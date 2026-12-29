//! Needs (#953): the need routes, what the scan reports, and what a move
//! carries, through `server::handle_with_body` over a fresh copy of the
//! invented fixture library.

use std::fs;
use std::path::PathBuf;

use print_library::server::{handle, handle_with_body, Site};
use print_library::{fixture, groups};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

const HERB: &str = "herb-planter";
const POT: &str = "g4pt03";
const RESERVOIR: &str = "projects/herb-planter/designs/self-watering/reservoir";
const POT_130: &str = "projects/herb-planter/designs/self-watering/pot-130mm";
/// In a project with no `library.yaml`.
const CLIP: &str = "projects/cable-tidy/clip-large";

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

    fn file(&self, project: &str) -> PathBuf {
        self.site.main_clone.join("projects").join(project).join(groups::FILE)
    }

    fn yaml(&self, project: &str) -> groups::LibraryFile {
        groups::parse(&fs::read_to_string(self.file(project)).unwrap()).unwrap()
    }

    /// The file as plain YAML, every key as written.
    fn raw(&self, project: &str) -> serde_yaml_ng::Value {
        serde_yaml_ng::from_str(&fs::read_to_string(self.file(project)).unwrap()).unwrap()
    }

    /// Sends a move out of `from` to `to`'s top level.
    fn move_model(&self, model: &str, from: Option<&str>, to: &str) {
        let mut body = json!({ "model": model, "to": { "project": to, "revision": self.revision(to), "group": null } });
        if let Some(from) = from {
            body["from"] = json!({ "project": from, "revision": self.revision(from) });
        }
        let (status, json) = self.send("POST", "/api/move", &body);
        assert_eq!(status, 200, "{json}");
    }

    fn has(&self, project: &str, model: &str) -> bool {
        self.project(project)["models"].as_array().unwrap().iter().any(|m| m["path"] == model)
    }

    fn project(&self, id: &str) -> Value {
        let r = handle(&self.site.clone(), "GET", "/api/projects", HOST, None);
        assert_eq!(r.status, 200);
        let json: Value = serde_json::from_slice(&r.body).unwrap();
        json["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
    }

    fn revision(&self, project: &str) -> Value {
        self.project(project)["tree"]["revision"].clone()
    }

    fn send(&self, method: &str, url: &str, body: &Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, method, url, HOST, ORIGIN, body.to_string().as_bytes());
        let json = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()));
        (r.status, json)
    }

    /// A need write on `project`, at the revision read just now; `need` is
    /// empty for an add.
    fn need(&self, method: &str, project: &str, need: &str, mut body: Value) -> (u16, Value) {
        body["revision"] = self.revision(project);
        let tail = if need.is_empty() { String::new() } else { format!("/{need}") };
        self.send(method, &format!("/api/projects/{project}/needs{tail}"), &body)
    }
}

fn group<'a>(p: &'a Value, id: &str) -> &'a Value {
    p["tree"]["groups"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap()
}

fn model<'a>(p: &'a Value, path: &str) -> &'a Value {
    p["models"].as_array().unwrap().iter().find(|m| m["path"] == path).unwrap()
}

/// The needs at `at` (`{}`, `{group}` or `{model}`) as the scan reports them.
fn at<'a>(p: &'a Value, at: &Value) -> &'a Vec<Value> {
    let holder = match (at["group"].as_str(), at["model"].as_str()) {
        (Some(g), _) => group(p, g),
        (_, Some(m)) => model(p, m),
        _ => &p["tree"],
    };
    holder["needs"].as_array().unwrap()
}

#[test]
fn a_need_on_a_project_a_group_or_a_model_is_added_reworded_ticked_unticked_and_removed() {
    for target in [json!({}), json!({ "group": POT }), json!({ "model": RESERVOIR })] {
        let lib = Lib::new();
        let was = at(&lib.project(HERB), &target).len();
        let with = |extra: Value| {
            let mut body = target.clone();
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            body
        };
        let (status, json) = lib.need("POST", HERB, "", with(json!({ "text": "  Needs measurements " })));
        assert_eq!(status, 201, "{json}");
        let id = json["id"].as_str().unwrap().to_string();
        assert_eq!(at(&json["project"], &target).len(), was + 1);
        // `project` reads through a site built afresh: nothing is held in memory.
        let read = || at(&lib.project(HERB), &target).iter().find(|n| n["id"] == id.as_str()).cloned();
        assert_eq!(read(), Some(json!({ "id": id, "kind": "other", "text": "Needs measurements", "done": false })));

        assert_eq!(lib.need("PATCH", HERB, &id, with(json!({ "text": "Measure the sill" }))).0, 200);
        assert_eq!(lib.need("PATCH", HERB, &id, with(json!({ "done": true }))).0, 200);
        assert_eq!(read(), Some(json!({ "id": id, "kind": "other", "text": "Measure the sill", "done": true })), "met needs stay listed");
        assert_eq!(lib.need("PATCH", HERB, &id, with(json!({ "done": false }))).0, 200);
        assert_eq!(read().unwrap()["done"], json!(false));

        let (status, json) = lib.need("DELETE", HERB, &id, target.clone());
        assert_eq!(status, 200, "{json}");
        assert_eq!(read(), None);
        assert_eq!(at(&lib.project(HERB), &target).len(), was);
    }
}

#[test]
fn an_entry_carrying_only_needs_is_kept_and_one_left_with_nothing_is_dropped() {
    let lib = Lib::new();
    assert!(!lib.file("cable-tidy").exists());
    let (status, json) = lib.need("POST", "cable-tidy", "", json!({ "model": CLIP, "text": "Needs measurements" }));
    assert_eq!(status, 201, "{json}");
    let id = json["id"].as_str().unwrap().to_string();
    // A flag set and cleared does not take the needs-only entry with it.
    for starred in [true, false] {
        let body = json!({ "revision": lib.revision("cable-tidy"), "model": CLIP, "starred": starred });
        assert_eq!(lib.send("PATCH", "/api/projects/cable-tidy/flags", &body).0, 200);
    }
    let file = lib.yaml("cable-tidy");
    assert_eq!(file.models.len(), 1);
    assert_eq!(lib.raw("cable-tidy")["models"][0]["needs"][0]["text"].as_str(), Some("Needs measurements"));
    assert_eq!(lib.need("DELETE", "cable-tidy", &id, json!({ "model": CLIP })).0, 200);
    assert!(lib.yaml("cable-tidy").models.is_empty());
}

#[test]
fn a_stale_or_wrong_need_write_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    let was = fs::read(lib.file(HERB)).unwrap();
    let cases = [
        ("POST", "", json!({ "text": "  " }), 422),
        ("POST", "", json!({ "text": "two\nlines" }), 422),
        ("POST", "", json!({ "text": "x".repeat(301) }), 422),
        ("POST", "", json!({}), 422),
        ("POST", "", json!({ "group": POT, "model": RESERVOIR, "text": "both" }), 422),
        ("POST", "", json!({ "group": "nope", "text": "x" }), 404),
        ("POST", "", json!({ "model": CLIP, "text": "another project's" }), 404),
        ("PATCH", "n4sm01", json!({ "text": "" }), 422),
        ("PATCH", "n4sm01", json!({}), 422),
        ("PATCH", "n4sm01", json!({ "group": POT, "done": true }), 404),
        ("PATCH", "nope", json!({ "done": true }), 404),
        ("DELETE", "n4sm01", json!({ "model": RESERVOIR }), 404),
        ("GET", "n4sm01", json!({}), 405),
        ("DELETE", "", json!({}), 405),
    ];
    for (method, need, body, want) in cases {
        let (status, json) = lib.need(method, HERB, need, body.clone());
        assert_eq!(status, want, "{method} {body}: {json}");
    }
    assert_eq!(fs::read(lib.file(HERB)).unwrap(), was);

    // The file changes on disk after the page read it.
    let read = lib.revision(HERB);
    let edited = [was, b"# by hand\n".to_vec()].concat();
    fs::write(lib.file(HERB), &edited).unwrap();
    for (method, url, body) in [
        ("POST", "/api/projects/herb-planter/needs", json!({ "revision": read, "text": "x" })),
        ("PATCH", "/api/projects/herb-planter/needs/n4sm01", json!({ "revision": read, "done": true })),
        ("DELETE", "/api/projects/herb-planter/needs/n4sm01", json!({ "revision": read })),
    ] {
        assert_eq!(lib.send(method, url, &body).0, 409, "{method}");
    }
    assert_eq!(fs::read(lib.file(HERB)).unwrap(), edited);
}

#[test]
fn a_need_of_an_unknown_kind_is_listed_kept_whole_and_never_changed() {
    let lib = Lib::new();
    let yaml = "version: 1\nneeds:\n  - {id: n1, kind: later, text: 'ASA, black', supply: s9, later: [1, 2]}\n  - {id: n2, text: By hand}\ngroups:\n  - {id: g1, name: Clips, kind: part, needs: }\n";
    fs::write(lib.file("cable-tidy"), yaml).unwrap();
    let p = lib.project("cable-tidy");
    assert_eq!(p["tree"]["error"], Value::Null, "a bare `needs:` is an empty list");
    assert_eq!(
        p["tree"]["needs"],
        json!([{ "id": "n1", "kind": "later", "text": "ASA, black", "done": false }, { "id": "n2", "kind": "other", "text": "By hand", "done": false }])
    );
    assert_eq!(lib.need("PATCH", "cable-tidy", "n1", json!({ "done": true })).0, 422);
    assert_eq!(lib.need("DELETE", "cable-tidy", "n1", json!({})).0, 422);
    // A write beside it keeps every key it has.
    let before = lib.raw("cable-tidy")["needs"][0].clone();
    assert_eq!(lib.need("PATCH", "cable-tidy", "n2", json!({ "done": true })).0, 200);
    let after = lib.raw("cable-tidy");
    assert_eq!(after["needs"][0], before);
    assert_eq!(after["needs"][1]["done"].as_bool(), Some(true));
}

#[test]
fn a_write_answers_the_revision_it_wrote_whoever_saves_the_file_next() {
    for _ in 0..10 {
        let lib = Lib::new();
        let file = lib.file("cable-tidy");
        fs::write(&file, "version: 1\n").unwrap();
        let revision = lib.revision("cable-tidy");
        // Someone saves over the write as soon as it lands, most often before
        // the service has read the project back for its answer.
        let outside = std::thread::spawn({
            let file = file.clone();
            move || loop {
                let now = fs::read(&file).unwrap();
                if now != b"version: 1\n" {
                    fs::write(&file, "version: 1\nstarred: true\n").unwrap();
                    return groups::revision(&now);
                }
            }
        });
        let (status, json) = lib.send("POST", "/api/projects/cable-tidy/needs", &json!({ "revision": revision, "text": "x" }));
        assert_eq!(status, 201, "{json}");
        assert_eq!(json["revision"], outside.join().unwrap());
    }
}

#[test]
fn a_null_in_a_need_reads_as_absent() {
    let lib = Lib::new();
    fs::write(lib.file("cable-tidy"), "version: 1\nneeds:\n  - {id: n1, kind: null, text: null, done: null}\n  - {id: n2, kind: supply, text: null}\n").unwrap();
    let p = lib.project("cable-tidy");
    assert_eq!(p["tree"]["error"], Value::Null);
    assert_eq!(
        p["tree"]["needs"],
        json!([{ "id": "n1", "kind": "other", "text": "", "done": false }, { "id": "n2", "kind": "supply", "text": "", "done": false }])
    );
    // And it can be put right from the page.
    assert_eq!(lib.need("PATCH", "cable-tidy", "n1", json!({ "text": "Measure", "done": true })).0, 200);
    assert_eq!(lib.project("cable-tidy")["tree"]["needs"][0], json!({ "id": "n1", "kind": "other", "text": "Measure", "done": true }));
}

#[test]
fn a_bare_number_or_boolean_in_a_need_reads_as_text() {
    let lib = Lib::new();
    let yaml = "version: 1\nneeds:\n  - {id: 5, text: 130}\n  - {id: true, text: true}\n  - {id: n3, kind: 7, text: 1.5}\n  - {id: n4, kind: false}\n  - {id: n5, text: Ticked}\n";
    fs::write(lib.file("cable-tidy"), yaml).unwrap();
    let p = lib.project("cable-tidy");
    assert_eq!(p["tree"]["error"], Value::Null);
    assert_eq!(
        p["tree"]["needs"],
        json!([
            { "id": "5", "kind": "other", "text": "130", "done": false },
            { "id": "true", "kind": "other", "text": "true", "done": false },
            { "id": "n3", "kind": "7", "text": "1.5", "done": false },
            { "id": "n4", "kind": "false", "text": "", "done": false },
            { "id": "n5", "kind": "other", "text": "Ticked", "done": false },
        ])
    );
    // A write beside them leaves each a number or a boolean.
    let was = lib.raw("cable-tidy");
    assert_eq!(lib.need("PATCH", "cable-tidy", "n5", json!({ "done": true })).0, 200);
    let now = lib.raw("cable-tidy");
    for i in 0..4 {
        assert_eq!(now["needs"][i], was["needs"][i]);
    }
    // And such an id names its need.
    assert_eq!(lib.need("PATCH", "cable-tidy", "5", json!({ "done": true })).0, 200);
    assert_eq!(lib.need("DELETE", "cable-tidy", "true", json!({})).0, 200);
    let needs = &lib.project("cable-tidy")["tree"]["needs"];
    assert_eq!(needs[0], json!({ "id": "5", "kind": "other", "text": "130", "done": true }));
    assert_eq!(needs[1]["id"], "n3");
}

#[test]
fn a_need_a_write_did_not_touch_goes_back_as_it_was() {
    let lib = Lib::new();
    let yaml = "version: 1\nneeds:\n  - {id: n1, kind: supply, supply: s9}\n  - {kind: test, id: n2, text: null, done: null, model: a/b}\n  - {id: n3, text: By hand}\n  - {id: n4, text: Ticked}\n";
    fs::write(lib.file("cable-tidy"), yaml).unwrap();
    let was = lib.raw("cable-tidy");
    assert_eq!(lib.need("PATCH", "cable-tidy", "n4", json!({ "done": true })).0, 200);
    assert_eq!(lib.need("POST", "cable-tidy", "", json!({ "model": CLIP, "text": "Elsewhere" })).0, 201);
    let now = lib.raw("cable-tidy");
    for i in 0..3 {
        assert_eq!(now["needs"][i], was["needs"][i]);
    }
}

#[test]
fn a_bare_entry_that_is_what_places_the_model_here_is_kept() {
    const CUBE: &str = "misc/calibration/cube-20mm";
    // Moved here from another project, and from a loose folder.
    for (model, from) in [(CLIP, Some("cable-tidy")), (CUBE, None)] {
        let lib = Lib::new();
        lib.move_model(model, from, HERB);
        let (_, json) = lib.need("POST", HERB, "", json!({ "model": model, "text": "Needs measurements" }));
        let id = json["id"].as_str().unwrap().to_string();
        assert_eq!(lib.need("DELETE", HERB, &id, json!({ "model": model })).0, 200);
        assert!(lib.has(HERB, model), "{model}: its last need removed");
        for starred in [true, false] {
            let body = json!({ "revision": lib.revision(HERB), "model": model, "starred": starred });
            assert_eq!(lib.send("PATCH", "/api/projects/herb-planter/flags", &body).0, 200);
        }
        assert!(lib.has(HERB, model), "{model}: unstarred");
    }
}

#[test]
fn a_bare_entry_is_kept_while_another_project_lists_the_model_too() {
    let lib = Lib::new();
    let (_, json) = lib.need("POST", "cable-tidy", "", json!({ "model": CLIP, "text": "x" }));
    let id = json["id"].as_str().unwrap().to_string();
    // Only by hand: both files list it, and the folder's project wins.
    fs::write(lib.file("phone-stand"), format!("version: 1\nmodels:\n  - {{path: {CLIP}}}\n")).unwrap();
    assert!(lib.has("cable-tidy", CLIP));
    assert_eq!(lib.need("DELETE", "cable-tidy", &id, json!({ "model": CLIP })).0, 200);
    assert!(lib.has("cable-tidy", CLIP));
}

#[test]
fn a_file_with_no_needs_is_not_given_the_key_by_another_write() {
    let lib = Lib::new();
    let (status, _) = lib.send("PATCH", "/api/projects/cable-tidy/flags", &json!({ "revision": "absent", "model": CLIP, "starred": true }));
    assert_eq!(status, 200);
    assert!(!fs::read_to_string(lib.file("cable-tidy")).unwrap().contains("needs"));
    assert_eq!(lib.project("cable-tidy")["tree"]["needs"], json!([]));
}

#[test]
fn a_group_or_a_model_moved_to_another_project_keeps_its_needs() {
    let lib = Lib::new();
    let mv = |thing: Value| {
        let mut body = json!({
            "from": { "project": HERB, "revision": lib.revision(HERB) },
            "to": { "project": "cable-tidy", "revision": lib.revision("cable-tidy"), "group": null },
        });
        body.as_object_mut().unwrap().extend(thing.as_object().unwrap().clone());
        let (status, json) = lib.send("POST", "/api/move", &body);
        assert_eq!(status, 200, "{json}");
    };
    // A model that carries only needs besides its place, then the group.
    mv(json!({ "model": POT_130 }));
    mv(json!({ "group": POT }));
    let p = lib.project("cable-tidy");
    assert_eq!(model(&p, POT_130)["needs"][0]["text"], json!("Check it clears the shelf above"));
    assert_eq!(group(&p, POT)["needs"][0]["text"], json!("Needs measurements"));
    assert!(!fs::read_to_string(lib.file(HERB)).unwrap().contains("Needs measurements"));
}

const BRACKET: &str = "shelf-bracket";
const SLOT: &str = "projects/shelf-bracket/slot-test";

impl Lib {
    fn queue(&self) -> Value {
        serde_json::from_slice(&handle(&self.site, "GET", "/api/queue", HOST, None).body).unwrap()
    }

    /// Sets the queue file's rows by hand.
    fn hand_queue(&self, rows: &str) {
        fs::write(self.site.main_clone.join("queue.yaml"), format!("version: 1\nrows:\n{rows}")).unwrap();
    }

    fn set_state(&self, row: usize, state: &str) {
        let (status, json) = self.send("PATCH", &format!("/api/queue/{row}"), &json!({ "revision": self.queue()["revision"], "state": state }));
        assert_eq!(status, 200, "{json}");
    }

    fn print(&self, row: usize) -> Value {
        self.queue()["rows"][row]["print"].clone()
    }

    fn fail(&self) -> (u16, Value) {
        self.need("POST", BRACKET, "n4st08/fail", json!({ "queue": self.queue()["revision"] }))
    }

    /// The fixture's test print, as the scan reports it.
    fn test_print(&self) -> Value {
        self.project(BRACKET)["tree"]["needs"][0].clone()
    }
}

#[test]
fn a_test_print_is_added_passed_set_back_reworded_and_removed() {
    let lib = Lib::new();
    for (target, text) in [(json!({}), Some(" Fits the rail ")), (json!({ "model": "projects/shelf-bracket/bracket" }), None)] {
        let with = |extra: Value| {
            let mut body = target.clone();
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            body
        };
        let mut new = with(json!({ "test": SLOT }));
        if let Some(text) = text {
            new["text"] = text.into();
        }
        let (status, json) = lib.need("POST", BRACKET, "", new);
        assert_eq!(status, 201, "{json}");
        let id = json["id"].as_str().unwrap().to_string();
        let read = || at(&lib.project(BRACKET), &target).iter().find(|n| n["id"] == id.as_str()).cloned();
        assert_eq!(read(), Some(json!({ "id": id, "kind": "test", "text": text.unwrap_or_default().trim(), "done": false, "model": SLOT })));
        assert_eq!(lib.need("PATCH", BRACKET, &id, with(json!({ "done": true }))).0, 200);
        assert_eq!(read().unwrap()["done"], json!(true));
        assert_eq!(lib.need("PATCH", BRACKET, &id, with(json!({ "done": false, "text": "" }))).0, 200, "what it checks is optional");
        assert_eq!(read().unwrap()["done"], json!(false));
        assert_eq!(lib.need("DELETE", BRACKET, &id, target.clone()).0, 200);
        assert_eq!(read(), None);
    }
}

#[test]
fn only_a_printable_model_of_the_project_can_be_a_test_print() {
    let lib = Lib::new();
    let was = fs::read(lib.file(HERB)).unwrap();
    let lid = "projects/herb-planter/designs/self-watering/lid";
    for (body, want) in [
        (json!({ "test": CLIP }), 404),
        (json!({ "test": "../outside" }), 404),
        (json!({ "test": lid }), 422),
        (json!({ "test": POT_130, "text": "two\nlines" }), 422),
        (json!({ "test": POT_130, "supply": { "id": "s4pe01" } }), 422),
    ] {
        assert_eq!(lib.need("POST", HERB, "", body.clone()).0, want, "{body}");
    }
    let queue = lib.queue()["revision"].clone();
    assert_eq!(lib.need("POST", HERB, "n4sm01/fail", json!({ "queue": queue })).0, 422, "a free-form need has no verdict");
    assert_eq!(lib.need("POST", HERB, "nope/fail", json!({ "queue": queue })).0, 404);
    assert_eq!(lib.need("POST", HERB, "n4sm01/fail", json!({})).0, 422);
    assert_eq!(lib.need("GET", HERB, "n4sm01/fail", json!({})).0, 405);
    assert_eq!(fs::read(lib.file(HERB)).unwrap(), was);
}

#[test]
fn a_fail_remembers_the_print_it_judged_and_the_next_print_is_another() {
    let lib = Lib::new();
    lib.hand_queue(&format!("  - {{model: {SLOT}, state: printing}}\n"));
    assert_eq!(lib.print(0), Value::Null, "only a printed row stands for a print");
    lib.set_state(0, "printed");
    let first = lib.print(0);
    assert!(first.is_string());
    let was = lib.queue();
    let (status, json) = lib.fail();
    assert_eq!(status, 200, "{json}");
    assert_eq!(json["queue"], was, "a print with an id leaves the queue as it was");
    assert_eq!(lib.test_print()["done"], json!(false));
    assert_eq!(lib.test_print()["failed"], json!([first]));

    // The same row printed again, then a new row beside it.
    lib.set_state(0, "queued");
    assert_eq!(lib.print(0), Value::Null);
    lib.set_state(0, "printed");
    assert!(lib.print(0).is_string() && lib.print(0) != first);
    let body = json!({ "revision": lib.queue()["revision"], "models": [SLOT] });
    assert_eq!(lib.send("POST", "/api/queue", &body).0, 201);
    lib.set_state(1, "printed");
    assert_ne!(lib.print(1), lib.print(0));
    // One verdict covers every print there is of it.
    assert_eq!(lib.fail().0, 200);
    assert_eq!(lib.test_print()["failed"], json!([lib.print(0), lib.print(1)]));
}

#[test]
fn a_row_printed_by_hand_is_given_its_print_by_the_fail() {
    let lib = Lib::new();
    lib.hand_queue(&format!("  - {{model: {CLIP}, state: printed, colour: red}}\n  - {{model: {SLOT}, state: printed, print: null}}\n"));
    let (status, json) = lib.fail();
    assert_eq!(status, 200, "{json}");
    let print = json["queue"]["rows"][1]["print"].clone();
    assert!(print.is_string());
    assert_eq!(json["project"]["tree"]["needs"][0]["failed"], json!([print]));
    assert_eq!(lib.print(0), Value::Null, "another model's row is left alone");
    assert!(fs::read_to_string(lib.site.main_clone.join("queue.yaml")).unwrap().contains("colour: red"));
    let status = lib.send("GET", "/api/commit", &json!({})).1.to_string();
    assert!(status.contains("queue.yaml") && status.contains("projects/shelf-bracket/library.yaml"), "{status}");
}

#[test]
fn a_verdict_needs_no_row_and_no_model_file() {
    let lib = Lib::new();
    fs::remove_file(lib.site.main_clone.join("queue.yaml")).unwrap();
    fs::remove_file(lib.site.models.join(format!("{SLOT}.stl"))).unwrap();
    assert_eq!(lib.need("PATCH", BRACKET, "n4st08", json!({ "done": true })).0, 200);
    assert_eq!(lib.test_print()["done"], json!(true));
    assert_eq!(lib.fail().0, 200);
    assert_eq!(lib.test_print()["done"], json!(false));
    assert_eq!(lib.test_print()["failed"], json!([]));
    assert!(!lib.site.main_clone.join("queue.yaml").exists());
}

#[test]
fn a_fail_over_a_change_to_either_file_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    lib.hand_queue(&format!("  - {{model: {SLOT}, state: printed}}\n"));
    let files = [lib.site.main_clone.join("queue.yaml"), lib.file(BRACKET)];
    let drawn = json!({ "revision": lib.revision(BRACKET), "queue": lib.queue()["revision"] });
    for changed in &files {
        let was = fs::read(changed).unwrap();
        fs::write(changed, [was.clone(), b"# by hand\n".to_vec()].concat()).unwrap();
        let now = files.each_ref().map(|f| fs::read(f).unwrap());
        assert_eq!(lib.send("POST", "/api/projects/shelf-bracket/needs/n4st08/fail", &drawn).0, 409);
        assert_eq!(files.each_ref().map(|f| fs::read(f).unwrap()), now);
        fs::write(changed, was).unwrap();
    }
    assert_eq!(lib.send("POST", "/api/projects/shelf-bracket/needs/n4st08/fail", &drawn).0, 200);
}

#[test]
fn a_test_print_read_with_odd_values_still_reads_and_moves_whole() {
    let lib = Lib::new();
    fs::write(lib.file("cable-tidy"), format!("version: 1\ngroups:\n  - {{id: g1, name: Clips, kind: part, needs: [{{id: n1, kind: test, model: {CLIP}, text: null, done: null, failed: null, later: 1}}, {{id: n2, kind: test, model: null, failed: [p1, 7, null]}}]}}\n")).unwrap();
    let was = lib.raw("cable-tidy")["groups"][0]["needs"].clone();
    let expected = json!([{ "id": "n1", "kind": "test", "text": "", "done": false, "model": CLIP }, { "id": "n2", "kind": "test", "text": "", "done": false, "failed": ["p1", "7"] }]);
    assert_eq!(group(&lib.project("cable-tidy"), "g1")["needs"], expected);
    let body = json!({ "group": "g1", "from": { "project": "cable-tidy", "revision": lib.revision("cable-tidy") }, "to": { "project": BRACKET, "revision": lib.revision(BRACKET), "group": null } });
    assert_eq!(lib.send("POST", "/api/move", &body).0, 200);
    assert_eq!(lib.raw(BRACKET)["groups"][0]["needs"], was);
}

#[test]
fn a_bare_number_or_boolean_in_a_test_print_reads_as_text() {
    let lib = Lib::new();
    let yaml = "version: 1\nneeds:\n  - {id: 5, kind: test, model: 130, text: 1.5, failed: [7, true]}\n  - {id: n2, kind: test, model: true, text: false, done: null}\n  - {id: n3, kind: test, model: null, text: null, failed: null}\n  - {id: n4, text: Ticked}\n";
    fs::write(lib.file("cable-tidy"), yaml).unwrap();
    let p = lib.project("cable-tidy");
    assert_eq!(p["tree"]["error"], Value::Null);
    assert_eq!(
        p["tree"]["needs"],
        json!([
            { "id": "5", "kind": "test", "text": "1.5", "done": false, "model": "130", "failed": ["7", "true"] },
            { "id": "n2", "kind": "test", "text": "false", "done": false, "model": "true" },
            { "id": "n3", "kind": "test", "text": "", "done": false },
            { "id": "n4", "kind": "other", "text": "Ticked", "done": false },
        ])
    );
    // A write beside them leaves each as it was; one to the first changes only its verdict.
    let was = lib.raw("cable-tidy");
    assert_eq!(lib.need("PATCH", "cable-tidy", "n4", json!({ "done": true })).0, 200);
    let now = lib.raw("cable-tidy");
    for i in 0..3 {
        assert_eq!(now["needs"][i], was["needs"][i]);
    }
    assert_eq!(lib.need("PATCH", "cable-tidy", "5", json!({ "done": true })).0, 200);
    let mut passed = was["needs"][0].clone();
    passed["done"] = true.into();
    assert_eq!(lib.raw("cable-tidy")["needs"][0], passed);
}

#[test]
fn a_need_write_is_in_the_commit_ledger() {
    let lib = Lib::new();
    assert_eq!(lib.need("PATCH", HERB, "n4sm01", json!({ "done": true })).0, 200);
    let (_, status) = lib.send("GET", "/api/commit", &json!({}));
    let text = status.to_string();
    assert!(text.contains("projects/herb-planter/library.yaml") && text.contains("Changed the needs of herb-planter"), "{text}");
}
