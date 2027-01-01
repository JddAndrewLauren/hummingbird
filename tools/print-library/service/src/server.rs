//! The loopback server: the scan route, the file route, the doc route, the
//! change stream and the built page (#926, #927, #928, #935), the group
//! writes (#929), the needs (#953), the write-up writes (#931), the commit
//! (#934) and the download inbox.
//!
//! **Loopback only** (plan #924's inherited rules, from this slice on):
//!
//! - it binds `127.0.0.1` and nothing else;
//! - it refuses (421) any request whose `Host` is not a loopback name
//!   (`127.0.0.1`, `localhost`, `[::1]`) with the port it is serving on, so a
//!   page on another origin cannot reach it through DNS rebinding;
//! - it refuses (403) any request that could write (anything but `GET`,
//!   `HEAD` and `OPTIONS`) whose `Origin` is not its own page's.
//!
//! It writes each project's `library.yaml` (#929, #930, #932), the notebook's
//! `queue.yaml` (#933), `supplies.yaml` (#954) and `board.yaml`, and markdown in the main clone (#931): a write-up's
//! fields, a write-up's or a note's whole text, and a new project's
//! write-up. Keeping a download (`crate::inbox`) also writes one model file
//! to the synced folder and its README to the main clone. Every write obeys the safe-write rule (`crate::groups`,
//! `crate::queue`, `crate::files`). It holds no
//! hummingbird token and never calls the authority.
//!
//! Routes:
//!
//! - `GET /api/projects`: `{"projects": [...], "loose": [...]}`, as
//!   `crate::scan::Library` serializes it, scanned afresh on every request.
//! - `GET /api/file/<path>`: one model file from the **synced model folder**,
//!   `<path>` being its repo-relative path, percent-encoded (#927). Read-only
//!   (any other method is 405) and confined to that folder, see [`model_file`].
//! - `GET /api/events`: the change stream (#935), server-sent events. Each
//!   run of changes in the main clone, the synced model folder or the inbox is one
//!   `change` event whose data is its sequence number (`crate::watch` says
//!   what counts); a `: keep` comment every [`KEEPALIVE`] finds pages that
//!   went away. The page answers an event by refetching `/api/projects`.
//! - `GET /api/doc/<path>`: one document from the **main clone**, `<path>`
//!   being its repo-relative path, percent-encoded (#928): a markdown file's
//!   raw text, or an image a document shows. Read-only and confined to the
//!   main clone the way the file route is to the synced folder, see
//!   [`document`].
//! - The group writes (#929), each a JSON body naming the `revision` of the
//!   project's `library.yaml` it was based on (`tree.revision` in the scan),
//!   each answering `{"project": <the project, scanned afresh>, "revision":
//!   <the one the write itself left>}` plus the
//!   new `id` when one was made. The rules are `crate::groups`'s:
//!   - `POST /api/projects/<id>/groups` `{revision, name, kind, parent?, note?}`;
//!   - `PATCH /api/projects/<id>/groups/<group>` `{revision, name?, note?,
//!     kind?, status?, state?}`;
//!   - `POST /api/projects/<id>/wanted` `{revision, name, source?, group?}`;
//!   - `PATCH /api/projects/<id>/flags` `{revision, group? | model?,
//!     starred?, archived?}` (#932): stars or archives the project itself,
//!     or the group or model (a stem) named; 404 for a model with no file in
//!     the project;
//!   - `PATCH /api/projects/<id>/status` `{revision, group | model, status}`:
//!     gives a group or a model a status of its own, an empty one clearing
//!     it; the targets and statuses are the flags'. The project's own is its
//!     write-up's;
//!   - `POST /api/projects/<id>/needs` `{revision, group? | model?, text}`
//!     (#953): adds a free-form need to the project itself, or to the group
//!     or model named. With `supply` in place of `text` (#954) the need
//!     waits on a supply: `{id}` names one in `supplies.yaml`, and
//!     `{name, needs_drying?, revision}` makes one, `revision` being
//!     `supplies.yaml`'s; that writes both files or neither, and the answer
//!     gains `supplies` (read afresh) and `supplies_revision` (the one the
//!     write left); `PATCH /api/projects/<id>/needs/<need>` `{revision,
//!     group? | model?, text?, done?}` changes one and `DELETE` of the same
//!     path `{revision, group? | model?}` removes it. 404 for a need that is
//!     not there, 422 for an empty text, a kind this version does not know,
//!     or a change to a need for a supply, which can only be removed. With
//!     `test` (a printable model's stem, `text` then optional) the need is a
//!     test print (#955): `done: true` says it passed, and `POST
//!     /api/projects/<id>/needs/<need>/fail` `{revision, queue, group? |
//!     model?}` that it failed, `queue` being `queue.yaml`'s revision; that
//!     answer gains `queue`, read afresh.
//!
//!   409 when the file changed on disk since that revision, or cannot be
//!   read (nothing is written either way: the page reloads); 404 for a
//!   project or group that is not there; 422 for a request that is wrong;
//!   413 for a body over [`MAX_BODY`].
//! - `POST /api/move` (#930) `{from: {project, revision}, group | model |
//!   wanted, to: {project, revision?, group}}`: moves a group, a model or a
//!   wanted model to a group
//!   (or a project's top level, `group` null), in the same project or
//!   another, by `crate::moves`'s rules; `to.revision` is needed only for
//!   another project. A loose model names no `from`. A move that failed half
//!   way and could not be undone answers 500 saying which file holds it. Answers `{"projects": [...], "ids": {old: new}}`: each
//!   project written, scanned afresh, and each moved group's id (a new one
//!   where the destination already used it). The statuses are the group
//!   writes'.
//! - `PATCH /api/supplies/<id>` (#954) `{revision, name?, state?,
//!   needs_drying?, dried?}`: changes one supply by `crate::supplies`'s
//!   rules, answering `{"supplies": <read afresh>, "revision": <the one the
//!   write itself left>}`. The scan carries the supplies, so there is no
//!   `GET`. Statuses as for the group writes, 404 being a supply that is not
//!   there.
//! - The queue (#933): `GET /api/queue` answers `crate::queue::Queue`; each
//!   write is a JSON body naming the queue's `revision`, answering
//!   `{"queue": <the queue, read afresh>}`. Each row carries its print time
//!   (`crate::print_time`). The rules are `crate::queue`'s:
//!   - `POST /api/queue` `{revision, models: [stem, ...]}` adds;
//!   - `PATCH /api/queue/<index>` `{revision, qty?, state?, to?}`, `to`
//!     being the index the row moves to;
//!   - `DELETE /api/queue/<index>` `{revision}`;
//!   - `POST /api/queue/clear-printed` `{revision}`.
//!
//!   Statuses as for the group writes, 404 being a row that is not there.
//! - The board's order (`crate::board`): `GET /api/board` answers
//!   `{"revision", "error", "columns": {status: [card, ...]}}`, and `PATCH
//!   /api/board` `{revision, column, cards}` sets one column's, answering
//!   `{"board": <read afresh>, "revision": <the one the write itself left>}`.
//!   409 when the file changed since or cannot be read, 422 for a request
//!   that is wrong.
//! - `GET /api/source/<path>`: a markdown document's raw text for editing
//!   (#931), as `{"path", "text", "revision", "editable"}`, confined like
//!   the doc route. `editable` is whether `PUT` takes it: a write-up
//!   (`projects/<id>/README.md`) or a note (under `kb/` or `resources/`).
//! - `PUT /api/source/<path>` `{revision, text}`: replaces an editable
//!   document's whole text; answers `{"text", "revision"}`.
//! - `PATCH /api/writeup/<id>` `{revision, field, value}`: one field of a
//!   project's write-up (`crate::edit`): `field` is `title`, `status`,
//!   `description` or `next_step` with a string `value`, or `tags` with a list.
//!   Answers `{"text", "revision"}`; 422 when the edit is refused.
//! - `POST /api/projects` `{title, date}`: a new project from the notebook's
//!   template (`crate::new_project`), `date` being the page's today. Answers
//!   201 `{"id", "path"}`; 422 for a bad request or no usable template.
//!
//!   Each write's `revision` is what the page last read (the scan's
//!   `revision` for a write-up, the source route's for a document). When
//!   the file changed on disk since, the write is refused with 409 and
//!   nothing is written; the answer is `{"error", "text", "revision"}`, the
//!   file as it is now, so the page can show it. 413 for a body over
//!   [`MAX_BODY`].
//! - The commit (#934, `crate::commit`): every write above that changes a
//!   file is recorded in the site's ledger ([`Site::ledger`]), outside the
//!   notebook. `GET /api/commit` answers `crate::commit::Status`: the
//!   branch, why a commit would be refused, the files the page changed
//!   since the last commit (each `mine` or shared) and a message to start
//!   from. `POST /api/commit` `{message, files: [{path, revision}]}`
//!   commits exactly those files, each at the revision the page drew, and
//!   answers `{"commit", "branch", "status"}`. A refusal answers
//!   `{"error", "status"}`, the status as it is now: 409 while a merge or
//!   rebase is in progress, `HEAD` is detached, or a named file changed
//!   since; 422 for a wrong request; 500 when git refuses. It never
//!   pushes, stashes or changes branch.
//! - The inbox (`crate::inbox`), 404 when the config names none except where
//!   said:
//!   - `GET /api/inbox`: `{"items", "others"}`, or `null` with no inbox;
//!   - `GET /api/inbox/picture/<file>`: the picture a waiting 3MF carries;
//!   - `POST /api/inbox/keep` `{file, revision, date, title?, source?,
//!     project?}`: files it, answering 201 `{"model", "readme", "left"}`;
//!   - `POST /api/inbox/skip` `{file, revision}`: sets it aside, 200.
//!
//!   409 when the file is gone or changed since the page drew it, 422 when
//!   it cannot be filed; nothing is done either way.
//! - `GET /api/picture/<path>`: the picture a 3MF in the synced model folder
//!   carries, confined like the file route; 404 when it has none.
//! - anything else under `/api/`: 404.
//! - every other `GET`: a file from the built page (`page/dist`), `/` being
//!   `index.html`. 503 when the page has not been built.
//!
//! [`handle`] decides every answer and touches no socket, so the rules are
//! tested without one; [`serve`] is the loop around it. For the change
//! stream `handle` answers [`Reply::events`] and `serve` holds the socket
//! open on its own thread, one per open page; every other answer is written
//! and closed on the loop.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::edit::{self, Field};
use crate::files::{self, WriteError};
use crate::inbox::{self, InboxError};
use crate::new_project::{self, NewError};
use crate::{board, groups, moves, needs, print_time, queue, scan, supplies};
use crate::watch::{self, Hub};

/// The change stream's content type: an answer with it is a stream to hold
/// open, not a body to send.
pub const EVENT_STREAM: &str = "text/event-stream";
/// How often an idle change stream writes a comment, to find a page that
/// went away.
pub const KEEPALIVE: Duration = Duration::from_secs(15);

/// What the server serves.
#[derive(Debug, Clone)]
pub struct Site {
    pub main_clone: PathBuf,
    /// Holds the notebook's other checkouts, whose model names Keep avoids.
    pub checkouts: PathBuf,
    pub models: PathBuf,
    /// The built page: `page/dist`.
    pub page: PathBuf,
    /// The port it listens on, which a request's `Host` must name.
    pub port: u16,
    /// The notebook's project template, repo-relative (#931); `None` and
    /// New refuses.
    pub template: Option<String>,
    /// The ledger of files the page wrote since the last commit (#934): a
    /// file outside the notebook (`crate::commit`).
    pub ledger: PathBuf,
    /// Where downloads wait (`crate::inbox`); `None` and the page shows none.
    pub inbox: Option<PathBuf>,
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
    /// The answer to `GET /api/events`: `serve` streams it.
    pub fn events() -> Reply {
        Reply { status: 200, content_type: EVENT_STREAM, body: Vec::new() }
    }

    fn text(status: u16, body: &str) -> Reply {
        Reply { status, content_type: "text/plain; charset=utf-8", body: body.as_bytes().to_vec() }
    }

    fn json(status: u16, value: serde_json::Value) -> Reply {
        Reply { status, content_type: "application/json", body: value.to_string().into_bytes() }
    }
}

/// The largest request body a write route reads: a whole document's text.
pub const MAX_BODY: usize = 1024 * 1024;

/// Whether `host` (a `Host` header) is a loopback name with `port`.
pub fn is_loopback_host(host: &str, port: u16) -> bool {
    let Some((name, p)) = host.rsplit_once(':') else { return false };
    p.parse::<u16>() == Ok(port) && matches!(name.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// Answers one request with no body. `host` and `origin` are the headers,
/// if sent.
pub fn handle(site: &Site, method: &str, url: &str, host: Option<&str>, origin: Option<&str>) -> Reply {
    handle_with_body(site, method, url, host, origin, b"")
}

/// Answers one request, `body` being what it sent (the write routes read it).
pub fn handle_with_body(site: &Site, method: &str, url: &str, host: Option<&str>, origin: Option<&str>, body: &[u8]) -> Reply {
    let Some(host) = host.filter(|h| is_loopback_host(h, site.port)) else {
        return Reply::text(421, "refused: this service answers only on loopback");
    };
    let reads = matches!(method, "GET" | "HEAD" | "OPTIONS");
    if !reads && origin != Some(format!("http://{host}").as_str()) {
        return Reply::text(403, "refused: a write must come from this service's own page");
    }

    let path = url.split(['?', '#']).next().unwrap_or("/");
    if !reads && body.len() > MAX_BODY {
        return Reply::text(413, "the request body is too large");
    }
    if path == "/api/commit" {
        return commit_route(site, method, body);
    }
    if reads {
        return route(site, method, path, body);
    }
    // A write: note what its files held before, and record each change (#934).
    let touched = touched(method, path, body);
    let before: Vec<Option<Vec<u8>>> = touched.iter().map(|(rel, _)| fs::read(site.main_clone.join(rel)).ok()).collect();
    let reply = route(site, method, path, body);
    if !(200..300).contains(&reply.status) {
        return reply;
    }
    let mut changes: Vec<(String, String, Option<Vec<u8>>)> = touched.into_iter().zip(before).map(|((rel, what), b)| (rel, what, b)).collect();
    if method == "POST" && path == "/api/projects" {
        // New names its folder only in its answer.
        let made = serde_json::from_slice::<serde_json::Value>(&reply.body).ok();
        if let Some(dir) = made.as_ref().and_then(|v| v["path"].as_str()) {
            let id = dir.rsplit('/').next().unwrap_or(dir);
            changes.push((format!("{dir}/README.md"), format!("Started the project {id}"), None));
        }
    }
    if path == "/api/inbox/keep" {
        // Keep names its folder only in its answer, too.
        let kept = serde_json::from_slice::<serde_json::Value>(&reply.body).ok();
        if let Some(readme) = kept.as_ref().and_then(|v| v["readme"].as_str()) {
            let name = readme.rsplit('/').nth(1).unwrap_or(readme);
            changes.push((readme.to_string(), format!("Kept the download {name}"), None));
        }
    }
    for (rel, what, before) in changes {
        let Ok(after) = fs::read(site.main_clone.join(&rel)) else { continue };
        if before.as_deref() != Some(after.as_slice()) {
            if let Err(e) = crate::commit::record(&site.ledger, &site.main_clone, &rel, before.as_deref(), &after, &what) {
                eprintln!("print-library: recording {rel} in the commit ledger: {e}");
            }
        }
    }
    reply
}

/// The files a write route may change, repo-relative, each with a few
/// words on what the page did, for the commit's ledger (#934). Only those
/// whose bytes changed are recorded. New's file is known only from its
/// answer.
fn touched(method: &str, path: &str, body: &[u8]) -> Vec<(String, String)> {
    let tree = |id: &str| format!("{}/{id}/{}", scan::PROJECTS_DIR, groups::FILE);
    let project = |enc: &str| percent_decode(enc).filter(|id| scan::is_project_id(id));
    if let Some(rel) = path.strip_prefix("/api/source/") {
        return match percent_decode(rel) {
            Some(rel) if method == "PUT" => vec![(rel.clone(), format!("Edited {rel}"))],
            _ => Vec::new(),
        };
    }
    if let Some(id) = path.strip_prefix("/api/writeup/") {
        return project(id).map(|id| (format!("{}/{id}/README.md", scan::PROJECTS_DIR), format!("Edited the write-up of {id}"))).into_iter().collect();
    }
    if path == "/api/queue" || path.starts_with("/api/queue/") {
        return vec![(queue::FILE.to_string(), "Changed the print queue".to_string())];
    }
    if path == "/api/board" {
        return vec![(board::FILE.to_string(), "Arranged the board".to_string())];
    }
    if path.starts_with("/api/supplies/") {
        return vec![(supplies::FILE.to_string(), "Changed the supplies".to_string())];
    }
    if path == "/api/move" {
        // A move writes the `library.yaml` it leaves and the one it reaches
        // (#930), and a moved group's card changes its name on the board.
        let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
        let mut ids: Vec<&str> = [&v["from"]["project"], &v["to"]["project"]].into_iter().filter_map(|p| p.as_str()).filter(|id| scan::is_project_id(id)).collect();
        ids.dedup();
        let trees = ids.into_iter().map(|id| (tree(id), format!("Moved things in {id}")));
        return trees.chain([(board::FILE.to_string(), "Arranged the board".to_string())]).collect();
    }
    let Some(rest) = path.strip_prefix("/api/projects/") else { return Vec::new() };
    let mut parts = rest.split('/');
    let Some(id) = parts.next().and_then(project) else { return Vec::new() };
    let what = match parts.next() {
        Some("groups" | "wanted") => format!("Arranged the groups of {id}"),
        Some("flags") => format!("Starred or archived in {id}"),
        Some("status") => format!("Changed statuses in {id}"),
        Some("needs") => format!("Changed the needs of {id}"),
        _ => return Vec::new(),
    };
    let mut files = vec![(tree(&id), what)];
    // A new supply is written with the need naming it (#954).
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    if method == "POST" && !v["supply"]["name"].is_null() {
        files.push((supplies::FILE.to_string(), "Changed the supplies".to_string()));
    }
    // Failing a test print can name its print in the queue (#955).
    if path.ends_with("/fail") {
        files.push((queue::FILE.to_string(), "Changed the print queue".to_string()));
    }
    files
}

/// `GET` and `POST /api/commit` (#934).
fn commit_route(site: &Site, method: &str, body: &[u8]) -> Reply {
    use crate::commit::{self, CommitError, Pick};
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Commit {
        message: String,
        files: Vec<Pick>,
    }
    let status = || commit::status(&site.ledger, &site.main_clone);
    match method {
        "GET" | "HEAD" => match status() {
            Ok(s) => Reply::json(200, json!(s)),
            Err(e) => Reply::text(500, &format!("reading the notebook's git state: {e}")),
        },
        "POST" => {
            let c: Commit = match body_of(body) {
                Ok(c) => c,
                Err(reply) => return reply,
            };
            let done = commit::commit(&site.ledger, &site.main_clone, &c.message, &c.files);
            let now = status().ok();
            match done {
                Ok(made) => Reply::json(200, json!({ "commit": made.commit, "branch": made.branch, "status": now })),
                Err(e) => {
                    let code = match e {
                        CommitError::Blocked(_) | CommitError::Stale(_) => 409,
                        CommitError::Invalid(_) => 422,
                        CommitError::Git(_) => 500,
                    };
                    Reply::json(code, json!({ "error": e.to_string(), "status": now }))
                }
            }
        }
        _ => Reply::text(405, "method not allowed"),
    }
}

/// Every route but the commit's, after the loopback checks.
fn route(site: &Site, method: &str, path: &str, body: &[u8]) -> Reply {
    if path == "/api/projects" && method == "POST" {
        return new_project(site, body);
    }
    if let Some(rel) = path.strip_prefix("/api/source/") {
        return match method {
            "GET" | "HEAD" => source(&site.main_clone, rel),
            "PUT" => put_source(&site.main_clone, rel, body),
            _ => Reply::text(405, "method not allowed"),
        };
    }
    if let Some(id) = path.strip_prefix("/api/writeup/") {
        if method != "PATCH" {
            return Reply::text(405, "method not allowed");
        }
        return patch_writeup(&site.main_clone, id, body);
    }
    if path == "/api/projects" {
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "method not allowed");
        }
        return match scan::library(&site.main_clone, &site.models) {
            Ok(library) => {
                let body = serde_json::to_vec(&library).expect("the scan always serializes");
                Reply { status: 200, content_type: "application/json", body }
            }
            Err(e) => Reply::text(500, &format!("scan failed: {e}")),
        };
    }
    if path == "/api/events" {
        if method != "GET" {
            return Reply::text(405, "method not allowed");
        }
        return Reply::events();
    }
    if let Some(rel) = path.strip_prefix("/api/file/") {
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "method not allowed: model files are read-only here");
        }
        return model_file(&site.models, rel);
    }
    if let Some(rel) = path.strip_prefix("/api/picture/") {
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "method not allowed");
        }
        return match model_path(&site.models, rel) {
            Ok(path) => picture(&path),
            Err(reply) => reply,
        };
    }
    if let Some(rest) = path.strip_prefix("/api/inbox").filter(|r| r.is_empty() || r.starts_with('/')) {
        return inbox_route(site, method, rest, body);
    }
    if let Some(rel) = path.strip_prefix("/api/doc/") {
        if method != "GET" && method != "HEAD" {
            return Reply::text(405, "method not allowed: documents are read-only here");
        }
        return document(&site.main_clone, rel);
    }
    if path == "/api/move" {
        if method != "POST" {
            return Reply::text(405, "method not allowed");
        }
        return move_write(site, body);
    }
    if let Some(rest) = path.strip_prefix("/api/queue").filter(|r| r.is_empty() || r.starts_with('/')) {
        return queue_route(site, method, rest, body);
    }
    if path == "/api/board" {
        return board_route(&site.main_clone, method, body);
    }
    if let Some(id) = path.strip_prefix("/api/supplies/") {
        if method != "PATCH" {
            return Reply::text(405, "method not allowed");
        }
        return patch_supply(&site.main_clone, id, body);
    }
    if let Some(rest) = path.strip_prefix("/api/projects/") {
        return group_write(site, method, rest, body);
    }
    if path.starts_with("/api/") {
        return Reply::text(404, "no such route");
    }
    if method != "GET" && method != "HEAD" {
        return Reply::text(405, "method not allowed");
    }
    static_file(&site.page, path)
}

/// The request bodies of the write routes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutSource {
    revision: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchWriteup {
    revision: String,
    field: String,
    value: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewProject {
    title: String,
    date: String,
}

fn body_of<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Reply> {
    serde_json::from_slice(body).map_err(|e| Reply::text(422, &format!("the request body is wrong: {e}")))
}

/// A refused or failed write, as the page reads it.
fn write_error(e: WriteError) -> Reply {
    let message = e.to_string();
    match e {
        WriteError::Stale { text, revision } => Reply::json(409, json!({ "error": message, "text": text, "revision": revision })),
        WriteError::Unreadable(_) | WriteError::Exists => Reply::text(409, &message),
        WriteError::Io(_) => Reply::text(500, &message),
    }
}

/// Whether the source route's `PUT` takes `rel`: a project's write-up or a
/// note, nothing else in the main clone.
pub fn is_editable(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    let writeup = parts.len() == 3 && parts[0] == scan::PROJECTS_DIR && parts[2] == "README.md";
    let note = parts.len() >= 2 && scan::NOTES_DIRS.contains(&parts[0]);
    (writeup || note) && rel.to_ascii_lowercase().ends_with(".md")
}

/// A markdown document's path, decoded and confined to the main clone by
/// the doc route's rules ([`document`]): the path on disk and the decoded
/// repo-relative path.
fn markdown_path(main_clone: &Path, encoded: &str) -> Result<(PathBuf, String), Reply> {
    const REFUSED: &str = "refused: the source route serves markdown inside the notebook's main clone only";
    let rel = percent_decode(encoded).ok_or_else(|| Reply::text(403, REFUSED))?;
    if !rel.to_ascii_lowercase().ends_with(".md") {
        return Err(Reply::text(403, REFUSED));
    }
    // The doc route's checks, reused: a 200 there is a readable document here.
    let probe = document(main_clone, encoded);
    if probe.status != 200 {
        return Err(probe);
    }
    Ok((main_clone.join(&rel), rel))
}

fn source(main_clone: &Path, encoded: &str) -> Reply {
    let (path, rel) = match markdown_path(main_clone, encoded) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    match files::read(&path) {
        Ok(t) => Reply::json(200, json!({ "path": rel, "text": t.text, "revision": t.revision, "editable": is_editable(&rel) })),
        Err(e) => Reply::text(404, &e.to_string()),
    }
}

fn put_source(main_clone: &Path, encoded: &str, body: &[u8]) -> Reply {
    let (path, rel) = match markdown_path(main_clone, encoded) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    if !is_editable(&rel) {
        return Reply::text(403, "refused: only a project's write-up or a note can be edited here");
    }
    let put: PutSource = match body_of(body) {
        Ok(p) => p,
        Err(reply) => return reply,
    };
    match files::replace::<WriteError>(&path, &put.revision, |_| Ok(put.text)) {
        Ok(t) => Reply::json(200, json!({ "text": t.text, "revision": t.revision })),
        Err(e) => write_error(e),
    }
}

/// Why a field edit did not happen.
enum FieldError {
    Write(WriteError),
    Edit(edit::EditError),
}

impl From<WriteError> for FieldError {
    fn from(e: WriteError) -> Self {
        FieldError::Write(e)
    }
}

fn patch_writeup(main_clone: &Path, encoded_id: &str, body: &[u8]) -> Reply {
    let id = percent_decode(encoded_id).unwrap_or_default();
    let plain = !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0']);
    let path = main_clone.join(scan::PROJECTS_DIR).join(&id).join("README.md");
    if !plain || !path.is_file() {
        return Reply::text(404, "no such project");
    }
    let patch: PatchWriteup = match body_of(body) {
        Ok(p) => p,
        Err(reply) => return reply,
    };
    let text = |v: &serde_json::Value| v.as_str().map(str::to_string);
    let field = match (patch.field.as_str(), &patch.value) {
        ("title", v) => text(v).map(Field::Title),
        ("status", v) => text(v).map(Field::Status),
        ("description", v) => text(v).map(Field::Description),
        ("next_step", v) => text(v).map(Field::NextStep),
        ("tags", serde_json::Value::Array(list)) => list.iter().map(text).collect::<Option<Vec<_>>>().map(Field::Tags),
        _ => None,
    };
    let Some(field) = field else {
        return Reply::text(422, "the request body is wrong: `field` is title, status, description or next_step with a text `value`, or tags with a list");
    };
    match files::replace(&path, &patch.revision, |now| edit::apply(now, &field).map_err(FieldError::Edit)) {
        Ok(t) => Reply::json(200, json!({ "text": t.text, "revision": t.revision })),
        Err(FieldError::Write(e)) => write_error(e),
        Err(FieldError::Edit(e)) => Reply::text(422, &format!("{e}; nothing was written")),
    }
}

fn new_project(site: &Site, body: &[u8]) -> Reply {
    let new: NewProject = match body_of(body) {
        Ok(n) => n,
        Err(reply) => return reply,
    };
    match new_project::create(&site.main_clone, &site.models, site.template.as_deref(), &new.title, &new.date) {
        Ok(id) => Reply::json(201, json!({ "path": format!("{}/{id}", scan::PROJECTS_DIR), "id": id })),
        Err(NewError::Write(e)) => write_error(e),
        Err(e) => Reply::text(422, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct Based<T> {
    revision: String,
    #[serde(flatten)]
    change: T,
}

/// A flag or need write's body after its revision: what it names (the
/// project itself when neither), and the change.
#[derive(serde::Deserialize)]
struct Targeted<T> {
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(flatten)]
    change: T,
}

/// A need's removal names nothing more than where it is.
#[derive(serde::Deserialize)]
struct NoChange {}

/// Failing a test print names the queue its prints were read from.
#[derive(serde::Deserialize)]
struct Failing {
    queue: String,
}

/// The group writes, `rest` being the path after `/api/projects/`.
fn group_write(site: &Site, method: &str, rest: &str, body: &[u8]) -> Reply {
    let parts: Vec<&str> = rest.split('/').collect();
    let route = match (method, parts.as_slice()) {
        ("POST", [_, "groups"]) => "group",
        ("PATCH", [_, "groups", _]) => "patch",
        ("POST", [_, "wanted"]) => "wanted",
        ("PATCH", [_, "flags"]) => "flags",
        ("PATCH", [_, "status"]) => "status",
        ("POST", [_, "needs"]) => "need",
        ("PATCH", [_, "needs", _]) => "need patch",
        ("DELETE", [_, "needs", _]) => "need removal",
        ("POST", [_, "needs", _, "fail"]) => "need failure",
        (_, [_, "groups"] | [_, "groups", _] | [_, "wanted"] | [_, "flags"] | [_, "status"] | [_, "needs"] | [_, "needs", _] | [_, "needs", _, "fail"]) => return Reply::text(405, "method not allowed"),
        _ => return Reply::text(404, "no such route"),
    };
    let Some(id) = percent_decode(parts[0]).filter(|id| scan::is_project_id(id)) else {
        return Reply::text(404, "no such project");
    };
    let dir = site.main_clone.join(scan::PROJECTS_DIR).join(&id);
    if !dir.join("README.md").is_file() {
        return Reply::text(404, "no such project");
    }
    if body.len() > MAX_BODY {
        return Reply::text(413, "the request body is too large");
    }
    fn parse<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<Based<T>, Reply> {
        serde_json::from_slice(body).map_err(|e| Reply::text(422, &format!("the request body is wrong: {e}")))
    }
    /// The body of a write that names the project itself, a group or a model.
    fn targeted<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<(String, groups::Target, T), Reply> {
        let b = parse::<Targeted<T>>(body)?;
        let target = match (b.change.group, b.change.model) {
            (Some(_), Some(_)) => return Err(Reply::text(422, "the request body is wrong: name a group or a model, not both")),
            (Some(g), None) => groups::Target::Group(g),
            (None, Some(m)) => groups::Target::Model(m),
            (None, None) => groups::Target::Project,
        };
        Ok((b.revision, target, b.change.change))
    }
    // The project's models that have files: the ones a flag or a need can name.
    let stems = || match scan::project(&site.main_clone, &site.models, &id) {
        Ok(Some(p)) => Ok(p.models.into_iter().map(|m| m.path).collect()),
        Ok(None) => Err(Reply::text(404, "no such project")),
        Err(e) => Err(Reply::text(500, &format!("scan failed: {e}"))),
    };
    // What a write made (a new thing's id, if any) and the revision it left.
    let made = |w: groups::Wrote<String>| (Some(w.made), w.revision);
    let plain = |w: groups::Wrote<()>| (None, w.revision);
    // The revision a write that made a supply left `supplies.yaml` at (#954).
    let mut supplies_left = None;
    let wrote = match route {
        "group" => parse::<groups::NewGroup>(body).map(|b| groups::create_group(&dir, &b.revision, b.change).map(made)),
        "wanted" => parse::<groups::NewWanted>(body).map(|b| groups::create_wanted(&dir, &b.revision, b.change).map(made)),
        "flags" => targeted::<groups::Flags>(body).and_then(|(rev, target, flags)| {
            let stems = stems()?;
            Ok(groups::set_flags(&dir, &rev, &target, flags, &stems).map(plain))
        }),
        "status" => targeted::<groups::StatusChange>(body).and_then(|(rev, target, change)| {
            let stems = stems()?;
            Ok(groups::set_status(&dir, &rev, &target, &change, &stems).map(plain))
        }),
        "need" => targeted::<needs::NewNeed>(body).and_then(|(rev, target, new)| {
            let stems = stems()?;
            Ok(needs::add(&site.main_clone, &site.models, &dir, &rev, &target, &new, &stems).map(|added| {
                supplies_left = added.supplies;
                made(added.need)
            }))
        }),
        "need patch" | "need removal" | "need failure" => {
            let Some(need) = percent_decode(parts[2]) else { return Reply::text(404, "no such need") };
            if route == "need patch" {
                targeted::<needs::NeedPatch>(body).and_then(|(rev, target, patch)| {
                    let stems = stems()?;
                    Ok(needs::update(&dir, &rev, &target, &need, patch, &stems).map(plain))
                })
            } else if route == "need failure" {
                targeted::<Failing>(body).and_then(|(rev, target, f)| {
                    let stems = stems()?;
                    Ok(needs::fail(&site.main_clone, &dir, &rev, &target, &need, &f.queue, &stems).map(plain))
                })
            } else {
                targeted::<NoChange>(body).and_then(|(rev, target, _)| {
                    let stems = stems()?;
                    Ok(needs::remove(&dir, &rev, &target, &need, &stems).map(plain))
                })
            }
        }
        _ => {
            let Some(group) = percent_decode(parts[2]) else { return Reply::text(404, "no such group") };
            parse::<groups::GroupPatch>(body).map(|b| groups::update_group(&dir, &b.revision, &group, b.change).map(plain))
        }
    };
    let (id_made, revision) = match wrote {
        Err(reply) => return reply,
        Ok(Ok(done)) => done,
        Ok(Err(e)) => {
            return Reply::text(write_status(&e), &e.to_string());
        }
    };
    // The project is read again, and someone may have saved the file since:
    // `revision` is what this write left, `project.tree.revision` what is there.
    match scan::project(&site.main_clone, &site.models, &id) {
        Ok(Some(project)) => {
            let mut json = serde_json::json!({ "project": project, "revision": revision });
            if let Some(made) = id_made {
                json["id"] = made.into();
            }
            if let Some(left) = supplies_left {
                json["supplies"] = json!(supplies::read(&site.main_clone));
                json["supplies_revision"] = left.into();
            }
            if route == "need failure" {
                match timed_queue(site) {
                    Ok(q) => json["queue"] = json!(q),
                    Err(e) => return Reply::text(500, &format!("reading {}: {e}", queue::FILE)),
                }
            }
            Reply { status: if matches!(route, "patch" | "flags" | "status" | "need patch" | "need removal" | "need failure") { 200 } else { 201 }, content_type: "application/json", body: json.to_string().into_bytes() }
        }
        Ok(None) => Reply::text(404, "no such project"),
        Err(e) => Reply::text(500, &format!("scan failed: {e}")),
    }
}

/// Changes one supply (#954).
fn patch_supply(main_clone: &Path, encoded_id: &str, body: &[u8]) -> Reply {
    let Some(id) = percent_decode(encoded_id) else { return Reply::text(404, "no such supply") };
    let patch: Based<supplies::SupplyPatch> = match body_of(body) {
        Ok(p) => p,
        Err(reply) => return reply,
    };
    match supplies::update(main_clone, &patch.revision, &id, patch.change) {
        Ok(done) => Reply::json(200, json!({ "supplies": supplies::read(main_clone), "revision": done.revision })),
        Err(e) => Reply::text(supply_status(&e), &e.to_string()),
    }
}

fn supply_status(e: &supplies::WriteError) -> u16 {
    match e {
        supplies::WriteError::Stale | supplies::WriteError::Broken(_) => 409,
        supplies::WriteError::NoSupply(_) => 404,
        supplies::WriteError::Invalid(_) => 422,
        supplies::WriteError::Io(_) => 500,
    }
}

fn queue_status(e: &queue::WriteError) -> u16 {
    match e {
        queue::WriteError::Stale | queue::WriteError::Broken(_) => 409,
        queue::WriteError::NoRow(_) => 404,
        queue::WriteError::Invalid(_) => 422,
        queue::WriteError::Io(_) => 500,
    }
}

/// The board's order (`crate::board`).
fn board_route(main_clone: &Path, method: &str, body: &[u8]) -> Reply {
    let now = || board::read(main_clone).map_err(|e| Reply::text(500, &format!("reading {}: {e}", board::FILE)));
    match method {
        "GET" | "HEAD" => match now() {
            Ok(b) => Reply::json(200, json!(b)),
            Err(reply) => reply,
        },
        "PATCH" => {
            let change: Based<board::Arrange> = match body_of(body) {
                Ok(c) => c,
                Err(reply) => return reply,
            };
            match board::arrange(main_clone, &change.revision, change.change) {
                Ok(left) => match now() {
                    Ok(b) => Reply::json(200, json!({ "board": b, "revision": left })),
                    Err(reply) => reply,
                },
                Err(e) => {
                    let status = match e {
                        board::WriteError::Stale | board::WriteError::Broken(_) => 409,
                        board::WriteError::Invalid(_) => 422,
                        board::WriteError::Io(_) => 500,
                    };
                    Reply::text(status, &e.to_string())
                }
            }
        }
        _ => Reply::text(405, "method not allowed"),
    }
}

/// The move route (#930).
fn move_write(site: &Site, body: &[u8]) -> Reply {
    if body.len() > MAX_BODY {
        return Reply::text(413, "the request body is too large");
    }
    let req: moves::MoveRequest = match serde_json::from_slice(body) {
        Ok(r) => r,
        Err(e) => return Reply::text(422, &format!("the request body is wrong: {e}")),
    };
    let moved = match moves::apply(&site.main_clone, &req) {
        Ok(m) => m,
        Err(moves::MoveError::NoProject(id)) => return Reply::text(404, &format!("no project `{id}` in the notebook")),
        Err(moves::MoveError::Write(e)) => return Reply::text(write_status(&e), &e.to_string()),
        // Half written and not undone: never an ordinary failure (#930 review).
        Err(e @ moves::MoveError::Torn(_)) => return Reply::text(500, &format!("not saved, and not undone: {e}")),
    };
    let mut projects = Vec::new();
    for id in &moved.projects {
        match scan::project(&site.main_clone, &site.models, id) {
            Ok(Some(p)) => projects.push(p),
            Ok(None) => return Reply::text(404, "no such project"),
            Err(e) => return Reply::text(500, &format!("scan failed: {e}")),
        }
    }
    let json = serde_json::json!({ "projects": projects, "ids": moved.ids });
    Reply { status: 200, content_type: "application/json", body: json.to_string().into_bytes() }
}

/// The status a refused or failed group write answers.
fn write_status(e: &groups::WriteError) -> u16 {
    match e {
        groups::WriteError::Stale { .. } | groups::WriteError::Broken(_) => 409,
        groups::WriteError::NoGroup(_) | groups::WriteError::NoModel(_) | groups::WriteError::NoNeed(_) => 404,
        groups::WriteError::Invalid(_) => 422,
        groups::WriteError::Supplies(e) => supply_status(e),
        groups::WriteError::Queue(e) => queue_status(e),
        groups::WriteError::Io(_) | groups::WriteError::Torn(_) => 500,
    }
}

/// The queue as every route answers it: read afresh, each row with its time.
fn timed_queue(site: &Site) -> io::Result<queue::Queue> {
    let mut q = queue::read(&site.main_clone, &site.models)?;
    print_time::fill(&mut q, &site.models, &print_time::cache_path(&site.ledger));
    Ok(q)
}

/// The queue's routes (#933), `rest` being the path after `/api/queue`.
fn queue_route(site: &Site, method: &str, rest: &str, body: &[u8]) -> Reply {
    #[derive(serde::Deserialize)]
    struct Add {
        revision: String,
        models: Vec<String>,
    }
    #[derive(serde::Deserialize)]
    struct Base {
        revision: String,
    }
    #[derive(serde::Deserialize)]
    struct Patch {
        revision: String,
        #[serde(flatten)]
        change: queue::RowPatch,
    }
    fn parse<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Reply> {
        serde_json::from_slice(body).map_err(|e| Reply::text(422, &format!("the request body is wrong: {e}")))
    }
    let (main, models) = (&site.main_clone, &site.models);
    if matches!((method, rest), ("GET" | "HEAD", "")) {
        return match timed_queue(site) {
            Ok(q) => Reply { status: 200, content_type: "application/json", body: serde_json::to_vec(&q).expect("the queue always serializes") },
            Err(e) => Reply::text(500, &format!("reading {}: {e}", queue::FILE)),
        };
    }
    if body.len() > MAX_BODY {
        return Reply::text(413, "the request body is too large");
    }
    let row = rest.strip_prefix('/').filter(|r| !r.is_empty() && *r != "clear-printed");
    let done = match (method, rest, row) {
        ("POST", "", _) => parse::<Add>(body).map(|b| (201, queue::add(main, models, &b.revision, &b.models))),
        ("POST", "/clear-printed", _) => parse::<Base>(body).map(|b| (200, queue::clear_printed(main, &b.revision))),
        ("PATCH" | "DELETE", _, Some(row)) => {
            let Some(i) = row.parse::<usize>().ok() else { return Reply::text(404, "no such row") };
            if method == "PATCH" {
                parse::<Patch>(body).map(|b| (200, queue::update(main, &b.revision, i, b.change)))
            } else {
                parse::<Base>(body).map(|b| (200, queue::remove(main, &b.revision, i)))
            }
        }
        (_, "" | "/clear-printed", _) => return Reply::text(405, "method not allowed"),
        _ => return Reply::text(404, "no such route"),
    };
    let status = match done {
        Err(reply) => return reply,
        Ok((status, Ok(()))) => status,
        Ok((_, Err(e))) => return Reply::text(queue_status(&e), &e.to_string()),
    };
    match timed_queue(site) {
        Ok(q) => Reply { status, content_type: "application/json", body: serde_json::json!({ "queue": q }).to_string().into_bytes() },
        Err(e) => Reply::text(500, &format!("reading {}: {e}", queue::FILE)),
    }
}

/// One model file from the synced folder `models`, by its percent-encoded
/// repo-relative path. It **cannot be walked out of that folder**, and each
/// rule refuses with 403:
///
/// - after decoding, the path must be relative and every component a plain
///   name: no `..`, no `.`, no root, no empty path, no NUL byte (so `%2e%2e`
///   and `%2f` are caught too, since the check runs on the decoded path);
/// - it must name a model file (`crate::models::is_model`), so nothing else
///   that happens to sit in the folder is served;
/// - the file it resolves to, symlinks followed, must still be inside the
///   folder as resolved, so a link pointing out is refused.
///
/// A path that passes and names nothing is 404. Nothing here writes.
fn model_file(models: &Path, encoded: &str) -> Reply {
    let target = match model_path(models, encoded) {
        Ok(path) => path,
        Err(reply) => return reply,
    };
    match fs::read(&target) {
        Ok(body) => {
            let stl = target.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl"));
            Reply { status: 200, content_type: if stl { "model/stl" } else { "application/octet-stream" }, body }
        }
        Err(_) => Reply::text(404, "not found"),
    }
}

/// The file [`model_file`]'s rules let `encoded` name.
fn model_path(models: &Path, encoded: &str) -> Result<PathBuf, Reply> {
    const REFUSED: &str = "refused: the file route serves model files inside the synced model folder only";
    let Some(rel) = percent_decode(encoded) else { return Err(Reply::text(403, REFUSED)) };
    let rel_path = Path::new(&rel);
    let plain = !rel.is_empty()
        && !rel.contains('\0')
        && rel_path.components().all(|c| matches!(c, Component::Normal(_)));
    let name = rel_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !plain || !crate::models::is_model(name) {
        return Err(Reply::text(403, REFUSED));
    }
    let Ok(root) = fs::canonicalize(models) else { return Err(Reply::text(404, "not found")) };
    let Ok(target) = fs::canonicalize(models.join(rel_path)) else { return Err(Reply::text(404, "not found")) };
    if !target.starts_with(&root) {
        return Err(Reply::text(403, REFUSED));
    }
    if !target.is_file() {
        return Err(Reply::text(404, "not found"));
    }
    Ok(target)
}

/// The picture in the 3MF at `path`.
fn picture(path: &Path) -> Reply {
    match inbox::picture(path) {
        Some((content_type, body)) => Reply { status: 200, content_type, body },
        None => Reply::text(404, "no picture in that file"),
    }
}

/// The inbox's routes, `rest` being the path after `/api/inbox`.
fn inbox_route(site: &Site, method: &str, rest: &str, body: &[u8]) -> Reply {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Skip {
        file: String,
        revision: String,
    }
    let reads = matches!(method, "GET" | "HEAD");
    let Some(folder) = &site.inbox else {
        return if rest.is_empty() && reads { Reply::json(200, json!(null)) } else { Reply::text(404, "no inbox is configured") };
    };
    let refused = |e: InboxError| {
        let status = match e {
            InboxError::Gone | InboxError::Changed => 409,
            InboxError::Invalid(_) => 422,
            InboxError::Io(_) => 500,
        };
        Reply::text(status, &e.to_string())
    };
    match (method, rest) {
        ("GET" | "HEAD", "") => match inbox::list(folder, &site.models) {
            Ok(waiting) => Reply::json(200, json!(waiting)),
            Err(e) => Reply::text(500, &format!("reading the inbox: {e}")),
        },
        ("POST", "/keep") => match body_of::<inbox::Keep>(body) {
            Err(reply) => reply,
            Ok(keep) => match inbox::keep(folder, &site.main_clone, &site.checkouts, &site.models, &keep) {
                Ok(kept) => Reply::json(201, json!(kept)),
                Err(e) => refused(e),
            },
        },
        ("POST", "/skip") => match body_of::<Skip>(body) {
            Err(reply) => reply,
            Ok(s) => match inbox::skip(folder, &s.file, &s.revision) {
                Ok(()) => Reply::json(200, json!({})),
                Err(e) => refused(e),
            },
        },
        (_, "" | "/keep" | "/skip") => Reply::text(405, "method not allowed"),
        _ => match rest.strip_prefix("/picture/").filter(|_| reads).and_then(percent_decode) {
            Some(file) => match inbox::waiting(folder, &file) {
                Ok(path) => picture(&path),
                Err(_) => Reply::text(404, "not found"),
            },
            None => Reply::text(404, "no such route"),
        },
    }
}

/// What the doc route serves, by lower-case extension: markdown as text, and
/// the images a document may show. SVG is left out on purpose: opened on its
/// own it would run script on this service's origin.
const DOCUMENTS: &[(&str, &str)] = &[
    ("md", "text/markdown; charset=utf-8"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];

/// One document from the main clone `main_clone`, by its percent-encoded
/// repo-relative path (#928). It **cannot be walked out of the main clone**,
/// by the file route's rules ([`model_file`]), and each refuses with 403:
///
/// - after decoding, the path must be relative and every component a plain
///   name: no `..`, no `.`, no root, no empty path, no NUL byte;
/// - no component may start with `.`, so `.git` and every other hidden file
///   stays unread;
/// - it must end in one of [`DOCUMENTS`]' extensions, so sources and
///   anything else in the clone are not served;
/// - the file it resolves to, symlinks followed, must still be inside the
///   main clone as resolved, and not in a hidden folder there, so a link
///   pointing out (or into `.git`) is refused.
///
/// A path that passes and names nothing is 404. Nothing here writes.
fn document(main_clone: &Path, encoded: &str) -> Reply {
    const REFUSED: &str = "refused: the doc route serves documents inside the notebook's main clone only";
    let Some(rel) = percent_decode(encoded) else { return Reply::text(403, REFUSED) };
    let rel_path = Path::new(&rel);
    let plain = !rel.is_empty()
        && !rel.contains('\0')
        && rel_path.components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.')));
    let ext = rel.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let Some((_, content_type)) = DOCUMENTS.iter().find(|(e, _)| *e == ext) else { return Reply::text(403, REFUSED) };
    if !plain {
        return Reply::text(403, REFUSED);
    }
    let Ok(root) = fs::canonicalize(main_clone) else { return Reply::text(404, "not found") };
    let Ok(target) = fs::canonicalize(main_clone.join(rel_path)) else { return Reply::text(404, "not found") };
    let Ok(inside) = target.strip_prefix(&root) else { return Reply::text(403, REFUSED) };
    if inside.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
        return Reply::text(403, REFUSED);
    }
    if !target.is_file() {
        return Reply::text(404, "not found");
    }
    match fs::read(&target) {
        Ok(body) => Reply { status: 200, content_type, body },
        Err(_) => Reply::text(404, "not found"),
    }
}

/// Decodes `%XX` escapes; `None` for a broken escape or bytes that are not
/// UTF-8. `+` stays `+` (a path, not a form).
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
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

/// Serves `site` on `127.0.0.1:<port>` until the process ends, watching its
/// main clone, synced model folder and inbox for the change stream.
pub fn serve(site: Site) -> io::Result<()> {
    let hub = Arc::new(Hub::default());
    let folders: Vec<&Path> = [&site.main_clone, &site.models].into_iter().chain(&site.inbox).map(PathBuf::as_path).collect();
    let _watch = watch::start(&folders, Arc::clone(&hub)).map_err(io::Error::other)?;
    let server = tiny_http::Server::http(("127.0.0.1", site.port)).map_err(io::Error::other)?;
    let times = print_time::cache_path(&site.ledger);
    print_time::start(site.main_clone.clone(), site.models.clone(), times, print_time::APP.into(), Arc::clone(&hub));
    println!("print-library: serving http://127.0.0.1:{}/", site.port);
    // One request at a time: a write's read, check and rename are never
    // interleaved with another's.
    for mut request in server.incoming_requests() {
        let header = |name: &'static str| {
            request
                .headers()
                .iter()
                .find(|h| h.field.equiv(name))
                .map(|h| h.value.as_str().to_string())
        };
        let (host, origin) = (header("Host"), header("Origin"));
        let method = request.method().as_str().to_string();
        let mut body = Vec::new();
        // Read one byte past the limit, so an oversized body is refused (413), not cut.
        let _ = io::Read::read_to_end(&mut io::Read::take(request.as_reader(), MAX_BODY as u64 + 1), &mut body);
        let url = request.url().to_string();
        let reply = handle_with_body(&site, &method, &url, host.as_deref(), origin.as_deref(), &body);
        if reply.status == 200 && reply.content_type == EVENT_STREAM {
            let changes = hub.subscribe();
            let writer = request.into_writer();
            thread::spawn(move || stream(writer, changes));
            continue;
        }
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

/// Writes the change stream to one page until it goes away. The response is
/// written by hand, not through `tiny_http::Response`, so that each event
/// leaves at once instead of waiting in a chunk buffer.
fn stream(mut out: Box<dyn Write + Send>, changes: std::sync::mpsc::Receiver<u64>) {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {EVENT_STREAM}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\nretry: 1000\n\n"
    );
    if out.write_all(head.as_bytes()).and_then(|()| out.flush()).is_err() {
        return;
    }
    loop {
        let chunk = match changes.recv_timeout(KEEPALIVE) {
            Ok(seq) => format!("event: change\ndata: {seq}\n\n"),
            Err(RecvTimeoutError::Timeout) => ": keep\n\n".to_string(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // A write that fails means the page went away; dropping `changes`
        // takes it off the hub at the next notice.
        if out.write_all(chunk.as_bytes()).and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}
