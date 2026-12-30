//! The print queue (#933): `queue.yaml` at the notebook's root, read and
//! written through the queue routes over a fresh copy of the fixture library.

use std::fs;
use std::path::PathBuf;

use print_library::fixture;
use print_library::queue;
use print_library::server::{handle, handle_with_body, Site};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

const POT_110: &str = "projects/herb-planter/designs/self-watering/pot-110mm";
const POT_90: &str = "projects/herb-planter/designs/self-watering/pot-90mm";
const WICK: &str = "projects/herb-planter/designs/self-watering/wick-holder";
const LID: &str = "projects/herb-planter/designs/self-watering/lid";
const SAUCER: &str = "projects/herb-planter/designs/plain/saucer-plain";
const CUBE: &str = "misc/calibration/cube-20mm";

struct Lib {
    _dir: tempfile::TempDir,
    site: Site,
}

impl Lib {
    fn new() -> Lib {
        let dir = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
        let site = Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page: dir.path().join("no-page"), port: 4926, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) };
        Lib { _dir: dir, site }
    }

    /// An empty queue: the fixture's file taken away.
    fn empty() -> Lib {
        let lib = Lib::new();
        fs::remove_file(lib.file()).unwrap();
        lib
    }

    fn file(&self) -> PathBuf {
        self.site.main_clone.join(queue::FILE)
    }

    /// The queue as a service started afresh over the same folders reads it:
    /// nothing carries over but the file.
    fn queue(&self) -> Value {
        let site = self.site.clone();
        let r = handle(&site, "GET", "/api/queue", HOST, None);
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        serde_json::from_slice(&r.body).unwrap()
    }

    fn revision(&self) -> String {
        self.queue()["revision"].as_str().unwrap().to_string()
    }

    fn rows(&self) -> Vec<(String, u64, String)> {
        self.queue()["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["model"].as_str().unwrap().to_string(), r["qty"].as_u64().unwrap(), r["state"].as_str().unwrap().to_string()))
            .collect()
    }

    fn send(&self, method: &str, url: &str, body: Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, method, url, HOST, ORIGIN, body.to_string().as_bytes());
        let json = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()));
        (r.status, json)
    }

    fn add(&self, models: &[&str]) -> (u16, Value) {
        self.send("POST", "/api/queue", json!({ "revision": self.revision(), "models": models }))
    }

    fn row(&self, model: &str) -> usize {
        self.rows().iter().position(|r| r.0 == model).unwrap_or_else(|| panic!("no row for {model}"))
    }
}

fn row(model: &str, qty: u64, state: &str) -> (String, u64, String) {
    (model.to_string(), qty, state.to_string())
}

#[test]
fn the_fixture_queue_is_read_with_its_missing_row_marked() {
    let lib = Lib::new();
    let q = lib.queue();
    assert_eq!(q["error"], Value::Null);
    let rows = q["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    let missing: Vec<&str> = rows.iter().filter(|r| r["missing"] == true).map(|r| r["model"].as_str().unwrap()).collect();
    assert_eq!(missing, [SAUCER]);
}

#[test]
fn no_file_is_an_empty_queue_and_the_first_add_writes_it() {
    let lib = Lib::empty();
    let q = lib.queue();
    assert_eq!(q["revision"], queue::ABSENT);
    assert_eq!(q["rows"], json!([]));
    let (status, json) = lib.add(&[POT_90]);
    assert_eq!(status, 201, "{json}");
    assert_eq!(json["queue"]["rows"][0]["model"], POT_90);
    let text = fs::read_to_string(lib.file()).unwrap();
    assert!(text.starts_with("version: 1\n"), "{text}");
    assert_eq!(lib.rows(), [row(POT_90, 1, "queued")]);
}

#[test]
fn adding_changing_cycling_and_removing_each_persist_across_a_restart() {
    let lib = Lib::empty();
    // Add, then add again: one more of the same row.
    assert_eq!(lib.add(&[POT_90]).0, 201);
    assert_eq!(lib.add(&[WICK]).0, 201);
    assert_eq!(lib.add(&[POT_90]).0, 201);
    assert_eq!(lib.rows(), [row(POT_90, 2, "queued"), row(WICK, 1, "queued")]);

    // Quantity.
    let (status, json) = lib.send("PATCH", "/api/queue/1", json!({ "revision": lib.revision(), "qty": 5 }));
    assert_eq!(status, 200, "{json}");
    assert_eq!(lib.rows()[1], row(WICK, 5, "queued"));

    // State: queued, printing, printed.
    for state in ["printing", "printed", "queued"] {
        let (status, json) = lib.send("PATCH", "/api/queue/0", json!({ "revision": lib.revision(), "state": state }));
        assert_eq!(status, 200, "{json}");
        assert_eq!(lib.rows()[0].2, state);
    }

    // Remove.
    let (status, json) = lib.send("DELETE", "/api/queue/0", json!({ "revision": lib.revision() }));
    assert_eq!(status, 200, "{json}");
    assert_eq!(lib.rows(), [row(WICK, 5, "queued")]);
}

#[test]
fn a_row_moves_to_the_index_named_and_the_others_keep_their_order() {
    let lib = Lib::empty();
    lib.add(&[POT_90, WICK, CUBE]);
    let models = || lib.rows().into_iter().map(|r| r.0).collect::<Vec<_>>();
    let (status, json) = lib.send("PATCH", "/api/queue/0", json!({ "revision": lib.revision(), "to": 2 }));
    assert_eq!(status, 200, "{json}");
    assert_eq!(json["queue"]["rows"][2]["model"], POT_90);
    assert_eq!(models(), [WICK, CUBE, POT_90]);
    assert_eq!(lib.send("PATCH", "/api/queue/1", json!({ "revision": lib.revision(), "to": 0 })).0, 200);
    assert_eq!(models(), [CUBE, WICK, POT_90]);
    // A place past the end is no row, and nothing is written.
    assert_eq!(lib.send("PATCH", "/api/queue/0", json!({ "revision": lib.revision(), "to": 3 })).0, 404);
    assert_eq!(models(), [CUBE, WICK, POT_90]);
}

#[test]
fn a_printed_row_keeps_its_print_when_it_moves() {
    let lib = Lib::empty();
    lib.add(&[POT_90, WICK]);
    for i in ["0", "1"] {
        lib.send("PATCH", &format!("/api/queue/{i}"), json!({ "revision": lib.revision(), "state": "printed" }));
    }
    let print = lib.queue()["rows"][0]["print"].clone();
    assert!(print.is_string());
    assert_eq!(lib.send("PATCH", "/api/queue/0", json!({ "revision": lib.revision(), "to": 1 })).0, 200);
    let moved = &lib.queue()["rows"][1];
    assert_eq!((&moved["model"], &moved["print"]), (&json!(POT_90), &print));
}

#[test]
fn adding_a_model_whose_only_row_is_printed_queues_it_afresh() {
    let lib = Lib::empty();
    lib.add(&[POT_90]);
    lib.send("PATCH", "/api/queue/0", json!({ "revision": lib.revision(), "state": "printed" }));
    lib.add(&[POT_90]);
    assert_eq!(lib.rows(), [row(POT_90, 1, "printed"), row(POT_90, 1, "queued")]);
    lib.add(&[POT_90]);
    assert_eq!(lib.rows(), [row(POT_90, 1, "printed"), row(POT_90, 2, "queued")]);
}

#[test]
fn clear_printed_removes_only_the_printed_rows() {
    let lib = Lib::new();
    let before = lib.rows();
    let (status, json) = lib.send("POST", "/api/queue/clear-printed", json!({ "revision": lib.revision() }));
    assert_eq!(status, 200, "{json}");
    let after = lib.rows();
    let expected: Vec<_> = before.into_iter().filter(|r| r.2 != "printed").collect();
    assert_eq!(after, expected);
    assert_eq!(after.len(), 6);
}

#[test]
fn only_a_printable_model_with_a_file_can_be_added() {
    let lib = Lib::empty();
    // A STEP file is not printable as it is.
    let (status, _) = lib.add(&[LID]);
    assert_eq!(status, 422);
    // No such model.
    assert_eq!(lib.add(&["projects/herb-planter/nothing"]).0, 422);
    // Paths that try to leave the synced folder.
    for bad in ["../outside", "/etc/passwd", "projects/../../x", "", "projects/.hidden/x"] {
        assert_eq!(lib.add(&[bad]).0, 422, "{bad}");
    }
    assert!(!lib.file().exists(), "a refused add writes nothing");
    // A loose folder's model is printable too.
    assert_eq!(lib.add(&[CUBE]).0, 201);
    // One bad model in a batch refuses the whole batch.
    let rev = lib.revision();
    let (status, _) = lib.send("POST", "/api/queue", json!({ "revision": rev, "models": [POT_90, LID] }));
    assert_eq!(status, 422);
    assert_eq!(lib.rows(), [row(CUBE, 1, "queued")]);
}

#[test]
fn a_batch_add_appends_each_model_once() {
    let lib = Lib::empty();
    let (status, _) = lib.add(&[POT_90, WICK, POT_90]);
    assert_eq!(status, 201);
    assert_eq!(lib.rows(), [row(POT_90, 1, "queued"), row(WICK, 1, "queued")]);
}

#[test]
fn a_row_whose_model_file_is_gone_is_preserved_on_the_next_write() {
    let lib = Lib::new();
    let saucer = lib.row(SAUCER);
    assert_eq!(lib.add(&[POT_90]).0, 201);
    assert_eq!(lib.send("PATCH", "/api/queue/0", json!({ "revision": lib.revision(), "qty": 3 })).0, 200);
    let q = lib.queue();
    assert_eq!(q["rows"][saucer]["model"], SAUCER);
    assert_eq!(q["rows"][saucer]["missing"], true);
    // And a pot's file going away later keeps its row too.
    fs::remove_file(lib.site.models.join(format!("{POT_110}.stl"))).unwrap();
    fs::remove_file(lib.site.models.join(format!("{POT_110}.3mf"))).unwrap();
    assert_eq!(lib.add(&[WICK]).0, 201);
    let q = lib.queue();
    let pot = &q["rows"][lib.row(POT_110)];
    assert_eq!(pot["missing"], true);
    assert_eq!(pot["state"], "printing");
}

#[test]
fn a_write_against_a_queue_that_changed_on_disk_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    let stale = lib.revision();
    let edited = fs::read_to_string(lib.file()).unwrap() + "  - { model: projects/cable-tidy/clip-small, qty: 1, state: queued }\n";
    fs::write(lib.file(), &edited).unwrap();
    let attempts = [
        ("POST", "/api/queue", json!({ "revision": stale, "models": [POT_90] })),
        ("PATCH", "/api/queue/0", json!({ "revision": stale, "qty": 9 })),
        ("PATCH", "/api/queue/0", json!({ "revision": stale, "to": 1 })),
        ("DELETE", "/api/queue/0", json!({ "revision": stale })),
        ("POST", "/api/queue/clear-printed", json!({ "revision": stale })),
    ];
    for (method, url, body) in attempts {
        let (status, json) = lib.send(method, url, body);
        assert_eq!(status, 409, "{method} {url}: {json}");
        assert_eq!(fs::read_to_string(lib.file()).unwrap(), edited, "{method} {url} wrote");
    }
    // A queue file created on disk since the page read "absent" is not overwritten either.
    let lib = Lib::empty();
    fs::write(lib.file(), "version: 1\nrows: []\n").unwrap();
    let (status, _) = lib.send("POST", "/api/queue", json!({ "revision": queue::ABSENT, "models": [POT_90] }));
    assert_eq!(status, 409);
    assert_eq!(fs::read_to_string(lib.file()).unwrap(), "version: 1\nrows: []\n");
}

#[test]
fn a_queue_that_cannot_be_read_refuses_every_write() {
    let lib = Lib::new();
    fs::write(lib.file(), "version: 7\nrows: []\n").unwrap();
    let q = lib.queue();
    assert!(q["error"].as_str().unwrap().contains("version 7"), "{q}");
    assert_eq!(q["rows"], json!([]));
    let (status, _) = lib.add(&[POT_90]);
    assert_eq!(status, 409);
    assert_eq!(fs::read_to_string(lib.file()).unwrap(), "version: 7\nrows: []\n");
}

#[test]
fn unknown_keys_survive_a_write() {
    let lib = Lib::empty();
    fs::write(lib.file(), "version: 1\nprinter: mk4\nrows:\n  - { model: projects/herb-planter/designs/self-watering/pot-90mm, qty: 1, state: queued, colour: green }\n").unwrap();
    assert_eq!(lib.add(&[WICK]).0, 201);
    let text = fs::read_to_string(lib.file()).unwrap();
    assert!(text.contains("printer: mk4"), "{text}");
    assert!(text.contains("colour: green"), "{text}");
}

#[test]
fn wrong_requests_are_refused() {
    let lib = Lib::new();
    let rev = lib.revision();
    for (method, url, body) in [
        ("PATCH", "/api/queue/0", json!({ "revision": rev, "qty": 0 })),
        ("PATCH", "/api/queue/0", json!({ "revision": rev, "qty": 1000 })),
        ("PATCH", "/api/queue/0", json!({ "revision": rev, "state": "lost" })),
        ("POST", "/api/queue", json!({ "revision": rev, "models": [] })),
        ("POST", "/api/queue", json!({ "models": [POT_90] })),
    ] {
        assert_eq!(lib.send(method, url, body.clone()).0, 422, "{method} {url} {body}");
    }
    assert_eq!(lib.send("PATCH", "/api/queue/99", json!({ "revision": rev, "qty": 2 })).0, 404);
    assert_eq!(lib.send("DELETE", "/api/queue/x", json!({ "revision": rev })).0, 404);
    assert_eq!(lib.send("PUT", "/api/queue", json!({ "revision": rev })).0, 405);
    // A write from another origin never reaches the queue.
    let r = handle_with_body(&lib.site, "POST", "/api/queue", HOST, Some("https://evil.example"), br#"{"models":[]}"#);
    assert_eq!(r.status, 403);
}
