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

#[test]
fn a_need_write_is_in_the_commit_ledger() {
    let lib = Lib::new();
    assert_eq!(lib.need("PATCH", HERB, "n4sm01", json!({ "done": true })).0, 200);
    let (_, status) = lib.send("GET", "/api/commit", &json!({}));
    let text = status.to_string();
    assert!(text.contains("projects/herb-planter/library.yaml") && text.contains("Changed the needs of herb-planter"), "{text}");
}
