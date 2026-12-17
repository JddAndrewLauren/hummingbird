//! The loopback rules and the scan route (#926), through `server::handle`
//! (no socket needed: it decides every answer).

use std::fs;

use print_library::fixture;
use print_library::server::{handle, is_loopback_host, Site};

const PORT: u16 = 4926;

fn site(page: &std::path::Path) -> (tempfile::TempDir, Site) {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let site = Site { main_clone: built.main_clone, models: built.models, page: page.to_path_buf(), port: PORT };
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
    assert_eq!(projects.len(), 7);
    let first = &projects[0];
    for key in ["id", "path", "title", "status", "tags", "description", "sections", "words", "front_matter", "counts", "changed"] {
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
    // Its own page's origin passes the rule; no route writes yet.
    let r = handle(&site, "POST", "/api/projects", host, Some("http://127.0.0.1:4926"));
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
