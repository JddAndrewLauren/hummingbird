//! The board: a group's or a model's own status, and the order kept in
//! `board.yaml`, through `server::handle_with_body` over a fresh copy of the
//! invented fixture library.

use std::fs;

use print_library::server::{handle, handle_with_body, Site};
use print_library::{board, fixture, groups};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

/// A design, which had no status before the board.
const SELF_WATERING: &str = "g4sw01";
/// A part, designing in the fixture.
const POT: &str = "g4pt03";
/// A model no `library.yaml` lists: cable-tidy has none.
const BASE_PLATE: &str = "projects/cable-tidy/base-plate";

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

    fn get(&self, url: &str) -> Value {
        let r = handle(&self.site, "GET", url, HOST, None);
        assert_eq!(r.status, 200);
        serde_json::from_slice(&r.body).unwrap()
    }

    fn patch(&self, url: &str, body: &Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, "PATCH", url, HOST, ORIGIN, body.to_string().as_bytes());
        (r.status, serde_json::from_slice(&r.body).unwrap_or_else(|_| String::from_utf8_lossy(&r.body).into()))
    }

    fn project(&self, id: &str) -> Value {
        self.get("/api/projects")["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
    }

    /// Sets a status at the revision read just now.
    fn status(&self, project: &str, mut body: Value) -> (u16, Value) {
        body["revision"] = self.project(project)["tree"]["revision"].clone();
        self.patch(&format!("/api/projects/{project}/status"), &body)
    }

    /// Sets a column's order at the revision read just now.
    fn arrange(&self, column: &str, cards: Value) -> (u16, Value) {
        let revision = self.get("/api/board")["revision"].clone();
        self.patch("/api/board", &json!({ "revision": revision, "column": column, "cards": cards }))
    }

    fn board_file(&self) -> String {
        fs::read_to_string(self.site.main_clone.join(board::FILE)).unwrap()
    }
}

fn group_status(p: &Value, id: &str) -> Value {
    p["tree"]["groups"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap()["status"].clone()
}

fn model_status(p: &Value, path: &str) -> Value {
    p["models"].as_array().unwrap().iter().find(|m| m["path"] == path).unwrap()["status"].clone()
}

#[test]
fn any_group_takes_a_status_and_gives_it_up() {
    let lib = Lib::new();
    let (code, json) = lib.status("herb-planter", json!({ "group": SELF_WATERING, "status": "printing" }));
    assert_eq!(code, 200, "{json}");
    assert_eq!(group_status(&json["project"], SELF_WATERING), "printing");
    assert_eq!(json["revision"], lib.project("herb-planter")["tree"]["revision"]);
    lib.status("herb-planter", json!({ "group": POT, "status": "" }));
    assert_eq!(group_status(&lib.project("herb-planter"), POT), Value::Null);
}

#[test]
fn a_status_outlives_a_change_of_kind() {
    let lib = Lib::new();
    let revision = lib.project("herb-planter")["tree"]["revision"].clone();
    let (code, json) = lib.patch(&format!("/api/projects/herb-planter/groups/{POT}"), &json!({ "revision": revision, "kind": "design" }));
    assert_eq!(code, 200, "{json}");
    assert_eq!(group_status(&json["project"], POT), "designing");
}

#[test]
fn a_models_status_makes_its_entry_and_clearing_it_drops_it() {
    let lib = Lib::new();
    let yaml = lib.site.main_clone.join("projects/cable-tidy").join(groups::FILE);
    assert_eq!(model_status(&lib.project("cable-tidy"), BASE_PLATE), Value::Null);
    let (code, json) = lib.status("cable-tidy", json!({ "model": BASE_PLATE, "status": "done" }));
    assert_eq!(code, 200, "{json}");
    assert_eq!(model_status(&lib.project("cable-tidy"), BASE_PLATE), "done");
    assert!(fs::read_to_string(&yaml).unwrap().contains("status: done"));
    lib.status("cable-tidy", json!({ "model": BASE_PLATE, "status": "" }));
    assert!(!fs::read_to_string(&yaml).unwrap().contains(BASE_PLATE), "an entry carrying nothing is dropped");
}

#[test]
fn a_models_status_moves_with_it_to_another_project() {
    let lib = Lib::new();
    lib.status("cable-tidy", json!({ "model": BASE_PLATE, "status": "done" }));
    let rev = |id: &str| lib.project(id)["tree"]["revision"].clone();
    let body = json!({ "from": { "project": "cable-tidy", "revision": rev("cable-tidy") }, "model": BASE_PLATE, "to": { "project": "tool-wall", "revision": rev("tool-wall"), "group": null } });
    let r = handle_with_body(&lib.site, "POST", "/api/move", HOST, ORIGIN, body.to_string().as_bytes());
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(model_status(&lib.project("tool-wall"), BASE_PLATE), "done");
}

#[test]
fn a_wrong_status_write_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    let yaml = lib.site.main_clone.join("projects/herb-planter").join(groups::FILE);
    let was = fs::read(&yaml).unwrap();
    for (body, want) in [
        (json!({ "group": POT, "status": "finished" }), 422),
        (json!({ "status": "done" }), 422),
        (json!({ "group": "nope", "status": "done" }), 404),
        (json!({ "model": "projects/herb-planter/nope", "status": "done" }), 404),
    ] {
        let (code, json) = lib.status("herb-planter", body.clone());
        assert_eq!(code, want, "{body}: {json}");
    }
    let (code, _) = lib.patch("/api/projects/herb-planter/status", &json!({ "revision": "stale", "group": POT, "status": "done" }));
    assert_eq!(code, 409);
    assert_eq!(fs::read(&yaml).unwrap(), was);
}

#[test]
fn a_columns_order_is_kept_and_a_card_is_in_one_column() {
    let lib = Lib::new();
    assert_eq!(lib.get("/api/board"), json!({ "revision": "absent", "error": null, "columns": {} }));
    let pot = format!("group:herb-planter/{POT}");
    let (code, json) = lib.arrange("designing", json!(["project:shelf-bracket", pot, "project:herb-planter"]));
    assert_eq!(code, 200, "{json}");
    assert_eq!(json["board"], lib.get("/api/board"));
    assert_eq!(json["revision"], json["board"]["revision"]);
    let (_, json) = lib.arrange("printing", json!([pot, "project:cable-tidy"]));
    assert_eq!(json["board"]["columns"], json!({ "designing": ["project:shelf-bracket", "project:herb-planter"], "printing": [pot, "project:cable-tidy"] }));
    // It is the page's write, so the commit offers it.
    let files = lib.get("/api/commit")["files"].clone();
    assert!(files.as_array().unwrap().iter().any(|f| f["path"] == board::FILE && f["mine"] == true), "{files}");
}

#[test]
fn a_hand_edited_board_is_never_overwritten() {
    let lib = Lib::new();
    let path = lib.site.main_clone.join(board::FILE);
    lib.arrange("idea", json!(["project:tool-wall"]));
    let drawn = lib.get("/api/board")["revision"].clone();
    fs::write(&path, "version: 1\nlater: kept\ncolumns:\n  idea: [project:lamp-shade]\n").unwrap();
    let (code, _) = lib.patch("/api/board", &json!({ "revision": drawn, "column": "idea", "cards": ["project:tool-wall"] }));
    assert_eq!(code, 409);
    assert!(lib.board_file().contains("lamp-shade"));
    // At the revision it now has, it is written, and what this version does not know stays.
    assert_eq!(lib.arrange("idea", json!(["project:tool-wall"])).0, 200);
    assert!(lib.board_file().contains("later: kept"));

    fs::write(&path, "version: 9\n").unwrap();
    assert!(lib.get("/api/board")["error"].as_str().unwrap().contains("version 9"));
    assert_eq!(lib.arrange("idea", json!(["project:tool-wall"])).0, 409);
    assert_eq!(lib.board_file(), "version: 9\n");
}

#[test]
fn a_wrong_arrangement_is_refused() {
    let lib = Lib::new();
    for (column, cards) in [("waiting", json!(["project:a"])), ("idea", json!(["a"])), ("idea", json!(["project:a", "project:a"]))] {
        assert_eq!(lib.arrange(column, cards.clone()).0, 422, "{column} {cards}");
    }
    assert!(!lib.site.main_clone.join(board::FILE).exists());
    assert_eq!(handle_with_body(&lib.site, "DELETE", "/api/board", HOST, ORIGIN, b"{}").status, 405);
    assert_eq!(handle_with_body(&lib.site, "PATCH", "/api/board", HOST, Some("http://evil.example"), b"{}").status, 403);
}
