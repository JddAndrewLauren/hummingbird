//! A project's groups (#929): the scan's tree and the write routes, through
//! `server::handle_with_body` over a fresh copy of the fixture library.

use std::fs;
use std::path::PathBuf;

use print_library::fixture;
use print_library::groups;
use print_library::server::{handle, handle_with_body, Site};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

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

    /// A service started afresh over the same folders: nothing carries over
    /// but the files.
    fn restart(&self) -> Site {
        self.site.clone()
    }

    fn file(&self, project: &str) -> PathBuf {
        self.site.main_clone.join("projects").join(project).join(groups::FILE)
    }

    fn project(&self, id: &str) -> Value {
        project_from(&self.site, id)
    }

    fn send(&self, method: &str, url: &str, body: Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, method, url, HOST, ORIGIN, body.to_string().as_bytes());
        let json = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()));
        (r.status, json)
    }

    fn revision(&self, project: &str) -> String {
        self.project(project)["tree"]["revision"].as_str().unwrap().to_string()
    }

    /// Creates a group and returns its id.
    fn group(&self, project: &str, name: &str, kind: &str, parent: Option<&str>) -> String {
        let body = json!({ "revision": self.revision(project), "name": name, "kind": kind, "parent": parent });
        let (status, json) = self.send("POST", &format!("/api/projects/{project}/groups"), body);
        assert_eq!(status, 201, "{json}");
        json["id"].as_str().unwrap().to_string()
    }
}

fn project_from(site: &Site, id: &str) -> Value {
    let r = handle(site, "GET", "/api/projects", HOST, None);
    assert_eq!(r.status, 200);
    let json: Value = serde_json::from_slice(&r.body).unwrap();
    json["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
}

fn group_of<'a>(project: &'a Value, id: &str) -> &'a Value {
    project["tree"]["groups"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap()
}

#[test]
fn a_project_without_library_yaml_has_every_model_at_the_top_and_its_first_group_writes_the_file() {
    let lib = Lib::new();
    let p = lib.project("cable-tidy");
    assert_eq!(p["tree"]["revision"], groups::ABSENT);
    assert_eq!(p["tree"]["groups"], json!([]));
    assert!(!p["models"].as_array().unwrap().is_empty());
    assert!(p["models"].as_array().unwrap().iter().all(|m| m["group"].is_null()));
    assert!(!lib.file("cable-tidy").exists());

    let id = lib.group("cable-tidy", "Clips", "part", None);
    let text = fs::read_to_string(lib.file("cable-tidy")).unwrap();
    let file = groups::parse(&text).unwrap();
    assert_eq!(file.version, 1);
    assert_eq!(file.groups.len(), 1);
    assert_eq!((file.groups[0].id.as_str(), file.groups[0].name.as_str(), file.groups[0].kind.as_str()), (id.as_str(), "Clips", "part"));
    // Models stay where they were: at the top level, and on disk.
    let p = lib.project("cable-tidy");
    assert!(p["models"].as_array().unwrap().iter().all(|m| m["group"].is_null()));
    assert!(lib.site.models.join("projects/cable-tidy/clip-large.stl").is_file());
}

#[test]
fn groups_nest_five_deep_and_survive_a_restart() {
    let lib = Lib::new();
    let kinds = ["design", "part", "variation", "iteration", "group", "group"];
    let mut parent: Option<String> = None;
    let mut made = Vec::new();
    for (depth, kind) in kinds.iter().enumerate() {
        let name = format!("Level {}", depth + 1);
        let id = lib.group("spool-holder", &name, kind, parent.as_deref());
        made.push((id.clone(), name, kind.to_string(), parent.clone()));
        parent = Some(id);
    }
    // A sibling at the top, after the chain, to pin the order.
    let last = lib.group("spool-holder", "Beside", "design", None);
    made.push((last, "Beside".into(), "design".into(), None));

    let after = project_from(&lib.restart(), "spool-holder");
    let shown: Vec<(String, String, String, Option<String>)> = after["tree"]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["id"].as_str().unwrap().into(),
                g["name"].as_str().unwrap().into(),
                g["kind"].as_str().unwrap().into(),
                g["parent"].as_str().map(String::from),
            )
        })
        .collect();
    assert_eq!(shown, made);
}

#[test]
fn renaming_keeps_the_id() {
    let lib = Lib::new();
    let rev = lib.revision("herb-planter");
    let (status, json) = lib.send("PATCH", "/api/projects/herb-planter/groups/g4v105", json!({ "revision": rev, "name": "110 mm wide", "note": "Mint." }));
    assert_eq!(status, 200, "{json}");
    let g = group_of(&json["project"], "g4v105");
    assert_eq!((g["name"].as_str(), g["note"].as_str(), g["parent"].as_str()), (Some("110 mm wide"), Some("Mint."), Some("g4pt03")));
    // Its model still sits in it.
    let model = json["project"]["models"].as_array().unwrap().iter().find(|m| m["name"] == "pot-110mm").unwrap().clone();
    assert_eq!(model["group"], "g4v105");
}

#[test]
fn making_an_iteration_current_supersedes_its_siblings_in_the_file() {
    let lib = Lib::new();
    let rev = lib.revision("herb-planter");
    let (status, json) = lib.send("PATCH", "/api/projects/herb-planter/groups/g4i110", json!({ "revision": rev, "state": "current" }));
    assert_eq!(status, 200, "{json}");
    let file = groups::parse(&fs::read_to_string(lib.file("herb-planter")).unwrap()).unwrap();
    let state = |id: &str| file.groups.iter().find(|g| g.id == id).unwrap().state.clone();
    assert_eq!(state("g4i110").as_deref(), Some("current"));
    assert_eq!(state("g4i211").as_deref(), Some("superseded"));

    // A new iteration is the current one.
    let v3 = lib.group("herb-planter", "v3", "iteration", Some("g4dt09"));
    let file = groups::parse(&fs::read_to_string(lib.file("herb-planter")).unwrap()).unwrap();
    let states: Vec<_> = file.groups.iter().filter(|g| g.parent.as_deref() == Some("g4dt09")).map(|g| (g.id.clone(), g.state.clone().unwrap())).collect();
    assert_eq!(states, [("g4i110".into(), "superseded".into()), ("g4i211".into(), "superseded".into()), (v3, "current".to_string())]);

    // The current one is not superseded directly.
    let rev = lib.revision("herb-planter");
    let (status, _) = lib.send("PATCH", "/api/projects/herb-planter/groups/g4i110", json!({ "revision": rev, "state": "superseded" }));
    assert_eq!(status, 422);
}

#[test]
fn a_write_against_a_file_changed_on_disk_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    let rev = lib.revision("herb-planter");
    // Someone edits the file by hand after the page read it.
    let mut text = fs::read_to_string(lib.file("herb-planter")).unwrap();
    text.push_str("# edited by hand\n");
    fs::write(lib.file("herb-planter"), &text).unwrap();

    for (method, url, body) in [
        ("POST", "/api/projects/herb-planter/groups", json!({ "revision": rev, "name": "X", "kind": "part" })),
        ("PATCH", "/api/projects/herb-planter/groups/g4pt03", json!({ "revision": rev, "name": "X" })),
        ("POST", "/api/projects/herb-planter/wanted", json!({ "revision": rev, "name": "X" })),
    ] {
        let (status, _) = lib.send(method, url, body);
        assert_eq!(status, 409, "{method} {url}");
        assert_eq!(fs::read_to_string(lib.file("herb-planter")).unwrap(), text);
    }

    // The same for a project whose first write races another's.
    let rev = lib.revision("cable-tidy");
    fs::write(lib.file("cable-tidy"), "version: 1\n").unwrap();
    let (status, _) = lib.send("POST", "/api/projects/cable-tidy/groups", json!({ "revision": rev, "name": "X", "kind": "part" }));
    assert_eq!(status, 409);
    assert_eq!(fs::read_to_string(lib.file("cable-tidy")).unwrap(), "version: 1\n");
    // And no temporary file is left behind.
    let names: Vec<_> = fs::read_dir(lib.file("cable-tidy").parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(names.iter().all(|n| !n.to_string_lossy().starts_with(".library")), "{names:?}");
}

#[test]
fn an_entry_for_a_model_that_is_gone_is_shown_missing_and_kept_on_the_next_write() {
    let lib = Lib::new();
    let p = lib.project("herb-planter");
    let missing = p["tree"]["missing"].as_array().unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0]["path"], "projects/herb-planter/designs/plain/saucer-plain");
    assert_eq!(missing[0]["name"], "Saucer (plain)");
    assert_eq!(missing[0]["group"], "g4pl02");

    lib.group("herb-planter", "Trials", "group", None);
    let file = groups::parse(&fs::read_to_string(lib.file("herb-planter")).unwrap()).unwrap();
    assert!(file.models.iter().any(|m| m.path == "projects/herb-planter/designs/plain/saucer-plain" && m.group.as_deref() == Some("g4pl02")));
    assert_eq!(lib.project("herb-planter")["tree"]["missing"].as_array().unwrap().len(), 1);
}

#[test]
fn the_fixture_tree_places_models_and_lists_wanted_ones() {
    let lib = Lib::new();
    let p = lib.project("herb-planter");
    let placed = |name: &str| p["models"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap()["group"].clone();
    assert_eq!(placed("drip-tray-v2"), "g4i211");
    assert_eq!(placed("pot-plain"), "g4pl02");
    assert_eq!(p["tree"]["groups"].as_array().unwrap().len(), 12);
    assert_eq!(p["tree"]["wanted"], json!([{ "id": "w4wc13", "name": "Wick clip", "source": "https://example.com/wick-clip", "group": "g4wk08" }]));
}

#[test]
fn a_wanted_model_is_added_with_its_source() {
    let lib = Lib::new();
    let rev = lib.revision("herb-planter");
    let (status, json) = lib.send("POST", "/api/projects/herb-planter/wanted", json!({ "revision": rev, "name": "Lid hinge", "source": "https://example.com/hinge", "group": "g4sc12" }));
    assert_eq!(status, 201, "{json}");
    let wanted = json["project"]["tree"]["wanted"].as_array().unwrap();
    assert_eq!(wanted.last().unwrap()["name"], "Lid hinge");
    assert_eq!(wanted.last().unwrap()["id"], json["id"]);
    let (status, _) = lib.send("POST", "/api/projects/herb-planter/wanted", json!({ "revision": lib.revision("herb-planter"), "name": "x", "source": "javascript:alert(1)" }));
    assert_eq!(status, 422);
}

#[test]
fn bad_requests_are_refused_and_write_nothing() {
    let lib = Lib::new();
    let before = fs::read(lib.file("herb-planter")).unwrap();
    let rev = lib.revision("herb-planter");
    let cases = [
        ("POST", "/api/projects/herb-planter/groups", json!({ "revision": rev, "name": "X", "kind": "box" }), 422),
        ("POST", "/api/projects/herb-planter/groups", json!({ "revision": rev, "name": "  ", "kind": "part" }), 422),
        ("POST", "/api/projects/herb-planter/groups", json!({ "revision": rev, "name": "X", "kind": "part", "parent": "nope" }), 404),
        ("POST", "/api/projects/herb-planter/groups", json!({ "name": "X", "kind": "part" }), 422),
        ("PATCH", "/api/projects/herb-planter/groups/nope", json!({ "revision": rev, "name": "X" }), 404),
        ("PATCH", "/api/projects/herb-planter/groups/g4sw01", json!({ "revision": rev, "status": "done" }), 422),
        ("PATCH", "/api/projects/herb-planter/groups/g4pt03", json!({ "revision": rev, "status": "finished" }), 422),
        ("POST", "/api/projects/no-such/groups", json!({ "revision": rev, "name": "X", "kind": "part" }), 404),
        ("POST", "/api/projects/..%2F..%2Fx/groups", json!({ "revision": rev, "name": "X", "kind": "part" }), 404),
        ("DELETE", "/api/projects/herb-planter/groups/g4pt03", json!({}), 405),
    ];
    for (method, url, body, want) in cases {
        let (status, json) = lib.send(method, url, body);
        assert_eq!(status, want, "{method} {url}: {json}");
    }
    assert_eq!(fs::read(lib.file("herb-planter")).unwrap(), before);

    // From another origin, or none: refused before anything is read.
    for origin in [Some("https://evil.example"), None] {
        let body = json!({ "revision": rev, "name": "X", "kind": "part" }).to_string();
        let r = handle_with_body(&lib.site, "POST", "/api/projects/herb-planter/groups", HOST, origin, body.as_bytes());
        assert_eq!(r.status, 403);
    }
    assert_eq!(fs::read(lib.file("herb-planter")).unwrap(), before);
}

#[test]
fn a_file_that_cannot_be_read_shows_models_at_the_top_and_refuses_writes() {
    let lib = Lib::new();
    fs::write(lib.file("herb-planter"), "version: 1\ngroups: [\n").unwrap();
    let p = lib.project("herb-planter");
    assert!(p["tree"]["error"].as_str().unwrap().contains("does not parse"));
    assert!(p["models"].as_array().unwrap().iter().all(|m| m["group"].is_null()));
    let rev = p["tree"]["revision"].as_str().unwrap();
    let (status, _) = lib.send("POST", "/api/projects/herb-planter/groups", json!({ "revision": rev, "name": "X", "kind": "part" }));
    assert_eq!(status, 409);
    assert_eq!(fs::read_to_string(lib.file("herb-planter")).unwrap(), "version: 1\ngroups: [\n");
}

#[test]
fn keys_this_version_does_not_know_are_kept() {
    let lib = Lib::new();
    let mut text = fs::read_to_string(lib.file("herb-planter")).unwrap();
    text.push_str("layout: { columns: 3 }\n");
    fs::write(lib.file("herb-planter"), &text).unwrap();
    lib.group("herb-planter", "Trials", "group", None);
    let file = groups::parse(&fs::read_to_string(lib.file("herb-planter")).unwrap()).unwrap();
    assert!(file.extra.contains_key("layout"));
}
