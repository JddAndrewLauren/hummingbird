//! Star and archive (#932): the flags route and what the scan reports of
//! them, through `server::handle_with_body` over a fresh copy of the fixture.

use std::fs;

use print_library::fixture;
use print_library::groups;
use print_library::server::{handle, handle_with_body, Site};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

/// The herb planter's nested part holding three variations, one model each.
const POT: &str = "g4pt03";
const POT_90: &str = "projects/herb-planter/designs/self-watering/pot-90mm";
const RESERVOIR: &str = "projects/herb-planter/designs/self-watering/reservoir";

struct Lib {
    dir: tempfile::TempDir,
    site: Site,
}

impl Lib {
    fn new() -> Lib {
        let dir = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
        let site = Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page: dir.path().join("no-page"), port: 4926, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) };
        Lib { dir, site }
    }

    fn project(&self, id: &str) -> Value {
        project_from(&self.site, id)
    }

    fn flag(&self, project: &str, body: Value) -> (u16, Value) {
        let mut body = body;
        body["revision"] = self.project(project)["tree"]["revision"].clone();
        self.send(project, body)
    }

    fn send(&self, project: &str, body: Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, "PATCH", &format!("/api/projects/{project}/flags"), HOST, ORIGIN, body.to_string().as_bytes());
        let json = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()));
        (r.status, json)
    }
}

fn project_from(site: &Site, id: &str) -> Value {
    let r = handle(site, "GET", "/api/projects", HOST, None);
    assert_eq!(r.status, 200);
    let json: Value = serde_json::from_slice(&r.body).unwrap();
    json["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
}

fn group<'a>(p: &'a Value, id: &str) -> &'a Value {
    p["tree"]["groups"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap()
}

fn model<'a>(p: &'a Value, path: &str) -> &'a Value {
    p["models"].as_array().unwrap().iter().find(|m| m["path"] == path).unwrap()
}

#[test]
fn starring_and_archiving_a_project_a_group_and_a_model_persist_across_a_restart() {
    let lib = Lib::new();
    for body in [
        json!({ "starred": true }),
        json!({ "group": POT, "starred": true, "archived": true }),
        json!({ "model": RESERVOIR, "starred": true }),
        json!({ "model": POT_90, "archived": true }),
    ] {
        let (status, json) = lib.flag("herb-planter", body.clone());
        assert_eq!(status, 200, "{body}: {json}");
    }
    // A service started afresh over the same folders.
    let after = project_from(&lib.site.clone(), "herb-planter");
    assert_eq!((after["tree"]["starred"].clone(), after["tree"]["archived"].clone()), (json!(true), json!(false)));
    let pot = group(&after, POT);
    assert_eq!((pot["starred"].clone(), pot["archived"].clone()), (json!(true), json!(true)));
    assert_eq!(model(&after, RESERVOIR)["starred"], json!(true));
    assert_eq!(model(&after, POT_90)["archived"], json!(true));
    // And back.
    lib.flag("herb-planter", json!({ "archived": true }));
    lib.flag("herb-planter", json!({ "group": POT, "archived": false }));
    let after = project_from(&lib.site.clone(), "herb-planter");
    assert_eq!(after["tree"]["archived"], json!(true));
    assert_eq!(group(&after, POT)["archived"], json!(false));
}

#[test]
fn an_archived_groups_models_leave_the_projects_count_and_the_scan_still_returns_them_marked() {
    let lib = Lib::new();
    let before = lib.project("herb-planter");
    assert_eq!(before["counts"]["models"], json!(10));
    lib.flag("herb-planter", json!({ "group": POT, "archived": true }));
    let p = lib.project("herb-planter");
    // Its three variations' models are no longer counted, but still listed.
    assert_eq!(p["counts"]["models"], json!(7));
    assert_eq!(p["models"].as_array().unwrap().len(), 10);
    assert_eq!(group(&p, POT)["archived"], json!(true));
    assert_eq!(model(&p, POT_90)["archived"], json!(false), "a model inside keeps its own flag");
    // An archived model on its own leaves the count too.
    lib.flag("herb-planter", json!({ "model": RESERVOIR, "archived": true }));
    assert_eq!(lib.project("herb-planter")["counts"]["models"], json!(6));
}

#[test]
fn flagging_a_model_outside_any_group_writes_an_entry_and_clearing_it_removes_the_bare_entry() {
    let lib = Lib::new();
    let stem = "projects/cable-tidy/clip-large";
    let (status, json) = lib.flag("cable-tidy", json!({ "model": stem, "starred": true }));
    assert_eq!(status, 200, "{json}");
    let file = groups::parse(&fs::read_to_string(lib.site.main_clone.join("projects/cable-tidy/library.yaml")).unwrap()).unwrap();
    assert_eq!(file.models.len(), 1);
    assert!(file.models[0].starred && file.models[0].group.is_none());
    assert!(model(&json["project"], stem)["group"].is_null(), "it stays at the top level");

    lib.flag("cable-tidy", json!({ "model": stem, "starred": false }));
    let file = groups::parse(&fs::read_to_string(lib.site.main_clone.join("projects/cable-tidy/library.yaml")).unwrap()).unwrap();
    assert!(file.models.is_empty(), "an entry carrying nothing is dropped");
    // The model file was never touched.
    assert!(lib.site.models.join("projects/cable-tidy/clip-large.stl").is_file());
}

#[test]
fn a_flag_write_that_is_wrong_or_stale_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    let path = lib.site.main_clone.join("projects/herb-planter/library.yaml");
    let was = fs::read(&path).unwrap();
    let cases = [
        (json!({ "group": "nope", "starred": true }), 404),
        (json!({ "model": "projects/herb-planter/nothing-here", "starred": true }), 404),
        (json!({ "model": "projects/cable-tidy/clip-large", "starred": true }), 404),
        (json!({ "group": POT, "model": RESERVOIR, "starred": true }), 422),
        (json!({ "group": POT }), 422),
        (json!({ "starred": "yes" }), 422),
    ];
    for (body, want) in cases {
        let (status, json) = lib.flag("herb-planter", body.clone());
        assert_eq!(status, want, "{body}: {json}");
    }
    let (status, _) = lib.send("herb-planter", json!({ "revision": "stale", "starred": true }));
    assert_eq!(status, 409);
    assert_eq!(fs::read(&path).unwrap(), was);
    // Only PATCH.
    let r = handle_with_body(&lib.site, "POST", "/api/projects/herb-planter/flags", HOST, ORIGIN, b"{}");
    assert_eq!(r.status, 405);
    drop(lib.dir);
}
