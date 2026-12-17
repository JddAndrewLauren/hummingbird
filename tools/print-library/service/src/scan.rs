//! The scan: every project in the notebook, with what its card shows (#926).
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
//!   #924's "a model is a stem"). The main clone's own copies are not
//!   counted: git ignores them, and gather puts them in the synced folder.
//! - **sources**: files in the main clone's project folder whose extension
//!   is on [`SOURCE_EXTENSIONS`].
//! - **log**, **links**: from the write-up (`crate::writeup`).
//!
//! **changed** is the newest of the project's last commit in the main clone
//! (`git log -1 -- projects/<id>`) and the newest modification time of its
//! model files in the synced folder, in Unix seconds; `None` when neither
//! exists. Tracked files take their time from git because a checkout's
//! mtime is when it was pulled; model files are ignored by git, so theirs is
//! the mtime.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::models::is_model;
use crate::writeup::{self, FrontMatter};

/// The folder of the main clone that holds the projects.
pub const PROJECTS_DIR: &str = "projects";

/// Files counted as a project's sources (lower-case, without the dot).
pub const SOURCE_EXTENSIONS: &[&str] = &["py", "scad", "sc"];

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct Counts {
    pub models: usize,
    pub sources: usize,
    pub log: usize,
    pub links: usize,
}

/// Scans every project, sorted by id. A missing `projects/` folder is an
/// empty notebook, not an error; an unreadable write-up is skipped.
pub fn scan(main_clone: &Path, models: &Path) -> io::Result<Vec<Project>> {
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
        let folder = root.join(&id);
        let Ok(text) = fs::read_to_string(folder.join("README.md")) else { continue };
        let w = writeup::parse(&text);
        let path = format!("{PROJECTS_DIR}/{id}");

        let mut stems = BTreeSet::new();
        let mut newest_model = None;
        walk(&models.join(&path), &mut |file, name| {
            if is_model(name) {
                let stem = file.with_extension("");
                stems.insert(stem);
                newest_model = newest_model.max(mtime(file));
            }
        });
        let mut sources = 0;
        walk(&folder, &mut |_, name| {
            if has_extension(name, SOURCE_EXTENSIONS) {
                sources += 1;
            }
        });

        out.push(Project {
            title: w.title.clone().unwrap_or_else(|| id.clone()),
            status: w.status,
            tags: w.tags,
            description: w.description,
            sections: w.sections,
            words: w.words,
            front_matter: w.front_matter,
            counts: Counts { models: stems.len(), sources, log: w.log_entries, links: w.links },
            changed: last_commit(main_clone, &path).max(newest_model),
            id,
            path,
        });
    }
    Ok(out)
}

/// Calls `visit(path, file_name)` for every file under `dir`, skipping
/// hidden files and [`SKIP_DIRS`]. A missing or unreadable folder visits
/// nothing.
fn walk(dir: &Path, visit: &mut dyn FnMut(&Path, &str)) {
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

fn mtime(path: &Path) -> Option<i64> {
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
