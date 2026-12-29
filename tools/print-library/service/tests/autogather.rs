//! The automatic gather, on an invented notebook in a temp folder and the
//! OS's real file events.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use notify::event::{AccessKind, CreateKind, RemoveKind};
use notify::{Event, EventKind};
use print_library::autogather::{self, wants_gather, AutoGather};
use print_library::config::Config;
use print_library::gather::{gather, Mode};
use print_library::watch::Roots;

const QUIET: Duration = Duration::from_millis(150);
const CAP: Duration = Duration::from_secs(1);
/// How long a test waits for a copy it expects.
const WAIT: Duration = Duration::from_secs(10);

const CLIP: &str = "projects/cable-clip/models/clip.stl";

struct Bench {
    _dir: tempfile::TempDir,
    root: PathBuf,
    config: Config,
}

impl Bench {
    /// A notebook with one other checkout, `bench-a`, and no model files.
    fn new() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for checkout in ["notebook", "checkouts/bench-a"] {
            fs::create_dir_all(root.join(checkout).join(".git")).unwrap();
            fs::create_dir_all(root.join(checkout).join("projects/cable-clip/models")).unwrap();
        }
        fs::create_dir_all(root.join("synced")).unwrap();
        let config = Config {
            main_clone: root.join("notebook"),
            checkouts: root.join("checkouts"),
            models: root.join("synced"),
            port: None,
            project_template: None,
            inbox: None,
        }
        .check()
        .unwrap();
        Bench { _dir: dir, root, config }
    }

    fn start(&self) -> AutoGather {
        autogather::start_with(self.config.clone(), QUIET, CAP).unwrap()
    }

    fn a(&self) -> PathBuf {
        self.root.join("checkouts/bench-a")
    }

    /// Waits until the synced folder holds `content` at `rel`.
    fn synced(&self, rel: &str, content: &str) {
        let target = self.config.models.join(rel);
        let deadline = Instant::now() + WAIT;
        while fs::read_to_string(&target).ok().as_deref() != Some(content) {
            assert!(Instant::now() < deadline, "{rel} never held {content:?}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Starts it, and returns once it has gathered a first file, so the next
    /// change is seen by the watcher and not by the gather at start.
    fn started(&self) -> AutoGather {
        fs::write(self.a().join("first.stl"), "first").unwrap();
        let auto = self.start();
        self.synced("first.stl", "first");
        auto
    }
}

#[test]
fn a_model_made_while_it_was_off_is_gathered_at_start() {
    let b = Bench::new();
    fs::write(b.a().join(CLIP), "v1").unwrap();
    let _auto = b.start();
    b.synced(CLIP, "v1");
}

#[test]
fn a_new_export_and_its_next_version_are_gathered() {
    let b = Bench::new();
    let _auto = b.started();
    fs::write(b.a().join(CLIP), "v1").unwrap();
    b.synced(CLIP, "v1");
    fs::write(b.a().join(CLIP), "v2, longer").unwrap();
    b.synced(CLIP, "v2, longer");
}

#[test]
fn an_export_in_the_main_clone_is_gathered() {
    let b = Bench::new();
    let _auto = b.started();
    fs::write(b.config.main_clone.join(CLIP), "main").unwrap();
    b.synced(CLIP, "main");
}

#[test]
fn a_new_checkout_renamed_into_place_is_gathered() {
    let b = Bench::new();
    let _auto = b.started();
    let made = b.root.join("made-elsewhere");
    fs::create_dir_all(made.join(".git")).unwrap();
    fs::write(made.join("hook.stl"), "hook").unwrap();
    fs::rename(&made, b.root.join("checkouts/bench-b")).unwrap();
    b.synced("hook.stl", "hook");
}

#[test]
fn a_removed_checkout_leaves_its_models_and_the_gather_running() {
    let b = Bench::new();
    let _auto = b.started();
    fs::write(b.a().join(CLIP), "v1").unwrap();
    b.synced(CLIP, "v1");
    fs::remove_dir_all(b.a()).unwrap();
    fs::write(b.config.main_clone.join("later.stl"), "later").unwrap();
    b.synced("later.stl", "later");
    b.synced(CLIP, "v1");
}

/// A slow unzip: the file grows for longer than the cap, then gets back a
/// time older than any half copy would carry.
#[test]
fn a_half_written_file_is_not_gathered_until_it_is_whole() {
    let b = Bench::new();
    let _auto = b.started();
    let target = b.config.models.join(CLIP);
    let mut file = fs::File::create(b.a().join(CLIP)).unwrap();
    let until = Instant::now() + CAP * 2;
    let mut whole = String::new();
    while Instant::now() < until {
        file.write_all(b"facet\n").unwrap();
        whole.push_str("facet\n");
        assert!(!target.exists(), "a half-written file was gathered");
        thread::sleep(Duration::from_millis(10));
    }
    file.set_modified(SystemTime::now() - Duration::from_secs(86_400)).unwrap();
    drop(file);
    b.synced(CLIP, &whole);
}

#[test]
fn one_copy_that_fails_does_not_hold_back_the_others() {
    let b = Bench::new();
    let locked = b.config.models.join("projects/b-locked");
    fs::create_dir_all(&locked).unwrap();
    for project in ["a-first", "b-locked", "c-last"] {
        fs::create_dir_all(b.a().join("projects").join(project)).unwrap();
        fs::write(b.a().join("projects").join(project).join("part.stl"), project).unwrap();
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let report = gather(&b.config, Mode::Copy).unwrap();
    assert_eq!(report.entries.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["projects/a-first/part.stl", "projects/c-last/part.stl"]);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(report.failed[0].contains("b-locked"), "{:?}", report.failed);
    b.synced("projects/c-last/part.stl", "c-last");
    // The automatic gather keeps trying the one that failed.
    let _auto = b.start();
    thread::sleep(QUIET * 2);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    b.synced("projects/b-locked/part.stl", "b-locked");
}

#[test]
fn a_failed_gather_is_tried_again_by_itself() {
    let b = Bench::new();
    fs::write(b.a().join(CLIP), "v1").unwrap();
    // A folder where the copy must go, which cannot be written.
    let synced = &b.config.models;
    fs::set_permissions(synced, fs::Permissions::from_mode(0o555)).unwrap();
    let _auto = b.start();
    thread::sleep(QUIET * 2);
    assert!(!synced.join(CLIP).exists(), "the gather was meant to fail");
    // The synced folder is not watched, so only a retry can copy it now.
    fs::set_permissions(synced, fs::Permissions::from_mode(0o755)).unwrap();
    b.synced(CLIP, "v1");
}

#[test]
fn only_a_model_or_a_folder_that_exists_wants_a_gather() {
    let b = Bench::new();
    let a = b.a();
    let roots = Roots::new(&[&b.config.main_clone, &b.config.checkouts]);
    for name in [CLIP, "notes.md", ".git/blob.stl"] {
        fs::write(a.join(name), "x").unwrap();
    }
    let wants = |kind: EventKind, path: &Path| wants_gather(&roots, &Event::new(kind).add_path(path.to_path_buf()));
    let made = EventKind::Create(CreateKind::Any);
    assert!(wants(made, &a.join(CLIP)));
    assert!(wants(made, &a.join("projects")), "a folder may hold models");
    assert!(!wants(made, &a.join("notes.md")));
    assert!(!wants(made, &a.join(".git/blob.stl")));
    assert!(!wants(made, &b.config.models), "the synced folder is not a checkout");
    assert!(!wants(EventKind::Access(AccessKind::Any), &a.join(CLIP)));
    assert!(!wants(EventKind::Remove(RemoveKind::Any), &a.join("gone.stl")));
}
