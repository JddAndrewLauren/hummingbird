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
        let site = Site { main_clone: built.main_clone, models: built.models, page: dir.path().join("no-page"), port: 4926, template: built.project_template, ledger: built.ledger };
        Lib { _dir: dir, site }
    }

    fn file(&self, project: &str) -> PathBuf {
        self.site.main_clone.join("projects").join(project).join(groups::FILE)
    }

    fn yaml(&self, project: &str) -> groups::LibraryFile {
        groups::parse(&fs::read_to_string(self.file(project)).unwrap()).unwrap()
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
    assert_eq!(file.models[0].needs[0].text, "Needs measurements");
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
    let yaml = "version: 1\nneeds:\n  - {id: n1, kind: supply, text: 'ASA, black', supply: s9, later: [1, 2]}\n  - {id: n2, text: By hand}\ngroups:\n  - {id: g1, name: Clips, kind: part, needs: }\n";
    fs::write(lib.file("cable-tidy"), yaml).unwrap();
    let p = lib.project("cable-tidy");
    assert_eq!(p["tree"]["error"], Value::Null, "a bare `needs:` is an empty list");
    assert_eq!(
        p["tree"]["needs"],
        json!([{ "id": "n1", "kind": "supply", "text": "ASA, black", "done": false }, { "id": "n2", "kind": "other", "text": "By hand", "done": false }])
    );
    assert_eq!(lib.need("PATCH", "cable-tidy", "n1", json!({ "done": true })).0, 422);
    assert_eq!(lib.need("DELETE", "cable-tidy", "n1", json!({})).0, 422);
    // A write beside it keeps every key it has.
    let before = groups::parse(yaml).unwrap().needs[0].clone();
    assert_eq!(lib.need("PATCH", "cable-tidy", "n2", json!({ "done": true })).0, 200);
    let after = lib.yaml("cable-tidy");
    assert_eq!(after.needs[0], before);
    assert!(before.extra.contains_key("later") && before.extra.contains_key("supply"));
    assert!(after.needs[1].done);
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
