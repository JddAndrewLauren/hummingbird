//! Gather's acceptance tests (#925), on an invented fixture notebook.
//!
//! Nothing here is taken from the operator's real notebook (plan #924). The
//! fixture is shaped like it: one project with designs, parts, variations
//! and a pair of iterations, and two flat projects. Model files are ignored
//! by the notebook's git, so the main clone holds none of them; they sit in
//! two other checkouts, `bench-a` and `bench-b`. A third folder in the
//! checkouts folder is not a git working copy and must be skipped.
//!
//! Git does not keep modification times, so the fixture is built in a temp
//! folder with each time set by hand rather than committed.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use print_library::config::{Config, ConfigError};
use print_library::gather::{gather, Action, Mode, Report};

const DAY: u64 = 86_400;

fn at_day(day: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + day * DAY)
}

fn write(root: &Path, rel: &str, content: &str, day: u64) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    File::options().write(true).open(&path).unwrap().set_modified(at_day(day)).unwrap();
}

fn stl(name: &str) -> String {
    format!("solid {name}\nendsolid {name}\n")
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    config: Config,
}

impl Fixture {
    fn main(&self) -> PathBuf {
        self.root.join("notebook")
    }
    fn bench(&self, name: &str) -> PathBuf {
        self.root.join("checkouts").join(name)
    }
    fn models(&self) -> PathBuf {
        self.root.join("synced-models")
    }
}

/// The notebook's prose in every checkout, and its model files split
/// between `bench-a` and `bench-b`. One path, the organizer's tray, is in
/// both with different content: `bench-b`'s is newer.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    let main = root.join("notebook");
    let a = root.join("checkouts/bench-a");
    let b = root.join("checkouts/bench-b");
    for checkout in [&main, &a, &b] {
        fs::create_dir_all(checkout.join(".git")).unwrap();
        write(checkout, "README.md", "# Workshop notebook (fixture)\n", 1);
        write(checkout, "projects/desk-organizer/README.md", "# Desk organizer\n", 1);
        write(checkout, "projects/cable-clip/README.md", "# Cable clip\n", 1);
        write(checkout, "projects/plant-tag/README.md", "# Plant tag\n", 1);
    }
    // Not a checkout: no `.git`. Its model file must never be gathered.
    write(&root.join("checkouts/scratch"), "stray.stl", &stl("stray"), 1);
    // A model under `.git` is git's business, never a model file.
    write(&a, ".git/lfs/objects/blob.stl", &stl("blob"), 1);

    let org = "projects/desk-organizer/models";
    // Two designs, each with parts.
    write(&a, &format!("{org}/drawer-design/drawer-body.stl"), &stl("drawer-body"), 2);
    write(&a, &format!("{org}/drawer-design/drawer-front.3mf"), "3mf drawer-front", 2);
    write(&b, &format!("{org}/shelf-design/shelf-base.step"), "step shelf-base", 3);
    write(&b, &format!("{org}/shelf-design/shelf-riser.STL"), &stl("shelf-riser"), 3);
    // Variations: pick the one that fits.
    write(&a, &format!("{org}/pen-cup-60mm.stl"), &stl("pen-cup-60"), 2);
    write(&a, &format!("{org}/pen-cup-75mm.stl"), &stl("pen-cup-75"), 2);
    // A pair of iterations, in different checkouts.
    write(&a, &format!("{org}/tray-v1.stl"), &stl("tray-v1"), 2);
    write(&b, &format!("{org}/tray-v2.stl"), &stl("tray-v2"), 4);
    // The same path in both, differing: bench-b's is newer.
    write(&a, &format!("{org}/tray.stl"), &stl("tray from bench-a"), 2);
    write(&b, &format!("{org}/tray.stl"), &stl("tray from bench-b"), 5);
    // The same path in both, identical: not a difference.
    write(&a, &format!("{org}/divider.stl"), &stl("divider"), 2);
    write(&b, &format!("{org}/divider.stl"), &stl("divider"), 3);
    // The flat projects.
    write(&b, "projects/cable-clip/models/cable-clip.stl", &stl("cable-clip"), 3);
    write(&a, "projects/plant-tag/plant-tag.gcode", "; plant-tag gcode\n", 2);
    // Not models: kept out of the report.
    write(&a, "projects/plant-tag/photo.jpg", "jpg", 2);
    write(&b, "projects/cable-clip/library.yaml", "version: 1\n", 3);

    fs::create_dir_all(root.join("synced-models")).unwrap();
    let config = Config {
        main_clone: main,
        checkouts: root.join("checkouts"),
        models: root.join("synced-models"),
        port: None,
        project_template: None,
        inbox: None,
    }
    .check()
    .unwrap();
    Fixture { _dir: dir, root, config }
}

const ALL_MODELS: &[&str] = &[
    "projects/cable-clip/models/cable-clip.stl",
    "projects/desk-organizer/models/divider.stl",
    "projects/desk-organizer/models/drawer-design/drawer-body.stl",
    "projects/desk-organizer/models/drawer-design/drawer-front.3mf",
    "projects/desk-organizer/models/pen-cup-60mm.stl",
    "projects/desk-organizer/models/pen-cup-75mm.stl",
    "projects/desk-organizer/models/shelf-design/shelf-base.step",
    "projects/desk-organizer/models/shelf-design/shelf-riser.STL",
    "projects/desk-organizer/models/tray-v1.stl",
    "projects/desk-organizer/models/tray-v2.stl",
    "projects/desk-organizer/models/tray.stl",
    "projects/plant-tag/plant-tag.gcode",
];

/// Every file under `root`: its content, modification time and inode.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime, u64)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.clone(), (fs::read(&path).unwrap(), meta.modified().unwrap(), meta.ino()));
            }
        }
    }
    out
}

fn paths(report: &Report, action: Action) -> Vec<&str> {
    report.entries.iter().filter(|e| e.action == action).map(|e| e.path.as_str()).collect()
}

#[test]
fn dry_run_lists_every_model_binary_and_copies_nothing() {
    let fx = fixture();
    let before = snapshot(&fx.root);

    let report = gather(&fx.config, Mode::DryRun).unwrap();

    assert_eq!(report.checkouts, ["notebook", "bench-a", "bench-b"]);
    assert_eq!(paths(&report, Action::Copy), ALL_MODELS);
    assert_eq!(report.entries.len(), ALL_MODELS.len());
    assert_eq!(snapshot(&fx.root), before, "a dry run writes nothing anywhere");
    assert_eq!(
        report.summary(),
        "summary (dry run): 12 to copy, 0 to update, 0 already there, 0 left alone, 1 differed between checkouts"
    );
}

#[test]
fn real_run_copies_each_file_to_its_relative_path() {
    let fx = fixture();

    let report = gather(&fx.config, Mode::Copy).unwrap();

    assert_eq!(paths(&report, Action::Copy), ALL_MODELS);
    for rel in ALL_MODELS {
        let entry = report.entries.iter().find(|e| e.path == *rel).unwrap();
        let source = fx.bench(&entry.from).join(rel);
        let target = fx.models().join(rel);
        assert_eq!(fs::read(&target).unwrap(), fs::read(&source).unwrap(), "{rel}");
        assert_eq!(
            fs::metadata(&target).unwrap().modified().unwrap(),
            fs::metadata(&source).unwrap().modified().unwrap(),
            "{rel} keeps its source's time"
        );
    }
    // Exactly the model files, and no temporary file left behind.
    let copied: Vec<PathBuf> = snapshot(&fx.models()).into_keys().collect();
    let expected: Vec<PathBuf> = ALL_MODELS.iter().map(|r| fx.models().join(r)).collect();
    let mut expected_sorted = expected.clone();
    expected_sorted.sort();
    assert_eq!(copied, expected_sorted);
    assert!(report.summary().starts_with("summary: 12 copied, 0 updated"));
}

#[test]
fn differing_checkouts_copy_the_newest_and_name_both_sources() {
    let fx = fixture();

    let report = gather(&fx.config, Mode::Copy).unwrap();

    let tray = "projects/desk-organizer/models/tray.stl";
    let differed: Vec<_> = report.differed().collect();
    assert_eq!(differed.len(), 1);
    assert_eq!(differed[0].path, tray);
    assert_eq!(differed[0].from, "bench-b");
    assert_eq!(differed[0].sources, ["bench-a", "bench-b"]);
    assert_eq!(fs::read_to_string(fx.models().join(tray)).unwrap(), stl("tray from bench-b"));

    // Identical copies in two checkouts are not a difference.
    let divider = report.entries.iter().find(|e| e.path.ends_with("divider.stl")).unwrap();
    assert!(!divider.differed);

    let text = report.to_string();
    assert!(text.contains("Differed between checkouts (the newest wins):"), "{text}");
    assert!(text.contains(&format!("  {tray}  bench-a, bench-b (newest)")), "{text}");
}

#[test]
fn second_run_reports_nothing_to_copy() {
    let fx = fixture();
    gather(&fx.config, Mode::Copy).unwrap();
    let after_first = snapshot(&fx.root);

    let dry = gather(&fx.config, Mode::DryRun).unwrap();
    let second = gather(&fx.config, Mode::Copy).unwrap();

    for report in [&dry, &second] {
        assert_eq!(report.count(Action::Copy), 0);
        assert_eq!(report.count(Action::Update), 0);
        assert_eq!(report.count(Action::Same), ALL_MODELS.len());
    }
    assert_eq!(
        second.summary(),
        "summary: 0 copied, 0 updated, 12 already there, 0 left alone, 1 differed between checkouts"
    );
    assert_eq!(snapshot(&fx.root), after_first, "the second run wrote nothing");
}

#[test]
fn a_newer_synced_copy_is_left_alone_and_an_older_one_updated() {
    let fx = fixture();
    let newer = "projects/desk-organizer/models/pen-cup-60mm.stl";
    let older = "projects/cable-clip/models/cable-clip.stl";
    write(&fx.models(), newer, &stl("pen-cup edited after gathering"), 9);
    write(&fx.models(), older, &stl("cable-clip, an earlier print"), 0);

    let report = gather(&fx.config, Mode::Copy).unwrap();

    assert_eq!(paths(&report, Action::LeftAlone), [newer]);
    assert_eq!(paths(&report, Action::Update), [older]);
    assert_eq!(fs::read_to_string(fx.models().join(newer)).unwrap(), stl("pen-cup edited after gathering"));
    assert_eq!(fs::read_to_string(fx.models().join(older)).unwrap(), stl("cable-clip"));
    let text = report.to_string();
    assert!(text.contains("Left alone (the synced copy is newer than every checkout's):"), "{text}");
    assert!(text.contains(&format!("  {older}  from bench-b")), "{text}");
}

#[test]
fn no_run_deletes_or_modifies_a_file_in_place() {
    let fx = fixture();
    // Files already in the synced folder: one newer than every checkout's
    // (kept), one older (replaced), one unrelated to any checkout (kept).
    write(&fx.models(), "projects/desk-organizer/models/pen-cup-60mm.stl", &stl("newer"), 9);
    write(&fx.models(), "projects/cable-clip/models/cable-clip.stl", &stl("older"), 0);
    write(&fx.models(), "projects/retired/models/old-hook.stl", &stl("old-hook"), 0);
    let checkouts_before = snapshot(&fx.root.join("checkouts"));
    let main_before = snapshot(&fx.main());
    let models_before = snapshot(&fx.models());

    gather(&fx.config, Mode::DryRun).unwrap();
    gather(&fx.config, Mode::Copy).unwrap();
    gather(&fx.config, Mode::Copy).unwrap();

    assert_eq!(snapshot(&fx.root.join("checkouts")), checkouts_before, "no checkout is touched");
    assert_eq!(snapshot(&fx.main()), main_before, "the main clone is not touched");
    let models_after = snapshot(&fx.models());
    for (path, (content, modified, inode)) in &models_before {
        let (content_after, modified_after, inode_after) =
            models_after.get(path).unwrap_or_else(|| panic!("{} was deleted", path.display()));
        if content_after != content {
            // Replaced by rename, never written through: a new file.
            assert_ne!(inode_after, inode, "{} was modified in place", path.display());
        } else {
            assert_eq!(modified_after, modified, "{} was touched", path.display());
            assert_eq!(inode_after, inode, "{} was rewritten", path.display());
        }
    }
}

#[test]
fn a_missing_configured_path_is_an_error_naming_it() {
    let fx = fixture();
    let missing = fx.root.join("no-such-folder");
    let err = Config { checkouts: missing.clone(), ..fx.config.clone() }.check().unwrap_err();
    assert!(matches!(err, ConfigError::Path { key: "checkouts", .. }));
    let text = err.to_string();
    assert!(text.contains("`checkouts`") && text.contains(&missing.display().to_string()), "{text}");
}

#[test]
fn a_models_folder_inside_a_checkout_is_refused() {
    let fx = fixture();
    let inside = fx.main().join("projects");
    let err = Config { models: inside, ..fx.config.clone() }.check().unwrap_err();
    assert!(matches!(err, ConfigError::Overlap { key: "models", inside_key: "main_clone", .. }), "{err}");
}

#[test]
fn an_inbox_overlapping_any_other_folder_is_refused() {
    let fx = fixture();
    let apart = fx.root.join("inbox");
    fs::create_dir_all(&apart).unwrap();
    assert!(Config { inbox: Some(apart), ..fx.config.clone() }.check().unwrap().inbox.is_some());
    let inside = fx.config.models.join("inbox");
    fs::create_dir_all(&inside).unwrap();
    for (inbox, with) in [(inside, "models"), (fx.main().join("projects"), "main_clone"), (fx.root.clone(), "main_clone")] {
        let err = Config { inbox: Some(inbox), ..fx.config.clone() }.check().unwrap_err();
        assert!(matches!(err, ConfigError::Overlap { key: "inbox", inside_key, .. } if inside_key == with), "{err}");
    }
}

#[test]
fn the_config_file_is_read_and_its_errors_name_the_file() {
    let fx = fixture();
    let file = fx.root.join("config.toml");
    fs::write(
        &file,
        format!(
            "main_clone = {:?}\ncheckouts = {:?}\nmodels = {:?}\nport = 4925\n",
            fx.main(),
            fx.root.join("checkouts"),
            fx.models()
        ),
    )
    .unwrap();
    let config = Config::load(&file).unwrap();
    assert_eq!(config.port, Some(4925));
    assert_eq!(config.models, fx.models());

    fs::write(&file, "main_clone = \"/x\"\n").unwrap();
    let err = Config::load(&file).unwrap_err().to_string();
    assert!(err.contains(&file.display().to_string()) && err.contains("checkouts"), "{err}");

    let absent = fx.root.join("absent.toml");
    let err = Config::load(&absent).unwrap_err().to_string();
    assert!(err.contains(&absent.display().to_string()), "{err}");
}
