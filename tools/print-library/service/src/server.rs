//! The loopback server: the scan route and the built page (#926).
//!
//! **Loopback only** (plan #924's inherited rules, from this slice on):
//!
//! - it binds `127.0.0.1` and nothing else;
//! - it refuses (421) any request whose `Host` is not a loopback name
//!   (`127.0.0.1`, `localhost`, `[::1]`) with the port it is serving on, so a
//!   page on another origin cannot reach it through DNS rebinding;
//! - it refuses (403) any request that could write (anything but `GET`,
//!   `HEAD` and `OPTIONS`) whose `Origin` is not its own page's. No route
//!   writes yet; the rule is in place for the slices that add them.
//!
//! It holds no hummingbird token and never calls the authority.
//!
//! Routes:
//!
//! - `GET /api/projects`: `{"projects": [...]}`, one entry per project as
//!   `crate::scan::Project` serializes it, scanned afresh on every request.
//! - anything else under `/api/`: 404.
//! - every other `GET`: a file from the built page (`page/dist`), `/` being
//!   `index.html`. 503 when the page has not been built.
//!
//! [`handle`] decides every answer and touches no socket, so the rules are
//! tested without one; [`serve`] is the loop around it.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::scan;

/// What the server serves.
#[derive(Debug, Clone)]
pub struct Site {
    pub main_clone: PathBuf,
    pub models: PathBuf,
    /// The built page: `page/dist`.
    pub page: PathBuf,
    /// The port it listens on, which a request's `Host` must name.
    pub port: u16,
}

/// The default page folder: `page/dist` beside the service crate, which is
/// where `pnpm build` in `tools/print-library/page` writes it.
pub fn default_page() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../page/dist")
}

/// One answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Reply {
    fn text(status: u16, body: &str) -> Reply {
        Reply { status, content_type: "text/plain; charset=utf-8", body: body.as_bytes().to_vec() }
    }
}

/// Whether `host` (a `Host` header) is a loopback name with `port`.
pub fn is_loopback_host(host: &str, port: u16) -> bool {
    let Some((name, p)) = host.rsplit_once(':') else { return false };
    p.parse::<u16>() == Ok(port) && matches!(name.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// Answers one request. `host` and `origin` are the headers, if sent.
pub fn handle(site: &Site, method: &str, url: &str, host: Option<&str>, origin: Option<&str>) -> Reply {
    let Some(host) = host.filter(|h| is_loopback_host(h, site.port)) else {
        return Reply::text(421, "refused: this service answers only on loopback");
    };
    let reads = matches!(method, "GET" | "HEAD" | "OPTIONS");
    if !reads && origin != Some(format!("http://{host}").as_str()) {
        return Reply::text(403, "refused: a write must come from this service's own page");
    }

    let path = url.split(['?', '#']).next().unwrap_or("/");
    if path == "/api/projects" {
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "method not allowed");
        }
        return match scan::scan(&site.main_clone, &site.models) {
            Ok(projects) => {
                let body = serde_json::to_vec(&serde_json::json!({ "projects": projects }))
                    .expect("the scan always serializes");
                Reply { status: 200, content_type: "application/json", body }
            }
            Err(e) => Reply::text(500, &format!("scan failed: {e}")),
        };
    }
    if path.starts_with("/api/") {
        return Reply::text(404, "no such route");
    }
    if method != "GET" && method != "HEAD" {
        return Reply::text(405, "method not allowed");
    }
    static_file(&site.page, path)
}

fn static_file(page: &Path, path: &str) -> Reply {
    if !page.join("index.html").is_file() {
        return Reply::text(503, "the page is not built: run `pnpm install && pnpm build` in tools/print-library/page");
    }
    let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    let rel = Path::new(rel);
    // Only plain names: no `..`, no root, nothing that leaves the page folder.
    if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Reply::text(404, "not found");
    }
    match fs::read(page.join(rel)) {
        Ok(body) => Reply { status: 200, content_type: content_type(rel), body },
        Err(_) => Reply::text(404, "not found"),
    }
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Serves `site` on `127.0.0.1:<port>` until the process ends.
pub fn serve(site: Site) -> io::Result<()> {
    let server = tiny_http::Server::http(("127.0.0.1", site.port)).map_err(io::Error::other)?;
    println!("print-library: serving http://127.0.0.1:{}/", site.port);
    for request in server.incoming_requests() {
        let header = |name: &'static str| {
            request
                .headers()
                .iter()
                .find(|h| h.field.equiv(name))
                .map(|h| h.value.as_str().to_string())
        };
        let (host, origin) = (header("Host"), header("Origin"));
        let method = request.method().as_str().to_string();
        let reply = handle(&site, &method, request.url(), host.as_deref(), origin.as_deref());
        let head = |k: &str, v: &str| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("static header");
        let body = if method == "HEAD" { Vec::new() } else { reply.body };
        let response = tiny_http::Response::from_data(body)
            .with_status_code(reply.status)
            .with_header(head("Content-Type", reply.content_type))
            .with_header(head("Cache-Control", "no-store"))
            .with_header(head("X-Content-Type-Options", "nosniff"));
        // A client that hung up is not the server's problem.
        let _ = request.respond(response);
    }
    Ok(())
}
