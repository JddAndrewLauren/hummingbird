//! A project's groups: its `library.yaml` (#929), read for the scan and
//! written by the page's group and wanted-model routes.
//!
//! The file sits in the project's folder in the **main clone**
//! (`projects/<id>/library.yaml`). A project without one is a project whose
//! models all sit at its top level; the first write creates the file. Its
//! format, version 1, is documented in `../README.md` ("library.yaml"), and
//! [`LibraryFile`] is that format.
//!
//! **Groups.** Each has a generated id ([`new_id`]) that is never changed,
//! so a rename breaks nothing pointing at it. The `groups` array's order is
//! display order, and a group's `parent` is another group's id or null (the
//! project's top level). One of five kinds ([`KINDS`]). Among the iterations
//! under one parent exactly one is `current` and the rest `superseded`; the
//! writes here keep that true ([`settle_iterations`]).
//!
//! **Status.** Any group or model entry may carry a `status` from the
//! write-up's vocabulary ([`STATUSES`], [`set_status`]): it is then a card of
//! its own on the page's board. Without one it has its project's.
//!
//! **Models.** An entry places a model (a stem, repo-relative) in a group.
//! An unlisted model sits at the top level. An entry whose file is gone is
//! kept, written back untouched, and reported by the scan as missing.
//! Models are never moved on disk: the tree is a view over the files.
//!
//! **Wanted.** A model with no file yet: a name, an optional source link, a
//! group.
//!
//! **Flags** (#932). The project itself, each group and each model entry
//! carry `starred` and `archived` ([`set_flags`]). Archiving hides a thing
//! from the page and from every count, and hides everything inside an
//! archived group ([`gone_groups`], [`is_live`]); it never moves or deletes
//! a file. Flagging a model with no entry writes one at the top level, and
//! an entry left carrying nothing is dropped, unless it is what places the
//! model in this project.
//!
//! **Needs** (#953). The project itself, each group and each model entry may
//! carry a `needs` list; `crate::needs` says what a need is and changes
//! them. The key is written only where there are some, so a file without
//! needs reads and is written as before.
//!
//! **Tolerant reading.** The notebook is edited by hand. A parent or group id
//! that names nothing, or a loop of parents, puts the group or model at the
//! top level for display; the file itself is left as it is. Keys this
//! version does not know are kept and written back. A file that does not
//! parse, or names another version, is reported ([`Tree::error`]), shows its
//! models at the top level, and refuses every write until it is fixed by
//! hand: nothing here overwrites what it cannot read.
//!
//! **Safe writes** (plan #924's inherited rule). Every read yields a
//! [`revision`] of the file's bytes, and every write names the revision it
//! was based on. If the file changed on disk since, the write is refused
//! ([`WriteError::Stale`]) and nothing is written; the page reloads. A write
//! goes to a temporary file in the same folder, is flushed, and is renamed
//! over `library.yaml`, so a reader sees the old file or the new one, never
//! half of either. Writing re-serializes the file: comments in a
//! hand-edited `library.yaml` do not survive a write from the page.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use crate::files::{self, BothError, Prepared, Torn};
use crate::moves;
use crate::needs::{self, Need, NeedView};
use crate::queue;
use crate::supplies;

/// The file's name in a project's folder.
pub const FILE: &str = "library.yaml";

/// The one version this tool reads and writes.
pub const VERSION: u32 = 1;

/// The five kinds, in the order the page sections them.
pub const KINDS: &[&str] = &["design", "part", "variation", "iteration", "group"];

/// The write-up's status vocabulary, which a group's or a model's `status` shares.
pub const STATUSES: &[&str] = &["idea", "researching", "designing", "printing", "done", "shelved"];

/// The revision of a project with no `library.yaml`.
pub const ABSENT: &str = "absent";

/// `library.yaml`, version 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryFile {
    pub version: u32,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub archived: bool,
    /// The project's own needs (#953).
    #[serde(default, deserialize_with = "needs::list", skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub models: Vec<ModelEntry>,
    #[serde(default)]
    pub wanted: Vec<Wanted>,
    /// Keys this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for LibraryFile {
    fn default() -> Self {
        LibraryFile {
            version: VERSION,
            starred: false,
            archived: false,
            needs: Vec::new(),
            groups: Vec::new(),
            models: Vec::new(),
            wanted: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl LibraryFile {
    /// Every need in the file: the project's own, each group's, each entry's.
    pub(crate) fn all_needs(&self) -> impl Iterator<Item = &Need> {
        self.needs.iter().chain(self.groups.iter().flat_map(|g| &g.needs)).chain(self.models.iter().flat_map(|m| &m.needs))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// Iterations only: `current` or `superseded`.
    #[serde(default)]
    pub state: Option<String>,
    /// Optional: one of [`STATUSES`].
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default, deserialize_with = "needs::list", skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelEntry {
    /// Repo-relative, no extension: a model's stem.
    pub path: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// Optional: one of [`STATUSES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default, deserialize_with = "needs::list", skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wanted {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// What the scan reports of a project's `library.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tree {
    /// What a write must name: [`ABSENT`] or the bytes' [`revision`].
    pub revision: String,
    /// Why the file could not be read; while set, writes are refused.
    pub error: Option<String>,
    /// The project's own flags (#932).
    pub starred: bool,
    pub archived: bool,
    /// The project's own needs (#953).
    pub needs: Vec<NeedView>,
    /// In the file's order, each `parent` resolved: one that names no group
    /// or closes a loop reads as `null`.
    pub groups: Vec<GroupView>,
    pub wanted: Vec<WantedView>,
    /// Entries whose model has no file in the synced model folder.
    pub missing: Vec<MissingView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub parent: Option<String>,
    pub note: Option<String>,
    pub state: Option<String>,
    pub status: Option<String>,
    pub starred: bool,
    /// Its own flag; a group inside an archived one is hidden too ([`gone_groups`]).
    pub archived: bool,
    pub needs: Vec<NeedView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WantedView {
    pub id: String,
    pub name: String,
    pub source: Option<String>,
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingView {
    pub path: String,
    /// The entry's name, else the stem's last component.
    pub name: String,
    pub group: Option<String>,
    pub starred: bool,
    pub archived: bool,
}

/// Where an entry puts an existing model, its status, flags (#932) and needs (#953).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placed {
    /// The resolved group; `None` is the top level.
    pub group: Option<String>,
    pub status: Option<String>,
    pub starred: bool,
    pub archived: bool,
    pub needs: Vec<NeedView>,
}

/// One read of a project's file.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    Absent,
    Ok { file: LibraryFile, revision: String },
    Broken { error: String, revision: String },
}

impl Read {
    pub fn revision(&self) -> &str {
        match self {
            Read::Absent => ABSENT,
            Read::Ok { revision, .. } | Read::Broken { revision, .. } => revision,
        }
    }
}

/// The revision of a file's bytes: FNV-1a over them, and their length.
pub fn revision(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}-{}", h, bytes.len())
}

/// Parses a file's text. `Err` says why it cannot be used.
pub fn parse(text: &str) -> Result<LibraryFile, String> {
    let file: LibraryFile = serde_yaml_ng::from_str(text).map_err(|e| format!("{FILE} does not parse: {e}"))?;
    if file.version != VERSION {
        return Err(format!("{FILE} is version {}; this tool reads version {VERSION}", file.version));
    }
    Ok(file)
}

/// Reads the `library.yaml` in `project_dir`.
pub fn read(project_dir: &Path) -> io::Result<Read> {
    Ok(read_with_bytes(project_dir)?.0)
}

/// [`read`], with the bytes it read (`None` when there is no file).
fn read_with_bytes(project_dir: &Path) -> io::Result<(Read, Option<Vec<u8>>)> {
    let bytes = match fs::read(project_dir.join(FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Read::Absent, None)),
        Err(e) => return Err(e),
    };
    let revision = revision(&bytes);
    let read = match std::str::from_utf8(&bytes).map_err(|_| format!("{FILE} is not UTF-8")).and_then(parse) {
        Ok(file) => Read::Ok { file, revision },
        Err(error) => Read::Broken { error, revision },
    };
    Ok((read, Some(bytes)))
}

/// What the scan shows of `read`, given the stems that have files.
/// Returns the tree, and each existing stem's entry: its group (the
/// resolved one), status, flags and needs. A stem with no entry is at the
/// top level, with none of them.
pub fn view(read: &Read, stems: &HashSet<String>) -> (Tree, BTreeMap<String, Placed>) {
    let mut placed = BTreeMap::new();
    let empty = |revision: String, error: Option<String>| Tree {
        revision,
        error,
        starred: false,
        archived: false,
        needs: vec![],
        groups: vec![],
        wanted: vec![],
        missing: vec![],
    };
    let file = match read {
        Read::Absent => return (empty(ABSENT.into(), None), placed),
        Read::Broken { error, revision } => return (empty(revision.clone(), Some(error.clone())), placed),
        Read::Ok { file, .. } => file,
    };
    let parents = resolved_parents(file);
    let known = |g: &Option<String>| g.as_ref().filter(|id| parents.contains_key(id.as_str())).cloned();
    let groups = file
        .groups
        .iter()
        .filter(|g| parents.contains_key(g.id.as_str()))
        .map(|g| GroupView {
            id: g.id.clone(),
            name: g.name.clone(),
            kind: g.kind.clone(),
            parent: parents[g.id.as_str()].clone(),
            note: g.note.clone(),
            state: g.state.clone(),
            status: g.status.clone(),
            starred: g.starred,
            archived: g.archived,
            needs: needs::view(&g.needs),
        })
        .collect();
    let wanted = file
        .wanted
        .iter()
        .map(|w| WantedView { id: w.id.clone(), name: w.name.clone(), source: w.source.clone(), group: known(&w.group) })
        .collect();
    let mut missing = Vec::new();
    for m in &file.models {
        let group = known(&m.group);
        if stems.contains(&m.path) {
            placed.entry(m.path.clone()).or_insert(Placed { group, status: m.status.clone(), starred: m.starred, archived: m.archived, needs: needs::view(&m.needs) });
        } else {
            let name = m.name.clone().unwrap_or_else(|| m.path.rsplit('/').next().unwrap_or(&m.path).to_string());
            missing.push(MissingView { path: m.path.clone(), name, group, starred: m.starred, archived: m.archived });
        }
    }
    let tree = Tree { revision: read.revision().to_string(), error: None, starred: file.starred, archived: file.archived, needs: needs::view(&file.needs), groups, wanted, missing };
    (tree, placed)
}

/// The groups hidden by archiving (#932): each archived group and every
/// group inside one, by id.
pub fn gone_groups(tree: &Tree) -> HashSet<String> {
    let parent: BTreeMap<&str, Option<&str>> = tree.groups.iter().map(|g| (g.id.as_str(), g.parent.as_deref())).collect();
    let archived: HashSet<&str> = tree.groups.iter().filter(|g| g.archived).map(|g| g.id.as_str()).collect();
    let mut out = HashSet::new();
    for g in &tree.groups {
        // Parents are resolved, so the chain ends; the bound is belt and braces.
        let mut at = Some(g.id.as_str());
        for _ in 0..=tree.groups.len() {
            let Some(id) = at else { break };
            if archived.contains(id) {
                out.insert(g.id.clone());
                break;
            }
            at = parent.get(id).copied().flatten();
        }
    }
    out
}

/// Whether a model with this entry is live: not archived itself, and not
/// inside an archived group. What every count counts (#932).
pub fn is_live(placed: Option<&Placed>, gone: &HashSet<String>) -> bool {
    placed.is_none_or(|p| !p.archived && !p.group.as_ref().is_some_and(|g| gone.contains(g)))
}

/// Every group's parent as displayed, keyed by id (the first group with an
/// id wins; a later duplicate is not shown). A parent naming no group, or a
/// parent chain that loops, reads as the top level.
fn resolved_parents(file: &LibraryFile) -> BTreeMap<&str, Option<String>> {
    let mut by_id: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    for g in &file.groups {
        by_id.entry(g.id.as_str()).or_insert(g.parent.as_deref());
    }
    let mut out = BTreeMap::new();
    for (&id, &parent) in &by_id {
        let shown = match parent {
            Some(p) if by_id.contains_key(p) && !loops(&by_id, id) => Some(p.to_string()),
            _ => None,
        };
        out.insert(id, shown);
    }
    out
}

/// Whether following parents up from `id` comes back to a group seen before.
fn loops(by_id: &BTreeMap<&str, Option<&str>>, id: &str) -> bool {
    let mut seen = HashSet::new();
    let mut at = Some(id);
    while let Some(cur) = at {
        if !seen.insert(cur) {
            return true;
        }
        at = by_id.get(cur).copied().flatten().filter(|p| by_id.contains_key(p));
    }
    false
}

/// A write refused, or failed.
#[derive(Debug)]
pub enum WriteError {
    /// The file changed on disk since the revision the write named.
    Stale { current: String },
    /// The file on disk cannot be read; it must be fixed by hand.
    Broken(String),
    /// The group named does not exist.
    NoGroup(String),
    /// The model named has no file in this project (#932).
    NoModel(String),
    /// The need named is not on that project, group or model (#953).
    NoNeed(String),
    /// `supplies.yaml` refused its part of the write (#954).
    Supplies(supplies::WriteError),
    /// `queue.yaml` refused its part of the write (#955).
    Queue(queue::WriteError),
    /// The request itself is wrong.
    Invalid(String),
    Io(io::Error),
    /// Two files, half written and not undone (#954).
    Torn(Torn),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Stale { .. } => write!(f, "{FILE} changed on disk since the page read it; nothing was written"),
            WriteError::Broken(e) => write!(f, "{e}; fix it by hand, nothing was written"),
            WriteError::NoGroup(id) => write!(f, "no group `{id}` in this project"),
            WriteError::NoModel(path) => write!(f, "no model `{path}` in this project"),
            WriteError::NoNeed(id) => write!(f, "no need `{id}` there"),
            WriteError::Invalid(m) => write!(f, "{m}"),
            WriteError::Supplies(e) => e.fmt(f),
            WriteError::Queue(e) => e.fmt(f),
            WriteError::Io(e) => write!(f, "writing {FILE}: {e}"),
            WriteError::Torn(t) => write!(f, "not saved, and not undone: {t}"),
        }
    }
}

impl From<io::Error> for WriteError {
    fn from(e: io::Error) -> Self {
        WriteError::Io(e)
    }
}

impl From<supplies::WriteError> for WriteError {
    fn from(e: supplies::WriteError) -> Self {
        WriteError::Supplies(e)
    }
}

impl From<queue::WriteError> for WriteError {
    fn from(e: queue::WriteError) -> Self {
        WriteError::Queue(e)
    }
}

impl From<BothError> for WriteError {
    fn from(e: BothError) -> Self {
        match e {
            BothError::Io(e) => WriteError::Io(e),
            BothError::Torn(t) => WriteError::Torn(t),
        }
    }
}

/// A write done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote<T> {
    /// What it made: a new thing's id, or nothing.
    pub made: T,
    /// The revision of the bytes it wrote. Not what the file holds when it
    /// is next read: someone else may have saved it since.
    pub revision: String,
}

/// A new group.
#[derive(Debug, Clone, Deserialize)]
pub struct NewGroup {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Changes to one group; an absent field is left alone, an empty `note` or
/// `status` clears it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GroupPatch {
    pub name: Option<String>,
    pub note: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    /// Only `current`: making an iteration current supersedes its siblings.
    /// The current one is never superseded directly; another is made current.
    pub state: Option<String>,
}

/// A new wanted model.
#[derive(Debug, Clone, Deserialize)]
pub struct NewWanted {
    pub name: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
}

/// What a flag or need write changes: the project itself, one group, or one model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Project,
    Group(String),
    /// A model's stem, repo-relative.
    Model(String),
}

/// A flag write's change; an absent flag is left alone.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Flags {
    pub starred: Option<bool>,
    pub archived: Option<bool>,
}

/// Stars or archives the project, a group or a model (#932). A model is
/// flagged on its entry, which is written (at the top level) when it has
/// none; an entry left carrying nothing is dropped ([`drop_bare_entry`]). `stems`
/// are the project's models that have files: only those can be flagged.
/// Nothing is moved or deleted on disk.
pub fn set_flags(project_dir: &Path, base: &str, target: &Target, flags: Flags, stems: &HashSet<String>) -> Result<Wrote<()>, WriteError> {
    if flags.starred.is_none() && flags.archived.is_none() {
        return Err(WriteError::Invalid("name `starred` or `archived`".into()));
    }
    edit(project_dir, base, |file| {
        let (starred, archived) = match target {
            Target::Project => (&mut file.starred, &mut file.archived),
            Target::Group(id) => {
                let g = group_mut(file, id)?;
                (&mut g.starred, &mut g.archived)
            }
            Target::Model(path) => {
                let m = entry_mut(file, path, stems)?;
                (&mut m.starred, &mut m.archived)
            }
        };
        if let Some(v) = flags.starred {
            *starred = v;
        }
        if let Some(v) = flags.archived {
            *archived = v;
        }
        if let Target::Model(path) = target {
            drop_bare_entry(project_dir, file, path);
        }
        Ok(())
    })
}

/// A status write's change: one of [`STATUSES`], or empty to clear it.
#[derive(Debug, Clone, Deserialize)]
pub struct StatusChange {
    pub status: String,
}

/// Gives a group or a model a status of its own, or clears it. A model's
/// sits on its entry, by [`set_flags`]' rules. The project's own status is
/// its write-up's, which `crate::edit` writes.
pub fn set_status(project_dir: &Path, base: &str, target: &Target, change: &StatusChange, stems: &HashSet<String>) -> Result<Wrote<()>, WriteError> {
    let status = check_status(&change.status)?;
    edit(project_dir, base, |file| {
        match target {
            Target::Project => return Err(WriteError::Invalid("name a `group` or a `model`; a project's status is in its write-up".into())),
            Target::Group(id) => group_mut(file, id)?.status = status,
            Target::Model(path) => {
                entry_mut(file, path, stems)?.status = status;
                drop_bare_entry(project_dir, file, path);
            }
        }
        Ok(())
    })
}

/// The group `id` of `file`.
pub(crate) fn group_mut<'a>(file: &'a mut LibraryFile, id: &str) -> Result<&'a mut Group, WriteError> {
    file.groups.iter_mut().find(|g| g.id == id).ok_or_else(|| WriteError::NoGroup(id.to_string()))
}

/// The entry of model `path`, added at the top level when it has none.
/// `stems` are the project's models that have files: any other is refused.
pub(crate) fn entry_mut<'a>(file: &'a mut LibraryFile, path: &str, stems: &HashSet<String>) -> Result<&'a mut ModelEntry, WriteError> {
    if !stems.contains(path) {
        return Err(WriteError::NoModel(path.to_string()));
    }
    let i = match file.models.iter().position(|m| m.path == path) {
        Some(i) => i,
        None => {
            file.models.push(ModelEntry {
                path: path.to_string(),
                group: None,
                name: None,
                note: None,
                status: None,
                starred: false,
                archived: false,
                needs: Vec::new(),
                extra: BTreeMap::new(),
            });
            file.models.len() - 1
        }
    };
    Ok(&mut file.models[i])
}

/// Drops model `path`'s entry if it carries nothing: no group, name, note,
/// status, flag, need or unknown key. An unlisted model is the same thing, but only
/// where the entry is not what places the model in this project: one moved
/// in by its entry alone keeps it (`crate::moves::placed_by_entry`).
pub(crate) fn drop_bare_entry(project_dir: &Path, file: &mut LibraryFile, path: &str) {
    if moves::placed_by_entry(project_dir, path) {
        return;
    }
    file.models.retain(|m| {
        m.path != path || m.group.is_some() || m.name.is_some() || m.note.is_some() || m.status.is_some() || m.starred || m.archived || !m.needs.is_empty() || !m.extra.is_empty()
    });
}

/// Adds a group at the end of the array and returns its id. A new
/// iteration is the current one; its siblings become superseded.
pub fn create_group(project_dir: &Path, base: &str, new: NewGroup) -> Result<Wrote<String>, WriteError> {
    edit(project_dir, base, |file| {
        let name = clean_name(&new.name)?;
        let kind = check_kind(&new.kind)?;
        let parent = check_group(file, new.parent.as_deref())?;
        let id = new_id(file, 'g');
        file.groups.push(Group {
            id: id.clone(),
            name,
            kind: kind.clone(),
            parent: parent.clone(),
            note: clean_note(new.note.as_deref()),
            state: None,
            status: None,
            starred: false,
            archived: false,
            needs: Vec::new(),
            extra: BTreeMap::new(),
        });
        if kind == "iteration" {
            make_current(file, &id);
        }
        Ok(id)
    })
}

/// Changes one group in place.
pub fn update_group(project_dir: &Path, base: &str, id: &str, patch: GroupPatch) -> Result<Wrote<()>, WriteError> {
    edit(project_dir, base, |file| {
        let i = file.groups.iter().position(|g| g.id == id).ok_or_else(|| WriteError::NoGroup(id.to_string()))?;
        if let Some(name) = &patch.name {
            file.groups[i].name = clean_name(name)?;
        }
        if let Some(note) = &patch.note {
            file.groups[i].note = clean_note(Some(note));
        }
        if let Some(kind) = &patch.kind {
            let kind = check_kind(kind)?;
            let was = std::mem::replace(&mut file.groups[i].kind, kind.clone());
            if was != kind {
                if was == "iteration" {
                    file.groups[i].state = None;
                }
                let parent = file.groups[i].parent.clone();
                settle_iterations(file, parent.as_deref(), (kind == "iteration").then_some(id));
            }
        }
        if let Some(status) = &patch.status {
            file.groups[i].status = check_status(status)?;
        }
        if let Some(state) = &patch.state {
            if file.groups[i].kind != "iteration" {
                return Err(WriteError::Invalid("only an iteration has a state".into()));
            }
            if state != "current" {
                return Err(WriteError::Invalid("an iteration is superseded by making another one current".into()));
            }
            make_current(file, id);
        }
        Ok(())
    })
}

/// Adds a wanted model and returns its id.
pub fn create_wanted(project_dir: &Path, base: &str, new: NewWanted) -> Result<Wrote<String>, WriteError> {
    edit(project_dir, base, |file| {
        let name = clean_name(&new.name)?;
        let group = check_group(file, new.group.as_deref())?;
        let source = match new.source.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(s) if (s.starts_with("https://") || s.starts_with("http://")) && !s.chars().any(char::is_whitespace) => {
                Some(s.to_string())
            }
            Some(_) => return Err(WriteError::Invalid("a source is an http(s) link, or empty for an own design".into())),
        };
        let id = new_id(file, 'w');
        file.wanted.push(Wanted { id: id.clone(), name, source, group, extra: BTreeMap::new() });
        Ok(id)
    })
}

/// Makes iteration `id` current and every sibling iteration superseded.
fn make_current(file: &mut LibraryFile, id: &str) {
    let parent = file.groups.iter().find(|g| g.id == id).and_then(|g| g.parent.clone());
    for g in file.groups.iter_mut().filter(|g| g.kind == "iteration" && g.parent == parent) {
        g.state = Some(if g.id == id { "current" } else { "superseded" }.into());
    }
}

/// Keeps "exactly one current" among the iterations under `parent` after a
/// kind change. `joined` is a group that just became an iteration: it is
/// current only if none of its siblings is. If the current one left, the
/// last iteration in the array's order takes over.
pub fn settle_iterations(file: &mut LibraryFile, parent: Option<&str>, joined: Option<&str>) {
    let sibs: Vec<usize> = (0..file.groups.len())
        .filter(|&i| file.groups[i].kind == "iteration" && file.groups[i].parent.as_deref() == parent)
        .collect();
    let others_current = sibs.iter().any(|&i| Some(file.groups[i].id.as_str()) != joined && file.groups[i].state.as_deref() == Some("current"));
    if let Some(j) = joined {
        if let Some(&i) = sibs.iter().find(|&&i| file.groups[i].id == j) {
            file.groups[i].state = Some(if others_current { "superseded" } else { "current" }.into());
        }
    } else if !others_current {
        if let Some(&last) = sibs.last() {
            let id = file.groups[last].id.clone();
            make_current(file, &id);
        }
    }
}

fn clean_name(name: &str) -> Result<String, WriteError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(WriteError::Invalid("a name is needed".into()));
    }
    if name.chars().count() > 200 || name.contains(['\n', '\r']) {
        return Err(WriteError::Invalid("a name is one line of at most 200 characters".into()));
    }
    Ok(name.to_string())
}

fn clean_note(note: Option<&str>) -> Option<String> {
    note.map(str::trim).filter(|n| !n.is_empty()).map(str::to_string)
}

fn check_kind(kind: &str) -> Result<String, WriteError> {
    if KINDS.contains(&kind) {
        Ok(kind.to_string())
    } else {
        Err(WriteError::Invalid(format!("`{kind}` is not a kind; one of {}", KINDS.join(", "))))
    }
}

/// A status as it is kept: empty clears it, and any word outside
/// [`STATUSES`] is refused.
fn check_status(status: &str) -> Result<Option<String>, WriteError> {
    match status.trim() {
        "" => Ok(None),
        s if STATUSES.contains(&s) => Ok(Some(s.to_string())),
        s => Err(WriteError::Invalid(format!("`{s}` is not a status; one of {}", STATUSES.join(", ")))),
    }
}

fn check_group(file: &LibraryFile, id: Option<&str>) -> Result<Option<String>, WriteError> {
    match id {
        None | Some("") => Ok(None),
        Some(id) if file.groups.iter().any(|g| g.id == id) => Ok(Some(id.to_string())),
        Some(id) => Err(WriteError::NoGroup(id.to_string())),
    }
}

/// A fresh id: `prefix` and six base-36 characters, used by no group,
/// wanted model or need in the file.
pub fn new_id(file: &LibraryFile, prefix: char) -> String {
    let taken: HashSet<String> =
        file.groups.iter().map(|g| g.id.clone()).chain(file.wanted.iter().map(|w| w.id.clone())).chain(file.all_needs().map(Need::id)).collect();
    fresh_id(prefix, |id| taken.contains(id))
}

/// `prefix` and six base-36 characters that are not `taken`.
pub(crate) fn fresh_id(prefix: char, taken: impl Fn(&str) -> bool) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    loop {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        let mut x = nanos ^ COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(std::process::id());
        // A splitmix64 round, so consecutive calls differ in every digit.
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        let mut id = String::from(prefix);
        for _ in 0..6 {
            id.push(DIGITS[(x % 36) as usize] as char);
            x /= 36;
        }
        if !taken(&id) {
            return id;
        }
    }
}

/// Reads the file, checks `base` against it, applies `change`, and writes
/// the result atomically. Nothing is written when any step refuses.
pub(crate) fn edit<T>(project_dir: &Path, base: &str, change: impl FnOnce(&mut LibraryFile) -> Result<T, WriteError>) -> Result<Wrote<T>, WriteError> {
    let (made, revision, write) = prepare(project_dir, base, change)?.at(project_dir.join(FILE));
    files::write_all(&[write])?;
    Ok(Wrote { made, revision })
}

/// [`edit`] up to the write: the file read once, checked and changed.
pub(crate) fn prepare<T>(project_dir: &Path, base: &str, change: impl FnOnce(&mut LibraryFile) -> Result<T, WriteError>) -> Result<Prepared<T>, WriteError> {
    let (read, original) = read_with_bytes(project_dir)?;
    if read.revision() != base {
        return Err(WriteError::Stale { current: read.revision().to_string() });
    }
    let mut file = match read {
        Read::Absent => LibraryFile::default(),
        Read::Ok { file, .. } => file,
        Read::Broken { error, .. } => return Err(WriteError::Broken(error)),
    };
    let made = change(&mut file)?;
    let text = serde_yaml_ng::to_string(&file).map_err(|e| WriteError::Io(io::Error::other(e)))?;
    Ok(Prepared { made, text, original })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(yaml: &str) -> LibraryFile {
        parse(yaml).unwrap()
    }

    #[test]
    fn unknown_keys_survive_a_round_trip() {
        let f = file("version: 1\nlater: [1, 2]\ngroups:\n  - {id: g1, name: A, kind: part, colour: red}\n");
        let back = file(&serde_yaml_ng::to_string(&f).unwrap());
        assert_eq!(back, f);
        assert!(back.extra.contains_key("later"));
        assert!(back.groups[0].extra.contains_key("colour"));
    }

    #[test]
    fn another_version_or_bad_yaml_is_refused() {
        assert!(parse("version: 2\n").unwrap_err().contains("version 2"));
        assert!(parse("groups: [\n").is_err());
        assert!(parse("groups: []\n").is_err(), "the version is required");
    }

    #[test]
    fn dangling_and_looping_parents_read_as_the_top_level() {
        let f = file(
            "version: 1\ngroups:\n  - {id: a, name: A, kind: group, parent: nowhere}\n  - {id: b, name: B, kind: group, parent: c}\n  - {id: c, name: C, kind: group, parent: b}\n  - {id: d, name: D, kind: group, parent: a}\n",
        );
        let read = Read::Ok { file: f, revision: "r".into() };
        let (tree, _) = view(&read, &HashSet::new());
        let parents: Vec<_> = tree.groups.iter().map(|g| (g.id.as_str(), g.parent.as_deref())).collect();
        assert_eq!(parents, [("a", None), ("b", None), ("c", None), ("d", Some("a"))]);
    }

    #[test]
    fn a_kind_change_keeps_one_current_iteration() {
        let mut f = file(
            "version: 1\ngroups:\n  - {id: a, name: A, kind: iteration, state: superseded}\n  - {id: b, name: B, kind: iteration, state: current}\n  - {id: c, name: C, kind: part}\n",
        );
        // C joins: B is still current, so C is superseded.
        f.groups[2].kind = "iteration".into();
        settle_iterations(&mut f, None, Some("c"));
        assert_eq!(f.groups[2].state.as_deref(), Some("superseded"));
        // B leaves: the last remaining, C, takes over.
        f.groups[1].kind = "part".into();
        f.groups[1].state = None;
        settle_iterations(&mut f, None, None);
        let states: Vec<_> = f.groups.iter().map(|g| g.state.as_deref()).collect();
        assert_eq!(states, [Some("superseded"), None, Some("current")]);
    }

    #[test]
    fn ids_are_fresh() {
        let mut f = LibraryFile::default();
        for _ in 0..500 {
            let id = new_id(&f, 'g');
            assert_eq!(id.len(), 7);
            assert!(!f.groups.iter().any(|g| g.id == id));
            f.groups.push(Group {
                id,
                name: "x".into(),
                kind: "group".into(),
                parent: None,
                note: None,
                state: None,
                status: None,
                starred: false,
                archived: false,
                needs: Vec::new(),
                extra: BTreeMap::new(),
            });
        }
    }
}
