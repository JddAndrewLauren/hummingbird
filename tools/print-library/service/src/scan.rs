//! The scan: every project in the notebook, with what its card shows (#926),
//! its models and sources (#927), and the loose model folders (#927).
//!
//! A **project** is an immediate subfolder of the main clone's `projects/`
//! folder that holds a `README.md` (its write-up); a folder without one, or
//! whose name starts with `.`, is not a project. Nothing is cached: every
//! call reads the files again, so the page always shows the notebook as it
//! is on disk.
//!
//! What each count is:
//!
//! - **models**: distinct model stems under the project's folder in the
//!   **synced model folder** (`box.stl` and `box.3mf` are one model, plan
//!   #924's "a model is a stem"), live ones only (#932): an archived model,
//!   or one inside an archived group, is listed but not counted. The main clone's own copies are not
//!   counted: git ignores them, and gather puts them in the synced folder.
//! - **sources**: files in the main clone's project folder whose extension
//!   is on [`SOURCE_EXTENSIONS`].
//! - **log**, **links**: from the write-up (`crate::writeup`).
//!
//! **models** (#927): each model is a file stem (`Model::path`, repo-relative,
//! no extension); its **formats** are the files in the synced model folder
//! sharing that stem, sorted by extension, each with its size and
//! modification time. Its **preview** is the format with the `stl`
//! extension, if any: STL is the only format the page draws (plan #924, out
//! of scope: other previews). Models are sorted by path.
//!
//! **sources** (#927): the files counted as sources, by repo-relative path.
//! They live in the main clone, not the synced folder, so the file route
//! does not serve them; the page only names them.
//!
//! **loose** (#927): model files in the synced folder that sit under no
//! project's folder (a folder outside `projects/`, or a `projects/<x>` with
//! no write-up), grouped by the folder that holds them, sorted by path.
//!
//! **notes** (#928): every markdown file under the main clone's
//! [`NOTES_DIRS`] (its knowledge base and its resources), with its title (the
//! first `# ` heading, else the file's stem) and its **group**: the `kb/`
//! subfolder it sits in, or the top folder's own name when it sits directly
//! in it or under `resources/`. Sorted by path. Search finds them by name;
//! the reader opens them through the doc route (`crate::server`).
//!
//! **revision** (#931) is the write-up's [`crate::files::revision`], which
//! a field edit names (`crate::server`'s write-up route).
//!
//! **tree** (#929): the project's `library.yaml`, as `crate::groups`
//! reads it: its groups, wanted models and missing entries, and the
//! revision a write must name. Each model's **group** is the group its entry
//! places it in, `null` at the top level (and always for a loose folder's
//! models). Search indexes groups from here. Since #932 each model also
//! carries its entry's **starred** and **archived** flags, and the tree the
//! project's own and each group's: the scan returns archived things, marked,
//! so the page can show and restore them. Since #953 all three also carry
//! their own **needs** (`crate::needs`), met ones included.
//!
//! **supplies** (#954): the notebook's `supplies.yaml`, as
//! `crate::supplies` reads it, in the same answer as the needs that name
//! them, so the page never draws one without the other.
//!
//! **Ownership** (#930): a model belongs to the project whose
//! `library.yaml` lists it, else to the project whose folder holds it
//! (`crate::moves::owners`). So a model moved into another project is that
//! project's model, counted and shown there and not in the project whose
//! folder holds its files, and a loose model listed by a project is no
//! longer loose. Its files never move. A listed stem that is not a plain
//! relative path inside the synced folder (`crate::moves::safe_stem`) is
//! ignored, and so is one whose folder or file, after resolving symlinks,
//! lies outside that folder (as the file route checks), so nothing outside
//! it is ever listed. If the file that
//! lists a moved-in model stops parsing, it lists nothing, and the model
//! shows again where its folder puts it.
//!
//! **changed** is the newest of the project's last commit in the main clone
//! (`git log -1 -- projects/<id>`) and the newest modification time of its
//! model files in the synced folder, in Unix seconds; `None` when neither
//! exists. Tracked files take their time from git because a checkout's
//! mtime is when it was pulled; model files are ignored by git, so theirs is
//! the mtime.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::groups::{self, Tree};
use crate::models::is_model;
use crate::moves;
use crate::needs::NeedView;
use crate::supplies::{self, Supplies};
use crate::writeup::{self, FrontMatter};

/// The folder of the main clone that holds the projects.
pub const PROJECTS_DIR: &str = "projects";

/// Files counted as a project's sources (lower-case, without the dot).
pub const SOURCE_EXTENSIONS: &[&str] = &["py", "scad", "sc"];

/// The main clone's folders whose markdown files are notes: the knowledge
/// base and the resources.
pub const NOTES_DIRS: &[&str] = &["kb", "resources"];

/// Folders never walked into.
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "__pycache__", ".venv"];

/// One project, as its card needs it. Serialized as the scan route's JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    /// The folder's name, unique within the notebook.
    pub id: String,
    /// Repo-relative: `projects/<id>`.
    pub path: String,
    /// The write-up's `# ` heading, else the folder's name.
    pub title: String,
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub description: String,
    pub sections: Vec<String>,
    pub words: usize,
    pub front_matter: FrontMatter,
    pub counts: Counts,
    /// Unix seconds; see the module header.
    pub changed: Option<i64>,
    /// The write-up's `## Next step` text; empty when there is none.
    pub next_step: String,
    /// The revision of the write-up's bytes (`crate::files::revision`): what
    /// an edit names, so one made against an older read is refused (#931).
    pub revision: String,
    /// The project's models in the synced folder, sorted by path.
    pub models: Vec<Model>,
    /// The project's source files in the main clone, sorted by path.
    pub sources: Vec<Source>,
    /// Its `library.yaml`: groups, wanted models, missing entries (#929).
    pub tree: Tree,
}

/// One model: a stem and the files that share it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    /// Repo-relative, no extension: `projects/<id>/models/box`.
    pub path: String,
    /// The stem's last component: `box`.
    pub name: String,
    /// The repo-relative folder holding its files.
    pub folder: String,
    /// One per file sharing the stem, sorted by extension.
    pub formats: Vec<ModelFile>,
    /// The repo-relative path of its STL, the one format the page draws.
    pub preview: Option<String>,
    /// The group its `library.yaml` entry places it in; `None` is the top level.
    pub group: Option<String>,
    /// Its entry's own status; `None` is its project's.
    pub status: Option<String>,
    /// Its entry's flags (#932); `false` without one.
    pub starred: bool,
    pub archived: bool,
    /// Its entry's needs (#953); empty without one.
    pub needs: Vec<NeedView>,
}

/// One file of a model, in the synced model folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelFile {
    /// The extension, lower-case, without the dot.
    pub ext: String,
    /// Repo-relative, with its extension as written: what the file route takes.
    pub path: String,
    /// Bytes.
    pub size: u64,
    /// Unix seconds.
    pub modified: Option<i64>,
}

/// One source file, in the main clone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    /// Repo-relative.
    pub path: String,
    /// Bytes.
    pub size: u64,
}

/// A folder of model files that belongs to no project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LooseFolder {
    /// Repo-relative.
    pub path: String,
    pub models: Vec<Model>,
}

/// One note in the main clone (#928).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// Repo-relative, with its extension: what the doc route takes.
    pub path: String,
    /// Its first `# ` heading, else the file's stem.
    pub title: String,
    /// The `kb/` subfolder holding it, else its top folder's name.
    pub group: String,
}

/// Everything the page reads: the scan route's JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Library {
    pub projects: Vec<Project>,
    pub loose: Vec<LooseFolder>,
    pub notes: Vec<Note>,
    /// `supplies.yaml` (#954): what the needs of kind `supply` name.
    pub supplies: Supplies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct Counts {
    pub models: usize,
    pub sources: usize,
    pub log: usize,
    pub links: usize,
}

/// Scans every project and the loose model folders.
pub fn library(main_clone: &Path, models: &Path) -> io::Result<Library> {
    let owners = moves::owners(main_clone);
    let projects = scan_owned(main_clone, models, &owners)?;
    let owned: Vec<String> = projects.iter().map(|p| format!("{}/", p.path)).collect();
    let mut loose: BTreeMap<String, Vec<(String, std::path::PathBuf)>> = BTreeMap::new();
    walk(models, &mut |file, name| {
        if !is_model(name) {
            return;
        }
        let Some(rel) = relative(models, file) else { return };
        if owned.iter().any(|prefix| rel.starts_with(prefix.as_str())) {
            return;
        }
        if rel.rsplit_once('.').is_some_and(|(stem, _)| owners.contains_key(stem)) {
            return;
        }
        let folder = rel.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
        loose.entry(folder).or_default().push((rel, file.to_path_buf()));
    });
    let loose = loose
        .into_iter()
        .map(|(path, files)| LooseFolder { path, models: group(files) })
        .collect();
    Ok(Library { projects, loose, notes: notes(main_clone), supplies: supplies::read(main_clone) })
}

/// Every note under [`NOTES_DIRS`] in `main_clone`, sorted by path. A
/// missing folder holds none; an unreadable file is skipped.
pub fn notes(main_clone: &Path) -> Vec<Note> {
    let mut out = Vec::new();
    for top in NOTES_DIRS {
        walk(&main_clone.join(top), &mut |file, name| {
            if !has_extension(name, &["md"]) {
                return;
            }
            let (Some(rel), Ok(text)) = (relative(main_clone, file), fs::read_to_string(file)) else { return };
            let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
            let title = writeup::parse(&text).title.unwrap_or_else(|| stem.to_string());
            let parts: Vec<&str> = rel.split('/').collect();
            let group = if *top == "kb" && parts.len() > 2 { parts[1] } else { top };
            out.push(Note { group: group.to_string(), title, path: rel });
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Scans every project, sorted by id. A missing `projects/` folder is an
/// empty notebook, not an error; an unreadable write-up is skipped.
pub fn scan(main_clone: &Path, models: &Path) -> io::Result<Vec<Project>> {
    scan_owned(main_clone, models, &moves::owners(main_clone))
}

fn scan_owned(main_clone: &Path, models: &Path, owners: &BTreeMap<String, String>) -> io::Result<Vec<Project>> {
    let root = main_clone.join(PROJECTS_DIR);
    let entries = match fs::read_dir(&root) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut ids: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    ids.sort();

    let mut out = Vec::new();
    for id in ids {
        if let Some(project) = project_owned(main_clone, models, &id, owners)? {
            out.push(project);
        }
    }
    Ok(out)
}

/// Whether `id` can name a project folder: one plain, visible name.
pub fn is_project_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0'])
}

/// Scans one project; `None` when `id` names no project (see the module
/// header). An unreadable `library.yaml` is an error, not a missing tree.
pub fn project(main_clone: &Path, models: &Path, id: &str) -> io::Result<Option<Project>> {
    project_owned(main_clone, models, id, &moves::owners(main_clone))
}

fn project_owned(main_clone: &Path, models: &Path, id: &str, owners: &BTreeMap<String, String>) -> io::Result<Option<Project>> {
    if !is_project_id(id) {
        return Ok(None);
    }
    let id = id.to_string();
    {
        let folder = main_clone.join(PROJECTS_DIR).join(&id);
        let Ok(bytes) = fs::read(folder.join("README.md")) else { return Ok(None) };
        let revision = crate::files::revision(&bytes);
        let Ok(text) = String::from_utf8(bytes) else { return Ok(None) };
        let w = writeup::parse(&text);
        let path = format!("{PROJECTS_DIR}/{id}");

        let mut files = Vec::new();
        let mut newest_model = None;
        let mut take = |file: &Path, name: &str| {
            if !is_model(name) {
                return;
            }
            let Some(rel) = relative(models, file) else { return };
            let owner = rel.rsplit_once('.').and_then(|(stem, _)| owners.get(stem));
            if owner.is_some_and(|o| *o != id) {
                return;
            }
            files.push((rel, file.to_path_buf()));
            newest_model = newest_model.max(mtime(file));
        };
        walk(&models.join(&path), &mut take);
        // Models this project's file lists from another folder (#930).
        // A folder or file reached through a symlink that resolves outside
        // the synced folder is skipped, as the file route refuses it.
        let root = fs::canonicalize(models).ok();
        let inside = |p: &Path| root.as_ref().is_some_and(|r| fs::canonicalize(p).is_ok_and(|t| t.starts_with(r)));
        for (stem, _) in owners.iter().filter(|(stem, o)| **o == id && moves::folder_project(stem).as_deref() != Some(id.as_str())) {
            let Some((dir, base)) = stem.rsplit_once('/') else { continue };
            if !inside(&models.join(dir)) {
                continue;
            }
            let Ok(entries) = fs::read_dir(models.join(dir)) else { continue };
            for entry in entries.filter_map(Result::ok) {
                let Ok(name) = entry.file_name().into_string() else { continue };
                if name.rsplit_once('.').is_some_and(|(s, _)| s == base) && entry.file_type().is_ok_and(|t| t.is_file()) && inside(&entry.path()) {
                    take(&entry.path(), &name);
                }
            }
        }
        let mut model_list = group(files);
        let stems = model_list.iter().map(|m| m.path.clone()).collect();
        let (mut tree, placed) = groups::view(&groups::read(&folder)?, &stems);
        // A listed stem that could leave the synced folder is not reported, even as missing (#930 review).
        tree.missing.retain(|m| moves::safe_stem(&m.path));
        for m in &mut model_list {
            if let Some(at) = placed.get(&m.path) {
                (m.group, m.status, m.starred, m.archived, m.needs) = (at.group.clone(), at.status.clone(), at.starred, at.archived, at.needs.clone());
            }
        }
        let gone = groups::gone_groups(&tree);
        let live = model_list.iter().filter(|m| groups::is_live(placed.get(&m.path), &gone)).count();
        let mut sources = Vec::new();
        walk(&folder, &mut |file, name| {
            if has_extension(name, SOURCE_EXTENSIONS) {
                if let Some(rel) = relative(main_clone, file) {
                    sources.push(Source { path: rel, size: fs::metadata(file).map(|m| m.len()).unwrap_or(0) });
                }
            }
        });
        sources.sort_by(|a, b| a.path.cmp(&b.path));

        Ok(Some(Project {
            title: w.title.clone().unwrap_or_else(|| id.clone()),
            status: w.status,
            tags: w.tags,
            description: w.description,
            sections: w.sections,
            words: w.words,
            front_matter: w.front_matter,
            counts: Counts { models: live, sources: sources.len(), log: w.log_entries, links: w.links },
            changed: last_commit(main_clone, &path).max(newest_model),
            next_step: w.next_step,
            revision,
            models: model_list,
            sources,
            tree,
            id,
            path,
        }))
    }
}

/// Groups model files (repo-relative path, path on disk) into models by
/// stem, sorted by path, each model's formats sorted by extension.
fn group(files: Vec<(String, std::path::PathBuf)>) -> Vec<Model> {
    let mut by_stem: BTreeMap<String, Vec<ModelFile>> = BTreeMap::new();
    for (rel, disk) in files {
        let Some((stem, ext)) = rel.rsplit_once('.') else { continue };
        let meta = fs::metadata(&disk).ok();
        by_stem.entry(stem.to_string()).or_default().push(ModelFile {
            ext: ext.to_ascii_lowercase(),
            size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            modified: mtime(&disk),
            path: rel,
        });
    }
    by_stem
        .into_iter()
        .map(|(path, mut formats)| {
            formats.sort_by(|a, b| a.ext.cmp(&b.ext).then(a.path.cmp(&b.path)));
            let preview = formats.iter().find(|f| f.ext == "stl").map(|f| f.path.clone());
            let (folder, name) = match path.rsplit_once('/') {
                Some((f, n)) => (f.to_string(), n.to_string()),
                None => (String::new(), path.clone()),
            };
            Model { path, name, folder, formats, preview, group: None, status: None, starred: false, archived: false, needs: Vec::new() }
        })
        .collect()
}

/// `file` relative to `root`, with `/` separators; `None` when it is not
/// under `root` or a component is not UTF-8.
pub(crate) fn relative(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    Some(parts?.join("/"))
}

/// Calls `visit(path, file_name)` for every file under `dir`, skipping
/// hidden files and [`SKIP_DIRS`]. A missing or unreadable folder visits
/// nothing.
pub(crate) fn walk(dir: &Path, visit: &mut dyn FnMut(&Path, &str)) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&path, visit);
            }
        } else if kind.is_file() {
            visit(&path, &name);
        }
    }
}

fn has_extension(name: &str, list: &[&str]) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => list.contains(&ext.to_ascii_lowercase().as_str()),
        _ => false,
    }
}

pub(crate) fn mtime(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// The commit time of the newest commit touching `rel` in `repo`; `None`
/// when there is none, or git is missing, or `repo` is not a repo.
fn last_commit(repo: &Path, rel: &str) -> Option<i64> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["log", "-1", "--format=%ct", "--", rel])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()?.trim().parse().ok()
}
