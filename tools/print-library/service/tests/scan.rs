//! The scan over the invented fixture library (#926): one entry per project,
//! with what its card needs, built fresh by `fixture::build` for each test.

use print_library::fixture;
use print_library::scan::{library, scan, Counts, Model, Project};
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
        ["cable-tidy", "drawer-labels", "herb-planter", "lamp-shade", "phone-stand", "shelf-bracket", "spool-holder", "tool-wall"]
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
    // 10 stems: pot-110mm (.stl + .3mf) and reservoir (.stl + .step) count once.
    assert_eq!(p.counts, Counts { models: 10, sources: 2, log: 5, links: 3 });
    assert_eq!(p.next_step, "Print the 110 mm pot in PETG and leave it on the sill for a week with basil.");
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

fn model<'a>(p: &'a Project, path: &str) -> &'a Model {
    p.models.iter().find(|m| m.path == path).unwrap_or_else(|| panic!("no model `{path}` in {}", p.id))
}

#[test]
fn a_project_groups_its_files_into_models_by_stem() {
    let (_dir, projects) = scanned();
    let p = find(&projects, "herb-planter");
    assert_eq!(p.models.len(), p.counts.models);
    let paths: Vec<&str> = p.models.iter().map(|m| m.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted, "models come sorted by path");

    let pot = model(p, "projects/herb-planter/designs/self-watering/pot-110mm");
    assert_eq!(pot.name, "pot-110mm");
    assert_eq!(pot.folder, "projects/herb-planter/designs/self-watering");
    let exts: Vec<&str> = pot.formats.iter().map(|f| f.ext.as_str()).collect();
    assert_eq!(exts, ["3mf", "stl"]);
    assert_eq!(pot.formats[1].path, "projects/herb-planter/designs/self-watering/pot-110mm.stl");
    assert!(pot.formats.iter().all(|f| f.size > 0 && f.modified == Some(noon(2026, 9, 3))));
    assert_eq!(pot.preview.as_deref(), Some("projects/herb-planter/designs/self-watering/pot-110mm.stl"));

    let reservoir = model(p, "projects/herb-planter/designs/self-watering/reservoir");
    let exts: Vec<&str> = reservoir.formats.iter().map(|f| f.ext.as_str()).collect();
    assert_eq!(exts, ["step", "stl"]);
}

#[test]
fn a_model_with_no_stl_is_listed_without_a_preview() {
    let (_dir, projects) = scanned();
    let lid = model(find(&projects, "herb-planter"), "projects/herb-planter/designs/self-watering/lid");
    let exts: Vec<&str> = lid.formats.iter().map(|f| f.ext.as_str()).collect();
    assert_eq!(exts, ["step"]);
    assert_eq!(lid.preview, None);
}

#[test]
fn a_project_lists_its_sources() {
    let (_dir, projects) = scanned();
    let paths: Vec<&str> = find(&projects, "herb-planter").sources.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["projects/herb-planter/params.py", "projects/herb-planter/planter.scad"]);
    assert!(find(&projects, "drawer-labels").sources.is_empty());
}

#[test]
fn model_folders_outside_any_project_are_listed_as_loose() {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let lib = library(&built.main_clone, &built.models).unwrap();
    let folders: Vec<&str> = lib.loose.iter().map(|f| f.path.as_str()).collect();
    // `projects/retired-hook` has model files but no write-up: not a project.
    assert_eq!(folders, ["misc/calibration", "projects/retired-hook"]);
    let cube = &lib.loose[0].models[0];
    assert_eq!(cube.path, "misc/calibration/cube-20mm");
    assert_eq!(cube.preview.as_deref(), Some("misc/calibration/cube-20mm.stl"));
    // No project's model turns up as loose.
    assert!(lib.loose.iter().all(|f| !f.path.starts_with("projects/herb-planter")));
    assert_eq!(lib.projects.len(), 8);
}

#[test]
fn the_scan_lists_the_notebook_notes_with_title_and_path() {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let lib = library(&built.main_clone, &built.models).unwrap();
    let notes: Vec<(&str, &str, &str)> =
        lib.notes.iter().map(|n| (n.path.as_str(), n.title.as_str(), n.group.as_str())).collect();
    assert_eq!(
        notes,
        [
            ("kb/adhesion/first-layer.md", "First-layer adhesion", "adhesion"),
            ("kb/materials/petg.md", "PETG", "materials"),
            ("resources/suppliers.md", "Filament suppliers", "resources"),
        ]
    );
}

#[test]
fn a_note_with_no_heading_is_named_by_its_file_and_other_files_are_not_notes() {
    let dir = tempfile::tempdir().unwrap();
    let models = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("kb/.drafts")).unwrap();
    std::fs::write(dir.path().join("kb/loose-ends.md"), "Just text.\n").unwrap();
    std::fs::write(dir.path().join("kb/.drafts/hidden.md"), "# Hidden\n").unwrap();
    std::fs::write(dir.path().join("kb/photo.png"), "png").unwrap();
    std::fs::write(dir.path().join("elsewhere.md"), "# Not a note\n").unwrap();
    let lib = library(dir.path(), models.path()).unwrap();
    let notes: Vec<(&str, &str, &str)> =
        lib.notes.iter().map(|n| (n.path.as_str(), n.title.as_str(), n.group.as_str())).collect();
    assert_eq!(notes, [("kb/loose-ends.md", "loose-ends", "kb")]);
}
