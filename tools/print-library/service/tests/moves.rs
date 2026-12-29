//! Moving groups and models (#930): the move route, through
//! `server::handle_with_body` over a fresh copy of the fixture library. The
//! failure-midway case is a unit test in `src/moves.rs`, which can make the
//! second rename fail.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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

    fn file(&self, project: &str) -> PathBuf {
        self.site.main_clone.join("projects").join(project).join(groups::FILE)
    }

    fn read(&self, project: &str) -> Option<Vec<u8>> {
        fs::read(self.file(project)).ok()
    }

    fn yaml(&self, project: &str) -> groups::LibraryFile {
        groups::parse(&fs::read_to_string(self.file(project)).unwrap()).unwrap()
    }

    fn project(&self, id: &str) -> Value {
        let r = handle(&self.site, "GET", "/api/projects", HOST, None);
        assert_eq!(r.status, 200);
        let json: Value = serde_json::from_slice(&r.body).unwrap();
        json["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
    }

    fn revision(&self, project: &str) -> String {
        self.project(project)["tree"]["revision"].as_str().unwrap().to_string()
    }

    fn post(&self, body: Value) -> (u16, Value) {
        let r = handle_with_body(&self.site, "POST", "/api/move", HOST, ORIGIN, body.to_string().as_bytes());
        let json = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()));
        (r.status, json)
    }

    /// Moves `thing` (`("group", id)` or `("model", stem)`) out of `from` to
    /// `group` in `to`, with the revisions read just now.
    fn mv(&self, from: &str, thing: (&str, &str), to: &str, group: Option<&str>) -> (u16, Value) {
        let mut body = json!({
            "from": { "project": from, "revision": self.revision(from) },
            "to": { "project": to, "revision": self.revision(to), "group": group },
        });
        body[thing.0] = thing.1.into();
        self.post(body)
    }
}

/// Every file in the synced model folder and the main clone, by path, with its bytes.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap().filter_map(Result::ok) {
            let p = e.path();
            if e.file_type().unwrap().is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(p.strip_prefix(root).unwrap().to_path_buf(), fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn model<'a>(project: &'a Value, stem: &str) -> Option<&'a Value> {
    project["models"].as_array().unwrap().iter().find(|m| m["path"] == stem)
}

const POT_90: &str = "projects/herb-planter/designs/self-watering/pot-90mm";

#[test]
fn moving_a_model_to_another_group_changes_only_its_placement() {
    let lib = Lib::new();
    let before = lib.yaml("herb-planter");
    let (status, json) = lib.mv("herb-planter", ("model", POT_90), "herb-planter", Some("g4v105"));
    assert_eq!(status, 200, "{json}");
    let after = lib.yaml("herb-planter");
    // Only that entry's `group` differs.
    let mut expected = before.clone();
    expected.models.iter_mut().find(|m| m.path == POT_90).unwrap().group = Some("g4v105".into());
    assert_eq!(after, expected);
    // The answer is the project afresh, the model in its new group.
    assert_eq!(json["projects"].as_array().unwrap().len(), 1);
    assert_eq!(model(&json["projects"][0], POT_90).unwrap()["group"], "g4v105");

    // To the top level: the entry stays, with no group.
    let (status, _) = lib.mv("herb-planter", ("model", POT_90), "herb-planter", None);
    assert_eq!(status, 200);
    assert_eq!(lib.yaml("herb-planter").models.iter().find(|m| m.path == POT_90).unwrap().group, None);
}

#[test]
fn an_unlisted_model_gets_an_entry_when_moved() {
    let lib = Lib::new();
    let (status, _) = lib.mv("phone-stand", ("group", "x"), "phone-stand", None);
    assert_eq!(status, 404, "no such group in a project without a file");
    // Give cable-tidy a group, then move one of its unlisted models into it.
    let body = json!({ "revision": groups::ABSENT, "name": "Clips", "kind": "part" });
    let r = handle_with_body(&lib.site, "POST", "/api/projects/cable-tidy/groups", HOST, ORIGIN, body.to_string().as_bytes());
    let id = serde_json::from_slice::<Value>(&r.body).unwrap()["id"].as_str().unwrap().to_string();
    let (status, json) = lib.mv("cable-tidy", ("model", "projects/cable-tidy/clip-small"), "cable-tidy", Some(&id));
    assert_eq!(status, 200, "{json}");
    assert_eq!(model(&lib.project("cable-tidy"), "projects/cable-tidy/clip-small").unwrap()["group"], id.as_str());
}

#[test]
fn moving_a_group_into_itself_or_below_it_is_refused() {
    let lib = Lib::new();
    let before = lib.read("herb-planter");
    // Self-watering into itself, into its part Pot, and into Pot's variation.
    for dest in ["g4sw01", "g4pt03", "g4v904"] {
        let (status, json) = lib.mv("herb-planter", ("group", "g4sw01"), "herb-planter", Some(dest));
        assert_eq!(status, 422, "{dest}: {json}");
    }
    // Where it already is, too.
    let (status, _) = lib.mv("herb-planter", ("group", "g4pt03"), "herb-planter", Some("g4sw01"));
    assert_eq!(status, 422);
    assert_eq!(lib.read("herb-planter"), before, "nothing was written");
}

#[test]
fn a_group_moves_within_its_project_and_iterations_stay_settled() {
    let lib = Lib::new();
    // The current drip-tray iteration moves to the Plain design.
    let (status, json) = lib.mv("herb-planter", ("group", "g4i211"), "herb-planter", Some("g4pl02"));
    assert_eq!(status, 200, "{json}");
    let f = lib.yaml("herb-planter");
    let g = |id: &str| f.groups.iter().find(|g| g.id == id).unwrap().clone();
    assert_eq!(g("g4i211").parent.as_deref(), Some("g4pl02"));
    assert_eq!(g("g4i211").state.as_deref(), Some("current"), "alone under Plain, it is current");
    assert_eq!(g("g4i110").state.as_deref(), Some("current"), "the one left behind takes over");
    assert_eq!(json["ids"], json!({ "g4i211": "g4i211" }));
}

#[test]
fn a_cross_project_move_carries_the_group_its_descendants_and_their_models() {
    let lib = Lib::new();
    let models_before = snapshot(&lib.site.models);
    let before = lib.yaml("herb-planter");
    // Pot (three variations, a model in each, and a wanted model) to the cable tidy.
    let (status, json) = lib.mv("herb-planter", ("group", "g4pt03"), "cable-tidy", None);
    assert_eq!(status, 200, "{json}");
    let ids = ["g4pt03", "g4v904", "g4v105", "g4v306"];

    // Out of the source, wholly.
    let herb = lib.yaml("herb-planter");
    assert!(herb.groups.iter().all(|g| !ids.contains(&g.id.as_str())));
    assert!(herb.models.iter().all(|m| !m.path.contains("/pot-1") && !m.path.contains("/pot-90")));
    assert_eq!(herb.groups.len(), before.groups.len() - 4);
    assert_eq!(herb.models.len(), before.models.len() - 3);
    // Into the destination, the same records under the same ids, Pot at its top.
    let cable = lib.yaml("cable-tidy");
    for id in ids {
        let was = before.groups.iter().find(|g| g.id == id).unwrap();
        let now = cable.groups.iter().find(|g| g.id == id).unwrap();
        assert_eq!(now.name, was.name);
        assert_eq!(now.parent, if id == "g4pt03" { None } else { was.parent.clone() });
    }
    assert_eq!(cable.models.len(), 3);
    assert!(cable.models.iter().any(|m| m.path == POT_90 && m.group.as_deref() == Some("g4v904")));

    // The scan agrees: the pots are cable-tidy's models now, not herb-planter's.
    let (herb, cable) = (lib.project("herb-planter"), lib.project("cable-tidy"));
    assert!(model(&herb, POT_90).is_none());
    assert_eq!(model(&cable, POT_90).unwrap()["group"], "g4v904");
    assert_eq!(cable["counts"]["models"], 3 + 3);
    // Both files are whole and both read.
    assert!(herb["tree"]["error"].is_null() && cable["tree"]["error"].is_null());
    // The answer carries both projects, afresh.
    let ps: Vec<_> = json["projects"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ps, ["herb-planter", "cable-tidy"]);
    // No model file moved.
    assert_eq!(snapshot(&lib.site.models), models_before);

    // And back again, into the Self-watering design it came from.
    let (status, _) = lib.mv("cable-tidy", ("group", "g4pt03"), "herb-planter", Some("g4sw01"));
    assert_eq!(status, 200);
    assert_eq!(model(&lib.project("herb-planter"), POT_90).unwrap()["group"], "g4v904");
    assert!(lib.yaml("cable-tidy").groups.is_empty());
}

#[test]
fn a_clashing_id_is_replaced_in_the_destination() {
    let lib = Lib::new();
    // Make cable-tidy's file hold a group with Pot's id.
    fs::write(lib.file("cable-tidy"), "version: 1\ngroups:\n  - {id: g4pt03, name: Clips, kind: part}\n").unwrap();
    let (status, json) = lib.mv("herb-planter", ("group", "g4pt03"), "cable-tidy", Some("g4pt03"));
    assert_eq!(status, 200, "{json}");
    let fresh = json["ids"]["g4pt03"].as_str().unwrap();
    assert_ne!(fresh, "g4pt03");
    let cable = lib.yaml("cable-tidy");
    let pot = cable.groups.iter().find(|g| g.id == fresh).unwrap();
    assert_eq!((pot.name.as_str(), pot.parent.as_deref()), ("Pot", Some("g4pt03")));
    // Its children follow the new id.
    assert!(cable.groups.iter().filter(|g| g.parent.as_deref() == Some(fresh)).count() == 3);
}

#[test]
fn a_model_moved_to_another_project_belongs_there_and_back_home_at_the_top() {
    let lib = Lib::new();
    let models_before = snapshot(&lib.site.models);
    let stem = "projects/cable-tidy/clip-small";
    let (status, _) = lib.mv("cable-tidy", ("model", stem), "herb-planter", Some("g4pl02"));
    assert_eq!(status, 200);
    assert!(model(&lib.project("cable-tidy"), stem).is_none());
    assert_eq!(model(&lib.project("herb-planter"), stem).unwrap()["group"], "g4pl02");
    // Its old project no longer offers it to move.
    let (status, _) = lib.mv("cable-tidy", ("model", stem), "cable-tidy", None);
    assert_eq!(status, 422);
    // Home again, at the top: listed there with no group.
    let (status, _) = lib.mv("herb-planter", ("model", stem), "cable-tidy", None);
    assert_eq!(status, 200);
    assert!(model(&lib.project("cable-tidy"), stem).unwrap()["group"].is_null());
    assert!(lib.yaml("herb-planter").models.iter().all(|m| m.path != stem));
    assert_eq!(snapshot(&lib.site.models), models_before);
}

#[test]
fn a_stale_revision_on_either_side_writes_nothing() {
    let lib = Lib::new();
    let (herb, cable) = (lib.read("herb-planter"), lib.read("cable-tidy"));
    let body = json!({
        "from": { "project": "herb-planter", "revision": lib.revision("herb-planter") },
        "group": "g4pt03",
        "to": { "project": "cable-tidy", "revision": "0000000000000000-1", "group": null },
    });
    assert_eq!(lib.post(body).0, 409);
    let body = json!({
        "from": { "project": "herb-planter", "revision": "0000000000000000-1" },
        "group": "g4pt03",
        "to": { "project": "cable-tidy", "revision": groups::ABSENT, "group": null },
    });
    assert_eq!(lib.post(body).0, 409);
    assert_eq!((lib.read("herb-planter"), lib.read("cable-tidy")), (herb, cable));
}

#[test]
fn bad_move_requests_are_refused() {
    let lib = Lib::new();
    let rev = lib.revision("herb-planter");
    let cases = [
        (json!({ "from": { "project": "herb-planter", "revision": rev }, "to": { "project": "herb-planter", "group": null } }), 422),
        (json!({ "from": { "project": "nowhere", "revision": rev }, "group": "g4pt03", "to": { "project": "herb-planter", "group": null } }), 404),
        (json!({ "from": { "project": "herb-planter", "revision": rev }, "group": "g4pt03", "to": { "project": "cable-tidy", "group": null } }), 422),
        (json!({ "from": { "project": "herb-planter", "revision": rev }, "group": "g4pt03", "to": { "project": "herb-planter", "group": "nope" } }), 404),
        (json!({ "from": { "project": "../x", "revision": rev }, "group": "g4pt03", "to": { "project": "herb-planter", "group": null } }), 404),
    ];
    for (body, status) in cases {
        assert_eq!(lib.post(body.clone()).0, status, "{body}");
    }
    let r = handle_with_body(&lib.site, "POST", "/api/move", HOST, Some("http://evil.example"), b"{}");
    assert_eq!(r.status, 403);
    assert_eq!(handle(&lib.site, "GET", "/api/move", HOST, None).status, 405);
}

#[test]
fn a_wanted_model_moves_within_its_project_and_to_another() {
    let lib = Lib::new();
    let before = lib.yaml("herb-planter");
    // The wick clip, wanted in Wick holder, to the Reservoir part.
    let (status, json) = lib.mv("herb-planter", ("wanted", "w4wc13"), "herb-planter", Some("g4rs07"));
    assert_eq!(status, 200, "{json}");
    let mut expected = before.clone();
    expected.wanted.iter_mut().find(|w| w.id == "w4wc13").unwrap().group = Some("g4rs07".into());
    assert_eq!(lib.yaml("herb-planter"), expected, "only its group changed");
    // Where it already is: refused, nothing written.
    let (status, _) = lib.mv("herb-planter", ("wanted", "w4wc13"), "herb-planter", Some("g4rs07"));
    assert_eq!(status, 422);

    // To another project whose file already uses its id: carried, a fresh id.
    fs::write(lib.file("cable-tidy"), "version: 1\ngroups:\n  - {id: w4wc13, name: Clips, kind: part}\n").unwrap();
    let (status, json) = lib.mv("herb-planter", ("wanted", "w4wc13"), "cable-tidy", Some("w4wc13"));
    assert_eq!(status, 200, "{json}");
    let fresh = json["ids"]["w4wc13"].as_str().unwrap();
    assert_ne!(fresh, "w4wc13");
    assert!(lib.yaml("herb-planter").wanted.is_empty());
    let cable = lib.yaml("cable-tidy");
    let w = cable.wanted.iter().find(|w| w.id == fresh).unwrap();
    assert_eq!((w.name.as_str(), w.source.as_deref(), w.group.as_deref()), ("Wick clip", Some("https://example.com/wick-clip"), Some("w4wc13")));
    // The scan shows it there.
    assert_eq!(lib.project("cable-tidy")["tree"]["wanted"][0]["id"], fresh);

    // One that is not there.
    let (status, _) = lib.mv("herb-planter", ("wanted", "nope"), "herb-planter", None);
    assert_eq!(status, 422);
}

#[test]
fn a_loose_model_moves_into_a_projects_group_and_is_no_longer_loose() {
    let lib = Lib::new();
    let models_before = snapshot(&lib.site.models);
    let stem = "misc/calibration/cube-20mm";
    let loose = |lib: &Lib| -> Vec<String> {
        let r = handle(&lib.site, "GET", "/api/projects", HOST, None);
        let json: Value = serde_json::from_slice(&r.body).unwrap();
        json["loose"].as_array().unwrap().iter().flat_map(|f| f["models"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap().to_string())).collect()
    };
    assert!(loose(&lib).contains(&stem.to_string()));
    let herb_rev = lib.revision("herb-planter");
    let (status, json) = lib.post(json!({ "model": stem, "to": { "project": "herb-planter", "revision": herb_rev, "group": "g4pl02" } }));
    assert_eq!(status, 200, "{json}");
    assert_eq!(json["projects"].as_array().unwrap().len(), 1);
    assert_eq!(model(&lib.project("herb-planter"), stem).unwrap()["group"], "g4pl02");
    assert!(!loose(&lib).contains(&stem.to_string()));
    assert_eq!(snapshot(&lib.site.models), models_before, "the file never moves");

    // A model in a project names its project; without one it is refused.
    let rev = lib.revision("herb-planter");
    let (status, _) = lib.post(json!({ "model": POT_90, "to": { "project": "herb-planter", "revision": rev, "group": null } }));
    assert_eq!(status, 422);
    // A model in a `projects/<x>` folder with no write-up is loose too.
    let rev = lib.revision("cable-tidy");
    let (status, json) = lib.post(json!({ "model": "projects/retired-hook/hook-old", "to": { "project": "cable-tidy", "revision": rev, "group": null } }));
    assert_eq!(status, 200, "{json}");
    assert!(model(&lib.project("cable-tidy"), "projects/retired-hook/hook-old").is_some());
}

#[test]
fn a_stem_that_leaves_the_synced_folder_is_refused_and_never_listed() {
    let lib = Lib::new();
    // A model file outside the synced folder, beside it.
    let outside = lib.site.models.parent().unwrap().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.stl"), "solid x\nendsolid x\n").unwrap();
    let before = fs::read(lib.file("cable-tidy")).ok();

    // The move route refuses every such stem and writes nothing.
    for stem in ["../outside/secret", "/etc/hosts", "projects/cable-tidy/./clip-small", "projects/a\u{0}b"] {
        let rev = lib.revision("cable-tidy");
        let (status, json) = lib.post(json!({ "model": stem, "to": { "project": "cable-tidy", "revision": rev, "group": null } }));
        assert_eq!(status, 422, "{stem:?}: {json}");
    }
    assert_eq!(fs::read(lib.file("cable-tidy")).ok(), before);

    // A hand-edited file listing one: the scan ignores it.
    fs::write(lib.file("cable-tidy"), "version: 1\nmodels:\n  - path: ../outside/secret\n    group: null\n").unwrap();
    let all = handle(&lib.site, "GET", "/api/projects", HOST, None);
    assert_eq!(all.status, 200);
    let text = String::from_utf8(all.body).unwrap();
    let at = text.find("secret").map(|i| &text[i.saturating_sub(300)..(i + 80).min(text.len())]);
    assert!(at.is_none(), "an outside file was listed: {at:?}");
    assert!(model(&lib.project("cable-tidy"), "../outside/secret").is_none());
}

#[cfg(unix)]
#[test]
fn a_listed_stem_through_a_symlink_that_leaves_the_synced_folder_is_never_listed() {
    let lib = Lib::new();
    let outside = lib.site.models.parent().unwrap().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.stl"), "solid x\nendsolid x\n").unwrap();
    // A folder inside the synced folder that is a symlink to one outside it,
    // and a model file that is a symlink to a file outside it.
    std::os::unix::fs::symlink(&outside, lib.site.models.join("linked")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.stl"), lib.site.models.join("misc/calibration/alias.stl")).unwrap();
    fs::write(lib.file("cable-tidy"), "version: 1\nmodels:\n  - path: linked/secret\n    group: null\n  - path: misc/calibration/alias\n    group: null\n").unwrap();

    let all = handle(&lib.site, "GET", "/api/projects", HOST, None);
    assert_eq!(all.status, 200);
    let json: Value = serde_json::from_slice(&all.body).unwrap();
    let cable = lib.project("cable-tidy");
    for stem in ["linked/secret", "misc/calibration/alias"] {
        assert!(model(&cable, stem).is_none(), "{stem} was listed");
    }
    let listed: Vec<&str> = json["projects"].as_array().unwrap().iter().flat_map(|p| p["models"].as_array().unwrap()).chain(json["loose"].as_array().unwrap().iter().flat_map(|f| f["models"].as_array().unwrap())).map(|m| m["path"].as_str().unwrap()).collect();
    assert!(!listed.iter().any(|p| p.contains("secret") || p.contains("alias")), "{listed:?}");
}
