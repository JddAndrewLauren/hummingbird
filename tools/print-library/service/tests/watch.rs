//! The file watcher and the change stream (#935), on a fresh copy of the
//! invented fixture library and the OS's real file events.
//!
//! Each test watches with a short quiet window, lets the fixture build's own
//! writes settle, then changes files from "outside" and counts notices.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use print_library::fixture::{self, Built};
use print_library::scan;
use print_library::server::{self, Site};
use print_library::watch::{self, Hub, Watch};

const QUIET: Duration = Duration::from_millis(150);
const CAP: Duration = Duration::from_secs(3);
/// How long a test waits for a notice it expects.
const WAIT: Duration = Duration::from_secs(10);
/// How long a test listens for a notice it does not expect.
const HUSH: Duration = Duration::from_millis(1500);

struct Watched {
    _dir: tempfile::TempDir,
    built: Built,
    _watch: Watch,
    notices: Receiver<u64>,
}

fn watched() -> Watched {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    let hub = Arc::new(Hub::default());
    let notices = hub.subscribe();
    let watch = watch::start_with(&[&built.main_clone, &built.models], hub, QUIET, CAP).unwrap();
    let w = Watched { _dir: dir, built, _watch: watch, notices };
    // The fixture build's own writes may still be reported; let them pass.
    settle(&w.notices);
    w
}

/// Drains notices until none arrives for `HUSH`.
fn settle(notices: &Receiver<u64>) {
    while notices.recv_timeout(HUSH).is_ok() {}
}

/// Waits for one notice, then asserts no second one follows.
fn exactly_one(notices: &Receiver<u64>) {
    notices.recv_timeout(WAIT).expect("a change notice");
    assert!(notices.recv_timeout(HUSH).is_err(), "a second notice for one change");
}

fn edit_title(main_clone: &Path, project: &str, title: &str) {
    let readme = main_clone.join("projects").join(project).join("README.md");
    let text = fs::read_to_string(&readme).unwrap();
    let old = text.lines().find(|l| l.starts_with("# ")).expect("a title heading").to_string();
    fs::write(&readme, text.replacen(&old, &format!("# {title}"), 1)).unwrap();
}

#[test]
fn changing_a_write_up_is_one_notice() {
    let w = watched();
    edit_title(&w.built.main_clone, "phone-stand", "Phone stand, edited outside");
    exactly_one(&w.notices);
}

#[test]
fn a_burst_of_changes_is_one_notice() {
    let w = watched();
    let folder = w.built.main_clone.join("projects/herb-planter/notes");
    fs::create_dir_all(&folder).unwrap();
    for i in 0..300 {
        fs::write(folder.join(format!("note-{i}.md")), format!("note {i}\n")).unwrap();
    }
    for i in 0..300 {
        fs::write(folder.join(format!("note-{i}.md")), format!("note {i}, again\n")).unwrap();
    }
    exactly_one(&w.notices);
}

#[test]
fn changes_inside_the_git_folder_are_none() {
    let w = watched();
    let git = w.built.main_clone.join(".git");
    assert!(git.is_dir(), "the fixture's main clone is a git repo");
    for i in 0..20 {
        fs::write(git.join(format!("scratch-{i}")), "x").unwrap();
    }
    fs::write(git.join("index.lock"), "x").unwrap();
    fs::remove_file(git.join("index.lock")).unwrap();
    assert!(w.notices.recv_timeout(HUSH).is_err(), "git's own folder changed a page");
}

#[test]
fn editor_temp_files_are_none() {
    let w = watched();
    let folder = w.built.main_clone.join("projects/phone-stand");
    for name in [".README.md.swp", "4913", "README.md~", ".#README.md"] {
        fs::write(folder.join(name), "x").unwrap();
    }
    assert!(w.notices.recv_timeout(HUSH).is_err(), "an editor's temp file changed a page");
}

#[test]
fn a_new_model_file_is_a_notice_and_in_the_next_scan() {
    let w = watched();
    let target = w.built.models.join("projects/phone-stand/stand-v4.stl");
    fs::copy(w.built.models.join("projects/phone-stand/stand-v3.stl"), &target).unwrap();
    exactly_one(&w.notices);
    let projects = scan::scan(&w.built.main_clone, &w.built.models).unwrap();
    let stand = projects.iter().find(|p| p.id == "phone-stand").unwrap();
    assert!(stand.models.iter().any(|m| m.path == "projects/phone-stand/stand-v4"), "the new model is not in the scan");
}

#[test]
fn a_model_file_leaving_is_a_notice() {
    let w = watched();
    fs::remove_file(w.built.models.join("projects/spool-holder/arm.stl")).unwrap();
    exactly_one(&w.notices);
}

/// The whole path: `serve` on a socket, a page's `GET /api/events`, an
/// outside edit, and the `change` event arriving on the stream.
#[test]
fn the_change_stream_carries_a_notice_to_an_open_page() {
    let dir = tempfile::tempdir().unwrap();
    let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
    // With nothing queued, the print-time worker sends no notice of its own.
    fs::remove_file(built.main_clone.join("queue.yaml")).unwrap();
    let page = tempfile::tempdir().unwrap();
    fs::write(page.path().join("index.html"), "<!doctype html>").unwrap();
    // A fixed high port: the Host rule needs the port before the bind.
    let port = 49_000 + (std::process::id() % 1000) as u16;
    let site = Site { main_clone: built.main_clone.clone(), checkouts: built.checkouts.clone(), models: built.models.clone(), page: page.path().to_path_buf(), port, template: built.project_template.clone(), ledger: built.ledger.clone(), inbox: Some(built.inbox.clone()) };
    thread::spawn(move || server::serve(site));

    let deadline = Instant::now() + WAIT;
    let mut socket = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => break s,
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the server never listened: {e}"),
        }
    };
    socket.set_read_timeout(Some(WAIT)).unwrap();
    write!(socket, "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/event-stream\r\n\r\n").unwrap();
    let mut lines = BufReader::new(socket);
    let mut line = String::new();
    lines.read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), "HTTP/1.1 200 OK");
    let mut saw_type = false;
    loop {
        line.clear();
        lines.read_line(&mut line).unwrap();
        saw_type |= line.to_ascii_lowercase().starts_with("content-type: text/event-stream");
        if line == "\r\n" {
            break;
        }
    }
    assert!(saw_type, "the stream is not text/event-stream");

    // Let the fixture build's own writes pass before editing.
    thread::sleep(HUSH);
    edit_title(&built.main_clone, "cable-tidy", "Cable tidy, edited outside");
    loop {
        line.clear();
        assert!(lines.read_line(&mut line).unwrap() > 0, "the stream closed");
        if line.trim_end() == "event: change" {
            break;
        }
    }
    line.clear();
    lines.read_line(&mut line).unwrap();
    assert!(line.starts_with("data: "), "{line}");
}
