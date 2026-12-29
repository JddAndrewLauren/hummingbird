//! The download inbox (`crate::inbox`), through `server::handle_with_body`:
//! what is listed, where Keep files a download, and that no refusal or
//! failure loses a file.

use std::fs;
use std::path::PathBuf;

use print_library::config::Config;
use print_library::files::revision;
use print_library::fixture;
use print_library::gather::{gather, Mode};
use print_library::server::{handle_with_body, Reply, Site};
use serde_json::{json, Value};

const HOST: &str = "127.0.0.1:4926";
const GRILLE: &str = "120mm+fan+grille.3mf";
const COPY: &str = "120mm+fan+grille (1).3mf";

struct Fx {
    _dir: tempfile::TempDir,
    site: Site,
    inbox: PathBuf,
}

impl Fx {
    fn new() -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
        let inbox = built.inbox.clone();
        let site = Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page: dir.path().join("no-page"), port: 4926, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) };
        Fx { _dir: dir, site, inbox }
    }

    fn get(&self, url: &str) -> Reply {
        handle_with_body(&self.site, "GET", url, Some(HOST), None, b"")
    }

    fn post(&self, url: &str, body: Value) -> Reply {
        handle_with_body(&self.site, "POST", url, Some(HOST), Some("http://127.0.0.1:4926"), body.to_string().as_bytes())
    }

    fn list(&self) -> Value {
        json_of(&self.get("/api/inbox"))
    }

    fn item(&self, file: &str) -> Value {
        self.list()["items"].as_array().unwrap().iter().find(|i| i["file"] == file).unwrap_or_else(|| panic!("no {file}")).clone()
    }

    fn keep(&self, file: &str, more: Value) -> Reply {
        let mut body = json!({ "file": file, "revision": self.item(file)["revision"], "date": "2026-12-17" });
        for (k, v) in more.as_object().unwrap() {
            body[k] = v.clone();
        }
        self.post("/api/inbox/keep", body)
    }

    fn readme(&self, rel: &str) -> String {
        fs::read_to_string(self.site.main_clone.join(rel)).unwrap()
    }
}

fn json_of(r: &Reply) -> Value {
    serde_json::from_slice(&r.body).unwrap_or_else(|_| panic!("{} {}", r.status, String::from_utf8_lossy(&r.body)))
}

#[test]
fn the_list_says_what_each_download_is() {
    let fx = Fx::new();
    let list = fx.list();
    assert_eq!(list["items"].as_array().unwrap().len(), 3);
    assert_eq!(list["others"], json!(["drawer_divider_set.zip"]));

    let grille = fx.item(GRILLE);
    assert_eq!(grille["title"], "120mm fan grille");
    assert_eq!(grille["designer"], "Quill & Bracket");
    assert_eq!(grille["license"], "BY-NC");
    assert_eq!(grille["profile"], "0.2mm layer, 3 walls");
    assert_eq!(grille["copies"], json!([COPY]));
    assert_eq!(grille["picture"], true);
    assert_eq!(grille["kept"], Value::Null);
    assert_eq!(grille["search"], "https://makerworld.com/en/search/models?keyword=120mm%20fan%20grille%20Quill%20%26%20Bracket");

    let clip = fx.item("bag_clip.stl");
    assert_eq!((&clip["title"], &clip["search"]), (&json!("bag clip"), &Value::Null));
    assert_eq!(fx.item("clip small download.stl")["kept"], "projects/cable-tidy/clip-small.stl");
}

#[test]
fn keep_files_a_download_and_empties_its_place_in_the_inbox() {
    let fx = Fx::new();
    let bytes = fs::read(fx.inbox.join(GRILLE)).unwrap();
    let r = fx.keep(GRILLE, json!({}));
    assert_eq!(r.status, 201, "{}", String::from_utf8_lossy(&r.body));
    let kept = json_of(&r);
    assert_eq!(kept["model"], "models/downloaded/120mm-fan-grille/120mm-fan-grille");
    assert_eq!(kept["left"], json!([]));

    assert_eq!(fs::read(fx.site.models.join("models/downloaded/120mm-fan-grille/120mm-fan-grille.3mf")).unwrap(), bytes);
    let readme = fx.readme(kept["readme"].as_str().unwrap());
    for part in ["# 120mm fan grille\n", "Quill & Bracket, BY-NC", "kept 2026-12-17, downloaded as `120mm+fan+grille.3mf`", "keyword=120mm%20fan", "0.2mm layer, 3 walls", "## Print settings", "## Log"] {
        assert!(readme.contains(part), "missing {part:?} in\n{readme}");
    }
    assert!(!fx.inbox.join(GRILLE).exists() && !fx.inbox.join(COPY).exists());

    // It is in the library, and its README is the commit button's to commit.
    let library = json_of(&fx.get("/api/projects"));
    assert!(library["loose"].as_array().unwrap().iter().any(|f| f["path"] == "models/downloaded/120mm-fan-grille"));
    let commit = json_of(&fx.get("/api/commit"));
    assert_eq!(commit["files"][0]["path"], "models/downloaded/120mm-fan-grille/README.md");
    assert_eq!(commit["files"][0]["mine"], true);
}

#[test]
fn keep_takes_a_title_a_link_and_a_project() {
    let fx = Fx::new();
    let r = fx.keep("bag_clip.stl", json!({ "title": "Bag clip, long", "source": " https://example.invalid/models/7 ", "project": "cable-tidy" }));
    assert_eq!(r.status, 201, "{}", String::from_utf8_lossy(&r.body));
    let kept = json_of(&r);
    assert_eq!(kept["model"], "projects/cable-tidy/models/bag-clip-long/bag-clip-long");
    assert!(fx.readme(kept["readme"].as_str().unwrap()).contains("- **Source:** <https://example.invalid/models/7>\n"));
    let library = json_of(&fx.get("/api/projects"));
    let project = library["projects"].as_array().unwrap().iter().find(|p| p["id"] == "cable-tidy").unwrap();
    assert!(project["models"].as_array().unwrap().iter().any(|m| m["path"] == kept["model"]));
}

/// Keep into a project that has needs (#953) leaves its `library.yaml` alone,
/// so a need write based on what the page drew before it still lands.
#[test]
fn keep_leaves_the_projects_needs_and_their_revision_alone() {
    let fx = Fx::new();
    let yaml = fx.site.main_clone.join("projects/herb-planter/library.yaml");
    let text = fs::read_to_string(&yaml).unwrap() + "from_a_newer_version: kept\n";
    fs::write(&yaml, &text).unwrap();
    let herb = || json_of(&fx.get("/api/projects"))["projects"].as_array().unwrap().iter().find(|p| p["id"] == "herb-planter").unwrap().clone();
    let drawn = herb()["tree"].clone();
    assert!(!drawn["needs"].as_array().unwrap().is_empty());

    let kept = json_of(&fx.keep("bag_clip.stl", json!({ "project": "herb-planter" })));
    let model = kept["model"].as_str().unwrap();
    assert_eq!(fs::read_to_string(&yaml).unwrap(), text);
    assert_eq!(herb()["tree"]["needs"], drawn["needs"]);

    let r = fx.post("/api/projects/herb-planter/needs", json!({ "revision": drawn["revision"], "model": model, "text": "Measure the bag" }));
    assert_eq!(r.status, 201, "{}", String::from_utf8_lossy(&r.body));
    let project = herb();
    let clip = project["models"].as_array().unwrap().iter().find(|m| m["path"] == model).unwrap();
    assert_eq!(clip["needs"][0]["text"], "Measure the bag");
    assert_eq!(project["tree"]["needs"], drawn["needs"]);
    assert!(fs::read_to_string(&yaml).unwrap().contains("from_a_newer_version: kept"));

    // The commit offers both writes, under their own names.
    let commit = json_of(&fx.get("/api/commit"));
    let files: Vec<&str> = commit["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert!(files.contains(&"projects/herb-planter/library.yaml") && files.contains(&kept["readme"].as_str().unwrap()), "{files:?}");
}

#[test]
fn keep_never_uses_an_existing_folder() {
    let fx = Fx::new();
    // One taken in the notebook only, one in the synced folder only.
    fs::create_dir_all(fx.site.main_clone.join("models/downloaded/Bag-Clip")).unwrap();
    fs::create_dir_all(fx.site.models.join("models/downloaded/bag-clip-2")).unwrap();
    let kept = json_of(&fx.keep("bag_clip.stl", json!({})));
    assert_eq!(kept["model"], "models/downloaded/bag-clip-3/bag-clip-3");
}

#[test]
fn a_changed_or_missing_file_is_refused_and_nothing_is_written() {
    let fx = Fx::new();
    let old = fx.item("bag_clip.stl")["revision"].clone();
    fs::write(fx.inbox.join("bag_clip.stl"), "another download entirely").unwrap();
    let (outside, zip) = ("../models/projects/cable-tidy/base-plate.stl", "drawer_divider_set.zip");
    let of = |name: &str| revision(&fs::read(fx.inbox.join(name)).unwrap());
    for (route, body) in [
        ("/api/inbox/keep", json!({ "file": "bag_clip.stl", "revision": old, "date": "2026-12-17" })),
        ("/api/inbox/skip", json!({ "file": "bag_clip.stl", "revision": old })),
        ("/api/inbox/keep", json!({ "file": "gone.stl", "revision": old, "date": "2026-12-17" })),
        // Named with their own revisions, so only the name can refuse them.
        ("/api/inbox/keep", json!({ "file": outside, "revision": of(outside), "date": "2026-12-17" })),
        ("/api/inbox/skip", json!({ "file": outside, "revision": of(outside) })),
        ("/api/inbox/skip", json!({ "file": zip, "revision": of(zip) })),
    ] {
        assert_eq!(fx.post(route, body.clone()).status, 409, "{route} {body}");
    }
    assert_eq!(fs::read_to_string(fx.inbox.join("bag_clip.stl")).unwrap(), "another download entirely");
    assert!(fx.inbox.join(outside).exists() && fx.inbox.join(zip).exists());
    assert!(!fx.site.models.join("models").exists());
    assert!(!fx.site.main_clone.join("models").exists());
}

#[test]
fn a_wrong_request_is_refused() {
    let fx = Fx::new();
    for more in [json!({ "source": "javascript:alert(1)" }), json!({ "project": "no-such" }), json!({ "project": "../kb" }), json!({ "date": "today" }), json!({ "extra": 1 })] {
        assert_eq!(fx.keep("bag_clip.stl", more.clone()).status, 422, "{more}");
    }
    assert!(fx.inbox.join("bag_clip.stl").exists());
}

#[test]
fn half_a_file_is_listed_with_its_problem_and_not_kept() {
    let fx = Fx::new();
    let whole = fs::read(fx.inbox.join(GRILLE)).unwrap();
    let stl = fs::read(fx.inbox.join("bag_clip.stl")).unwrap();
    for (name, bytes) in [("half.3mf", &whole[..whole.len() / 2]), ("half.stl", &stl[..stl.len() / 2]), ("empty.stl", &[][..])] {
        fs::write(fx.inbox.join(name), bytes).unwrap();
        assert!(fx.item(name)["problem"].as_str().unwrap().contains("still be downloading"));
        assert_eq!(fx.keep(name, json!({})).status, 422);
        assert!(fx.inbox.join(name).exists());
    }
}

#[test]
fn a_failed_readme_takes_the_model_back_out_and_leaves_the_inbox() {
    let fx = Fx::new();
    // The folder is free when Keep looks, but nothing can be made in it.
    let parent = fx.site.main_clone.join("models/downloaded");
    fs::create_dir_all(&parent).unwrap();
    let set = |readonly: bool| {
        let mut p = fs::metadata(&parent).unwrap().permissions();
        p.set_readonly(readonly);
        fs::set_permissions(&parent, p).unwrap();
    };
    set(true);
    let blocked = fs::write(parent.join("probe"), "").is_err();
    let r = fx.keep("bag_clip.stl", json!({}));
    #[allow(clippy::permissions_set_readonly_false)]
    set(false);
    if !blocked {
        return; // Running as root: the folder cannot be made read-only.
    }
    assert_eq!(r.status, 500);
    assert!(fx.inbox.join("bag_clip.stl").exists());
    assert!(!fx.site.models.join("models/downloaded/bag-clip").exists());
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_library_is_not_written_through() {
    let fx = Fx::new();
    let outside = fx.inbox.parent().unwrap().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(fx.site.models.join("models")).unwrap();
    std::os::unix::fs::symlink(&outside, fx.site.models.join("models/downloaded")).unwrap();
    assert_eq!(fx.keep("bag_clip.stl", json!({})).status, 422);
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    assert!(fx.inbox.join("bag_clip.stl").exists());
}

#[test]
fn skip_sets_a_download_and_its_copies_aside() {
    let fx = Fx::new();
    fs::create_dir_all(fx.inbox.join("skipped")).unwrap();
    fs::write(fx.inbox.join("skipped").join(GRILLE), "an earlier one").unwrap();
    let revision = fx.item(GRILLE)["revision"].clone();
    assert_eq!(fx.post("/api/inbox/skip", json!({ "file": GRILLE, "revision": revision })).status, 200);
    assert_eq!(fx.list()["items"].as_array().unwrap().len(), 2);
    let mut aside: Vec<String> = fs::read_dir(fx.inbox.join("skipped")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    aside.sort();
    assert_eq!(aside, ["120mm+fan+grille (1).3mf", "120mm+fan+grille (2).3mf", "120mm+fan+grille.3mf"]);
    assert_eq!(fs::read_to_string(fx.inbox.join("skipped").join(GRILLE)).unwrap(), "an earlier one");
}

#[test]
fn keep_avoids_a_name_waiting_in_another_checkout() {
    let fx = Fx::new();
    let download = fs::read(fx.inbox.join("bag_clip.stl")).unwrap();
    let other = fx.site.checkouts.join("other");
    fs::create_dir_all(other.join(".git")).unwrap();
    fs::create_dir_all(other.join("models/downloaded/bag-clip")).unwrap();
    fs::write(other.join("models/downloaded/bag-clip/bag-clip.stl"), "a newer model, not gathered yet").unwrap();

    let kept = json_of(&fx.keep("bag_clip.stl", json!({})));
    assert_eq!(kept["model"], "models/downloaded/bag-clip-2/bag-clip-2");
    assert!(!fx.inbox.join("bag_clip.stl").exists() && !fx.inbox.join("skipped").exists());

    let config = Config { main_clone: fx.site.main_clone.clone(), checkouts: fx.site.checkouts.clone(), models: fx.site.models.clone(), port: None, project_template: None, inbox: None };
    gather(&config, Mode::Copy).unwrap();
    assert_eq!(fs::read(fx.site.models.join("models/downloaded/bag-clip-2/bag-clip-2.stl")).unwrap(), download);
}

#[test]
fn skip_never_replaces_a_name_the_disk_treats_as_the_same() {
    let fx = Fx::new();
    fs::create_dir_all(fx.inbox.join("skipped")).unwrap();
    // One name, composed and decomposed: one file on a Mac, two on Linux.
    fs::write(fx.inbox.join("skipped/caf\u{e9}.stl"), "an earlier one").unwrap();
    fs::copy(fx.inbox.join("bag_clip.stl"), fx.inbox.join("cafe\u{301}.stl")).unwrap();
    fs::remove_file(fx.inbox.join("bag_clip.stl")).unwrap();
    let item = fx.list()["items"].as_array().unwrap().iter().find(|i| i["file"].as_str().unwrap().starts_with("caf")).unwrap().clone();
    assert_eq!(fx.post("/api/inbox/skip", json!({ "file": item["file"], "revision": item["revision"] })).status, 200);
    assert_eq!(fs::read_dir(fx.inbox.join("skipped")).unwrap().count(), 2);
    assert_eq!(fs::read_to_string(fx.inbox.join("skipped/caf\u{e9}.stl")).unwrap(), "an earlier one");
}

#[test]
fn pictures_come_from_3mfs_only_and_stay_confined() {
    let fx = Fx::new();
    let r = fx.get("/api/inbox/picture/120mm%2Bfan%2Bgrille.3mf");
    assert_eq!((r.status, r.content_type), (200, "image/png"));
    fs::copy(fx.inbox.join(GRILLE), fx.inbox.join("../outside.3mf")).unwrap();
    for bad in ["bag_clip.stl", "drawer_divider_set.zip", "..%2Foutside.3mf", "gone.3mf"] {
        assert_eq!(fx.get(&format!("/api/inbox/picture/{bad}")).status, 404, "{bad}");
    }
    let model = json_of(&fx.keep(GRILLE, json!({})))["model"].as_str().unwrap().to_string();
    assert_eq!(fx.get(&format!("/api/picture/{model}.3mf")).content_type, "image/png");
    assert_eq!(fx.get("/api/picture/../inbox/x.3mf").status, 403);
}

#[test]
fn with_no_inbox_configured_there_is_none() {
    let mut fx = Fx::new();
    fx.site.inbox = None;
    assert_eq!(fx.list(), Value::Null);
    assert_eq!(fx.post("/api/inbox/skip", json!({ "file": "a.stl", "revision": "x" })).status, 404);
}

#[test]
fn a_write_from_another_origin_is_refused() {
    let fx = Fx::new();
    let r = handle_with_body(&fx.site, "POST", "/api/inbox/skip", Some(HOST), Some("https://evil.example"), b"{}");
    assert_eq!(r.status, 403);
}
