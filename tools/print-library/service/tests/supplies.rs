//! Supplies (#954): `supplies.yaml` at the notebook's root and the needs
//! that name what is in it, through `server::handle_with_body` over a fresh
//! copy of the invented fixture library.

use std::fs;
use std::path::PathBuf;

use print_library::server::{handle, handle_with_body, Site};
use print_library::{fixture, groups, supplies};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

const HERB: &str = "herb-planter";
const TOOLS: &str = "tool-wall";
const CABLE: &str = "cable-tidy";
/// In the fixture: ordered, needs drying, holds up the herb planter and the tool wall.
const PETG: &str = "s4pe01";
/// In the fixture: ordered, needs no drying, holds up the herb planter's wick holder.
const WICK: &str = "s4wk02";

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

    fn file(&self) -> PathBuf {
        self.site.main_clone.join(supplies::FILE)
    }

    fn library_yaml(&self, project: &str) -> PathBuf {
        self.site.main_clone.join("projects").join(project).join(groups::FILE)
    }

    fn raw(&self) -> serde_yaml_ng::Value {
        serde_yaml_ng::from_str(&fs::read_to_string(self.file()).unwrap()).unwrap()
    }

    fn scan(&self) -> Value {
        let r = handle(&self.site.clone(), "GET", "/api/projects", HOST, None);
        assert_eq!(r.status, 200);
        serde_json::from_slice(&r.body).unwrap()
    }

    fn supplies(&self) -> Value {
        self.scan()["supplies"].clone()
    }

    /// The supply as the scan reports it; null when it is not in the file.
    fn supply(&self, id: &str) -> Value {
        self.supplies()["supplies"].as_array().unwrap().iter().find(|s| s["id"] == id).cloned().unwrap_or_default()
    }

    fn tree(&self, project: &str) -> Value {
        self.scan()["projects"].as_array().unwrap().iter().find(|p| p["id"] == project).unwrap()["tree"].clone()
    }

    fn send(&self, method: &str, url: &str, body: &Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, method, url, HOST, ORIGIN, body.to_string().as_bytes());
        let json = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()));
        (r.status, json)
    }

    /// Changes a supply at the revision read just now.
    fn patch(&self, id: &str, mut change: Value) -> (u16, Value) {
        change["revision"] = self.supplies()["revision"].clone();
        self.send("PATCH", &format!("/api/supplies/{id}"), &change)
    }

    /// Adds a need for a supply to the project itself.
    fn wait_on(&self, project: &str, supply: Value) -> (u16, Value) {
        let body = json!({ "revision": self.tree(project)["revision"], "supply": supply });
        self.send("POST", &format!("/api/projects/{project}/needs"), &body)
    }

    fn make(&self, project: &str, name: &str, needs_drying: bool) -> (u16, Value) {
        self.wait_on(project, json!({ "name": name, "needs_drying": needs_drying, "revision": self.supplies()["revision"] }))
    }

    fn remove(&self, project: &str, need: &Value) -> u16 {
        let body = json!({ "revision": self.tree(project)["revision"] });
        self.send("DELETE", &format!("/api/projects/{project}/needs/{}", need.as_str().unwrap()), &body).0
    }
}

#[test]
fn one_supply_is_named_by_needs_in_several_projects() {
    let lib = Lib::new();
    let (status, json) = lib.make(CABLE, "  ASA, black ", true);
    assert_eq!(status, 201, "{json}");
    let need = &json["project"]["tree"]["needs"][0];
    let id = need["supply"].as_str().unwrap();
    // The need holds the id and nothing of the supply's state.
    assert_eq!(*need, json!({ "id": json["id"], "kind": "supply", "text": "", "done": false, "supply": id }));
    assert!(!fs::read_to_string(lib.library_yaml(CABLE)).unwrap().contains("done"));
    assert_eq!(lib.supply(id), json!({ "id": id, "name": "ASA, black", "state": "ordered", "needs_drying": true, "dried": false }));
    // Each half answers the revision it left.
    assert_eq!(json["supplies_revision"], lib.supplies()["revision"]);
    assert_eq!(json["revision"], lib.tree(CABLE)["revision"]);
    assert_eq!(json["supplies"], lib.supplies());

    // The second project picks it: only its own file is written.
    let was = fs::read(lib.file()).unwrap();
    let (status, json) = lib.wait_on("phone-stand", json!({ "id": id }));
    assert_eq!(status, 201, "{json}");
    assert_eq!(json["project"]["tree"]["needs"][0]["supply"], id);
    assert_eq!(json["supplies"], Value::Null);
    assert_eq!(fs::read(lib.file()).unwrap(), was);
}

#[test]
fn the_first_supply_makes_the_file() {
    let lib = Lib::new();
    fs::remove_file(lib.file()).unwrap();
    assert_eq!(lib.supplies(), json!({ "revision": "absent", "error": null, "supplies": [] }));
    assert_eq!(lib.make(CABLE, "Magnets", false).0, 201);
    assert_eq!(lib.supplies()["supplies"][0]["name"], "Magnets");
}

#[test]
fn a_supply_goes_from_ordered_to_dried_and_back() {
    let lib = Lib::new();
    let at = || {
        let s = lib.supply(PETG);
        (s["state"].as_str().unwrap().to_string(), s["dried"].as_bool().unwrap())
    };
    assert_eq!(lib.patch(PETG, json!({ "dried": true })).0, 422, "not before it has arrived");
    let (status, json) = lib.patch(PETG, json!({ "state": "arrived" }));
    assert_eq!(status, 200, "{json}");
    assert_eq!(json["revision"], json["supplies"]["revision"]);
    assert_eq!(at(), ("arrived".into(), false));
    assert_eq!(lib.patch(PETG, json!({ "dried": true })).0, 200);
    assert_eq!(at(), ("arrived".into(), true));
    // Back to ordered unticks dried, and arriving again does not tick it.
    assert_eq!(lib.patch(PETG, json!({ "state": "ordered" })).0, 200);
    assert_eq!(at(), ("ordered".into(), false));
    assert_eq!(lib.patch(PETG, json!({ "state": "arrived" })).0, 200);
    assert_eq!(at(), ("arrived".into(), false));

    // One that needs no drying is never dried; starting to need it starts undried.
    assert_eq!(lib.patch(PETG, json!({ "dried": true })).0, 200);
    assert_eq!(lib.patch(PETG, json!({ "needs_drying": false })).0, 200);
    assert_eq!(lib.patch(PETG, json!({ "dried": true })).0, 422);
    assert_eq!(lib.patch(PETG, json!({ "needs_drying": true, "name": " PETG, blue " })).0, 200);
    assert_eq!(at(), ("arrived".into(), false));
    assert_eq!(lib.supply(PETG)["name"], "PETG, blue");
}

#[test]
fn a_supply_no_need_names_goes_at_the_files_next_write() {
    let lib = Lib::new();
    assert_eq!(lib.make(CABLE, "Magnets", false).0, 201);
    let need = lib.tree(CABLE)["needs"][0].clone();
    let magnets = need["supply"].as_str().unwrap().to_string();
    assert_eq!(lib.remove(CABLE, &need["id"]), 200);
    assert_ne!(lib.supply(&magnets), Value::Null, "removing the need writes only library.yaml");
    // A write to a supply that is waited for by nothing changes nothing.
    let was = fs::read(lib.file()).unwrap();
    assert_eq!(lib.patch(&magnets, json!({ "state": "arrived" })).0, 404);
    assert_eq!(fs::read(lib.file()).unwrap(), was);
    assert_eq!(lib.patch(WICK, json!({ "state": "arrived" })).0, 200);
    assert_eq!(lib.supply(&magnets), Value::Null);
    // Met ones that a need names stay.
    assert_eq!(lib.supply(WICK)["state"], "arrived");
}

#[test]
fn nothing_is_dropped_that_a_hidden_or_unreadable_need_may_name() {
    let lib = Lib::new();
    // Named only on an entry whose model file is gone, which the scan does not show.
    let named = "version: 1\nmodels:\n  - {path: projects/tool-wall/gone, needs: [{id: n1, kind: supply, supply: s4pe01}]}\n";
    fs::write(lib.library_yaml(TOOLS), named).unwrap();
    let herb = fs::read_to_string(lib.library_yaml(HERB)).unwrap();
    fs::write(lib.library_yaml(HERB), herb.replace("supply: s4pe01", "supply: s4wk02")).unwrap();
    assert_eq!(lib.patch(WICK, json!({ "state": "arrived" })).0, 200);
    assert_ne!(lib.supply(PETG), Value::Null);
    // Named nowhere that can be read, while one file cannot be.
    fs::write(lib.library_yaml(TOOLS), "version: 1\nneeds: [\n").unwrap();
    assert_eq!(lib.patch(WICK, json!({ "state": "ordered" })).0, 200);
    assert_ne!(lib.supply(PETG), Value::Null);
    fs::write(lib.library_yaml(TOOLS), "version: 1\n").unwrap();
    assert_eq!(lib.patch(WICK, json!({ "state": "arrived" })).0, 200);
    assert_eq!(lib.supply(PETG), Value::Null);
}

#[test]
fn a_wrong_write_is_refused_and_writes_nothing() {
    let lib = Lib::new();
    let files = || [fs::read(lib.file()).ok(), fs::read(lib.library_yaml(TOOLS)).ok()];
    let was = files();
    for (change, want) in [
        (json!({}), 422),
        (json!({ "name": " " }), 422),
        (json!({ "name": "two\nlines" }), 422),
        (json!({ "name": null, "state": null }), 422),
        (json!({ "state": "dried" }), 422),
        (json!({ "state": "arrived", "needs_drying": false, "dried": true }), 422),
    ] {
        assert_eq!(lib.patch(PETG, change.clone()).0, want, "{change}");
    }
    assert_eq!(lib.patch("nope", json!({ "state": "arrived" })).0, 404);
    assert_eq!(lib.send("GET", "/api/supplies/s4pe01", &json!({})).0, 405);
    let rev = lib.supplies()["revision"].clone();
    for (supply, want) in [
        (json!({ "id": "nope" }), 404),
        (json!({ "id": PETG }), 422), // It already waits on it.
        (json!({}), 422),
        (json!({ "name": "Magnets" }), 422),
        (json!({ "name": " ", "revision": rev }), 422),
        (json!({ "name": "Magnets", "id": WICK, "revision": rev }), 422),
    ] {
        assert_eq!(lib.wait_on(TOOLS, supply.clone()).0, want, "{supply}");
    }
    let tree = lib.tree(TOOLS)["revision"].clone();
    let both = json!({ "revision": tree, "text": "x", "supply": { "id": WICK } });
    assert_eq!(lib.send("POST", "/api/projects/tool-wall/needs", &both).0, 422);
    // Its state is the supply's: the need itself is never ticked or reworded.
    for change in [json!({ "done": true }), json!({ "text": "x" })] {
        let mut body = change;
        body["revision"] = tree.clone();
        assert_eq!(lib.send("PATCH", "/api/projects/tool-wall/needs/n4pe05", &body).0, 422);
    }
    assert_eq!(files(), was);
}

#[test]
fn a_stale_write_is_refused_whichever_of_the_two_files_changed() {
    let lib = Lib::new();
    let (supplies, tree) = (lib.supplies()["revision"].clone(), lib.tree(TOOLS)["revision"].clone());
    let make = json!({ "revision": tree, "supply": { "name": "Magnets", "revision": supplies } });
    for file in [lib.file(), lib.library_yaml(TOOLS)] {
        let was = fs::read(&file).unwrap();
        fs::write(&file, [was.clone(), b"# by hand\n".to_vec()].concat()).unwrap();
        let now = || [fs::read(lib.file()).unwrap(), fs::read(lib.library_yaml(TOOLS)).unwrap()];
        let before = now();
        let (status, said) = lib.send("POST", "/api/projects/tool-wall/needs", &make);
        assert_eq!(status, 409);
        assert!(said.as_str().unwrap().contains(file.file_name().unwrap().to_str().unwrap()), "{said}");
        if file == lib.file() {
            assert_eq!(lib.send("PATCH", "/api/supplies/s4pe01", &json!({ "revision": supplies, "state": "arrived" })).0, 409);
        }
        assert_eq!(now(), before);
        fs::write(&file, was).unwrap();
    }
    assert_eq!(lib.send("POST", "/api/projects/tool-wall/needs", &make).0, 201);
}

#[test]
fn a_file_that_does_not_parse_is_reported_and_refuses_writes() {
    let lib = Lib::new();
    for bad in ["version: 1\nsupplies: [\n", "version: 2\n", "version: 1\nsupplies:\n  - {name: no id}\n"] {
        fs::write(lib.file(), bad).unwrap();
        assert!(lib.supplies()["error"].as_str().unwrap().contains("supplies.yaml"), "{bad}");
        assert_eq!(lib.patch(PETG, json!({ "state": "arrived" })).0, 409);
        assert_eq!(lib.make(CABLE, "Magnets", false).0, 409);
        assert_eq!(lib.wait_on(CABLE, json!({ "id": PETG })).0, 409);
        assert_eq!(fs::read_to_string(lib.file()).unwrap(), bad);
        assert!(!lib.library_yaml(CABLE).exists());
    }
}

#[test]
fn a_write_answers_the_revision_it_wrote_whoever_saves_the_file_next() {
    for _ in 0..10 {
        let lib = Lib::new();
        let (file, was) = (lib.file(), fs::read(lib.file()).unwrap());
        let revision = lib.supplies()["revision"].clone();
        let outside = std::thread::spawn(move || loop {
            let now = fs::read(&file).unwrap();
            if now != was {
                fs::write(&file, "version: 1\n").unwrap();
                return groups::revision(&now);
            }
        });
        let (status, json) = lib.send("PATCH", "/api/supplies/s4pe01", &json!({ "revision": revision, "state": "arrived" }));
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["revision"], outside.join().unwrap());
    }
}

#[test]
fn a_hand_edit_with_nulls_bare_values_and_unknown_keys_is_read_and_kept() {
    let lib = Lib::new();
    fs::write(lib.file(), "version: 1\nshop: example\nsupplies:\n  - {id: 12, name: 3000, state: null, needs_drying: null, dried: null, later: [1, 2]}\n  - {id: s4wk02, name: Wick}\n").unwrap();
    fs::write(lib.library_yaml(TOOLS), "version: 1\nneeds:\n  - {id: n1, kind: supply, supply: 12, done: true}\n  - {id: n2, kind: supply, supply: null}\n").unwrap();
    let tree = lib.tree(TOOLS);
    assert_eq!(tree["error"], Value::Null);
    assert_eq!(tree["needs"], json!([{ "id": "n1", "kind": "supply", "text": "", "done": false, "supply": "12" }, { "id": "n2", "kind": "supply", "text": "", "done": false }]));
    assert_eq!(lib.supply("12"), json!({ "id": "12", "name": "3000", "state": "ordered", "needs_drying": false, "dried": false }));
    let was = lib.raw();
    assert_eq!(lib.patch(WICK, json!({ "name": "Wick, 3 mm" })).0, 200);
    let now = lib.raw();
    assert_eq!(now["shop"], was["shop"]);
    assert_eq!(now["supplies"][0], was["supplies"][0], "one the write did not touch goes back as it was");
    assert_eq!(lib.patch("12", json!({ "state": "arrived" })).0, 200);
    let one = &lib.raw()["supplies"][0];
    assert_eq!((&one["later"], &one["id"], one["state"].as_str()), (&was["supplies"][0]["later"], &was["supplies"][0]["id"], Some("arrived")));
}

#[test]
fn the_commit_offers_supplies_yaml_once_the_page_changed_it() {
    let lib = Lib::new();
    let offered = || -> Vec<String> {
        let files = lib.send("GET", "/api/commit", &json!({})).1["files"].clone();
        files.as_array().unwrap().iter().filter(|f| f["mine"] == true).map(|f| f["path"].as_str().unwrap().to_string()).collect()
    };
    // Picking a supply writes only the project's file.
    assert_eq!(lib.wait_on(CABLE, json!({ "id": PETG })).0, 201);
    assert_eq!(offered(), ["projects/cable-tidy/library.yaml"]);
    assert_eq!(lib.make(CABLE, "Magnets", false).0, 201);
    assert_eq!(offered(), ["projects/cable-tidy/library.yaml", "supplies.yaml"]);

    let lib2 = Lib::new();
    assert_eq!(lib2.patch(PETG, json!({ "state": "arrived" })).0, 200);
    let status = lib2.send("GET", "/api/commit", &json!({})).1;
    assert_eq!((&status["files"][0]["path"], &status["message"]), (&json!("supplies.yaml"), &json!("Changed the supplies")));
}

#[test]
fn a_need_for_a_supply_moves_to_another_project_with_what_carries_it() {
    let lib = Lib::new();
    let body = json!({
        "from": { "project": HERB, "revision": lib.tree(HERB)["revision"] },
        "group": "g4rs07",
        "to": { "project": CABLE, "revision": lib.tree(CABLE)["revision"], "group": null },
    });
    assert_eq!(lib.send("POST", "/api/move", &body).0, 200);
    assert!(lib.tree(CABLE)["groups"][0]["needs"].as_array().unwrap().iter().any(|n| n["supply"] == PETG));
    // Still named there, so another write keeps it.
    assert_eq!(lib.patch(WICK, json!({ "state": "arrived" })).0, 200);
    assert_ne!(lib.supply(PETG), Value::Null);
}
