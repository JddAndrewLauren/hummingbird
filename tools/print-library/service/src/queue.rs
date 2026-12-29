//! The print queue (#933): `queue.yaml` at the root of the notebook's
//! **main clone**, read for the page and written by the queue routes.
//!
//! The queue is the library's own: its format is not shaped for hummingbird
//! items, and nothing here talks to hummingbird (plan #924). Version 1 is
//! documented in `../README.md` ("queue.yaml"); [`QueueFile`] is that format.
//!
//! **Rows.** Each names a model (a stem, repo-relative, as in
//! `library.yaml`), a quantity of at least one ([`MAX_QTY`] at most) and a
//! state ([`STATES`]). The array's order is the order rows were added; the
//! page sorts them for display, and rows are never ordered by hand. A row is
//! addressed by its index, which is safe because every write names the
//! revision it was based on.
//!
//! **Adding.** Only a **printable** model can be added: one with a file in
//! the synced model folder whose extension is on [`PRINTABLE`] (a mesh or a
//! sliced print). Adding a model with a row that is not printed yet adds one
//! to that row; otherwise a new row is appended, queued, quantity one. One
//! add may name several models (a group's "Queue all"); each is added once,
//! and one that cannot be added refuses the whole request.
//!
//! **A row whose model file is gone** is kept, written back as it was, and
//! reported as `missing`. Keys this version does not know are kept.
//!
//! **Safe writes**, as `crate::groups` does them: every read yields a
//! revision of the file's bytes ([`ABSENT`] when there is none); a write
//! naming another revision is refused ([`WriteError::Stale`]) and writes
//! nothing; a file that does not parse, or names another version, refuses
//! every write until it is fixed by hand; a write goes to a temporary file
//! beside `queue.yaml` and is renamed over it. Comments in a hand-edited
//! file do not survive a write from the page.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use crate::groups::revision;
use crate::models::is_model;
use crate::print_time::PrintTime;

/// The file's name at the main clone's root.
pub const FILE: &str = "queue.yaml";

/// The one version this tool reads and writes.
pub const VERSION: u32 = 1;

/// A row's states, in the order the page cycles them.
pub const STATES: &[&str] = &["queued", "printing", "printed"];

/// The largest quantity a row takes.
pub const MAX_QTY: u32 = 999;

/// The extensions that make a model printable (lower-case): meshes and
/// sliced prints. CAD exchange files are not printable as they are.
pub const PRINTABLE: &[&str] = &["stl", "3mf", "obj", "ply", "amf", "gcode", "bgcode"];

/// The revision of a notebook with no `queue.yaml`.
pub const ABSENT: &str = "absent";

/// `queue.yaml`, version 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueFile {
    pub version: u32,
    #[serde(default)]
    pub rows: Vec<Row>,
    /// Keys this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for QueueFile {
    fn default() -> Self {
        QueueFile { version: VERSION, rows: Vec::new(), extra: BTreeMap::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// Repo-relative, no extension: a model's stem.
    pub model: String,
    #[serde(default = "one")]
    pub qty: u32,
    #[serde(default = "queued")]
    pub state: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn one() -> u32 {
    1
}

fn queued() -> String {
    "queued".into()
}

/// What the queue route answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Queue {
    /// What a write must name: [`ABSENT`] or the bytes' revision.
    pub revision: String,
    /// Why the file could not be read; while set, writes are refused.
    pub error: Option<String>,
    /// In the file's order; a row's index is what a change names.
    pub rows: Vec<RowView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowView {
    pub model: String,
    pub qty: u32,
    pub state: String,
    /// The model has no file in the synced model folder any more.
    pub missing: bool,
    /// How long one print takes; [`read`] leaves it empty and
    /// `crate::print_time::fill` fills it in.
    pub time: Option<PrintTime>,
}

/// Parses a file's text. `Err` says why it cannot be used.
pub fn parse(text: &str) -> Result<QueueFile, String> {
    let file: QueueFile = serde_yaml_ng::from_str(text).map_err(|e| format!("{FILE} does not parse: {e}"))?;
    if file.version != VERSION {
        return Err(format!("{FILE} is version {}; this tool reads version {VERSION}", file.version));
    }
    Ok(file)
}

enum Read {
    Absent,
    Ok { file: QueueFile, revision: String },
    Broken { error: String, revision: String },
}

impl Read {
    fn revision(&self) -> &str {
        match self {
            Read::Absent => ABSENT,
            Read::Ok { revision, .. } | Read::Broken { revision, .. } => revision,
        }
    }
}

fn read_file(main_clone: &Path) -> io::Result<Read> {
    let bytes = match fs::read(main_clone.join(FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Read::Absent),
        Err(e) => return Err(e),
    };
    let revision = revision(&bytes);
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(Read::Broken { error: format!("{FILE} is not UTF-8"), revision });
    };
    Ok(match parse(&text) {
        Ok(file) => Read::Ok { file, revision },
        Err(error) => Read::Broken { error, revision },
    })
}

/// Reads the queue in `main_clone`, each row checked against the synced
/// model folder `models`.
pub fn read(main_clone: &Path, models: &Path) -> io::Result<Queue> {
    Ok(match read_file(main_clone)? {
        Read::Absent => Queue { revision: ABSENT.into(), error: None, rows: vec![] },
        Read::Broken { error, revision } => Queue { revision, error: Some(error), rows: vec![] },
        Read::Ok { file, revision } => Queue {
            revision,
            error: None,
            rows: file
                .rows
                .into_iter()
                .map(|r| RowView { missing: formats(models, &r.model).is_empty(), model: r.model, qty: r.qty, state: r.state, time: None })
                .collect(),
        },
    })
}

/// The model files sharing the stem `model` in `models`, each with its
/// lower-case extension. None for a stem that is not a plain repo-relative
/// path.
fn formats(models: &Path, model: &str) -> Vec<(String, PathBuf)> {
    let path = Path::new(model);
    let plain = !model.is_empty()
        && !model.contains('\0')
        && path.components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.')));
    let (Some(dir), Some(stem)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return vec![] };
    if !plain {
        return vec![];
    }
    let Ok(entries) = fs::read_dir(models.join(dir)) else { return vec![] };
    entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .filter(|(name, _)| is_model(name))
        .filter_map(|(name, path)| name.rsplit_once('.').filter(|(s, _)| *s == stem).map(|(_, ext)| (ext.to_ascii_lowercase(), path)))
        .collect()
}

/// Whether `model` has a printable file in `models`.
pub fn printable(models: &Path, model: &str) -> bool {
    !printable_files(models, model).is_empty()
}

/// `model`'s printable files in `models`, each with its lower-case extension.
pub fn printable_files(models: &Path, model: &str) -> Vec<(String, PathBuf)> {
    formats(models, model).into_iter().filter(|(ext, _)| PRINTABLE.contains(&ext.as_str())).collect()
}

/// A write refused, or failed.
#[derive(Debug)]
pub enum WriteError {
    /// The file changed on disk since the revision the write named.
    Stale,
    /// The file on disk cannot be read; it must be fixed by hand.
    Broken(String),
    /// The row named does not exist.
    NoRow(usize),
    /// The request itself is wrong.
    Invalid(String),
    Io(io::Error),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Stale => write!(f, "{FILE} changed on disk since the page read it; nothing was written"),
            WriteError::Broken(e) => write!(f, "{e}; fix it by hand, nothing was written"),
            WriteError::NoRow(i) => write!(f, "no row {i} in the queue"),
            WriteError::Invalid(m) => write!(f, "{m}"),
            WriteError::Io(e) => write!(f, "writing {FILE}: {e}"),
        }
    }
}

impl From<io::Error> for WriteError {
    fn from(e: io::Error) -> Self {
        WriteError::Io(e)
    }
}

/// Changes to one row; an absent field is left alone.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RowPatch {
    pub qty: Option<u32>,
    pub state: Option<String>,
}

/// Adds each of `models` once: one more on its unprinted row, else a new
/// queued row of one. Nothing is written if any model is not printable.
pub fn add(main_clone: &Path, models: &Path, base: &str, wanted: &[String]) -> Result<(), WriteError> {
    if wanted.is_empty() {
        return Err(WriteError::Invalid("name at least one model".into()));
    }
    if let Some(bad) = wanted.iter().find(|m| !printable(models, m)) {
        return Err(WriteError::Invalid(format!("`{bad}` is not a printable model in the synced model folder")));
    }
    edit(main_clone, base, |file| {
        let mut seen = Vec::new();
        for model in wanted {
            if seen.contains(&model) {
                continue;
            }
            seen.push(model);
            match file.rows.iter_mut().find(|r| &r.model == model && r.state != "printed") {
                Some(row) => row.qty = (row.qty + 1).min(MAX_QTY),
                None => file.rows.push(Row { model: model.clone(), qty: 1, state: queued(), extra: BTreeMap::new() }),
            }
        }
        Ok(())
    })
}

/// Changes row `index` in place.
pub fn update(main_clone: &Path, base: &str, index: usize, patch: RowPatch) -> Result<(), WriteError> {
    if let Some(qty) = patch.qty {
        if !(1..=MAX_QTY).contains(&qty) {
            return Err(WriteError::Invalid(format!("a quantity is 1 to {MAX_QTY}; remove the row instead of 0")));
        }
    }
    if let Some(state) = &patch.state {
        if !STATES.contains(&state.as_str()) {
            return Err(WriteError::Invalid(format!("`{state}` is not a state; one of {}", STATES.join(", "))));
        }
    }
    edit(main_clone, base, |file| {
        let row = file.rows.get_mut(index).ok_or(WriteError::NoRow(index))?;
        if let Some(qty) = patch.qty {
            row.qty = qty;
        }
        if let Some(state) = patch.state {
            row.state = state;
        }
        Ok(())
    })
}

/// Removes row `index`.
pub fn remove(main_clone: &Path, base: &str, index: usize) -> Result<(), WriteError> {
    edit(main_clone, base, |file| {
        if index >= file.rows.len() {
            return Err(WriteError::NoRow(index));
        }
        file.rows.remove(index);
        Ok(())
    })
}

/// Removes every printed row.
pub fn clear_printed(main_clone: &Path, base: &str) -> Result<(), WriteError> {
    edit(main_clone, base, |file| {
        file.rows.retain(|r| r.state != "printed");
        Ok(())
    })
}

/// Reads the file, checks `base` against it, applies `change`, and writes
/// the result atomically. Nothing is written when any step refuses.
fn edit(main_clone: &Path, base: &str, change: impl FnOnce(&mut QueueFile) -> Result<(), WriteError>) -> Result<(), WriteError> {
    let read = read_file(main_clone)?;
    if read.revision() != base {
        return Err(WriteError::Stale);
    }
    let mut file = match read {
        Read::Absent => QueueFile::default(),
        Read::Ok { file, .. } => file,
        Read::Broken { error, .. } => return Err(WriteError::Broken(error)),
    };
    change(&mut file)?;
    let text = serde_yaml_ng::to_string(&file).map_err(|e| WriteError::Io(io::Error::other(e)))?;
    let mut tmp = tempfile::Builder::new().prefix(".queue.yaml.").tempfile_in(main_clone)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(main_clone.join(FILE)).map_err(|e| WriteError::Io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_reads_with_defaults_and_keeps_unknown_keys() {
        let f = parse("version: 1\nrows:\n  - { model: a/b, colour: red }\n").unwrap();
        assert_eq!(f.rows[0].qty, 1);
        assert_eq!(f.rows[0].state, "queued");
        let back = parse(&serde_yaml_ng::to_string(&f).unwrap()).unwrap();
        assert_eq!(back, f);
        assert!(back.rows[0].extra.contains_key("colour"));
    }

    #[test]
    fn another_version_or_bad_yaml_is_refused() {
        assert!(parse("version: 2\n").unwrap_err().contains("version 2"));
        assert!(parse("rows: [\n").is_err());
        assert!(parse("rows: []\n").is_err(), "the version is required");
    }

    #[test]
    fn printable_means_a_mesh_or_a_sliced_print() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("p")).unwrap();
        for name in ["a.STL", "b.step", "c.gcode", "d.stl.bak"] {
            fs::write(dir.path().join("p").join(name), "x").unwrap();
        }
        assert!(printable(dir.path(), "p/a"));
        assert!(!printable(dir.path(), "p/b"));
        assert!(printable(dir.path(), "p/c"));
        assert!(!printable(dir.path(), "p/d"));
        assert!(!printable(dir.path(), "p/../p/a"));
    }
}
