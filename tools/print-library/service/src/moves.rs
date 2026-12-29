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
//! notes, needs (#953) and unknown keys. An id the destination already uses is replaced by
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
//! none), so a failure midway leaves both files as they were. If putting it
//! back fails too, the move is reported as torn ([`MoveError::Torn`]),
//! naming the file that holds the move, and the other file's new text is
//! kept beside it to recover by hand. Nothing covers the machine stopping
//! between the two renames. Iterations stay settled on both sides
//! (`groups::settle_iterations`).
//!
//! **Wanted models** (#930 review) move like a model's entry: within a
//! project their `group` changes; across projects the record is carried,
//! replacing a clashing id. **A loose model** (in no project's folder,
//! listed by no file) moves into a project by an entry added to that
//! project's file alone; the request names no `from`.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::groups::{self, LibraryFile, ModelEntry, Read, WriteError};
use crate::scan;

/// What is being moved: exactly one of `group`, `model` and `wanted`.
#[derive(Debug, Clone, Deserialize)]
pub struct MoveRequest {
    /// The project it is in; absent only for a loose model (in no project).
    #[serde(default)]
    pub from: Option<Side>,
    #[serde(default)]
    pub group: Option<String>,
    /// A model's stem, repo-relative.
    #[serde(default)]
    pub model: Option<String>,
    /// A wanted model's id.
    #[serde(default)]
    pub wanted: Option<String>,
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
    /// Refused or failed as any group write is; nothing was written.
    Write(WriteError),
    /// A move across projects failed half way and could not be undone:
    /// `written` holds the move and the other file does not. `kept` is the
    /// other file's new text, left beside it to recover by hand.
    Torn { written: PathBuf, kept: Option<PathBuf>, cause: io::Error, rollback: io::Error },
}

impl std::fmt::Display for MoveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveError::NoProject(id) => write!(f, "no project `{id}` in the notebook"),
            MoveError::Write(e) => e.fmt(f),
            MoveError::Torn { written, kept, cause, rollback } => {
                write!(f, "the move failed half way ({cause}) and could not be undone ({rollback}): {} already holds it", written.display())?;
                match kept {
                    Some(k) => write!(f, "; the other project's new {} is kept at {} to recover by hand", groups::FILE, k.display()),
                    None => write!(f, "; the other project's file was not written"),
                }
            }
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
            // A stem that could name a path outside the synced folder is never
            // an owner's: the scan joins listed stems onto that folder.
            for m in file.models.iter().filter(|m| safe_stem(&m.path)) {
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

/// Whether the entry for `stem` in the file of the project at `project_dir`
/// is what places the model there, so that dropping it would hand the model
/// to another project or leave it loose: its files sit outside the project's
/// folder, or another project lists it too. A file that cannot be read may
/// list it.
pub(crate) fn placed_by_entry(project_dir: &Path, stem: &str) -> bool {
    let id = project_dir.file_name().and_then(|n| n.to_str());
    if folder_project(stem).as_deref() != id {
        return true;
    }
    let Some(main_clone) = project_dir.parent().and_then(Path::parent) else { return true };
    project_ids(main_clone).iter().filter(|other| Some(other.as_str()) != id).any(|other| {
        match groups::read(&main_clone.join(scan::PROJECTS_DIR).join(other)) {
            Ok(Read::Absent) => false,
            Ok(Read::Ok { file, .. }) => file.models.iter().any(|m| m.path == stem),
            Ok(Read::Broken { .. }) | Err(_) => true,
        }
    })
}

/// Whether `stem` is a plain relative path inside the synced folder: no
/// `.` or `..` part, no empty part, no leading root or drive, no NUL or
/// backslash (#930 review). The move route refuses any other (422), and
/// [`owners`] skips one listed in a file, so the scan never lists it.
pub fn safe_stem(stem: &str) -> bool {
    !stem.is_empty()
        && !stem.contains(['\0', '\\'])
        && stem.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
        && Path::new(stem).components().all(|c| matches!(c, std::path::Component::Normal(_)))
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
    if let Some(model) = req.model.as_deref().filter(|m| !safe_stem(m)) {
        return Err(WriteError::Invalid(format!("`{}` is not a model path in the synced folder", model.escape_debug())).into());
    }
    let dest = req.to.group.as_deref();
    let Some(side) = &req.from else { return place_loose(main_clone, req, dir(&req.to.project)?) };
    let from_dir = dir(&side.project)?;
    let same = side.project == req.to.project;
    let to_dir = if same { from_dir.clone() } else { dir(&req.to.project)? };
    let (mut from, from_bytes) = load(&from_dir, &side.revision)?;
    let (mut to, to_bytes) = if same {
        (LibraryFile::default(), None)
    } else {
        let revision = req.to.revision.as_deref().ok_or_else(|| WriteError::Invalid("the destination project's revision is needed".into()))?;
        load(&to_dir, revision)?
    };

    let mut ids = BTreeMap::new();
    match (&req.group, &req.model, &req.wanted) {
        (Some(group), None, None) if same => {
            move_group_within(&mut from, group, dest)?;
            ids.insert(group.clone(), group.clone());
        }
        (Some(group), None, None) => ids = move_group_across(&mut from, &mut to, group, dest)?,
        (None, Some(model), None) => {
            let owner = owners(main_clone).remove(model).or_else(|| folder_project(model));
            if owner.as_deref() != Some(side.project.as_str()) {
                return Err(WriteError::Invalid(format!("`{model}` is not in project `{}`", side.project)).into());
            }
            if same {
                move_model_within(&mut from, model, dest)?;
            } else {
                move_model_across(&mut from, &mut to, model, dest)?;
            }
        }
        (None, None, Some(wanted)) if same => {
            move_wanted_within(&mut from, wanted, dest)?;
            ids.insert(wanted.clone(), wanted.clone());
        }
        (None, None, Some(wanted)) => {
            let fresh = move_wanted_across(&mut from, &mut to, wanted, dest)?;
            ids.insert(wanted.clone(), fresh);
        }
        _ => return Err(WriteError::Invalid("name one `group`, `model` or `wanted` to move".into()).into()),
    }

    let mut writes = vec![Pending { dir: from_dir, text: to_text(&from)?, original: from_bytes }];
    let mut projects = vec![side.project.clone()];
    if !same {
        writes.push(Pending { dir: to_dir, text: to_text(&to)?, original: to_bytes });
        projects.push(req.to.project.clone());
    }
    commit(&writes)?;
    Ok(Moved { projects, ids })
}

/// A loose model (in no project's folder, listed by no project's file) is
/// placed in a project by adding its entry to that project's file alone.
fn place_loose(main_clone: &Path, req: &MoveRequest, to_dir: PathBuf) -> Result<Moved, MoveError> {
    let Some(model) = req.model.as_deref().filter(|_| req.group.is_none() && req.wanted.is_none()) else {
        return Err(WriteError::Invalid("only a loose model moves without a `from` project".into()).into());
    };
    // A `projects/<x>` folder with no write-up is no project: its models are loose.
    let in_project = folder_project(model).is_some_and(|id| main_clone.join(scan::PROJECTS_DIR).join(id).join("README.md").is_file());
    if in_project || owners(main_clone).contains_key(model) {
        return Err(WriteError::Invalid(format!("`{model}` is not a loose model; name the project it is in")).into());
    }
    let revision = req.to.revision.as_deref().ok_or_else(|| WriteError::Invalid("the destination project's revision is needed".into()))?;
    let (mut to, to_bytes) = load(&to_dir, revision)?;
    move_model_across(&mut LibraryFile::default(), &mut to, model, req.to.group.as_deref())?;
    commit(&[Pending { dir: to_dir, text: to_text(&to)?, original: to_bytes }])?;
    Ok(Moved { projects: vec![req.to.project.clone()], ids: BTreeMap::new() })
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

fn move_wanted_within(file: &mut LibraryFile, id: &str, dest: Option<&str>) -> Result<(), WriteError> {
    has_group(file, dest)?;
    let groups: HashSet<&str> = file.groups.iter().map(|g| g.id.as_str()).collect();
    let w = file.wanted.iter_mut().find(|w| w.id == id).ok_or_else(|| WriteError::Invalid(format!("no wanted model `{id}` in this project")))?;
    // As the scan shows it: a group that does not exist reads as the top level.
    if w.group.as_deref().filter(|g| groups.contains(g)) == dest {
        return Err(WriteError::Invalid("it is already there".into()));
    }
    w.group = dest.map(str::to_string);
    Ok(())
}

/// Carries a wanted model's record to `to`; answers its id there (a fresh
/// one when `to` already uses it).
fn move_wanted_across(from: &mut LibraryFile, to: &mut LibraryFile, id: &str, dest: Option<&str>) -> Result<String, WriteError> {
    has_group(to, dest)?;
    let i = from.wanted.iter().position(|w| w.id == id).ok_or_else(|| WriteError::Invalid(format!("no wanted model `{id}` in this project")))?;
    let mut w = from.wanted.remove(i);
    if to.wanted.iter().any(|t| t.id == w.id) || to.groups.iter().any(|t| t.id == w.id) {
        w.id = groups::new_id(to, 'w');
    }
    w.group = dest.map(str::to_string);
    let fresh = w.id.clone();
    to.wanted.push(w);
    Ok(fresh)
}

fn entry_for(model: &str, group: Option<&str>) -> ModelEntry {
    ModelEntry { path: model.to_string(), group: group.map(str::to_string), name: None, note: None, starred: false, archived: false, needs: Vec::new(), extra: BTreeMap::new() }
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
    /// Tests only: fail putting files back after a failed rename.
    static FAIL_ROLLBACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Writes every file or none (see the module header). If a rename fails
/// and putting the earlier files back fails too, the answer is
/// [`MoveError::Torn`], never an ordinary write error.
fn commit(writes: &[Pending]) -> Result<(), MoveError> {
    let mut staged = Vec::new();
    for w in writes {
        let mut tmp = tempfile::Builder::new().prefix(".library.yaml.").tempfile_in(&w.dir)?;
        tmp.write_all(w.text.as_bytes())?;
        tmp.as_file().sync_all()?;
        staged.push(tmp);
    }
    for (i, tmp) in staged.into_iter().enumerate() {
        #[cfg(test)]
        let tmp = if FAIL_RENAME.with(|f| f.get()) == Some(i) {
            return Err(undo(writes, i, io::Error::other("injected failure"), Some(tmp)));
        } else {
            tmp
        };
        if let Err(e) = tmp.persist(writes[i].dir.join(groups::FILE)) {
            return Err(undo(writes, i, e.error, Some(e.file)));
        }
    }
    Ok(())
}

/// After the rename of `writes[failed]` failed with `cause`: puts back the
/// files renamed before it. If that fails too, keeps the unwritten staged
/// file (`staged`) on disk, so its records can be recovered by hand, and
/// answers [`MoveError::Torn`].
fn undo(writes: &[Pending], failed: usize, cause: io::Error, staged: Option<tempfile::NamedTempFile>) -> MoveError {
    match rollback(&writes[..failed]) {
        Ok(()) => MoveError::Write(WriteError::Io(cause)),
        Err((written, rollback)) => {
            let kept = staged.and_then(|t| t.keep().ok()).map(|(_, path)| path);
            MoveError::Torn { written, kept, cause, rollback }
        }
    }
}

/// Puts back files already renamed over, as they were before. The first
/// that cannot be put back is answered, with why.
fn rollback(done: &[Pending]) -> Result<(), (PathBuf, io::Error)> {
    let mut failed = None;
    for w in done {
        let target = w.dir.join(groups::FILE);
        let put = || -> io::Result<()> {
            #[cfg(test)]
            if FAIL_ROLLBACK.with(|f| f.get()) {
                return Err(io::Error::other("injected rollback failure"));
            }
            match &w.original {
                None => fs::remove_file(&target),
                Some(bytes) => {
                    let mut tmp = tempfile::Builder::new().prefix(".library.yaml.").tempfile_in(&w.dir)?;
                    tmp.write_all(bytes)?;
                    tmp.as_file().sync_all()?;
                    tmp.persist(&target).map_err(|e| e.error)?;
                    Ok(())
                }
            }
        };
        if let Err(e) = put() {
            failed.get_or_insert((target, e));
        }
    }
    failed.map_or(Ok(()), Err)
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
            from: Some(Side { project: "herb-planter".into(), revision: rev(&herb) }),
            group: Some("g4pt03".into()),
            model: None,
            wanted: None,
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
            from: Some(Side { project: "cable-tidy".into(), revision: groups::ABSENT.into() }),
            group: None,
            model: Some("projects/cable-tidy/clip-small".into()),
            wanted: None,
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
    fn a_rollback_that_fails_is_reported_torn_and_keeps_the_unwritten_file() {
        let tmp = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), tmp.path()).unwrap();
        let herb = built.main_clone.join("projects/herb-planter");
        let cable = built.main_clone.join("projects/cable-tidy");
        let req = MoveRequest {
            from: Some(Side { project: "herb-planter".into(), revision: rev(&herb) }),
            group: Some("g4pt03".into()),
            model: None,
            wanted: None,
            to: Destination { project: "cable-tidy".into(), revision: Some(groups::ABSENT.into()), group: None },
        };
        FAIL_RENAME.with(|f| f.set(Some(1)));
        FAIL_ROLLBACK.with(|f| f.set(true));
        let err = apply(&built.main_clone, &req).unwrap_err();
        FAIL_RENAME.with(|f| f.set(None));
        FAIL_ROLLBACK.with(|f| f.set(false));
        let MoveError::Torn { written, kept, .. } = &err else { panic!("not torn: {err}") };
        assert_eq!(written, &herb.join(groups::FILE));
        // The source already lost Pot; the destination's new text is kept beside it.
        assert!(!fs::read_to_string(herb.join(groups::FILE)).unwrap().contains("g4pt03"));
        let kept = kept.as_ref().expect("the staged destination file is kept");
        assert_eq!(kept.parent(), Some(cable.as_path()));
        assert!(fs::read_to_string(kept).unwrap().contains("g4pt03"));
        assert!(!cable.join(groups::FILE).exists());
        let said = err.to_string();
        assert!(said.contains("could not be undone") && said.contains(&kept.display().to_string()), "{said}");
    }

    #[test]
    fn only_a_plain_relative_stem_is_safe() {
        for ok in ["misc/cube", "projects/a/b-c.d", "x"] {
            assert!(safe_stem(ok), "{ok}");
        }
        for bad in ["", "../x", "a/../b", "a/./b", "./a", "/etc/x", "a//b", "a/", "a\0b", "a\\..\\b", "..", "."] {
            assert!(!safe_stem(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_stem_under_projects_names_its_folder_project() {
        assert_eq!(folder_project("projects/a/b/c"), Some("a".into()));
        assert_eq!(folder_project("misc/a"), None);
        assert_eq!(folder_project("projects/a"), None);
    }
}
