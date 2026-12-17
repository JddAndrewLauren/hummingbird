//! The scan over the invented fixture library (#926): one entry per project,
//! with what its card needs, built fresh by `fixture::build` for each test.

use print_library::fixture;
use print_library::scan::{scan, Counts, Project};
use print_library::writeup::FrontMatter;

/// Unix seconds at noon UTC on a fixture date.
fn noon(y: i64, m: i64, d: i64) -> i64 {
    // Same arithmetic as the builder, checked independently by one constant.
    let days = {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    };
    days * 86_400 + 43_200
}

fn scanned() -> (tempfile::TempDir, Vec<Project>) {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let projects = scan(&built.main_clone, &built.models).unwrap();
    (dir, projects)
}

fn find<'a>(projects: &'a [Project], id: &str) -> &'a Project {
    projects.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("no project `{id}`"))
}

#[test]
fn noon_helper_matches_a_known_instant() {
    assert_eq!(noon(2026, 12, 17), 1_797_508_800);
}

#[test]
fn one_entry_per_fixture_project() {
    let (_dir, projects) = scanned();
    let ids: Vec<&str> = projects.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        ["cable-tidy", "drawer-labels", "herb-planter", "lamp-shade", "phone-stand", "spool-holder", "tool-wall"]
    );
}

#[test]
fn a_full_project_carries_every_card_field() {
    let (_dir, projects) = scanned();
    let p = find(&projects, "herb-planter");
    assert_eq!(p.path, "projects/herb-planter");
    assert_eq!(p.title, "Modular herb planter");
    assert_eq!(p.status.as_deref(), Some("designing"));
    assert_eq!(p.tags, ["garden", "kitchen", "modular"]);
    assert!(p.description.starts_with("A stackable windowsill planter"), "{}", p.description);
    assert_eq!(p.sections, ["Goal", "Parts", "Research", "Models", "Log", "Links", "Next step"]);
    assert!(p.words > 200, "{} words", p.words);
    assert_eq!(p.front_matter, FrontMatter::Ok);
    // 9 stems: pot-110mm (.stl + .3mf) and reservoir (.stl + .step) count once.
    assert_eq!(p.counts, Counts { models: 9, sources: 2, log: 5, links: 3 });
}

#[test]
fn a_model_in_two_formats_is_one_model() {
    let (_dir, projects) = scanned();
    assert_eq!(find(&projects, "cable-tidy").counts.models, 3);
}

#[test]
fn no_front_matter_is_still_returned_with_a_null_status() {
    let (_dir, projects) = scanned();
    let p = find(&projects, "drawer-labels");
    assert_eq!(p.front_matter, FrontMatter::Missing);
    assert_eq!(p.status, None);
    assert!(p.tags.is_empty());
    assert_eq!(p.title, "Drawer labels");
    assert!(p.description.starts_with("Snap-in labels"));
    assert_eq!(p.counts, Counts::default());

    let json = serde_json::to_value(p).unwrap();
    assert!(json["status"].is_null(), "status serializes as null: {json}");
}

#[test]
fn malformed_front_matter_keeps_what_could_be_read() {
    let (_dir, projects) = scanned();
    let p = find(&projects, "lamp-shade");
    assert_eq!(p.front_matter, FrontMatter::Malformed);
    assert_eq!(p.status.as_deref(), Some("researching"));
    assert_eq!(p.title, "Lithophane lamp shade");
    assert_eq!(p.sections, ["Research"]);
}

#[test]
fn changed_is_the_newest_commit_or_a_newer_model_file() {
    let (_dir, projects) = scanned();
    // Committed 2026-03-20, but its synced model files are from 2026-12-10.
    assert_eq!(find(&projects, "phone-stand").changed, Some(noon(2026, 12, 10)));
    // Committed 2026-12-01; its model files (2026-11-30) are older.
    assert_eq!(find(&projects, "cable-tidy").changed, Some(noon(2026, 12, 1)));
    // No model files at all: the commit alone.
    assert_eq!(find(&projects, "drawer-labels").changed, Some(noon(2026, 7, 1)));
}

#[test]
fn a_notebook_without_projects_is_empty_and_not_a_repo_has_no_commit_time() {
    let dir = tempfile::tempdir().unwrap();
    let models = tempfile::tempdir().unwrap();
    assert!(scan(dir.path(), models.path()).unwrap().is_empty());

    std::fs::create_dir_all(dir.path().join("projects/loose")).unwrap();
    std::fs::write(dir.path().join("projects/loose/README.md"), "# Loose\n").unwrap();
    std::fs::create_dir_all(dir.path().join("projects/no-writeup")).unwrap();
    let projects = scan(dir.path(), models.path()).unwrap();
    assert_eq!(projects.len(), 1, "a folder without a README is not a project");
    assert_eq!(projects[0].changed, None);
}
