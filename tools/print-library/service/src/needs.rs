//! Needs (#953): what a project, a group or a model is waiting for before
//! its real print, kept as a `needs` list on the project itself, on a group
//! or on a model's entry in `library.yaml` (`crate::groups` reads and writes
//! the file, and its safe-write rules hold here unchanged).
//!
//! A need has an id and a `kind`. The free-form kind, [`OTHER`], has a
//! `text` and `done`. The [`SUPPLY`] kind (#954) has only the id of a
//! `supply` in the notebook's `supplies.yaml` (`crate::supplies`): its state
//! is always the supply's, so it is added and removed here and never ticked,
//! and the scan reports a `done` found on one as false. Adding one can make
//! the supply too, and then both files are written or neither
//! (`crate::files::write_all`), `supplies.yaml` first: if the machine stops
//! between the two, what is left is a supply nothing names, which the next
//! write drops.
//!
//! The [`TEST`] kind (#955) has the stem of the `model` to print and judge
//! first, an optional `text` saying what it checks, and `done`, true only
//! once the operator says it passed: nothing here reads the queue to decide
//! it. Failing one ([`fail`]) leaves it unmet and keeps in `failed` the ids
//! of the prints judged (`crate::queue`), so those are not asked about
//! again and a later print is. The stem is found wherever the model is now,
//! so neither a move of it nor of the need changes the need.
//!
//! A need of any other kind is
//! kept with every key it has, listed by the scan, and refused as a target
//! here: a tool that does not know what a kind means must not change it.
//! A need is held as the mapping it was read as ([`Need`]), so one that a
//! write did not touch goes back key for key; a null reads as absent, and a
//! bare number or boolean as text.
//!
//! **A need is named by where it sits and its id** ([`Target`]), so two
//! needs in different places may share an id. That is why a move
//! (`crate::moves`) carries needs along as they are and renames none.
//! [`groups::new_id`] still makes a fresh one unique in the file.
//!
//! A model with no entry gets one (at the top level) when a need is added
//! to it, and an entry carrying only needs is kept; an entry left with
//! nothing is dropped, as for flags, unless it is what places the model in
//! this project. A loose model has no `library.yaml`,
//! and a wanted or missing model no file, so none of them takes a need.
//!
//! Nothing here decides what a need holds up, or which projects are ready
//! to print: the page does, in one place (`page/src/needs.ts`).

use std::collections::HashSet;
use std::path::Path;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_yaml_ng::{Mapping, Value};

use crate::files;
use crate::groups::{self, LibraryFile, Target, WriteError, Wrote};
use crate::queue;
use crate::supplies;

/// The free-form kind: text and a checkbox.
pub const OTHER: &str = "other";

/// Waiting on a supply: the id of one in `supplies.yaml` (#954).
pub const SUPPLY: &str = "supply";

/// Waiting on a test print to pass (#955).
pub const TEST: &str = "test";

/// The longest text a need takes, in characters.
const MAX_TEXT: usize = 300;

/// One need, as `library.yaml` holds it: the mapping itself, so what this
/// version does not know, and what a hand edit left out or null, is written
/// back as it was. Reading checks it has an `id` and that the keys known
/// here hold what they should.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Need(Mapping);

impl<'de> Deserialize<'de> for Need {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[allow(dead_code)] // Read only to check the types.
        struct Known {
            id: String,
            kind: Option<String>,
            text: Option<String>,
            done: Option<bool>,
        }
        let map = Mapping::deserialize(d)?;
        // A bare number or boolean is text here, and stays what it is in `map`.
        let mut read = map.clone();
        for key in ["id", "kind", "text"] {
            if let Some(text) = read.get(key).and_then(supplies::scalar) {
                read.insert(key.into(), text.into());
            }
        }
        Known::deserialize(Value::Mapping(read)).map_err(D::Error::custom)?;
        Ok(Need(map))
    }
}

impl Need {
    fn new(id: &str, text: String) -> Self {
        let mut need = Need(Mapping::new());
        need.set("id", id.into());
        need.set("kind", OTHER.into());
        need.set("text", text.into());
        need.set("done", false.into());
        need
    }

    fn on(id: &str, supply: &str) -> Self {
        let mut need = Need(Mapping::new());
        need.set("id", id.into());
        need.set("kind", SUPPLY.into());
        need.set("supply", supply.into());
        need
    }

    fn testing(id: &str, model: &str, text: String) -> Self {
        let mut need = Need(Mapping::new());
        need.set("id", id.into());
        need.set("kind", TEST.into());
        need.set("model", model.into());
        need.set("text", text.into());
        need.set("done", false.into());
        need
    }

    fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.into(), value);
    }

    fn str(&self, key: &str) -> Option<String> {
        self.0.get(key).and_then(supplies::scalar)
    }

    pub fn id(&self) -> String {
        self.str("id").unwrap_or_default()
    }

    pub fn kind(&self) -> String {
        self.str("kind").unwrap_or_else(|| OTHER.into())
    }

    pub fn text(&self) -> String {
        self.str("text").unwrap_or_default()
    }

    pub fn done(&self) -> bool {
        self.kind() != SUPPLY && self.0.get("done").and_then(Value::as_bool).unwrap_or(false)
    }

    /// The id of the supply it names, if any.
    pub fn supply(&self) -> Option<String> {
        self.str("supply")
    }

    /// The stem of the model it tests, if any.
    fn model(&self) -> Option<String> {
        self.str("model")
    }

    /// The prints that failed it, by id; `None` until it was failed.
    fn failed(&self) -> Option<Vec<String>> {
        Some(self.0.get("failed")?.as_sequence()?.iter().filter_map(supplies::scalar).collect())
    }
}

/// One need, as the scan reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NeedView {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub done: bool,
    /// Only on a need of kind [`SUPPLY`] that names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supply: Option<String>,
    /// Only on a need of kind [`TEST`] that names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Only on a need of kind [`TEST`] that was failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<Vec<String>>,
}

/// The scan's view of a list of needs, in the file's order.
pub fn view(needs: &[Need]) -> Vec<NeedView> {
    needs
        .iter()
        .map(|n| NeedView {
            id: n.id(),
            kind: n.kind(),
            text: n.text(),
            done: n.done(),
            supply: n.supply().filter(|_| n.kind() == SUPPLY),
            model: n.model().filter(|_| n.kind() == TEST),
            failed: n.failed().filter(|_| n.kind() == TEST),
        })
        .collect()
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

/// A new need: a free-form `text`, a `supply`, or a `test` print of a model
/// of the project (a stem), with what it checks as its `text` if anything.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewNeed {
    pub text: Option<String>,
    pub supply: Option<SupplyChoice>,
    pub test: Option<String>,
}

/// The supply a new need waits on: one in the file, by `id`, or a new one,
/// by `name`, made against `revision` of `supplies.yaml`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SupplyChoice {
    pub id: Option<String>,
    pub name: Option<String>,
    pub needs_drying: Option<bool>,
    pub revision: Option<String>,
}

/// A need added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub need: Wrote<String>,
    /// The revision this left `supplies.yaml` at, when it made a supply.
    pub supplies: Option<String>,
}

/// Adds a need at the end of `target`'s list. `stems` are the project's
/// models that have files: only those take one, and only those printable in
/// the synced model folder `models` can be a test print.
pub fn add(main_clone: &Path, models: &Path, project_dir: &Path, base: &str, target: &Target, new: &NewNeed, stems: &HashSet<String>) -> Result<Added, WriteError> {
    let one = |need| Added { need, supplies: None };
    match (&new.text, &new.supply, &new.test) {
        (text, None, Some(model)) => {
            if !stems.contains(model) {
                return Err(WriteError::NoModel(model.clone()));
            }
            if !queue::printable(models, model) {
                return Err(WriteError::Invalid(format!("`{model}` is not printable as it is")));
            }
            groups::edit(project_dir, base, |file| {
                let text = clean_line(text.as_deref().unwrap_or_default())?;
                let id = groups::new_id(file, 'n');
                needs_of(file, target, stems)?.push(Need::testing(&id, model, text));
                Ok(id)
            })
            .map(one)
        }
        (Some(text), None, None) => groups::edit(project_dir, base, |file| {
            let text = clean_text(text)?;
            let id = groups::new_id(file, 'n');
            needs_of(file, target, stems)?.push(Need::new(&id, text));
            Ok(id)
        })
        .map(one),
        (None, Some(SupplyChoice { id: Some(supply), name: None, .. }), None) => {
            supplies::check(main_clone, supply)?;
            groups::edit(project_dir, base, |file| wait_on(file, target, supply, stems)).map(one)
        }
        (None, Some(SupplyChoice { id: None, name: Some(name), needs_drying, revision: Some(from) }), None) => {
            let supply = supplies::prepare_new(main_clone, from, name, needs_drying.unwrap_or(false))?;
            let need = groups::prepare(project_dir, base, |file| wait_on(file, target, &supply.made, stems))?;
            let (_, supplies, first) = supply.at(main_clone.join(supplies::FILE));
            let (made, revision, second) = need.at(project_dir.join(groups::FILE));
            files::write_all(&[first, second])?;
            Ok(Added { need: Wrote { made, revision }, supplies: Some(supplies) })
        }
        _ => Err(WriteError::Invalid("name a `text`, a `test` print's model, or a `supply` by its `id` or by a new `name` and the `revision` of supplies.yaml".into())),
    }
}

fn wait_on(file: &mut LibraryFile, target: &Target, supply: &str, stems: &HashSet<String>) -> Result<String, WriteError> {
    let id = groups::new_id(file, 'n');
    let needs = needs_of(file, target, stems)?;
    if needs.iter().any(|n| n.kind() == SUPPLY && n.supply().as_deref() == Some(supply)) {
        return Err(WriteError::Invalid("it is already waiting on that supply".into()));
    }
    needs.push(Need::on(&id, supply));
    Ok(id)
}

/// Rewords, ticks or unticks one need in place; ticking a test print is
/// saying it passed.
pub fn update(project_dir: &Path, base: &str, target: &Target, id: &str, patch: NeedPatch, stems: &HashSet<String>) -> Result<Wrote<()>, WriteError> {
    if patch.text.is_none() && patch.done.is_none() {
        return Err(WriteError::Invalid("name `text` or `done`".into()));
    }
    groups::edit(project_dir, base, |file| {
        let needs = needs_of(file, target, stems)?;
        let i = position(needs, id, &[OTHER, TEST])?;
        if let Some(text) = &patch.text {
            let text = if needs[i].kind() == TEST { clean_line(text)? } else { clean_text(text)? };
            needs[i].set("text", text.into());
        }
        if let Some(done) = patch.done {
            needs[i].set("done", done.into());
        }
        Ok(())
    })
}

/// Says a test print failed (#955): it is unmet, and every print of its
/// model in the queue at `queue_base` is remembered as judged. A print with
/// no id is given one, and then both files are written or neither,
/// `queue.yaml` first: an id nothing names means nothing.
pub fn fail(main_clone: &Path, project_dir: &Path, base: &str, target: &Target, id: &str, queue_base: &str, stems: &HashSet<String>) -> Result<Wrote<()>, WriteError> {
    let mut named = None;
    let need = groups::prepare(project_dir, base, |file| {
        let needs = needs_of(file, target, stems)?;
        let need = needs.iter_mut().find(|n| n.id() == id).ok_or_else(|| WriteError::NoNeed(id.to_string()))?;
        if need.kind() != TEST {
            return Err(WriteError::Invalid("only a test print can fail".into()));
        }
        let judged = queue::judge(main_clone, queue_base, &need.model().unwrap_or_default())?;
        need.set("done", false.into());
        need.set("failed", judged.prints.into_iter().map(Value::from).collect::<Vec<_>>().into());
        named = judged.write;
        Ok(())
    })?;
    let (made, revision, second) = need.at(project_dir.join(groups::FILE));
    let mut writes: Vec<_> = named.map(|q| q.at(main_clone.join(queue::FILE)).2).into_iter().collect();
    writes.push(second);
    files::write_all(&writes)?;
    Ok(Wrote { made, revision })
}

/// Removes one need.
pub fn remove(project_dir: &Path, base: &str, target: &Target, id: &str, stems: &HashSet<String>) -> Result<Wrote<()>, WriteError> {
    groups::edit(project_dir, base, |file| {
        let needs = needs_of(file, target, stems)?;
        let i = position(needs, id, &[OTHER, SUPPLY, TEST])?;
        needs.remove(i);
        if let Target::Model(path) = target {
            groups::drop_bare_entry(project_dir, file, path);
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

/// Where `id` is in `needs`, refusing a kind not in `kinds`.
fn position(needs: &[Need], id: &str, kinds: &[&str]) -> Result<usize, WriteError> {
    let i = needs.iter().position(|n| n.id() == id).ok_or_else(|| WriteError::NoNeed(id.to_string()))?;
    if needs[i].kind() == SUPPLY && !kinds.contains(&SUPPLY) {
        return Err(WriteError::Invalid("a need for a supply is met by its supply; change that".into()));
    }
    if !kinds.contains(&needs[i].kind().as_str()) {
        return Err(WriteError::Invalid(format!("a need of kind `{}` cannot be changed by this version", needs[i].kind())));
    }
    Ok(i)
}

fn clean_text(text: &str) -> Result<String, WriteError> {
    let text = clean_line(text)?;
    if text.is_empty() {
        return Err(WriteError::Invalid("a need says what it is waiting for: its text cannot be empty".into()));
    }
    Ok(text)
}

/// One line, which may be empty.
fn clean_line(text: &str) -> Result<String, WriteError> {
    let text = text.trim();
    if text.chars().count() > MAX_TEXT || text.contains(['\n', '\r']) {
        return Err(WriteError::Invalid(format!("a need is one line of at most {MAX_TEXT} characters")));
    }
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{FAIL_RENAME, FAIL_ROLLBACK};
    use crate::fixture;
    use std::fs;

    #[test]
    fn a_new_supply_and_its_need_are_both_written_or_neither() {
        // The library.yaml written to is there (tool-wall) or not (cable-tidy), and so is supplies.yaml.
        for (project, supplies_there) in [("tool-wall", true), ("tool-wall", false), ("cable-tidy", true)] {
            let tmp = tempfile::tempdir().unwrap();
            let main = fixture::build(&fixture::shipped(), tmp.path()).unwrap().main_clone;
            let dir = main.join("projects").join(project);
            let files = [main.join(supplies::FILE), dir.join(groups::FILE)];
            if !supplies_there {
                fs::remove_file(&files[0]).unwrap();
            }
            let read = || files.each_ref().map(|f| fs::read(f).ok());
            let was = read();
            let base = groups::read(&dir).unwrap().revision().to_string();
            let choice = SupplyChoice { name: Some("Magnets".into()), revision: Some(supplies::read(&main).revision), ..Default::default() };
            let new = NewNeed { supply: Some(choice), ..Default::default() };
            let go = || add(&main, tmp.path(), &dir, &base, &Target::Project, &new, &HashSet::new());

            for i in 0..2 {
                FAIL_RENAME.with(|f| f.set(Some(i)));
                assert!(matches!(go(), Err(WriteError::Io(_))));
                assert_eq!(read(), was, "{project}: rename {i} failed");
            }
            FAIL_ROLLBACK.with(|f| f.set(true));
            let err = go().unwrap_err();
            FAIL_RENAME.with(|f| f.set(None));
            FAIL_ROLLBACK.with(|f| f.set(false));
            let WriteError::Torn(t) = &err else { panic!("not torn: {err}") };
            assert_eq!(t.written, files[0]);
            let kept = t.kept.as_ref().unwrap();
            assert!(fs::read_to_string(kept).unwrap().contains("kind: supply"), "the need's file is kept beside it");
            assert_eq!(kept.parent(), Some(dir.as_path()));
        }
    }

    #[test]
    fn a_failed_print_with_no_id_is_named_in_both_files_or_neither() {
        const CLIP: &str = "projects/cable-tidy/clip-small";
        let tmp = tempfile::tempdir().unwrap();
        let main = fixture::build(&fixture::shipped(), tmp.path()).unwrap().main_clone;
        let dir = main.join("projects/tool-wall");
        let files = [main.join(queue::FILE), dir.join(groups::FILE)];
        fs::write(&files[0], format!("version: 1\nrows:\n  - {{model: {CLIP}, state: printed}}\n")).unwrap();
        fs::write(&files[1], format!("version: 1\nneeds:\n  - {{id: n1, kind: test, model: {CLIP}, done: true}}\n")).unwrap();
        let read = || files.each_ref().map(|f| fs::read_to_string(f).unwrap());
        let was = read();
        let revision = |i: usize| groups::revision(was[i].as_bytes());
        let go = || fail(&main, &dir, &revision(1), &Target::Project, "n1", &revision(0), &HashSet::new());

        for i in 0..2 {
            FAIL_RENAME.with(|f| f.set(Some(i)));
            assert!(matches!(go(), Err(WriteError::Io(_))));
            assert_eq!(read(), was, "rename {i} failed");
        }
        FAIL_RENAME.with(|f| f.set(None));
        let done = go().unwrap();
        assert_eq!(done.revision, groups::revision(read()[1].as_bytes()));
        let need = groups::parse(&read()[1]).unwrap().needs.remove(0);
        assert!(!need.done());
        let failed = need.failed().unwrap();
        assert_eq!(failed.len(), 1);
        assert!(read()[0].contains(&format!("print: {}", failed[0])));
    }
}
