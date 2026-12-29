//! The loopback rules and the scan route (#926), through `server::handle`
//! (no socket needed: it decides every answer).

use std::fs;

use print_library::fixture;
use print_library::server::{handle, is_loopback_host, Site};

const PORT: u16 = 4926;

fn site(page: &std::path::Path) -> (tempfile::TempDir, Site) {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let site = Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page: page.to_path_buf(), port: PORT, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) };
    (dir, site)
}

fn page() -> tempfile::TempDir {
    let page = tempfile::tempdir().unwrap();
    fs::write(page.path().join("index.html"), "<!doctype html><title>t</title>").unwrap();
    fs::create_dir_all(page.path().join("assets")).unwrap();
    fs::write(page.path().join("assets/app.js"), "export {}").unwrap();
    page
}

#[test]
fn loopback_names_with_the_serving_port_are_loopback() {
    for host in ["127.0.0.1:4926", "localhost:4926", "LOCALHOST:4926", "[::1]:4926"] {
        assert!(is_loopback_host(host, PORT), "{host}");
    }
    for host in ["127.0.0.1:4925", "127.0.0.1", "evil.example:4926", "192.168.1.5:4926", "127.0.0.1.evil.example:4926", ""] {
        assert!(!is_loopback_host(host, PORT), "{host}");
    }
}

#[test]
fn a_request_with_a_non_loopback_host_is_refused() {
    let page = page();
    let (_d, site) = site(page.path());
    for host in [Some("evil.example:4926"), Some("127.0.0.1:9999"), None] {
        let r = handle(&site, "GET", "/api/projects", host, None);
        assert_eq!(r.status, 421, "{host:?}");
        let r = handle(&site, "GET", "/", host, None);
        assert_eq!(r.status, 421, "{host:?}");
    }
}

#[test]
fn the_scan_route_returns_every_project() {
    let page = page();
    let (_d, site) = site(page.path());
    let r = handle(&site, "GET", "/api/projects", Some("127.0.0.1:4926"), None);
    assert_eq!(r.status, 200);
    assert_eq!(r.content_type, "application/json");
    let json: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    let projects = json["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 8);
    assert_eq!(json["loose"].as_array().unwrap().len(), 2);
    let first = &projects[0];
    for key in ["id", "path", "title", "status", "tags", "description", "sections", "words", "front_matter", "counts", "changed", "next_step", "revision", "models", "sources"] {
        assert!(first.get(key).is_some(), "missing `{key}` in {first}");
    }
    for key in ["models", "sources", "log", "links"] {
        assert!(first["counts"].get(key).is_some(), "missing counts.{key}");
    }
}

#[test]
fn a_write_from_another_origin_is_refused() {
    let page = page();
    let (_d, site) = site(page.path());
    let host = Some("127.0.0.1:4926");
    for origin in [Some("https://evil.example"), Some("http://localhost:4926"), Some("null"), None] {
        let r = handle(&site, "POST", "/api/projects", host, origin);
        assert_eq!(r.status, 403, "{origin:?}");
    }
    // Its own page's origin passes the rule, and the route then reads the
    // body (#931): an empty one is wrong.
    let r = handle(&site, "POST", "/api/projects", host, Some("http://127.0.0.1:4926"));
    assert_eq!(r.status, 422);
    let r = handle(&site, "DELETE", "/api/projects", host, Some("http://127.0.0.1:4926"));
    assert_eq!(r.status, 405);
}

#[test]
fn the_page_is_served_and_nothing_outside_it() {
    let page = page();
    let (_d, site) = site(page.path());
    let host = Some("localhost:4926");
    let r = handle(&site, "GET", "/", host, None);
    assert_eq!((r.status, r.content_type), (200, "text/html; charset=utf-8"));
    let r = handle(&site, "GET", "/assets/app.js?v=1", host, None);
    assert_eq!((r.status, r.content_type), (200, "text/javascript; charset=utf-8"));
    for path in ["/../Cargo.toml", "/assets/../../x", "/missing.css", "/api/nope"] {
        assert_eq!(handle(&site, "GET", path, host, None).status, 404, "{path}");
    }
}

#[test]
fn an_unbuilt_page_says_so() {
    let empty = tempfile::tempdir().unwrap();
    let (_d, site) = site(empty.path());
    let r = handle(&site, "GET", "/", Some("127.0.0.1:4926"), None);
    assert_eq!(r.status, 503);
    // The scan still answers.
    assert_eq!(handle(&site, "GET", "/api/projects", Some("127.0.0.1:4926"), None).status, 200);
}

const HOST: Option<&str> = Some("127.0.0.1:4926");

#[test]
fn the_file_route_serves_a_model_file_from_the_synced_folder() {
    let page = page();
    let (_d, site) = site(page.path());
    let r = handle(&site, "GET", "/api/file/projects/cable-tidy/clip-large.stl", HOST, None);
    assert_eq!(r.status, 200);
    assert_eq!(r.content_type, "model/stl");
    assert_eq!(r.body, fs::read(site.models.join("projects/cable-tidy/clip-large.stl")).unwrap());
    // Percent-encoded paths are decoded; a query is ignored.
    let r = handle(&site, "GET", "/api/file/misc/calibration/cube%2D20mm.stl?x=1", HOST, None);
    assert_eq!(r.status, 200);
    let r = handle(&site, "GET", "/api/file/projects/cable-tidy/clip-large.3mf", HOST, None);
    assert_eq!((r.status, r.content_type), (200, "application/octet-stream"));
    assert_eq!(handle(&site, "GET", "/api/file/projects/cable-tidy/nope.stl", HOST, None).status, 404);
}

#[test]
fn a_file_request_that_tries_to_leave_the_synced_folder_is_refused() {
    let page = page();
    let (dir, site) = site(page.path());
    // Something worth stealing just outside the synced folder, named like a model.
    fs::write(dir.path().join("outside.stl"), "solid secret\nendsolid secret\n").unwrap();
    std::os::unix::fs::symlink(dir.path().join("outside.stl"), site.models.join("link.stl")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("notebook"), site.models.join("notebook-link")).unwrap();
    for url in [
        "/api/file/../outside.stl",
        "/api/file/projects/../../outside.stl",
        "/api/file/%2e%2e/outside.stl",
        "/api/file/%2E%2E%2Foutside.stl",
        "/api/file/projects/cable-tidy/..%2F..%2F..%2Foutside.stl",
        "/api/file//etc/hosts",
        "/api/file/%2Fetc%2Fhosts",
        "/api/file/link.stl",
        "/api/file/notebook-link/projects/herb-planter/README.md",
        "/api/file/",
        "/api/file/projects/cable-tidy/clip-large.stl%00.txt",
    ] {
        let r = handle(&site, "GET", url, HOST, None);
        assert_eq!(r.status, 403, "{url}: {}", String::from_utf8_lossy(&r.body));
        assert!(!String::from_utf8_lossy(&r.body).contains("secret"), "{url}");
    }
}

#[test]
fn the_file_route_serves_model_files_only_and_only_reads() {
    let page = page();
    let (_d, site) = site(page.path());
    fs::write(site.models.join("projects/cable-tidy/notes.txt"), "not a model").unwrap();
    assert_eq!(handle(&site, "GET", "/api/file/projects/cable-tidy/notes.txt", HOST, None).status, 403);
    for method in ["POST", "PUT", "DELETE"] {
        let r = handle(&site, method, "/api/file/projects/cable-tidy/clip-large.stl", HOST, Some("http://127.0.0.1:4926"));
        assert_eq!(r.status, 405, "{method}");
    }
    assert!(site.models.join("projects/cable-tidy/clip-large.stl").is_file());
}

#[test]
fn the_doc_route_serves_a_note_a_write_up_and_an_image_from_the_main_clone() {
    let page = page();
    let (_d, site) = site(page.path());
    let r = handle(&site, "GET", "/api/doc/kb/materials/petg.md", HOST, None);
    assert_eq!((r.status, r.content_type), (200, "text/markdown; charset=utf-8"));
    assert_eq!(r.body, fs::read(site.main_clone.join("kb/materials/petg.md")).unwrap());
    let r = handle(&site, "GET", "/api/doc/projects/herb-planter/README.md", HOST, None);
    assert_eq!(r.status, 200);
    assert!(String::from_utf8_lossy(&r.body).contains("# Modular herb planter"));
    // Percent-encoded, with a query.
    let r = handle(&site, "GET", "/api/doc/kb/adhesion/first%2Dlayer.png?v=1", HOST, None);
    assert_eq!((r.status, r.content_type), (200, "image/png"));
    assert_eq!(handle(&site, "GET", "/api/doc/kb/materials/nope.md", HOST, None).status, 404);
}

#[test]
fn a_document_request_that_tries_to_leave_the_notebook_clone_is_refused() {
    let page = page();
    let (dir, site) = site(page.path());
    // Something worth stealing just outside the main clone, named like a document.
    fs::write(dir.path().join("outside.md"), "# secret\n").unwrap();
    std::os::unix::fs::symlink(dir.path().join("outside.md"), site.main_clone.join("kb/link.md")).unwrap();
    std::os::unix::fs::symlink(dir.path(), site.main_clone.join("kb/up")).unwrap();
    fs::write(site.main_clone.join(".hidden.md"), "# secret\n").unwrap();
    std::os::unix::fs::symlink(site.main_clone.join(".git/config"), site.main_clone.join("kb/config.md")).unwrap();
    for url in [
        "/api/doc/../outside.md",
        "/api/doc/kb/../../outside.md",
        "/api/doc/%2e%2e/outside.md",
        "/api/doc/%2E%2E%2Foutside.md",
        "/api/doc/kb/materials/..%2F..%2F..%2Foutside.md",
        "/api/doc//etc/hosts",
        "/api/doc/%2Fetc%2Fhosts",
        "/api/doc/%2F",
        "/api/doc/kb/link.md",
        "/api/doc/kb/up/outside.md",
        "/api/doc/",
        "/api/doc/kb/materials/petg.md%00.png",
        "/api/doc/.git/config",
        "/api/doc/.git/HEAD",
        "/api/doc/.hidden.md",
        "/api/doc/kb/config.md",
        // Inside, but not a document: sources and other text are not served.
        "/api/doc/projects/herb-planter/planter.scad",
        "/api/doc/kb/%zz.md",
    ] {
        let r = handle(&site, "GET", url, HOST, None);
        assert_eq!(r.status, 403, "{url}: {}", String::from_utf8_lossy(&r.body));
        assert!(!String::from_utf8_lossy(&r.body).contains("secret"), "{url}");
    }
}

#[test]
fn the_doc_route_only_reads() {
    let page = page();
    let (_d, site) = site(page.path());
    for method in ["POST", "PUT", "DELETE"] {
        let r = handle(&site, method, "/api/doc/kb/materials/petg.md", HOST, Some("http://127.0.0.1:4926"));
        assert_eq!(r.status, 405, "{method}");
    }
    assert!(site.main_clone.join("kb/materials/petg.md").is_file());
}

#[test]
fn the_scan_route_carries_the_notes() {
    let page = page();
    let (_d, site) = site(page.path());
    let r = handle(&site, "GET", "/api/projects", HOST, None);
    let json: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    let notes = json["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 3);
    for key in ["path", "title", "group"] {
        assert!(notes[0].get(key).is_some(), "missing `{key}` in {}", notes[0]);
    }
}

#[test]
fn an_stls_type_follows_its_decoded_name() {
    let page = page();
    let (_d, site) = site(page.path());
    for url in ["/api/file/projects/cable-tidy/clip-large.stl", "/api/file/projects/cable-tidy/clip-large%2Estl"] {
        let r = handle(&site, "GET", url, Some("127.0.0.1:4926"), None);
        assert_eq!((r.status, r.content_type), (200, "model/stl"), "{url}");
    }
}
