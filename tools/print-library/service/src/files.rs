//! Safe writes to the notebook's text files (#931), plan #924's inherited
//! rule: **a file that changed on disk since the page read it is never
//! overwritten**, and every write is atomic.
//!
//! - Every read hands the page a [`revision`] of the file's bytes, and every
//!   write names the revision it was based on. [`replace`] reads the file
//!   again first; if its revision is not the one named, nothing is written
//!   and the caller gets the file as it is now ([`WriteError::Stale`]), so
//!   the page can show it.
//! - A write goes to a hidden temporary file in the same folder, is flushed
//!   to disk, and is renamed over the target, so a reader sees the old file
//!   or the new one, never half of either. The temporary file is removed if
//!   anything fails before the rename.
//! - [`create`] makes a new file inside a new folder, and refuses when the
//!   folder already exists, so it never writes into anything already there.
//!
//! - [`write_all`] writes two files, **both or neither** (a move across
//!   projects, #930; a supply and the need naming it, #954): each new text
//!   goes to a temporary file beside its target and is flushed, and only
//!   then is each renamed over its target. If the second rename fails, the
//!   first file is put back as it was (its old bytes, or no file if there
//!   was none). If that fails too, the write is reported as [`Torn`], naming
//!   the file that holds it, and the other file's new text is kept beside it
//!   to recover by hand. Nothing covers the machine stopping between the two
//!   renames.
//!
//! The server answers one request at a time, so two of its own writes never
//! interleave between the check and the rename; an editor saving in that
//! window of a few microseconds is the one race left, and its save wins.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The revision of a file's bytes: FNV-1a over them, and their length,
/// the same one `library.yaml`'s writes name (#929). Not a security
/// measure; it only has to change when the bytes do.
pub use crate::groups::revision;

/// Why a write did not happen.
#[derive(Debug)]
pub enum WriteError {
    /// The file changed on disk since the named revision. Nothing was
    /// written; `text` and `revision` are the file as it is now.
    Stale { text: String, revision: String },
    /// The file is gone, or is not UTF-8 text.
    Unreadable(String),
    /// The folder a new file would go in already exists.
    Exists,
    Io(io::Error),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Stale { .. } => write!(f, "the file changed on disk since it was read; nothing was written"),
            WriteError::Unreadable(why) => write!(f, "the file cannot be read: {why}; nothing was written"),
            WriteError::Exists => write!(f, "that folder already exists; nothing was written"),
            WriteError::Io(e) => write!(f, "writing failed: {e}"),
        }
    }
}

impl std::error::Error for WriteError {}

impl From<io::Error> for WriteError {
    fn from(e: io::Error) -> Self {
        WriteError::Io(e)
    }
}

/// A text file as it is on disk, with its revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub revision: String,
}

/// Reads `path` as UTF-8 text with its revision.
pub fn read(path: &Path) -> Result<Text, WriteError> {
    let bytes = fs::read(path).map_err(|e| WriteError::Unreadable(e.to_string()))?;
    let revision = revision(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| WriteError::Unreadable("it is not UTF-8".to_string()))?;
    Ok(Text { text, revision })
}

/// Replaces `path` with what `change` makes of its text, if the file is
/// still at revision `base`. `change` sees the text as it is on disk and may
/// refuse with its own error. Returns the new revision. When `change`
/// returns the text unchanged, nothing is written.
pub fn replace<E: From<WriteError>>(path: &Path, base: &str, change: impl FnOnce(&str) -> Result<String, E>) -> Result<Text, E> {
    let now = read(path)?;
    if now.revision != base {
        return Err(WriteError::Stale { text: now.text, revision: now.revision }.into());
    }
    let next = change(&now.text)?;
    if next == now.text {
        return Ok(now);
    }
    atomic_write(path, next.as_bytes()).map_err(WriteError::from)?;
    Ok(Text { revision: revision(next.as_bytes()), text: next })
}

/// Creates the folder `dir` (which must not exist; its parent is created if
/// missing) and writes `name` in it atomically. On a failed write the new
/// folder is removed again, so a refused create leaves nothing behind.
pub fn create(dir: &Path, name: &str, text: &str) -> Result<Text, WriteError> {
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::create_dir(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(WriteError::Exists),
        Err(e) => return Err(e.into()),
    }
    if let Err(e) = atomic_write(&dir.join(name), text.as_bytes()) {
        let _ = fs::remove_dir(dir);
        return Err(e.into());
    }
    Ok(Text { text: text.to_string(), revision: revision(text.as_bytes()) })
}

/// One file to write: where, the new text, and the bytes it held when it
/// was read and checked (`None`: there was no file).
pub(crate) struct Pending {
    pub path: PathBuf,
    pub text: String,
    pub original: Option<Vec<u8>>,
}

/// A change checked and worked out, not written yet.
pub(crate) struct Prepared<T> {
    pub made: T,
    pub text: String,
    pub original: Option<Vec<u8>>,
}

impl<T> Prepared<T> {
    /// What it made, the revision its text will have, and the write itself.
    pub fn at(self, path: PathBuf) -> (T, String, Pending) {
        (self.made, revision(self.text.as_bytes()), Pending { path, text: self.text, original: self.original })
    }
}

/// Two files half written, and not undone.
#[derive(Debug)]
pub struct Torn {
    /// The file that holds the change.
    pub written: PathBuf,
    /// The other file's new text, left beside it to recover by hand.
    pub kept: Option<PathBuf>,
    pub cause: io::Error,
    pub rollback: io::Error,
}

impl fmt::Display for Torn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "it failed half way ({}) and could not be undone ({}): {} already holds it", self.cause, self.rollback, self.written.display())?;
        match &self.kept {
            Some(k) => write!(f, "; the other file's new text is kept at {} to recover by hand", k.display()),
            None => write!(f, "; the other file was not written"),
        }
    }
}

/// Why [`write_all`] did not write.
#[derive(Debug)]
pub(crate) enum BothError {
    /// Every file is as it was.
    Io(io::Error),
    Torn(Torn),
}

impl From<io::Error> for BothError {
    fn from(e: io::Error) -> Self {
        BothError::Io(e)
    }
}

#[cfg(test)]
thread_local! {
    /// Tests only: fail the rename of the write at this index.
    pub(crate) static FAIL_RENAME: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// Tests only: fail putting files back after a failed rename.
    pub(crate) static FAIL_ROLLBACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Writes `bytes` to a hidden temporary file beside `path`, flushed.
fn stage(path: &Path, bytes: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no folder to write in"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let mut tmp = tempfile::Builder::new().prefix(&format!(".{name}.")).tempfile_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    Ok(tmp)
}

/// Writes every file or none (see the module header), in order.
pub(crate) fn write_all(writes: &[Pending]) -> Result<(), BothError> {
    let staged = writes.iter().map(|w| stage(&w.path, w.text.as_bytes())).collect::<io::Result<Vec<_>>>()?;
    for (i, tmp) in staged.into_iter().enumerate() {
        #[cfg(test)]
        let tmp = if FAIL_RENAME.with(|f| f.get()) == Some(i) {
            return Err(undo(writes, i, io::Error::other("injected failure"), tmp));
        } else {
            tmp
        };
        if let Err(e) = tmp.persist(&writes[i].path) {
            return Err(undo(writes, i, e.error, e.file));
        }
    }
    Ok(())
}

/// After the rename of `writes[failed]` failed with `cause`: puts back the
/// files renamed before it. If that fails too, keeps the unwritten `staged`
/// file on disk, so its records can be recovered by hand.
fn undo(writes: &[Pending], failed: usize, cause: io::Error, staged: tempfile::NamedTempFile) -> BothError {
    match rollback(&writes[..failed]) {
        Ok(()) => BothError::Io(cause),
        Err((written, rollback)) => {
            let kept = staged.keep().ok().map(|(_, path)| path);
            BothError::Torn(Torn { written, kept, cause, rollback })
        }
    }
}

/// Puts back files already renamed over, as they were before. The first
/// that cannot be put back is answered, with why.
fn rollback(done: &[Pending]) -> Result<(), (PathBuf, io::Error)> {
    let mut failed = None;
    for w in done {
        let put = || -> io::Result<()> {
            #[cfg(test)]
            if FAIL_ROLLBACK.with(|f| f.get()) {
                return Err(io::Error::other("injected rollback failure"));
            }
            match &w.original {
                None => fs::remove_file(&w.path),
                Some(bytes) => stage(&w.path, bytes)?.persist(&w.path).map(|_| ()).map_err(|e| e.error),
            }
        };
        if let Err(e) = put() {
            failed.get_or_insert((w.path.clone(), e));
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Writes `bytes` beside `path` and renames the copy over it.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or_else(|| io::Error::other("no folder to write in"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.print-library-{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut file = fs::File::options().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        // Keep the file's permissions when it is being replaced.
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(s: &str) -> Result<String, WriteError> {
        Ok(s.to_uppercase())
    }

    #[test]
    fn a_revision_changes_with_the_bytes() {
        assert_eq!(revision(b"abc"), revision(b"abc"));
        assert_ne!(revision(b"abc"), revision(b"abd"));
        assert_ne!(revision(b""), revision(b"\0"));
    }

    #[test]
    fn replace_writes_when_the_revision_matches() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("README.md");
        fs::write(&path, "hello\n").unwrap();
        let base = read(&path).unwrap().revision;
        let out = replace(&path, &base, up).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "HELLO\n");
        assert_eq!(out.revision, revision(b"HELLO\n"));
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn replace_refuses_a_file_that_changed_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("README.md");
        fs::write(&path, "hello\n").unwrap();
        let base = read(&path).unwrap().revision;
        fs::write(&path, "edited by hand\n").unwrap();
        match replace(&path, &base, up) {
            Err(WriteError::Stale { text, revision: r }) => {
                assert_eq!(text, "edited by hand\n");
                assert_eq!(r, revision(b"edited by hand\n"));
            }
            other => panic!("expected Stale, got {other:?}"),
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited by hand\n");
    }

    #[test]
    fn replace_refuses_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(replace(&dir.path().join("gone.md"), "x", up), Err(WriteError::Unreadable(_))));
        assert!(!dir.path().join("gone.md").exists());
    }

    #[test]
    fn create_refuses_an_existing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("projects/new-one");
        create(&target, "README.md", "# New\n").unwrap();
        assert_eq!(fs::read_to_string(target.join("README.md")).unwrap(), "# New\n");
        assert!(matches!(create(&target, "README.md", "# Other\n"), Err(WriteError::Exists)));
        assert_eq!(fs::read_to_string(target.join("README.md")).unwrap(), "# New\n");
    }
}
