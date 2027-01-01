//! The board's order: `board.yaml` at the root of the notebook's **main
//! clone**, read for the page's board and written when a card is put down.
//! Version 1 is documented in `../README.md` ("board.yaml"); [`BoardFile`]
//! is that format.
//!
//! **Order only.** A card's column is its status: a project's in its
//! write-up, a group's or a model's in `library.yaml` (`crate::groups`).
//! This file never says which column a card is in, only which card comes
//! before which, so the two cannot disagree: a card listed under a column it
//! has left is passed over by the page, and a card not listed is drawn first.
//!
//! **Cards** are named `project:<id>`, `group:<project>/<id>` or
//! `model:<stem>`. What a name points at is the page's to know; here it is a
//! line of text. A card is in one list at most: writing it into one column
//! takes it out of the others. A group moved to another project changes its
//! name here, and keeps its place ([`follow`]).
//!
//! **Safe writes**, as `crate::queue` does them: a write names the revision
//! it was based on and is refused when the file changed since or cannot be
//! read, and goes through a temporary file renamed over the old one.
//! [`follow`] alone names none: it changes names where they stand, in the
//! file as it is then, so there is no order it could lose.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use crate::files;
use crate::groups::{revision, STATUSES};

/// The file's name at the main clone's root.
pub const FILE: &str = "board.yaml";

/// The one version this tool reads and writes.
pub const VERSION: u32 = 1;

/// The revision of a notebook with no `board.yaml`.
pub const ABSENT: &str = "absent";

/// `board.yaml`, version 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardFile {
    pub version: u32,
    /// Each column's cards, top first, by status.
    #[serde(default)]
    pub columns: BTreeMap<String, Vec<String>>,
    /// Keys this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// What the board route answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Board {
    /// What a write must name: [`ABSENT`] or the bytes' revision.
    pub revision: String,
    /// Why the file could not be read; while set, writes are refused.
    pub error: Option<String>,
    pub columns: BTreeMap<String, Vec<String>>,
}

/// A write refused, or failed.
#[derive(Debug)]
pub enum WriteError {
    /// The file changed on disk since the revision the write named.
    Stale,
    /// The file on disk cannot be read; it must be fixed by hand.
    Broken(String),
    /// The request itself is wrong.
    Invalid(String),
    Io(io::Error),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Stale => write!(f, "{FILE} changed on disk since the page read it; nothing was written"),
            WriteError::Broken(e) => write!(f, "{e}; fix it by hand, nothing was written"),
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

/// One column's cards as they now stand, top first.
#[derive(Debug, Clone, Deserialize)]
pub struct Arrange {
    pub column: String,
    pub cards: Vec<String>,
}

/// Parses a file's text. `Err` says why it cannot be used.
pub fn parse(text: &str) -> Result<BoardFile, String> {
    let file: BoardFile = serde_yaml_ng::from_str(text).map_err(|e| format!("{FILE} does not parse: {e}"))?;
    if file.version != VERSION {
        return Err(format!("{FILE} is version {}; this tool reads version {VERSION}", file.version));
    }
    Ok(file)
}

/// The file with its revision; `Err` in the first place is why it cannot be used.
fn load(main_clone: &Path) -> io::Result<(Result<BoardFile, String>, String)> {
    match fs::read(main_clone.join(FILE)) {
        Ok(bytes) => {
            let file = std::str::from_utf8(&bytes).map_err(|_| format!("{FILE} is not UTF-8")).and_then(parse);
            Ok((file, revision(&bytes)))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Ok((Ok(BoardFile { version: VERSION, columns: BTreeMap::new(), extra: BTreeMap::new() }), ABSENT.into()))
        }
        Err(e) => Err(e),
    }
}

/// Reads the board's order in `main_clone`.
pub fn read(main_clone: &Path) -> io::Result<Board> {
    let (file, revision) = load(main_clone)?;
    Ok(match file {
        Ok(f) => Board { revision, error: None, columns: f.columns },
        Err(error) => Board { revision, error: Some(error), columns: BTreeMap::new() },
    })
}

/// Sets one column's order, and takes its cards out of every other column.
/// Answers the revision it left the file at.
pub fn arrange(main_clone: &Path, base: &str, change: Arrange) -> Result<String, WriteError> {
    let Arrange { column, cards } = change;
    if !STATUSES.contains(&column.as_str()) {
        return Err(WriteError::Invalid(format!("`{column}` is not a column; one of {}", STATUSES.join(", "))));
    }
    if let Some(bad) = cards.iter().find(|c| !is_card(c)) {
        return Err(WriteError::Invalid(format!("`{}` does not name a card", bad.escape_debug())));
    }
    let named: HashSet<&String> = cards.iter().collect();
    if named.len() != cards.len() {
        return Err(WriteError::Invalid("a card is named twice".into()));
    }
    let (file, now) = load(main_clone)?;
    if now != base {
        return Err(WriteError::Stale);
    }
    let mut file = file.map_err(WriteError::Broken)?;
    for list in file.columns.values_mut() {
        list.retain(|c| !named.contains(c));
    }
    file.columns.insert(column, cards);
    Ok(save(main_clone, file)?)
}

/// Follows groups moved from project `from` to project `to` (`crate::moves`),
/// `ids` being each one's id before and after: its card takes its new name
/// where the old one stood. A card already listed under a new name was left
/// by a group that is gone, and gives way. With none of them on the board, or
/// a file that cannot be read, nothing is written.
pub fn follow(main_clone: &Path, from: &str, to: &str, ids: &BTreeMap<String, String>) -> io::Result<()> {
    let (Ok(mut file), _) = load(main_clone)? else { return Ok(()) };
    let renamed: BTreeMap<String, String> = ids.iter().map(|(was, now)| (format!("group:{from}/{was}"), format!("group:{to}/{now}"))).collect();
    if !file.columns.values().flatten().any(|c| renamed.contains_key(c)) {
        return Ok(());
    }
    let taken: HashSet<&String> = renamed.values().collect();
    for list in file.columns.values_mut() {
        list.retain(|c| !taken.contains(c));
        for card in list {
            if let Some(now) = renamed.get(card) {
                card.clone_from(now);
            }
        }
    }
    save(main_clone, file).map(|_| ())
}

/// Writes `file`, leaving out columns with no card; answers its revision.
fn save(main_clone: &Path, mut file: BoardFile) -> io::Result<String> {
    file.columns.retain(|_, list| !list.is_empty());
    let text = serde_yaml_ng::to_string(&file).map_err(io::Error::other)?;
    files::atomic_write(&main_clone.join(FILE), text.as_bytes())?;
    Ok(revision(text.as_bytes()))
}

/// Whether `card` is one line naming a project, a group or a model.
fn is_card(card: &str) -> bool {
    let named = ["project:", "group:", "model:"].iter().any(|k| card.strip_prefix(k).is_some_and(|rest| !rest.trim().is_empty()));
    named && !card.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_version_or_bad_yaml_is_refused() {
        assert!(parse("version: 2\n").unwrap_err().contains("version 2"));
        assert!(parse("columns: [\n").is_err());
        assert!(parse("columns: {}\n").is_err(), "the version is required");
    }

    #[test]
    fn a_card_is_a_named_thing_on_one_line() {
        for good in ["project:box", "group:box/g1", "model:projects/box/models/lid (1)"] {
            assert!(is_card(good), "{good}");
        }
        for bad in ["", "box", "project:", "model: ", "shelf:box", "project:a\nb"] {
            assert!(!is_card(bad), "{bad:?}");
        }
    }
}
