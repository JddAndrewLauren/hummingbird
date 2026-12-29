//! Needs (#953): what a project, a group or a model is waiting for before
//! its real print, kept as a `needs` list on the project itself, on a group
//! or on a model's entry in `library.yaml` (`crate::groups` reads and writes
//! the file, and its safe-write rules hold here unchanged).
//!
//! A need has an id, a `kind`, a `text` and `done`. This version writes and
//! changes only the free-form kind, [`OTHER`]. A need of any other kind is
//! kept with every key it has, listed by the scan, and refused as a target
//! here: a tool that does not know what a kind means must not change it.
//!
//! **A need is named by where it sits and its id** ([`Target`]), so two
//! needs in different places may share an id. That is why a move
//! (`crate::moves`) carries needs along as they are and renames none.
//! [`groups::new_id`] still makes a fresh one unique in the file.
//!
//! A model with no entry gets one (at the top level) when a need is added
//! to it, and an entry carrying only needs is kept; an entry left with
//! nothing is dropped, as for flags. A loose model has no `library.yaml`,
//! and a wanted or missing model no file, so none of them takes a need.
//!
//! Nothing here decides what a need holds up, or which projects are ready
//! to print: the page does, in one place (`page/src/needs.ts`).

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use serde_yaml_ng::Value;

use crate::groups::{self, LibraryFile, Target, WriteError};

/// The free-form kind: text and a checkbox.
pub const OTHER: &str = "other";

/// The longest text a need takes, in characters.
const MAX_TEXT: usize = 300;

/// One need, as `library.yaml` holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Need {
    pub id: String,
    #[serde(default = "other")]
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub done: bool,
    /// Keys this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn other() -> String {
    OTHER.to_string()
}

/// One need, as the scan reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NeedView {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub done: bool,
}

/// The scan's view of a list of needs, in the file's order.
pub fn view(needs: &[Need]) -> Vec<NeedView> {
    needs.iter().map(|n| NeedView { id: n.id.clone(), kind: n.kind.clone(), text: n.text.clone(), done: n.done }).collect()
}

/// Reads a list, a bare `needs:` left by a hand edit being an empty one.
pub fn list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Need>, D::Error> {
    Ok(Option::<Vec<Need>>::deserialize(d)?.unwrap_or_default())
}

/// A change to one need; an absent field is left alone.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NeedPatch {
    pub text: Option<String>,
    pub done: Option<bool>,
}

/// Adds a free-form need at the end of `target`'s list and returns its id.
/// `stems` are the project's models that have files: only those take one.
pub fn add(project_dir: &Path, base: &str, target: &Target, text: &str, stems: &HashSet<String>) -> Result<String, WriteError> {
    groups::edit(project_dir, base, |file| {
        let text = clean_text(text)?;
        let id = groups::new_id(file, 'n');
        needs_of(file, target, stems)?.push(Need { id: id.clone(), kind: other(), text, done: false, extra: BTreeMap::new() });
        Ok(id)
    })
}

/// Rewords, ticks or unticks one need in place.
pub fn update(project_dir: &Path, base: &str, target: &Target, id: &str, patch: NeedPatch, stems: &HashSet<String>) -> Result<(), WriteError> {
    if patch.text.is_none() && patch.done.is_none() {
        return Err(WriteError::Invalid("name `text` or `done`".into()));
    }
    groups::edit(project_dir, base, |file| {
        let needs = needs_of(file, target, stems)?;
        let i = position(needs, id)?;
        if let Some(text) = &patch.text {
            needs[i].text = clean_text(text)?;
        }
        if let Some(done) = patch.done {
            needs[i].done = done;
        }
        Ok(())
    })
}

/// Removes one need.
pub fn remove(project_dir: &Path, base: &str, target: &Target, id: &str, stems: &HashSet<String>) -> Result<(), WriteError> {
    groups::edit(project_dir, base, |file| {
        let needs = needs_of(file, target, stems)?;
        let i = position(needs, id)?;
        needs.remove(i);
        if let Target::Model(path) = target {
            groups::drop_bare_entry(file, path);
        }
        Ok(())
    })
}

fn needs_of<'a>(file: &'a mut LibraryFile, target: &Target, stems: &HashSet<String>) -> Result<&'a mut Vec<Need>, WriteError> {
    Ok(match target {
        Target::Project => &mut file.needs,
        Target::Group(id) => &mut groups::group_mut(file, id)?.needs,
        Target::Model(path) => &mut groups::entry_mut(file, path, stems)?.needs,
    })
}

/// Where `id` is in `needs`, refusing a kind this version does not know.
fn position(needs: &[Need], id: &str) -> Result<usize, WriteError> {
    let i = needs.iter().position(|n| n.id == id).ok_or_else(|| WriteError::NoNeed(id.to_string()))?;
    if needs[i].kind != OTHER {
        return Err(WriteError::Invalid(format!("a need of kind `{}` cannot be changed by this version", needs[i].kind)));
    }
    Ok(i)
}

fn clean_text(text: &str) -> Result<String, WriteError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(WriteError::Invalid("a need says what it is waiting for: its text cannot be empty".into()));
    }
    if text.chars().count() > MAX_TEXT || text.contains(['\n', '\r']) {
        return Err(WriteError::Invalid(format!("a need is one line of at most {MAX_TEXT} characters")));
    }
    Ok(text.to_string())
}
