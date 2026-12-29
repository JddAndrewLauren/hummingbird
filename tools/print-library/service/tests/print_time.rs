//! Print times: what is sliced, what is kept, and what the queue route says,
//! with a stand-in for Bambu Studio that logs its arguments.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use print_library::print_time::{self, cache_path, time_next};
use print_library::server::{handle, handle_with_body, Site};
use print_library::watch::Hub;
use serde_json::{json, Value};

/// One test at a time: Linux refuses to run a script ("text file busy")
/// while a process another test is starting still holds it open for writing.
static TURN: Mutex<()> = Mutex::new(());

struct Lib {
    _turn: MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
    site: Site,
    app: PathBuf,
}

impl Lib {
    /// Queues each of `models` (stems), all in the synced folder `p`.
    fn new(models: &[&str]) -> Lib {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        for folder in ["clone", "checkouts", "models/p", "app/MacOS"] {
            fs::create_dir_all(at(folder)).unwrap();
        }
        for (kind, name) in [("machine", print_time::PRINTER), ("process", print_time::PROCESS), ("filament", print_time::FILAMENT)] {
            let folder = at("app/Resources/profiles/BBL").join(kind);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("{name}.json")), json!({ "name": name }).to_string()).unwrap();
        }
        let rows: String = models.iter().map(|m| format!("  - {{ model: p/{m} }}\n")).collect();
        fs::write(at("clone/queue.yaml"), format!("version: 1\nrows:\n{rows}")).unwrap();
        let site = Site { main_clone: at("clone"), checkouts: at("checkouts"), models: at("models"), page: at("page"), port: 4926, template: None, ledger: at("written.json"), inbox: None };
        let app = at("app");
        let lib = Lib { _turn: turn, dir, site, app };
        lib.slicer(0, json!({ "sliced_plates": [{ "total_predication": 3600.4 }, { "total_predication": 60.0 }] }));
        lib
    }

    /// Installs a slicer that answers `result` and exits with `code`.
    fn slicer(&self, code: i32, result: Value) {
        let path = self.app.join("MacOS/BambuStudio");
        let log = self.log_path();
        fs::write(&path, format!("#!/bin/sh\necho \"$@\" >> '{}'\nprintf '%s' '{result}' > result.json\nexit {code}\n", log.display())).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn log_path(&self) -> PathBuf {
        self.dir.path().join("slicer.log")
    }

    /// The arguments of each run of the slicer.
    fn runs(&self) -> Vec<String> {
        fs::read_to_string(self.log_path()).unwrap_or_default().lines().map(String::from).collect()
    }

    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.site.models.join("p").join(name), bytes).unwrap();
    }

    fn next(&self) -> bool {
        time_next(&self.site.main_clone, &self.site.models, &cache_path(&self.site.ledger), &self.app).unwrap()
    }

    /// The first row's time, as the page reads it.
    fn time(&self) -> Value {
        self.time_of(0)
    }

    fn time_of(&self, row: usize) -> Value {
        let r = handle(&self.site, "GET", "/api/queue", Some("127.0.0.1:4926"), None);
        serde_json::from_slice::<Value>(&r.body).unwrap()["rows"][row]["time"].clone()
    }
}

fn a_3mf(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn an_stl_is_sliced_once_with_the_stock_settings_and_again_when_saved_again() {
    let lib = Lib::new(&["box"]);
    lib.put("box.stl", "one");
    assert_eq!(lib.time(), json!({ "state": "pending" }));
    assert!(lib.next());
    assert_eq!(lib.time(), json!({ "state": "ready", "seconds": 3660, "basis": "defaults" }), "both plates");
    assert!(!lib.next());
    assert_eq!(lib.runs().len(), 1);
    assert!(lib.runs()[0].contains("--load-settings") && lib.runs()[0].ends_with("box.stl"));

    lib.put("box.stl", "changed");
    assert_eq!(lib.time(), json!({ "state": "pending" }));
    assert!(lib.next());
    assert_eq!(lib.runs().len(), 2);
}

#[test]
fn a_3mf_with_settings_is_sliced_with_its_own() {
    let lib = Lib::new(&["box"]);
    lib.put("box.stl", "mesh");
    lib.put("box.3mf", a_3mf(&[("Metadata/project_settings.config", "{}"), ("Metadata/slice_info.config", "<config/>")]));
    lib.next();
    assert_eq!(lib.time()["basis"], "settings");
    assert!(lib.runs()[0].ends_with("box.3mf") && !lib.runs()[0].contains("--load-settings"));
}

#[test]
fn a_3mf_without_settings_gets_the_stock_ones_and_one_that_does_not_open_leaves_the_stl() {
    let lib = Lib::new(&["bare", "broken"]);
    lib.put("bare.3mf", a_3mf(&[("3D/3dmodel.model", "<model/>")]));
    lib.put("broken.3mf", "not a zip");
    lib.put("broken.stl", "mesh");
    lib.next();
    lib.next();
    let runs = lib.runs();
    assert!(runs[0].ends_with("bare.3mf") && runs[0].contains("--load-settings"));
    assert!(runs[1].ends_with("broken.stl"));
}

#[test]
fn a_time_already_in_the_file_is_read_not_sliced() {
    let plate = |s: u32| format!("<plate><metadata key=\"prediction\" value=\"{s}\"/></plate>");
    let lib = Lib::new(&["box"]);
    lib.put("box.3mf", a_3mf(&[("Metadata/slice_info.config", &(plate(100) + &plate(20)))]));
    lib.next();
    assert_eq!(lib.time(), json!({ "state": "ready", "seconds": 120, "basis": "sliced" }));

    for line in ["; model printing time: 1m 0s; total estimated time: 1h 2m 3s", "; estimated printing time (normal mode) = 1h 2m 3s"] {
        lib.put("box.gcode", format!("G28\n{line}\nG1 X1\n"));
        lib.next();
        assert_eq!(lib.time()["seconds"], 3723);
    }
    assert!(lib.runs().is_empty());
}

#[test]
fn a_model_that_cannot_be_sliced_says_why_and_does_not_hold_up_the_rest() {
    let lib = Lib::new(&["huge", "plate"]);
    lib.put("huge.stl", "mesh");
    lib.put("plate.gcode", "; total estimated time: 2m 0s\n");
    lib.slicer(206, json!({ "error_string": "Outside the plate." }));
    assert!(lib.next());
    assert_eq!(lib.time(), json!({ "state": "failed", "why": "Bambu Studio could not slice it: Outside the plate." }));
    assert!(lib.next());
    assert_eq!(lib.time_of(1)["seconds"], 120, "the next row is timed");
    assert!(!lib.next(), "a failure is not tried again by itself");
    assert_eq!(lib.runs().len(), 1);
}

#[test]
fn no_slicer_is_said_and_printed_or_missing_rows_are_left_alone() {
    let lib = Lib::new(&["box"]);
    lib.put("box.stl", "mesh");
    assert!(time_next(&lib.site.main_clone, &lib.site.models, &cache_path(&lib.site.ledger), Path::new("/nowhere")).unwrap());
    assert_eq!(lib.time()["why"], "Bambu Studio is not installed");

    let queue = "version: 1\nrows:\n  - { model: p/done, state: printed }\n  - { model: p/gone }\n";
    fs::write(lib.site.main_clone.join("queue.yaml"), queue).unwrap();
    lib.put("done.stl", "mesh");
    assert!(!lib.next());
    assert_eq!(lib.time(), Value::Null);
}

#[test]
fn the_worker_retries_old_failures_and_tells_the_pages() {
    let lib = Lib::new(&["box"]);
    lib.put("box.stl", "mesh");
    let cache = cache_path(&lib.site.ledger);
    time_next(&lib.site.main_clone, &lib.site.models, &cache, Path::new("/nowhere")).unwrap();
    assert_eq!(lib.time()["state"], "failed");
    let hub = Arc::new(Hub::default());
    let page = hub.subscribe();
    print_time::start(lib.site.main_clone.clone(), lib.site.models.clone(), cache, lib.app.clone(), Arc::clone(&hub));
    page.recv_timeout(Duration::from_secs(30)).expect("a notice once the time is known");
    assert_eq!(lib.time()["state"], "ready");

    // Idle now, it wakes for a model queued later.
    lib.put("late.stl", "mesh");
    fs::write(lib.site.main_clone.join("queue.yaml"), "version: 1\nrows:\n  - { model: p/box }\n  - { model: p/late }\n").unwrap();
    hub.publish();
    page.recv_timeout(Duration::from_secs(30)).expect("the queue's own notice");
    page.recv_timeout(Duration::from_secs(30)).expect("a notice once the later time is known");
    assert_eq!(lib.time_of(1)["state"], "ready");

    // Started again, it keeps the times it has.
    let again = Arc::new(Hub::default());
    let page = again.subscribe();
    lib.put("last.stl", "mesh");
    fs::write(lib.site.main_clone.join("queue.yaml"), "version: 1\nrows:\n  - { model: p/box }\n  - { model: p/last }\n").unwrap();
    print_time::start(lib.site.main_clone.clone(), lib.site.models.clone(), cache_path(&lib.site.ledger), lib.app.clone(), again);
    page.recv_timeout(Duration::from_secs(30)).expect("a notice for the new model");
    assert_eq!(lib.runs().iter().filter(|r| r.ends_with("box.stl")).count(), 1);
}

#[test]
fn a_part_the_slicer_will_not_arrange_is_centred_from_its_stl_and_sliced_again() {
    let lib = Lib::new(&["long"]);
    lib.put("long.3mf", a_3mf(&[("3D/3dmodel.model", "<model/>")]));
    let mut stl = vec![0u8; 80];
    stl.extend(1u32.to_le_bytes());
    stl.extend([0; 50]);
    lib.put("long.stl", stl);
    // Refuses to arrange, as Bambu Studio does with a part nearly as big as the bed.
    let ok = json!({ "sliced_plates": [{ "total_predication": 60.0 }] });
    lib.slicer(0, ok);
    let path = lib.app.join("MacOS/BambuStudio");
    let refuse = "case \"$*\" in *'--arrange 1'*) echo '{\"error_string\": \"One of the plate is empty or has no object fully inside it.\"}' > result.json; exit 206;; esac\nexit 0";
    let script = fs::read_to_string(&path).unwrap().replace("exit 0", refuse);
    fs::write(&path, script).unwrap();
    lib.next();
    assert_eq!(lib.time(), json!({ "state": "ready", "seconds": 60, "basis": "defaults" }));
    let runs = lib.runs();
    assert_eq!(runs.len(), 2);
    assert!(runs[1].ends_with("placed.stl") && runs[1].contains("--arrange 0"));

    lib.put("long.stl", "solid text");
    lib.next();
    assert_eq!(lib.time()["why"], "it does not fit on the printer's bed as it lies");
}

#[test]
fn a_3mf_with_only_some_plates_sliced_is_sliced_whole() {
    let info = "<plate><metadata key=\"prediction\" value=\"100\"/></plate>";
    let full = "<plate><model_instance></model_instance></plate>";
    let project = |plates: &str| a_3mf(&[("Metadata/project_settings.config", "{}"), ("Metadata/slice_info.config", info), ("Metadata/model_settings.config", plates)]);
    let lib = Lib::new(&["box"]);
    lib.put("box.3mf", project(&format!("{full}{full}")));
    lib.next();
    assert_eq!(lib.time(), json!({ "state": "ready", "seconds": 3660, "basis": "settings" }));
    // An empty plate has nothing to slice.
    lib.put("box.3mf", project(&format!("{full}<plate></plate>")));
    lib.next();
    assert_eq!(lib.time(), json!({ "state": "ready", "seconds": 100, "basis": "sliced" }));
}

#[test]
fn a_failure_other_than_placing_is_not_tried_again_from_the_stl() {
    let lib = Lib::new(&["bad"]);
    lib.put("bad.3mf", a_3mf(&[("3D/3dmodel.model", "<model/>")]));
    let mut stl = vec![0u8; 80];
    stl.extend(1u32.to_le_bytes());
    stl.extend([0; 50]);
    lib.put("bad.stl", stl);
    lib.slicer(1, json!({ "error_string": "Broken mesh." }));
    lib.next();
    assert_eq!(lib.time()["why"], "Bambu Studio could not slice it: Broken mesh.");
    assert_eq!(lib.runs().len(), 1);
}

#[test]
fn a_test_prints_verdict_answers_the_queue_with_its_times() {
    let lib = Lib::new(&["box", "next"]);
    lib.put("box.stl", "mesh");
    lib.put("next.stl", "mesh");
    assert!(lib.next() && lib.next());
    let clone = &lib.site.main_clone;
    fs::create_dir_all(clone.join("projects/shelf")).unwrap();
    fs::write(clone.join("projects/shelf/README.md"), "---\ntitle: Shelf\n---\n").unwrap();
    fs::write(clone.join("projects/shelf/library.yaml"), "version: 1\nneeds:\n  - { id: n1, kind: test, model: p/box, done: false }\n").unwrap();
    fs::write(clone.join("queue.yaml"), "version: 1\nrows:\n  - { model: p/box, state: printed }\n  - { model: p/next }\n").unwrap();
    let revision = |file: &str| print_library::groups::revision(&fs::read(clone.join(file)).unwrap());

    let body = json!({ "revision": revision("projects/shelf/library.yaml"), "queue": revision("queue.yaml") }).to_string();
    let r = handle_with_body(&lib.site, "POST", "/api/projects/shelf/needs/n1/fail", Some("127.0.0.1:4926"), Some("http://127.0.0.1:4926"), body.as_bytes());
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let rows = serde_json::from_slice::<Value>(&r.body).unwrap()["queue"]["rows"].clone();
    let ready = json!({ "state": "ready", "seconds": 3660, "basis": "defaults" });
    assert!(rows[0]["print"].is_string(), "the printed row has its print's id");
    assert_eq!((&rows[0]["time"], &rows[1]["time"]), (&ready, &ready));
}
