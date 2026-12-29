//! Gather: copy every model binary from the notebook's checkouts into the
//! synced model folder, at the same repo-relative path (#925).
//!
//! The notebook's git ignores its model files, so each one exists only in the
//! working copy that produced it. Gather walks the main clone and every other
//! checkout, and for each repo-relative path that holds a model binary
//! decides one of four things:
//!
//! - **copy**: the synced folder has no file there yet;
//! - **update**: the synced folder's file differs and is not newer than the
//!   newest checkout copy, so the newest copy replaces it;
//! - **same**: the synced folder already holds the newest copy's content;
//! - **left alone**: the synced folder's file differs and is newer than every
//!   checkout's copy, so it is kept and reported.
//!
//! Where checkouts disagree about one path, the newest copy (by modification
//! time; a tie goes to the main clone, then to checkouts in name order) wins,
//! and the report names the path with every checkout that holds it.
//!
//! The guarantees, each pinned by `tests/gather.rs`:
//!
//! - A dry run ([`Mode::DryRun`]) writes nothing. Both modes build the same
//!   [`Report`]; a real run then carries it out.
//! - Nothing is ever deleted or moved, and nothing is written inside a
//!   checkout: every write lands under the synced folder, which the config
//!   check keeps apart from every checkout.
//! - No file is modified in place. A copy or update is written to a temporary
//!   file beside its target and renamed over it, so a reader sees the old
//!   file or the new one, never half of one. The copy keeps the source's
//!   modification time.
//! - Running it twice copies nothing the second time.

use std::cmp::Ordering;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::config::Config;
use crate::models::is_model;

/// Whether gather copies or only reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    DryRun,
    Copy,
}

/// One working copy of the notebook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    /// Its folder name, which is how the report names it.
    pub name: String,
    pub root: PathBuf,
}

/// What gather does with one repo-relative path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Copy,
    Update,
    Same,
    LeftAlone,
}

/// One repo-relative path that holds a model binary in some checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Repo-relative, `/`-separated.
    pub path: String,
    pub action: Action,
    /// The checkout whose copy is newest, and so the one copied.
    pub from: String,
    /// Every checkout holding this path, in checkout order.
    pub sources: Vec<String>,
    /// Whether the checkouts holding this path disagree about its content.
    pub differed: bool,
}

/// The outcome of one run, the same shape for a dry run and a real one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub mode: Mode,
    /// The checkouts walked, main clone first.
    pub checkouts: Vec<String>,
    /// Sorted by path.
    pub entries: Vec<Entry>,
    /// Paths skipped because their newest copy may still be being written
    /// ([`gather_settled`]); always empty for the command.
    pub unsettled: Vec<String>,
    /// Why each copy that failed did, one message per path. Those paths are
    /// not in `entries`; every other copy was still made.
    pub failed: Vec<String>,
}

impl Report {
    pub fn count(&self, action: Action) -> usize {
        self.entries.iter().filter(|e| e.action == action).count()
    }

    pub fn differed(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.differed)
    }

    /// The report's last line: the one the operator records.
    pub fn summary(&self) -> String {
        let (copy, update, same, left) = (
            self.count(Action::Copy),
            self.count(Action::Update),
            self.count(Action::Same),
            self.count(Action::LeftAlone),
        );
        let differed = self.differed().count();
        match self.mode {
            Mode::DryRun => format!(
                "summary (dry run): {copy} to copy, {update} to update, {same} already there, {left} left alone, {differed} differed between checkouts"
            ),
            Mode::Copy => format!(
                "summary: {copy} copied, {update} updated, {same} already there, {left} left alone, {differed} differed between checkouts"
            ),
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dry = self.mode == Mode::DryRun;
        writeln!(
            f,
            "gather{}: {} checkouts ({})",
            if dry { " (dry run, nothing copied)" } else { "" },
            self.checkouts.len(),
            self.checkouts.join(", ")
        )?;
        let sections = [
            (Action::Copy, if dry { "Would copy" } else { "Copied" }),
            (Action::Update, if dry { "Would update" } else { "Updated" }),
            (Action::LeftAlone, "Left alone (the synced copy is newer than every checkout's)"),
            (Action::Same, "Already there"),
        ];
        for (action, heading) in sections {
            let rows: Vec<_> = self.entries.iter().filter(|e| e.action == action).collect();
            if rows.is_empty() {
                continue;
            }
            writeln!(f, "\n{heading}:")?;
            for e in rows {
                if action == Action::Same || action == Action::LeftAlone {
                    writeln!(f, "  {}", e.path)?;
                } else {
                    writeln!(f, "  {}  from {}", e.path, e.from)?;
                }
            }
        }
        let differed: Vec<_> = self.differed().collect();
        if !differed.is_empty() {
            writeln!(f, "\nDiffered between checkouts (the newest wins):")?;
            for e in differed {
                let named: Vec<String> = e
                    .sources
                    .iter()
                    .map(|s| if *s == e.from { format!("{s} (newest)") } else { s.clone() })
                    .collect();
                writeln!(f, "  {}  {}", e.path, named.join(", "))?;
            }
        }
        if !self.failed.is_empty() {
            writeln!(f, "\nFailed (nothing copied for these):")?;
            for message in &self.failed {
                writeln!(f, "  {message}")?;
            }
        }
        writeln!(f)?;
        write!(f, "{}", self.summary())
    }
}

#[derive(Debug)]
pub struct GatherError {
    pub path: PathBuf,
    pub what: &'static str,
    pub source: io::Error,
}

impl fmt::Display for GatherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot {} {}: {}", self.what, self.path.display(), self.source)
    }
}

impl std::error::Error for GatherError {}

fn at(what: &'static str, path: &Path) -> impl FnOnce(io::Error) -> GatherError {
    let path = path.to_path_buf();
    move |source| GatherError { path, what, source }
}

/// The main clone, then every immediate subfolder of the checkouts folder
/// that is a git working copy (has a `.git` folder or file), in name order.
/// The main clone is not listed twice if it sits in the checkouts folder.
pub fn checkouts(config: &Config) -> Result<Vec<Checkout>, GatherError> {
    let mut out = vec![Checkout { name: folder_name(&config.main_clone), root: config.main_clone.clone() }];
    let mut others = Vec::new();
    for entry in fs::read_dir(&config.checkouts).map_err(at("read", &config.checkouts))? {
        let entry = entry.map_err(at("read", &config.checkouts))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(at("read", &path))?;
        if !kind.is_dir() || !path.join(".git").exists() {
            continue;
        }
        let root = fs::canonicalize(&path).map_err(at("read", &path))?;
        if root == config.main_clone {
            continue;
        }
        others.push(Checkout { name: folder_name(&root), root });
    }
    others.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(others);
    Ok(out)
}

fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// A repo-relative path as the report writes it, `/`-separated.
fn rel_name(rel: &Path) -> String {
    rel.iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// One checkout's copy of one path.
struct Found {
    checkout: usize,
    file: PathBuf,
    modified: SystemTime,
}

/// Every model binary under `root`, as (repo-relative path, file) pairs.
/// Skips `.git` and never follows a symlink.
fn walk(root: &Path) -> Result<Vec<(PathBuf, PathBuf)>, GatherError> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel_dir) = stack.pop() {
        let dir = root.join(&rel_dir);
        for entry in fs::read_dir(&dir).map_err(at("read", &dir))? {
            let entry = entry.map_err(at("read", &dir))?;
            let name = entry.file_name();
            let kind = entry.file_type().map_err(at("read", &entry.path()))?;
            let rel = rel_dir.join(&name);
            if kind.is_dir() {
                if name != ".git" {
                    stack.push(rel);
                }
            } else if kind.is_file() && is_model(&name.to_string_lossy()) {
                out.push((rel, entry.path()));
            }
        }
    }
    Ok(out)
}

fn modified(path: &Path) -> Result<SystemTime, GatherError> {
    fs::metadata(path).and_then(|m| m.modified()).map_err(at("read", path))
}

/// Whether two files hold the same bytes. Compares sizes first, then streams.
pub fn same_content(a: &Path, b: &Path) -> Result<bool, GatherError> {
    let len = |p: &Path| fs::metadata(p).map(|m| m.len()).map_err(at("read", p));
    if len(a)? != len(b)? {
        return Ok(false);
    }
    let mut fa = File::open(a).map_err(at("read", a))?;
    let mut fb = File::open(b).map_err(at("read", b))?;
    let mut ba = vec![0u8; 64 * 1024];
    let mut bb = vec![0u8; 64 * 1024];
    loop {
        let na = read_full(&mut fa, &mut ba).map_err(at("read", a))?;
        let nb = read_full(&mut fb, &mut bb).map_err(at("read", b))?;
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
    }
}

fn read_full(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Builds the report, then, for [`Mode::Copy`], carries it out.
pub fn gather(config: &Config, mode: Mode) -> Result<Report, GatherError> {
    gather_settled(config, mode, Duration::ZERO)
}

/// [`gather`], skipping every path whose newest copy was modified less than
/// `settle` ago. A file caught half written must not be copied: an unzip or
/// a `cp -p` gives the finished file back its older time, and the half copy
/// would then count as the newer one and be kept for good.
pub fn gather_settled(config: &Config, mode: Mode, settle: Duration) -> Result<Report, GatherError> {
    let checkouts = checkouts(config)?;

    // Every repo-relative path, with each checkout's copy of it.
    let mut by_path: std::collections::BTreeMap<PathBuf, Vec<Found>> = Default::default();
    for (i, c) in checkouts.iter().enumerate() {
        for (rel, file) in walk(&c.root)? {
            let modified = modified(&file)?;
            by_path.entry(rel).or_default().push(Found { checkout: i, file, modified });
        }
    }

    // Read after the walk: a file written during it must not look like one
    // with a time in the future.
    let now = SystemTime::now();
    let mut entries = Vec::new();
    let mut unsettled = Vec::new();
    let mut work = Vec::new();
    for (rel, found) in by_path {
        // Newest first; a tie goes to the earlier checkout.
        let newest = found
            .iter()
            .min_by(|a, b| match b.modified.cmp(&a.modified) {
                Ordering::Equal => a.checkout.cmp(&b.checkout),
                o => o,
            })
            .expect("a path is only recorded with a copy");
        // A time in the future is no sign of a write going on now.
        if now.duration_since(newest.modified).is_ok_and(|age| age < settle) {
            unsettled.push(rel_name(&rel));
            continue;
        }
        let mut differed = false;
        for f in &found {
            if f.checkout != newest.checkout && !same_content(&f.file, &newest.file)? {
                differed = true;
            }
        }
        let target = config.models.join(&rel);
        let action = match fs::symlink_metadata(&target) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Action::Copy,
            Err(e) => return Err(at("read", &target)(e)),
            Ok(_) if same_content(&target, &newest.file)? => Action::Same,
            Ok(_) if modified(&target)? > newest.modified => Action::LeftAlone,
            Ok(_) => Action::Update,
        };
        if matches!(action, Action::Copy | Action::Update) {
            work.push((rel_name(&rel), newest.file.clone(), target, newest.modified));
        }
        let mut sources: Vec<usize> = found.iter().map(|f| f.checkout).collect();
        sources.sort();
        entries.push(Entry {
            path: rel_name(&rel),
            action,
            from: checkouts[newest.checkout].name.clone(),
            sources: sources.into_iter().map(|i| checkouts[i].name.clone()).collect(),
            differed,
        });
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));

    // One copy that fails must not hold back the rest.
    let mut failed = Vec::new();
    if mode == Mode::Copy {
        for (path, source, target, modified) in work {
            if let Err(e) = copy_atomic(&source, &target, modified) {
                entries.retain(|entry| entry.path != path);
                failed.push(e.to_string());
            }
        }
    }

    Ok(Report { mode, checkouts: checkouts.into_iter().map(|c| c.name).collect(), entries, unsettled, failed })
}

/// Copies `source` to a temporary file beside `target`, gives it `modified`,
/// and renames it over `target`. Never writes to `target` itself.
fn copy_atomic(source: &Path, target: &Path, modified: SystemTime) -> Result<(), GatherError> {
    let parent = target.parent().expect("a target is always under the models folder");
    fs::create_dir_all(parent).map_err(at("create", parent))?;
    let name = target.file_name().expect("a target names a file").to_string_lossy();
    let temp = parent.join(format!(".{name}.gather-{}.tmp", std::process::id()));
    let result = (|| {
        fs::copy(source, &temp).map_err(at("copy to", &temp))?;
        let file = File::options().write(true).open(&temp).map_err(at("write", &temp))?;
        file.set_modified(modified).map_err(at("set the time of", &temp))?;
        file.sync_all().map_err(at("write", &temp))?;
        drop(file);
        fs::rename(&temp, target).map_err(at("rename into", target))
    })();
    if result.is_err() {
        // Our own temporary file, never one gather did not just create.
        let _ = fs::remove_file(&temp);
    }
    result
}
