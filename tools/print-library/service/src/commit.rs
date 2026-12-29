//! Committing from the page (#934): which files the page has changed since
//! the last commit, and the commit of exactly those.
//!
//! **The ledger.** Every write the page makes (a write-up field, a whole
//! document, a new project, a `library.yaml`, the queue, the supplies) is recorded, by
//! the server, in a small JSON file *outside* the notebook repo: beside the
//! config file for `serve`, in the demo's temp folder for `demo`. It names
//! the main clone it belongs to (a ledger for another clone is read as
//! empty) and, per repo-relative path, the [`revision`] of the bytes the
//! page last wrote there, whether something else had changed the file
//! first, and a few words on what the page did ([`record`]).
//!
//! **Whose change is it.** A file the page wrote is *the page's* when it
//! still holds what the page wrote and nothing else had touched it since
//! the last commit: its bytes before the page's first write equalled
//! `HEAD`'s (or, on a later write, equalled the page's own last write).
//! Otherwise it is *shared*: changed both by the page and by something else
//! (an editor, an agent, a checkout), before or after the page wrote. A
//! file that now equals `HEAD` (committed outside, or put back) is not
//! listed. A file only something else changed is never in the ledger, so
//! it is never listed and never committed.
//!
//! **The commit** ([`commit`]) takes the page's files and any shared ones
//! the page ticked, each named with the revision the page drew, and
//! commits exactly those with `git commit --only` (other staged changes
//! stay staged and out of the commit), as the clone's configured author,
//! with the message as typed: no attribution is added. A new file is first
//! marked with `git add --intent-to-add`, which `--only` needs, and
//! unmarked again if the commit fails. It commits to the branch the main
//! clone has checked out, and refuses, staging nothing, when `HEAD` is
//! detached or a merge, rebase, cherry-pick or revert is in progress, or
//! when a named file changed since the page drew it ([`CommitError`]).
//!
//! Nothing here pushes, pulls, fetches, stashes, resets, checks out or
//! switches a branch: the git commands it runs are read-only ones plus
//! `add --intent-to-add`, `commit --only` and, to undo a failed commit's
//! marks, `rm --cached` of exactly the files it marked.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

pub use crate::groups::revision;

/// A file that does not exist, as a revision.
pub const ABSENT: &str = "absent";

/// The ledger file's name, beside the config file or in the demo's folder.
pub const LEDGER_FILE: &str = "written.json";

/// What the page wrote to one file since the last commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The revision of the bytes the page last wrote.
    pub written: String,
    /// Whether something other than the page had changed the file before
    /// one of the page's writes.
    #[serde(default)]
    pub outside: bool,
    /// What the page did, in order, each once: `Edited the write-up of tool-wall`.
    #[serde(default)]
    pub what: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Ledger {
    version: u32,
    main_clone: PathBuf,
    files: BTreeMap<String, Entry>,
}

fn load(ledger: &Path, main_clone: &Path) -> Ledger {
    let fresh = Ledger { version: 1, main_clone: main_clone.to_path_buf(), files: BTreeMap::new() };
    let Ok(text) = fs::read_to_string(ledger) else { return fresh };
    match serde_json::from_str::<Ledger>(&text) {
        Ok(l) if l.version == 1 && l.main_clone == main_clone => l,
        _ => fresh,
    }
}

fn save(ledger: &Path, l: &Ledger) -> io::Result<()> {
    let dir = ledger.parent().ok_or_else(|| io::Error::other("the ledger has no folder"))?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{LEDGER_FILE}.{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec_pretty(l).expect("the ledger always serializes"))?;
    fs::rename(&tmp, ledger)
}

/// Runs git in `repo` with `args`; its stdout, or its stderr as the error.
fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running git: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// `rel`'s bytes in `HEAD`, or `None` when `HEAD` has no such file (or no
/// commit yet).
fn at_head(repo: &Path, rel: &str) -> Option<Vec<u8>> {
    git(repo, &["cat-file", "blob", &format!("HEAD:{rel}")]).ok()
}

fn rev_of(bytes: Option<&[u8]>) -> String {
    bytes.map_or_else(|| ABSENT.to_string(), revision)
}

/// Records one write the page made to `rel` (repo-relative): `before` is
/// the file's bytes just before it (`None` when it did not exist), `after`
/// what the page wrote, `what` a few words on it. Called by the server
/// after each successful write that changed a file.
pub fn record(ledger: &Path, main_clone: &Path, rel: &str, before: Option<&[u8]>, after: &[u8], what: &str) -> io::Result<()> {
    let mut l = load(ledger, main_clone);
    let head = at_head(main_clone, rel);
    if head.as_deref() == Some(after) {
        // Put back as it was committed: nothing of the page's is left there.
        l.files.remove(rel);
        return save(ledger, &l);
    }
    let clean_before = head.as_deref() == before;
    let entry = match l.files.remove(rel) {
        // The file was as committed: whatever the ledger said is history.
        _ if clean_before => Entry { written: String::new(), outside: false, what: Vec::new() },
        // As the page last left it: the earlier writes still stand.
        Some(e) if e.written == rev_of(before) => e,
        // Changed by something else since the page last wrote it, or never
        // written by the page and already changed.
        Some(e) => Entry { outside: true, ..e },
        None => Entry { written: String::new(), outside: true, what: Vec::new() },
    };
    let mut entry = Entry { written: revision(after), ..entry };
    if !entry.what.iter().any(|w| w == what) {
        entry.what.push(what.to_string());
    }
    l.files.insert(rel.to_string(), entry);
    save(ledger, &l)
}

/// One file the page has changed since the last commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub path: String,
    /// The file's revision now ([`ABSENT`] when it is gone).
    pub revision: String,
    /// `true`: only the page changed it, and it is committed by default.
    /// `false`: shared, changed by the page and by something else; left
    /// out unless named.
    pub mine: bool,
    pub what: Vec<String>,
}

/// What the commit card shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    /// The branch the main clone has checked out; `None` when detached.
    pub branch: Option<String>,
    /// Why a commit would be refused now, if it would.
    pub blocked: Option<String>,
    /// The page's files first, then the shared ones, each by path.
    pub files: Vec<Changed>,
    /// A message summing up the page's own files, to start from.
    pub message: String,
}

/// The operation in progress in the main clone that a commit must not
/// interrupt, if any.
fn in_progress(repo: &Path) -> Result<Option<&'static str>, String> {
    const MARKS: &[(&str, &str)] = &[
        ("MERGE_HEAD", "a merge"),
        ("rebase-merge", "a rebase"),
        ("rebase-apply", "a rebase"),
        ("CHERRY_PICK_HEAD", "a cherry-pick"),
        ("REVERT_HEAD", "a revert"),
    ];
    let mut args = vec!["rev-parse"];
    for (mark, _) in MARKS {
        args.extend(["--git-path", mark]);
    }
    let out = git(repo, &args)?;
    let paths = String::from_utf8_lossy(&out);
    for ((_, what), line) in MARKS.iter().zip(paths.lines()) {
        let p = Path::new(line);
        if repo.join(p).exists() {
            return Ok(Some(what));
        }
    }
    Ok(None)
}

/// The commit card's state: the branch, whether a commit would be refused
/// and why, and every file the page has changed since the last commit.
pub fn status(ledger: &Path, main_clone: &Path) -> Result<Status, String> {
    let branch = git(main_clone, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .filter(|b| !b.is_empty());
    let blocked = match (in_progress(main_clone)?, &branch) {
        (Some(what), _) => Some(format!("{what} is in progress in the notebook; finish or abort it in a terminal, then commit")),
        (None, None) => Some("the notebook has no branch checked out (HEAD is detached); check one out in a terminal, then commit".to_string()),
        (None, Some(_)) => None,
    };
    let l = load(ledger, main_clone);
    let mut files: Vec<Changed> = Vec::new();
    for (rel, entry) in &l.files {
        let now = fs::read(main_clone.join(rel)).ok();
        if now == at_head(main_clone, rel) {
            continue;
        }
        let revision = rev_of(now.as_deref());
        let mine = !entry.outside && revision == entry.written;
        files.push(Changed { path: rel.clone(), revision, mine, what: entry.what.clone() });
    }
    files.sort_by(|a, b| b.mine.cmp(&a.mine).then(a.path.cmp(&b.path)));
    let message = message(&files);
    Ok(Status { branch, blocked, files, message })
}

/// A short summary of what the page did to its own files: one line when it
/// fits, else a count with a line each below.
pub fn message(files: &[Changed]) -> String {
    let mut said: Vec<&str> = Vec::new();
    for f in files.iter().filter(|f| f.mine) {
        for w in &f.what {
            if !said.contains(&w.as_str()) {
                said.push(w);
            }
        }
    }
    match said.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        many => {
            let line = many.join("; ");
            if line.len() <= 72 {
                return line;
            }
            let n = files.iter().filter(|f| f.mine).count();
            let mut out = format!("Print library: changes to {n} file{}\n", if n == 1 { "" } else { "s" });
            for w in many {
                out.push_str(&format!("\n- {w}"));
            }
            out
        }
    }
}

/// One file the page asks to commit, at the revision it drew.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub path: String,
    pub revision: String,
}

/// Why a commit did not happen. Nothing was staged in any of them.
#[derive(Debug)]
pub enum CommitError {
    /// A merge or rebase is in progress, or `HEAD` is detached.
    Blocked(String),
    /// A named file changed since the page drew it.
    Stale(String),
    /// The request is wrong: no message, no files, or a file the page did
    /// not change.
    Invalid(String),
    /// git refused (a hook, say) or could not run.
    Git(String),
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommitError::Blocked(why) => write!(f, "not committed: {why}"),
            CommitError::Stale(path) => write!(f, "not committed: {path} changed since the list was drawn; nothing was staged"),
            CommitError::Invalid(why) => write!(f, "not committed: {why}"),
            CommitError::Git(why) => write!(f, "not committed: git said: {why}"),
        }
    }
}

impl std::error::Error for CommitError {}

/// A commit made.
#[derive(Debug, Clone, Serialize)]
pub struct Made {
    /// Its short id.
    pub commit: String,
    pub branch: String,
}

/// Commits exactly `picks` with `message` to the main clone's branch, and
/// drops them from the ledger. See the module header for every refusal.
pub fn commit(ledger: &Path, main_clone: &Path, message: &str, picks: &[Pick]) -> Result<Made, CommitError> {
    if message.trim().is_empty() {
        return Err(CommitError::Invalid("the message is empty".to_string()));
    }
    if picks.is_empty() {
        return Err(CommitError::Invalid("no file was chosen".to_string()));
    }
    let now = status(ledger, main_clone).map_err(CommitError::Git)?;
    if let Some(why) = now.blocked {
        return Err(CommitError::Blocked(why));
    }
    let branch = now.branch.unwrap_or_default();
    let mut paths: Vec<&str> = Vec::new();
    for pick in picks {
        let Some(file) = now.files.iter().find(|f| f.path == pick.path) else {
            return Err(CommitError::Invalid(format!("{} is not a file the page changed since the last commit", pick.path)));
        };
        if file.revision != pick.revision {
            return Err(CommitError::Stale(pick.path.clone()));
        }
        if !paths.contains(&pick.path.as_str()) {
            paths.push(&pick.path);
        }
    }

    // `--only` takes only paths git knows: mark the new ones first.
    let mut ls = vec!["ls-files", "-z", "--"];
    ls.extend(&paths);
    let known = git(main_clone, &ls).map_err(CommitError::Git)?;
    let known: Vec<&[u8]> = known.split(|b| *b == 0).filter(|p| !p.is_empty()).collect();
    let new: Vec<&str> = paths.iter().copied().filter(|p| !known.contains(&p.as_bytes())).collect();
    if !new.is_empty() {
        let mut add = vec!["add", "--intent-to-add", "--"];
        add.extend(&new);
        git(main_clone, &add).map_err(CommitError::Git)?;
    }
    let mut args = vec!["commit", "--only", "--quiet", "-m", message, "--"];
    args.extend(&paths);
    if let Err(why) = git(main_clone, &args) {
        if !new.is_empty() {
            let mut rm = vec!["rm", "--cached", "--quiet", "--"];
            rm.extend(&new);
            let _ = git(main_clone, &rm);
        }
        return Err(CommitError::Git(why));
    }
    let id = git(main_clone, &["rev-parse", "--short", "HEAD"]).map_err(CommitError::Git)?;

    let mut l = load(ledger, main_clone);
    for p in &paths {
        l.files.remove(*p);
    }
    // The commit stands even if the ledger cannot be saved: committed files
    // equal HEAD and drop out of the status by themselves.
    let _ = save(ledger, &l);
    Ok(Made { commit: String::from_utf8_lossy(&id).trim().to_string(), branch })
}
