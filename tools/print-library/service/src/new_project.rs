//! Starting a new project (#931): a folder under `projects/` and its
//! write-up, made from the notebook's own project template.
//!
//! **The template is read from the notebook at runtime**, never from a copy
//! in this repo: the config's `project_template` names it, repo-relative to
//! the main clone (`../README.md`, "Configuration"). The fixture library
//! carries an invented one shaped like a write-up.
//!
//! **What is filled in**, so any template shaped like a write-up works
//! without placeholder syntax of its own:
//!
//! - the title: the template's `# ` heading line becomes `# <title>` (one is
//!   added when it has none), as editing the title does (`crate::edit`);
//! - today's date: the front matter's `started`, `created` or `date` key, each
//!   only when the template already has it, and every literal `YYYY-MM-DD`
//!   anywhere in the template (a log line's date, say).
//!
//! Everything else is copied as it is, line endings included. "Today" is the
//! page's, sent with the request, so the date is the operator's local day.
//!
//! **The folder's name** comes from the title ([`slug`]): lower-case ASCII
//! letters and digits, anything else turned into single dashes, at most 60
//! characters, `project` when nothing is left. It never collides with an
//! existing folder: if `projects/<name>` exists in the main clone (compared
//! without regard to case, as the Mac's disk does) or in the synced model
//! folder (whose model files would otherwise join the new project), `-2`,
//! `-3` and so on are added. The folder is created with a call that fails
//! when it already exists, so a folder made between the check and the write
//! is never written into (`crate::files::create`).

use std::fmt;
use std::fs;
use std::path::{Component, Path};

use crate::edit::{self, Field};
use crate::files::{self, WriteError};
use crate::scan::PROJECTS_DIR;

/// The front matter keys that take the new project's date, when present.
pub const DATE_KEYS: &[&str] = &["started", "created", "date"];

/// The placeholder replaced with the date wherever it appears.
pub const DATE_PLACEHOLDER: &str = "YYYY-MM-DD";

#[derive(Debug)]
pub enum NewError {
    /// The config names no project template.
    NoTemplate,
    /// The template named cannot be read, or is not a markdown file in the main clone.
    Template(String),
    /// The request is wrong: an empty title, a date that is not `YYYY-MM-DD`.
    Invalid(String),
    Write(WriteError),
}

impl fmt::Display for NewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NewError::NoTemplate => write!(
                f,
                "no project template is configured: set `project_template` in the config to the template's path in the notebook"
            ),
            NewError::Template(why) => write!(f, "the project template cannot be used: {why}"),
            NewError::Invalid(why) => f.write_str(why),
            NewError::Write(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for NewError {}

/// A folder name from a title. See the module header.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let mut out = out.trim_end_matches('-').to_string();
    if out.len() > 60 {
        out.truncate(60);
        out = out.trim_end_matches('-').to_string();
    }
    if out.is_empty() {
        "project".to_string()
    } else {
        out
    }
}

/// The write-up a new project starts with: `template` with `title` and
/// `date` filled in.
pub fn fill(template: &str, title: &str, date: &str) -> Result<String, NewError> {
    let mut text = template.replace(DATE_PLACEHOLDER, date);
    for key in DATE_KEYS {
        text = edit::set_if_present(&text, key, date);
    }
    edit::apply(&text, &Field::Title(title.to_string())).map_err(|e| NewError::Invalid(e.to_string()))
}

pub(crate) fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

/// Reads the template `rel` from `main_clone`, confined to it.
fn template(main_clone: &Path, rel: &str) -> Result<String, NewError> {
    let path = Path::new(rel);
    let plain = !rel.is_empty() && path.components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.')));
    if !plain || !rel.to_ascii_lowercase().ends_with(".md") {
        return Err(NewError::Template(format!("`{rel}` is not a markdown file's path inside the notebook")));
    }
    let (Ok(root), Ok(target)) = (fs::canonicalize(main_clone), fs::canonicalize(main_clone.join(path))) else {
        return Err(NewError::Template(format!("`{rel}` is not in the notebook")));
    };
    if !target.starts_with(&root) {
        return Err(NewError::Template(format!("`{rel}` leads outside the notebook")));
    }
    fs::read_to_string(&target).map_err(|e| NewError::Template(format!("`{rel}`: {e}")))
}

/// Whether `name` is taken in `dir`, regardless of case.
pub(crate) fn taken(dir: &Path, name: &str) -> bool {
    let Ok(entries) = fs::read_dir(dir) else { return false };
    entries.filter_map(Result::ok).any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
}

/// Creates the project and returns its folder's name (its id).
pub fn create(main_clone: &Path, models: &Path, template_rel: Option<&str>, title: &str, date: &str) -> Result<String, NewError> {
    let title = title.trim();
    if title.is_empty() || title.contains(['\n', '\r']) {
        return Err(NewError::Invalid("a project needs a title of one line".to_string()));
    }
    if !is_date(date) {
        return Err(NewError::Invalid(format!("`{date}` is not a YYYY-MM-DD date")));
    }
    let template_rel = template_rel.ok_or(NewError::NoTemplate)?;
    let text = fill(&template(main_clone, template_rel)?, title, date)?;

    let base = slug(title);
    let (here, synced) = (main_clone.join(PROJECTS_DIR), models.join(PROJECTS_DIR));
    for n in 1.. {
        let name = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        if taken(&here, &name) || taken(&synced, &name) {
            continue;
        }
        match files::create(&here.join(&name), "README.md", &text) {
            Ok(_) => return Ok(name),
            Err(WriteError::Exists) => continue,
            Err(e) => return Err(NewError::Write(e)),
        }
    }
    unreachable!("the loop only ends by returning")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writeup::parse;

    const TEMPLATE: &str = "---\nstatus: idea\nstarted: YYYY-MM-DD\ntags: []\n---\n# Project name\n\nWhat it is.\n\n## Log\n\n- YYYY-MM-DD: Started.\n\n## Next step\n\nThe first thing.\n";

    #[test]
    fn a_slug_is_plain_and_short() {
        assert_eq!(slug("Modular herb planter"), "modular-herb-planter");
        assert_eq!(slug("  Désk / cable tidy (v2)!  "), "d-sk-cable-tidy-v2");
        assert_eq!(slug("???"), "project");
        assert_eq!(slug(&"a".repeat(80)).len(), 60);
        assert_eq!(slug(&format!("{}-b", "a".repeat(59))), "a".repeat(59));
    }

    #[test]
    fn the_template_gets_the_title_and_the_date() {
        let text = fill(TEMPLATE, "Bench light", "2026-12-17").unwrap();
        assert_eq!(
            text,
            "---\nstatus: idea\nstarted: 2026-12-17\ntags: []\n---\n# Bench light\n\nWhat it is.\n\n## Log\n\n- 2026-12-17: Started.\n\n## Next step\n\nThe first thing.\n"
        );
        let w = parse(&text);
        assert_eq!((w.title.as_deref(), w.status.as_deref(), w.log_entries), (Some("Bench light"), Some("idea"), 1));
    }

    #[test]
    fn a_date_key_without_a_placeholder_is_filled_and_an_absent_one_is_not_added() {
        let text = fill("---\ncreated: someday\n---\n# X\n", "Y", "2026-12-17").unwrap();
        assert_eq!(text, "---\ncreated: 2026-12-17\n---\n# Y\n");
        assert_eq!(fill("# X\n", "Y", "2026-12-17").unwrap(), "# Y\n");
    }

    #[test]
    fn a_comment_line_in_the_template_front_matter_is_kept() {
        let template = "---\n# fields the notebook reads\nstatus: idea\nstarted: YYYY-MM-DD\n---\n# Project name\n\nWhat it is.\n";
        let text = fill(template, "Bench light", "2026-12-17").unwrap();
        assert_eq!(text, "---\n# fields the notebook reads\nstatus: idea\nstarted: 2026-12-17\n---\n# Bench light\n\nWhat it is.\n");
        assert_eq!(parse(&text).title.as_deref(), Some("Bench light"));
    }

    fn library() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (clone, models) = (dir.path().join("notebook"), dir.path().join("models"));
        fs::create_dir_all(clone.join("templates")).unwrap();
        fs::create_dir_all(clone.join("projects")).unwrap();
        fs::create_dir_all(&models).unwrap();
        fs::write(clone.join("templates/project.md"), TEMPLATE).unwrap();
        (dir, clone, models)
    }

    #[test]
    fn a_second_project_of_the_same_name_gets_its_own_folder() {
        let (_dir, clone, models) = library();
        let tpl = Some("templates/project.md");
        let a = create(&clone, &models, tpl, "Bench light", "2026-12-17").unwrap();
        let b = create(&clone, &models, tpl, "Bench light", "2026-12-17").unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("bench-light", "bench-light-2"));
        for id in [&a, &b] {
            let text = fs::read_to_string(clone.join("projects").join(id).join("README.md")).unwrap();
            assert_eq!(parse(&text).title.as_deref(), Some("Bench light"));
        }
    }

    #[test]
    fn a_folder_in_either_place_or_case_is_never_reused() {
        let (_dir, clone, models) = library();
        fs::create_dir_all(clone.join("projects/Bench-Light")).unwrap();
        fs::create_dir_all(models.join("projects/bench-light-2")).unwrap();
        let id = create(&clone, &models, Some("templates/project.md"), "Bench light", "2026-12-17").unwrap();
        assert_eq!(id, "bench-light-3");
        assert_eq!(fs::read_dir(clone.join("projects/Bench-Light")).unwrap().count(), 0, "the existing folder is untouched");
    }

    #[test]
    fn bad_requests_and_templates_write_nothing() {
        let (_dir, clone, models) = library();
        let tpl = Some("templates/project.md");
        assert!(matches!(create(&clone, &models, None, "X", "2026-12-17"), Err(NewError::NoTemplate)));
        assert!(matches!(create(&clone, &models, tpl, " ", "2026-12-17"), Err(NewError::Invalid(_))));
        assert!(matches!(create(&clone, &models, tpl, "X", "17/12/2026"), Err(NewError::Invalid(_))));
        assert!(matches!(create(&clone, &models, Some("../outside.md"), "X", "2026-12-17"), Err(NewError::Template(_))));
        assert!(matches!(create(&clone, &models, Some("templates/missing.md"), "X", "2026-12-17"), Err(NewError::Template(_))));
        assert_eq!(fs::read_dir(clone.join("projects")).unwrap().count(), 0);
    }
}
