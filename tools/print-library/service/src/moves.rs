//! Moving a group or a model to another group (#930), in the same project
//! or another one: the one write that can touch two projects' `library.yaml`.
//!
//! **What a move changes.** Placement only. A model is moved by changing
//! which group its entry names (an entry is added if it had none); a group
//! by changing its `parent`. Nothing else in the record changes, and **no
//! file on disk moves**: the tree is a view over the files (plan #924).
//!
//! **Who owns a model** (scan's rule too, `crate::scan`): the project whose
//! `library.yaml` lists it; a model no file lists belongs to the project
//! whose folder holds it. So a model moved into another project is listed
//! there and no longer in its old project's file, whatever folder its files
//! sit in. [`owners`] decides it for every model at once.
//!
//! **Across projects** a model's entry, or a group with everything below it
//! (its descendants, the entries placed in any of them, its wanted models),
//! leaves the source file and joins the destination's, keeping its flags,
//! notes and unknown keys. An id the destination already uses is replaced by
//! a fresh one ([`groups::new_id`]), and the answer says which ([`Moved::ids`]).
//!
//! **Refused**: a group into itself or anything below it, anything into the
//! place it already is, a destination group that does not exist, a project
//! whose file cannot be read, and (as every write) a file that changed on
//! disk since the revision the page read ([`groups::WriteError::Stale`]).
//!
//! **Both or neither.** Both files are read and checked, both new texts are
//! written to temporary files beside their targets and flushed, and only
//! then is each renamed over its target. If the second rename fails, the
//! first file is put back as it was (its old bytes, or no file if there was
//! none), so a failure midway leaves both files as they were. Iterations
//! stay settled on both sides (`groups::settle_iterations`).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::groups::{self, LibraryFile, ModelEntry, Read, WriteError};
use crate::scan;

/// What is being moved: exactly one of `group` and `model`.
#[derive(Debug, Clone, Deserialize)]
pub struct MoveRequest {
    pub from: Side,
    #[serde(default)]
    pub group: Option<String>,
    /// A model's stem, repo-relative.
    #[serde(default)]
    pub model: Option<String>,
    pub to: Destination,
}

/// The project a thing is moved out of, and the revision of its file the page read.
#[derive(Debug, Clone, Deserialize)]
pub struct Side {
    pub project: String,
    pub revision: String,
}

/// Where it goes: a group in `project`, or its top level (`group` null).
#[derive(Debug, Clone, Deserialize)]
pub struct Destination {
    pub project: String,
    /// The destination file's revision; needed only for another project.
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
}

/// A move done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The projects whose files were written: the source, then the
    /// destination if it is another.
    pub projects: Vec<String>,
    /// Each moved group's id before and after: the same unless the
    /// destination already used it.
    pub ids: BTreeMap<String, String>,
}

/// A move refused, or failed.
#[derive(Debug)]
pub enum MoveError {
    /// A project named is not in the notebook.
    NoProject(String),
    /// Refused or failed as any group write is.
    Write(WriteError),
}

impl std::fmt::Display for MoveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveError::NoProject(id) => write!(f, "no project `{id}` in the notebook"),
            MoveError::Write(e) => e.fmt(f),
        }
    }
}

impl From<WriteError> for MoveError {
    fn from(e: WriteError) -> Self {
        MoveError::Write(e)
    }
}

impl From<io::Error> for MoveError {
    fn from(e: io::Error) -> Self {
        MoveError::Write(WriteError::Io(e))
    }
}

/// Every listed model's owning project: the project whose `library.yaml`
/// lists it. Listed by more than one (only by hand), the project whose
/// folder holds it wins, else the first by id. Files that cannot be read
/// list nothing.
pub fn owners(main_clone: &Path) -> BTreeMap<String, String> {
    let mut listed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in project_ids(main_clone) {
        if let Ok(Read::Ok { file, .. }) = groups::read(&main_clone.join(scan::PROJECTS_DIR).join(&id)) {
            for m in &file.models {
                let by = listed.entry(m.path.clone()).or_default();
                if !by.contains(&id) {
                    by.push(id.clone());
                }
            }
        }
    }
    listed
        .into_iter()
        .map(|(stem, by)| {
            let home = folder_project(&stem);
            let owner = by.iter().find(|p| Some(p.as_str()) == home.as_deref()).unwrap_or(&by[0]).clone();
            (stem, owner)
        })
        .collect()
}

/// The project whose folder holds `stem` (`projects/<id>/...`), if any.
pub fn folder_project(stem: &str) -> Option<String> {
    let rest = stem.strip_prefix(scan::PROJECTS_DIR)?.strip_prefix('/')?;
    let (id, _) = rest.split_once('/')?;
    scan::is_project_id(id).then(|| id.to_string())
}

fn project_ids(main_clone: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(main_clone.join(scan::PROJECTS_DIR)) else { return Vec::new() };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| scan::is_project_id(id) && main_clone.join(scan::PROJECTS_DIR).join(id).join("README.md").is_file())
        .collect();
    ids.sort();
    ids
}

/// Does the move in `req` against the notebook at `main_clone`.
pub fn apply(main_clone: &Path, req: &MoveRequest) -> Result<Moved, MoveError> {
    let dir = |id: &str| -> Result<PathBuf, MoveError> {
        let d = main_clone.join(scan::PROJECTS_DIR).join(id);
        if scan::is_project_id(id) && d.join("README.md").is_file() {
            Ok(d)
        } else {
            Err(MoveError::NoProject(id.to_string()))
        }
    };
    let from_dir = dir(&req.from.project)?;
    let same = req.from.project == req.to.project;
    let to_dir = if same { from_dir.clone() } else { dir(&req.to.project)? };
    let (mut from, from_bytes) = load(&from_dir, &req.from.revision)?;
    let (mut to, to_bytes) = if same {
        (LibraryFile::default(), None)
    } else {
        let revision = req.to.revision.as_deref().ok_or_else(|| WriteError::Invalid("the destination project's revision is needed".into()))?;
        load(&to_dir, revision)?
    };

    let ids = match (&req.group, &req.model) {
        (Some(group), None) if same => {
            move_group_within(&mut from, group, req.to.group.as_deref())?;
            BTreeMap::from([(group.clone(), group.clone())])
        }
        (Some(group), None) => move_group_across(&mut from, &mut to, group, req.to.group.as_deref())?,
        (None, Some(model)) => {
            let owner = owners(main_clone).remove(model).or_else(|| folder_project(model));
            if owner.as_deref() != Some(req.from.project.as_str()) {
                return Err(WriteError::Invalid(format!("`{model}` is not in project `{}`", req.from.project)).into());
            }
            if same {
                move_model_within(&mut from, model, req.to.group.as_deref())?;
            } else {
                move_model_across(&mut from, &mut to, model, req.to.group.as_deref())?;
            }
            BTreeMap::new()
        }
        _ => return Err(WriteError::Invalid("name one `group` or one `model` to move".into()).into()),
    };

    let mut writes = vec![Pending { dir: from_dir, text: to_text(&from)?, original: from_bytes }];
    let mut projects = vec![req.from.project.clone()];
    if !same {
        writes.push(Pending { dir: to_dir, text: to_text(&to)?, original: to_bytes });
        projects.push(req.to.project.clone());
    }
    commit(&writes)?;
    Ok(Moved { projects, ids })
}

/// Reads a project's file and checks the revision; answers the file (empty
/// when absent) and its bytes (`None` when absent).
fn load(dir: &Path, base: &str) -> Result<(LibraryFile, Option<Vec<u8>>), WriteError> {
    let read = groups::read(dir)?;
    if read.revision() != base {
        return Err(WriteError::Stale { current: read.revision().to_string() });
    }
    match read {
        Read::Absent => Ok((LibraryFile::default(), None)),
        Read::Ok { file, .. } => Ok((file, Some(fs::read(dir.join(groups::FILE))?))),
        Read::Broken { error, .. } => Err(WriteError::Broken(error)),
    }
}

fn to_text(file: &LibraryFile) -> Result<String, WriteError> {
    serde_yaml_ng::to_string(file).map_err(|e| WriteError::Io(io::Error::other(e)))
}

fn has_group(file: &LibraryFile, id: Option<&str>) -> Result<(), WriteError> {
    match id {
        Some(id) if !file.groups.iter().any(|g| g.id == id) => Err(WriteError::NoGroup(id.to_string())),
        _ => Ok(()),
    }
}

/// `id` and every group below it, by the file's `parent` fields.
fn subtree(file: &LibraryFile, id: &str) -> HashSet<String> {
    let mut out = HashSet::from([id.to_string()]);
    loop {
        let more: Vec<String> = file
            .groups
            .iter()
            .filter(|g| !out.contains(&g.id) && g.parent.as_ref().is_some_and(|p| out.contains(p)))
            .map(|g| g.id.clone())
            .collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

fn move_group_within(file: &mut LibraryFile, id: &str, dest: Option<&str>) -> Result<(), WriteError> {
    let i = file.groups.iter().position(|g| g.id == id).ok_or_else(|| WriteError::NoGroup(id.to_string()))?;
    has_group(file, dest)?;
    if dest.is_some_and(|d| subtree(file, id).contains(d)) {
        return Err(WriteError::Invalid("a group cannot be moved into itself or a group inside it".into()));
    }
    let was = file.groups[i].parent.clone();
    if was.as_deref() == dest {
        return Err(WriteError::Invalid("it is already there".into()));
    }
    file.groups[i].parent = dest.map(str::to_string);
    if file.groups[i].kind == "iteration" {
        groups::settle_iterations(file, was.as_deref(), None);
        groups::settle_iterations(file, dest, Some(id));
    }
    Ok(())
}

fn move_group_across(from: &mut LibraryFile, to: &mut LibraryFile, id: &str, dest: Option<&str>) -> Result<BTreeMap<String, String>, WriteError> {
    let root = from.groups.iter().find(|g| g.id == id).cloned().ok_or_else(|| WriteError::NoGroup(id.to_string()))?;
    has_group(to, dest)?;
    let below = subtree(from, id);

    // Out of the source, in its order.
    let (moving, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut from.groups).into_iter().partition(|g| below.contains(&g.id));
    from.groups = kept;
    let in_below = |g: &Option<String>| g.as_ref().is_some_and(|g| below.contains(g));
    let (entries, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut from.models).into_iter().partition(|m| in_below(&m.group));
    from.models = kept;
    let (wanted, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut from.wanted).into_iter().partition(|w| in_below(&w.group));
    from.wanted = kept;
    if root.kind == "iteration" {
        groups::settle_iterations(from, root.parent.as_deref(), None);
    }

    // Ids the destination already uses are replaced. `taken` holds the
    // destination's ids, the moved ones and each fresh one as it is made, so
    // no two groups ever end up sharing one.
    let mut taken = to.clone();
    taken.groups.extend(moving.iter().cloned());
    let mut ids = BTreeMap::new();
    for g in &moving {
        let clash = to.groups.iter().any(|t| t.id == g.id) || to.wanted.iter().any(|w| w.id == g.id);
        let fresh = if clash { groups::new_id(&taken, 'g') } else { g.id.clone() };
        taken.groups.push(groups::Group { id: fresh.clone(), ..g.clone() });
        ids.insert(g.id.clone(), fresh);
    }
    let remap = |g: &Option<String>| g.as_ref().map(|g| ids.get(g).cloned().unwrap_or_else(|| g.clone()));
    for g in moving {
        let parent = if g.id == id { dest.map(str::to_string) } else { remap(&g.parent) };
        to.groups.push(groups::Group { id: ids[&g.id].clone(), parent, ..g });
    }
    for mut w in wanted {
        w.group = remap(&w.group);
        if to.wanted.iter().any(|t| t.id == w.id) || to.groups.iter().any(|t| t.id == w.id) {
            w.id = groups::new_id(to, 'w');
        }
        to.wanted.push(w);
    }
    for mut m in entries {
        m.group = remap(&m.group);
        to.models.retain(|t| t.path != m.path);
        to.models.push(m);
    }
    if root.kind == "iteration" {
        groups::settle_iterations(to, dest, Some(&ids[id]));
    }
    Ok(ids)
}

/// The group a model's entry places it in, as the scan shows it: a group
/// that does not exist reads as the top level.
fn placed(file: &LibraryFile, model: &str) -> Option<String> {
    let g = file.models.iter().find(|m| m.path == model)?.group.clone()?;
    file.groups.iter().any(|x| x.id == g).then_some(g)
}

fn move_model_within(file: &mut LibraryFile, model: &str, dest: Option<&str>) -> Result<(), WriteError> {
    has_group(file, dest)?;
    if placed(file, model).as_deref() == dest {
        return Err(WriteError::Invalid("it is already there".into()));
    }
    match file.models.iter_mut().find(|m| m.path == model) {
        Some(entry) => entry.group = dest.map(str::to_string),
        None => file.models.push(entry_for(model, dest)),
    }
    Ok(())
}

fn move_model_across(from: &mut LibraryFile, to: &mut LibraryFile, model: &str, dest: Option<&str>) -> Result<(), WriteError> {
    has_group(to, dest)?;
    let mut entry = from.models.iter().find(|m| m.path == model).cloned().unwrap_or_else(|| entry_for(model, None));
    from.models.retain(|m| m.path != model);
    entry.group = dest.map(str::to_string);
    to.models.retain(|m| m.path != model);
    to.models.push(entry);
    Ok(())
}

fn entry_for(model: &str, group: Option<&str>) -> ModelEntry {
    ModelEntry { path: model.to_string(), group: group.map(str::to_string), name: None, note: None, starred: false, archived: false, extra: BTreeMap::new() }
}

/// One file to write: its project's folder, the new text, and the bytes it
/// held before (`None`: there was no file).
struct Pending {
    dir: PathBuf,
    text: String,
    original: Option<Vec<u8>>,
}

#[cfg(test)]
thread_local! {
    /// Tests only: fail the rename of the write at this index.
    static FAIL_RENAME: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Writes every file or none (see the module header).
fn commit(writes: &[Pending]) -> Result<(), WriteError> {
    let mut staged = Vec::new();
    for w in writes {
        let mut tmp = tempfile::Builder::new().prefix(".library.yaml.").tempfile_in(&w.dir)?;
        tmp.write_all(w.text.as_bytes())?;
        tmp.as_file().sync_all()?;
        staged.push(tmp);
    }
    for (i, tmp) in staged.into_iter().enumerate() {
        #[cfg(test)]
        if FAIL_RENAME.with(|f| f.get()) == Some(i) {
            rollback(&writes[..i]);
            return Err(WriteError::Io(io::Error::other("injected failure")));
        }
        if let Err(e) = tmp.persist(writes[i].dir.join(groups::FILE)) {
            rollback(&writes[..i]);
            return Err(WriteError::Io(e.error));
        }
    }
    Ok(())
}

/// Puts back files already renamed over, as they were before.
fn rollback(done: &[Pending]) {
    for w in done {
        let target = w.dir.join(groups::FILE);
        match &w.original {
            None => {
                let _ = fs::remove_file(&target);
            }
            Some(bytes) => {
                let put = || -> io::Result<()> {
                    let mut tmp = tempfile::Builder::new().prefix(".library.yaml.").tempfile_in(&w.dir)?;
                    tmp.write_all(bytes)?;
                    tmp.as_file().sync_all()?;
                    tmp.persist(&target).map_err(|e| e.error)?;
                    Ok(())
                };
                let _ = put();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    fn rev(dir: &Path) -> String {
        groups::read(dir).unwrap().revision().to_string()
    }

    #[test]
    fn a_failure_between_the_two_renames_leaves_both_files_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), tmp.path()).unwrap();
        let herb = built.main_clone.join("projects/herb-planter");
        let cable = built.main_clone.join("projects/cable-tidy");
        // Give the destination a file first, so both sides have bytes to keep.
        groups::create_group(&cable, groups::ABSENT, groups::NewGroup { name: "Clips".into(), kind: "part".into(), parent: None, note: None }).unwrap();
        let herb_before = fs::read(herb.join(groups::FILE)).unwrap();
        let cable_before = fs::read(cable.join(groups::FILE)).unwrap();
        let req = MoveRequest {
            from: Side { project: "herb-planter".into(), revision: rev(&herb) },
            group: Some("g4pt03".into()),
            model: None,
            to: Destination { project: "cable-tidy".into(), revision: Some(rev(&cable)), group: None },
        };
        FAIL_RENAME.with(|f| f.set(Some(1)));
        let err = apply(&built.main_clone, &req).unwrap_err();
        FAIL_RENAME.with(|f| f.set(None));
        assert!(matches!(err, MoveError::Write(WriteError::Io(_))), "{err}");
        assert_eq!(fs::read(herb.join(groups::FILE)).unwrap(), herb_before);
        assert_eq!(fs::read(cable.join(groups::FILE)).unwrap(), cable_before);
        // No temporary file is left behind either.
        for d in [&herb, &cable] {
            let left: Vec<_> = fs::read_dir(d).unwrap().filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().starts_with(".library.yaml.")).collect();
            assert!(left.is_empty());
        }
        // And with no failure the same move happens.
        apply(&built.main_clone, &req).unwrap();
        assert_ne!(fs::read(herb.join(groups::FILE)).unwrap(), herb_before);
    }

    #[test]
    fn a_failure_after_the_first_rename_removes_a_file_that_was_not_there() {
        let tmp = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), tmp.path()).unwrap();
        let herb = built.main_clone.join("projects/herb-planter");
        let cable = built.main_clone.join("projects/cable-tidy");
        // The source has no file and is written first, so a failure on the
        // second (the destination) must take the new file away again.
        let req = MoveRequest {
            from: Side { project: "cable-tidy".into(), revision: groups::ABSENT.into() },
            group: None,
            model: Some("projects/cable-tidy/clip-small".into()),
            to: Destination { project: "herb-planter".into(), revision: Some(rev(&herb)), group: Some("g4pl02".into()) },
        };
        let herb_before = fs::read(herb.join(groups::FILE)).unwrap();
        FAIL_RENAME.with(|f| f.set(Some(1)));
        assert!(apply(&built.main_clone, &req).is_err());
        FAIL_RENAME.with(|f| f.set(None));
        assert!(!cable.join(groups::FILE).exists());
        assert_eq!(fs::read(herb.join(groups::FILE)).unwrap(), herb_before);
    }

    #[test]
    fn a_stem_under_projects_names_its_folder_project() {
        assert_eq!(folder_project("projects/a/b/c"), Some("a".into()));
        assert_eq!(folder_project("misc/a"), None);
        assert_eq!(folder_project("projects/a"), None);
    }
}
