//! The write routes (#931) through `server::handle_with_body`, over a fresh
//! copy of the fixture library: a field edit rewrites only its own part of
//! the write-up, a write against a file that changed on disk is refused and
//! writes nothing, the raw editor takes write-ups and notes only, and New
//! makes a folder from the notebook's template without ever reusing one.

use std::fs;
use std::path::Path;

use print_library::fixture;
use print_library::server::{handle, handle_with_body, Reply, Site, MAX_BODY};
use serde_json::{json, Value};

const PORT: u16 = 4926;
const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

fn site() -> (tempfile::TempDir, Site) {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let page = dir.path().join("page");
    let site = Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page, port: PORT, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) };
    (dir, site)
}

fn send(site: &Site, method: &str, url: &str, body: Value) -> Reply {
    handle_with_body(site, method, url, HOST, ORIGIN, body.to_string().as_bytes())
}

fn json_of(r: &Reply) -> Value {
    serde_json::from_slice(&r.body).unwrap_or_else(|_| panic!("not JSON: {}", String::from_utf8_lossy(&r.body)))
}

fn project(site: &Site, id: &str) -> Value {
    let r = handle(site, "GET", "/api/projects", HOST, None);
    json_of(&r)["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).cloned().unwrap_or(Value::Null)
}

fn writeup(site: &Site, id: &str) -> String {
    fs::read_to_string(site.main_clone.join("projects").join(id).join("README.md")).unwrap()
}

/// The lines of `a` and `b` that differ, side by side; the counts must match.
fn changed(a: &str, b: &str) -> Vec<(String, String)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split_inclusive('\n').collect(), b.split_inclusive('\n').collect());
    assert_eq!(a.len(), b.len());
    a.iter().zip(&b).filter(|(x, y)| x != y).map(|(x, y)| (x.to_string(), y.to_string())).collect()
}

fn patch(site: &Site, id: &str, field: &str, value: Value) -> Reply {
    let revision = project(site, id)["revision"].clone();
    send(site, "PATCH", &format!("/api/writeup/{id}"), json!({ "revision": revision, "field": field, "value": value }))
}

#[test]
fn changing_the_status_rewrites_one_front_matter_line_and_nothing_else() {
    let (_d, site) = site();
    let before = writeup(&site, "herb-planter");
    let r = patch(&site, "herb-planter", "status", json!("printing"));
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let after = writeup(&site, "herb-planter");
    assert_eq!(changed(&before, &after), [("status: designing\n".to_string(), "status: printing\n".to_string())]);
    assert_eq!(json_of(&r)["text"], after);
    assert_eq!(project(&site, "herb-planter")["status"], "printing");
}

#[test]
fn editing_the_description_or_the_next_step_leaves_the_other_sections_byte_identical() {
    let (_d, site) = site();
    let before = writeup(&site, "herb-planter");
    assert_eq!(patch(&site, "herb-planter", "next_step", json!("Leave the 110 mm pot on the sill.\n\nCheck it on Sunday.")).status, 200);
    let after = writeup(&site, "herb-planter");
    assert_eq!(
        after,
        before.replace(
            "Print the 110 mm pot in PETG and leave it on the sill for a week with basil.\n",
            "Leave the 110 mm pot on the sill.\n\nCheck it on Sunday.\n"
        )
    );
    let p = project(&site, "herb-planter");
    assert_eq!(p["next_step"], "Leave the 110 mm pot on the sill.\n\nCheck it on Sunday.");

    let before = after;
    assert_eq!(patch(&site, "herb-planter", "description", json!("A planter that waters itself.")).status, 200);
    let after = writeup(&site, "herb-planter");
    let (head, rest) = before.split_once("## Goal").unwrap();
    let (new_head, new_rest) = after.split_once("## Goal").unwrap();
    assert_eq!(rest, new_rest, "every section from Goal on is byte-identical");
    assert_eq!(changed(head, new_head).len(), 1);
    assert_eq!(project(&site, "herb-planter")["description"], "A planter that waters itself.");
}

#[test]
fn a_title_and_tags_edit_reach_the_scan() {
    let (_d, site) = site();
    assert_eq!(patch(&site, "tool-wall", "title", json!("Bench pegboard")).status, 200);
    assert_eq!(patch(&site, "tool-wall", "tags", json!(["workshop", "hooks"])).status, 200);
    let p = project(&site, "tool-wall");
    assert_eq!((p["title"].as_str(), p["tags"].clone()), (Some("Bench pegboard"), json!(["workshop", "hooks"])));
}

#[test]
fn the_writeup_with_no_front_matter_gets_a_status() {
    let (_d, site) = site();
    let before = writeup(&site, "drawer-labels");
    assert_eq!(patch(&site, "drawer-labels", "status", json!("idea")).status, 200);
    assert_eq!(writeup(&site, "drawer-labels"), format!("---\nstatus: idea\n---\n{before}"));
}

#[test]
fn a_refused_edit_writes_nothing_and_says_why() {
    let (_d, site) = site();
    // The lamp shade's front matter is never closed: no new key can go in.
    let before = writeup(&site, "lamp-shade");
    let r = patch(&site, "lamp-shade", "next_step", json!("## Not a step"));
    assert_eq!(r.status, 422);
    assert_eq!(patch(&site, "lamp-shade", "status", json!("someday")).status, 422);
    assert_eq!(writeup(&site, "lamp-shade"), before);
    assert_eq!(patch(&site, "lamp-shade", "field-that-is-not", json!("x")).status, 422);
    assert_eq!(patch(&site, "no-such-project", "status", json!("idea")).status, 404);
    assert_eq!(patch(&site, "..", "status", json!("idea")).status, 404);
}

#[test]
fn a_write_against_a_writeup_that_changed_on_disk_is_refused_and_nothing_is_written() {
    let (_d, site) = site();
    let revision = project(&site, "cable-tidy")["revision"].clone();
    let path = site.main_clone.join("projects/cable-tidy/README.md");
    let by_hand = writeup(&site, "cable-tidy").replace("Clips that hold", "Clips that keep");
    fs::write(&path, &by_hand).unwrap();

    let r = send(&site, "PATCH", "/api/writeup/cable-tidy", json!({ "revision": revision, "field": "status", "value": "done" }));
    assert_eq!(r.status, 409);
    let body = json_of(&r);
    assert_eq!(body["text"], by_hand, "the refusal carries the file as it is now");
    assert!(body["error"].as_str().unwrap().contains("changed on disk"));
    assert_eq!(fs::read_to_string(&path).unwrap(), by_hand, "nothing was written");

    // The raw editor is held to the same rule.
    let r = send(&site, "PUT", "/api/source/projects/cable-tidy/README.md", json!({ "revision": revision, "text": "# Gone\n" }));
    assert_eq!(r.status, 409);
    assert_eq!(fs::read_to_string(&path).unwrap(), by_hand);
    // No temporary file is left in the folder.
    let names: Vec<String> = fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
}

#[test]
fn the_raw_editor_reads_and_writes_a_note() {
    let (_d, site) = site();
    let url = "/api/source/kb/materials/petg.md";
    let r = handle(&site, "GET", url, HOST, None);
    assert_eq!(r.status, 200);
    let read = json_of(&r);
    assert_eq!(read["editable"], true);
    let text = format!("{}\nOne more line.\n", read["text"].as_str().unwrap());
    let r = send(&site, "PUT", url, json!({ "revision": read["revision"], "text": text }));
    assert_eq!(r.status, 200);
    assert_eq!(fs::read_to_string(site.main_clone.join("kb/materials/petg.md")).unwrap(), text);
    // The doc route serves the new text.
    let r = handle(&site, "GET", "/api/doc/kb/materials/petg.md", HOST, None);
    assert_eq!(String::from_utf8(r.body).unwrap(), text);
}

#[test]
fn the_raw_editor_takes_writeups_and_notes_only_and_stays_in_the_clone() {
    let (_d, site) = site();
    // The template reads but is not editable here.
    let r = handle(&site, "GET", "/api/source/templates/project.md", HOST, None);
    assert_eq!((r.status, json_of(&r)["editable"].clone()), (200, json!(false)));
    let r = send(&site, "PUT", "/api/source/templates/project.md", json!({ "revision": "x", "text": "x" }));
    assert_eq!(r.status, 403);
    for bad in ["/api/source/../outside.md", "/api/source/%2e%2e/outside.md", "/api/source/.git/config", "/api/source/projects/herb-planter/params.py"] {
        let r = send(&site, "PUT", bad, json!({ "revision": "x", "text": "x" }));
        assert_eq!(r.status, 403, "{bad}");
        assert_eq!(handle(&site, "GET", bad, HOST, None).status, 403, "{bad}");
    }
    let r = send(&site, "PUT", "/api/source/kb/nothing-here.md", json!({ "revision": "x", "text": "x" }));
    assert_eq!(r.status, 404);
    assert!(!site.main_clone.join("kb/nothing-here.md").exists());
    // Another origin cannot write at all.
    let r = handle_with_body(&site, "PUT", "/api/source/kb/materials/petg.md", HOST, Some("https://evil.example"), b"{}");
    assert_eq!(r.status, 403);
    let r = handle_with_body(&site, "PUT", "/api/source/kb/materials/petg.md", HOST, ORIGIN, &vec![b' '; MAX_BODY + 1]);
    assert_eq!(r.status, 413);
}

#[test]
fn new_makes_a_project_from_the_notebooks_template_and_never_reuses_a_folder() {
    let (_d, site) = site();
    let r = send(&site, "POST", "/api/projects", json!({ "title": "Bench light", "date": "2026-12-17" }));
    assert_eq!(r.status, 201, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(json_of(&r)["id"], "bench-light");
    let template = fs::read_to_string(site.main_clone.join(fixture::TEMPLATE)).unwrap();
    assert_eq!(writeup(&site, "bench-light"), template.replace("YYYY-MM-DD", "2026-12-17").replace("# Project name", "# Bench light"));
    let p = project(&site, "bench-light");
    assert_eq!((p["title"].as_str(), p["status"].as_str()), (Some("Bench light"), Some("idea")));

    let r = send(&site, "POST", "/api/projects", json!({ "title": "Bench light", "date": "2026-12-18" }));
    assert_eq!(json_of(&r)["id"], "bench-light-2");
    assert!(writeup(&site, "bench-light").contains("2026-12-17"), "the first is untouched");

    // A name whose folder exists only in the synced model folder is taken too.
    let r = send(&site, "POST", "/api/projects", json!({ "title": "Retired hook", "date": "2026-12-17" }));
    assert_eq!(json_of(&r)["id"], "retired-hook-2");
}

#[test]
fn new_without_a_template_says_so_and_makes_nothing() {
    let (_d, mut site) = site();
    site.template = None;
    let r = send(&site, "POST", "/api/projects", json!({ "title": "Bench light", "date": "2026-12-17" }));
    assert_eq!(r.status, 422);
    assert!(String::from_utf8_lossy(&r.body).contains("project_template"));
    assert!(!Path::new(&site.main_clone.join("projects/bench-light")).exists());
}
