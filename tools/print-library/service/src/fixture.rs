//! Builds a fresh, dated copy of the invented fixture library (#926).
//!
//! The fixture (`../fixture/`) is made up: no name, path or content in it
//! comes from the operator's notebook (plan #924). It is these:
//!
//! - `notebook/`: the notebook's text, copied into a new git repo with one
//!   commit per project, dated from `history.toml`, then one for its notes
//!   (`kb/`, `resources/`, #928) and its invented project template
//!   (`templates/project.md`, #931);
//! - `models/`: the synced model folder, copied with each file's
//!   modification time set from `history.toml`;
//! - `notebook/queue.yaml` (#933) and `notebook/supplies.yaml` (#954): the
//!   print queue and the supplies waited for, committed last;
//! - `inbox/`: the download inbox, with an invented 3MF waiting twice, an
//!   STL, a file the library already holds and a zip;
//! - `history.toml`: those dates, chosen so each of the page's three orders
//!   puts a different project first (its own header says which).
//!
//! The tests scan a copy built here, and so does `print-library demo`, which
//! the `print-library-demo` rig runs: a fresh copy on every start, so no run
//! sees what an earlier one left. git is run with the user's and the
//! system's config switched off, so a signing or hook setting on the machine
//! never reaches the fixture.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use serde::Deserialize;

/// The fixture shipped with this tool, beside the service crate.
pub fn shipped() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixture")
}

/// Where a built copy put things.
#[derive(Debug, Clone)]
pub struct Built {
    pub main_clone: PathBuf,
    pub checkouts: PathBuf,
    pub models: PathBuf,
    /// A config file naming the three folders above, and the template.
    pub config: PathBuf,
    /// The fixture's invented project template, repo-relative (#931).
    pub project_template: Option<String>,
    /// The commit's ledger (#934), beside the config, outside the notebook.
    pub ledger: PathBuf,
    /// The download inbox.
    pub inbox: PathBuf,
}

/// Where the fixture notebook keeps its invented project template (#931).
pub const TEMPLATE: &str = "templates/project.md";

#[derive(Debug)]
pub enum FixtureError {
    Io { what: String, source: io::Error },
    History(String),
    Git(String),
}

impl fmt::Display for FixtureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FixtureError::Io { what, source } => write!(f, "fixture: {what}: {source}"),
            FixtureError::History(m) => write!(f, "fixture history.toml: {m}"),
            FixtureError::Git(m) => write!(f, "fixture git: {m}"),
        }
    }
}

impl std::error::Error for FixtureError {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    projects: BTreeMap<String, Dates>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dates {
    committed: String,
    #[serde(default)]
    models_modified: Option<String>,
}

fn io_err(what: impl Into<String>) -> impl FnOnce(io::Error) -> FixtureError {
    let what = what.into();
    move |source| FixtureError::Io { what, source }
}

/// Builds a copy of the fixture at `source` inside `dest` (which must exist
/// and be empty), and returns where everything went.
pub fn build(source: &Path, dest: &Path) -> Result<Built, FixtureError> {
    let text = fs::read_to_string(source.join("history.toml")).map_err(io_err("reading history.toml"))?;
    let history: History = toml::from_str(&text).map_err(|e| FixtureError::History(e.message().to_string()))?;

    let main_clone = dest.join("notebook");
    let checkouts = dest.join("checkouts");
    let models = dest.join("models");
    let inbox = dest.join("inbox");
    copy_tree(&source.join("notebook"), &main_clone)?;
    copy_tree(&source.join("models"), &models)?;
    copy_tree(&source.join("inbox"), &inbox)?;
    fs::create_dir_all(&checkouts).map_err(io_err("creating checkouts"))?;

    // Every project folder must have a date, so the orders are deterministic.
    let projects = main_clone.join(crate::scan::PROJECTS_DIR);
    for entry in fs::read_dir(&projects).map_err(io_err("listing fixture projects"))? {
        let name = entry.map_err(io_err("listing fixture projects"))?.file_name();
        let name = name.to_string_lossy();
        if !history.projects.contains_key(name.as_ref()) {
            return Err(FixtureError::History(format!("project `{name}` has no entry")));
        }
    }

    git(&main_clone, &["init", "-q", "-b", "main"], None)?;
    let mut order: Vec<(&String, &Dates)> = history.projects.iter().collect();
    order.sort_by(|a, b| a.1.committed.cmp(&b.1.committed).then(a.0.cmp(b.0)));
    for (id, dates) in order {
        let at = noon(&dates.committed)?;
        let rel = format!("{}/{id}", crate::scan::PROJECTS_DIR);
        if !main_clone.join(&rel).is_dir() {
            return Err(FixtureError::History(format!("`{id}` has no folder in notebook/projects")));
        }
        git(&main_clone, &["add", "--", &rel], None)?;
        git(&main_clone, &["commit", "-q", "-m", &format!("{id}: fixture history")], Some(at))?;

        let stamp = noon(dates.models_modified.as_deref().unwrap_or(&dates.committed))?;
        set_mtimes(&models.join(&rel), stamp)?;
    }
    // The notes (#928) go in one last commit, dated with the newest project,
    // so the clone is clean and no project's own last commit moves.
    // The project template (#931) rides in the same commit.
    let notes: Vec<&str> =
        crate::scan::NOTES_DIRS.iter().copied().chain(["templates"]).filter(|d| main_clone.join(d).is_dir()).collect();
    if !notes.is_empty() {
        let newest = history.projects.values().map(|d| d.committed.as_str()).max().unwrap_or("1970-01-01");
        let mut add = vec!["add", "--"];
        add.extend(&notes);
        git(&main_clone, &add, None)?;
        git(&main_clone, &["commit", "-q", "-m", "notes: fixture history"], Some(noon(newest)?))?;
    }
    // The print queue (#933) sits at the root; committed too, so the clone stays clean.
    // So do the supplies (#954).
    let root: Vec<&str> = [crate::queue::FILE, crate::supplies::FILE].into_iter().filter(|f| main_clone.join(f).is_file()).collect();
    if !root.is_empty() {
        let newest = history.projects.values().map(|d| d.committed.as_str()).max().unwrap_or("1970-01-01");
        let mut add = vec!["add", "--"];
        add.extend(&root);
        git(&main_clone, &add, None)?;
        git(&main_clone, &["commit", "-q", "-m", "queue and supplies: fixture history"], Some(noon(newest)?))?;
    }

    let config = dest.join("config.toml");
    let project_template = main_clone.join(TEMPLATE).is_file().then(|| TEMPLATE.to_string());
    let mut body = format!(
        "# Written by the fixture builder (src/fixture.rs); a throwaway copy.\nmain_clone = {:?}\ncheckouts = {:?}\nmodels = {:?}\ninbox = {:?}\n",
        main_clone.display().to_string(),
        checkouts.display().to_string(),
        models.display().to_string(),
        inbox.display().to_string()
    );
    if let Some(t) = &project_template {
        body.push_str(&format!("project_template = {t:?}\n"));
    }
    fs::write(&config, body).map_err(io_err("writing config.toml"))?;
    // The clone's own author (#934): the page commits as whoever the clone
    // is configured for, so the fixture names an invented one, unsigned.
    for (key, value) in [("user.name", "fixture"), ("user.email", "fixture@example.invalid"), ("commit.gpgsign", "false")] {
        git(&main_clone, &["config", "--local", key, value], None)?;
    }
    let ledger = dest.join(crate::commit::LEDGER_FILE);
    Ok(Built { main_clone, checkouts, models, config, project_template, ledger, inbox })
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), FixtureError> {
    fs::create_dir_all(to).map_err(io_err(format!("creating {}", to.display())))?;
    for entry in fs::read_dir(from).map_err(io_err(format!("reading {}", from.display())))? {
        let entry = entry.map_err(io_err(format!("reading {}", from.display())))?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().map_err(io_err(format!("reading {}", src.display())))?.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(io_err(format!("copying {}", src.display())))?;
        }
    }
    Ok(())
}

fn set_mtimes(dir: &Path, at: i64) -> Result<(), FixtureError> {
    let Ok(entries) = fs::read_dir(dir) else { return Ok(()) };
    let when = UNIX_EPOCH + Duration::from_secs(at as u64);
    for entry in entries {
        let path = entry.map_err(io_err(format!("reading {}", dir.display())))?.path();
        if path.is_dir() {
            set_mtimes(&path, at)?;
        } else {
            let file = fs::File::options().write(true).open(&path).map_err(io_err(format!("opening {}", path.display())))?;
            file.set_modified(when).map_err(io_err(format!("dating {}", path.display())))?;
        }
    }
    Ok(())
}

fn git(repo: &Path, args: &[&str], at: Option<i64>) -> Result<(), FixtureError> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(repo)
        .args(["-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    if let Some(at) = at {
        let date = format!("{at} +0000");
        cmd.env("GIT_AUTHOR_DATE", &date).env("GIT_COMMITTER_DATE", &date);
    }
    let out = cmd.output().map_err(|e| FixtureError::Git(format!("running git: {e}")))?;
    if !out.status.success() {
        return Err(FixtureError::Git(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(())
}

/// `YYYY-MM-DD` -> Unix seconds at noon UTC that day.
fn noon(day: &str) -> Result<i64, FixtureError> {
    let bad = || FixtureError::History(format!("`{day}` is not a YYYY-MM-DD date"));
    let mut parts = day.splitn(3, '-').map(|p| p.parse::<i64>());
    let (Some(Ok(y)), Some(Ok(m)), Some(Ok(d))) = (parts.next(), parts.next(), parts.next()) else {
        return Err(bad());
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(bad());
    }
    Ok(days_from_civil(y, m, d) * 86_400 + 12 * 3_600)
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_utc_noon() {
        assert_eq!(noon("1970-01-01").unwrap(), 43_200);
        // 2026-12-17T12:00:00Z
        assert_eq!(noon("2026-12-17").unwrap(), 1_797_508_800);
        assert!(noon("2026-13-01").is_err());
        assert!(noon("soon").is_err());
    }
}
