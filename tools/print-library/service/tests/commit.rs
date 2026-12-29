//! Committing from the page (#934), through `server::handle_with_body`,
//! over a fresh copy of the invented fixture library in a temp folder
//! (never the real notebook), with a bare repo beside it as `origin`:
//!
//! - after page edits to two files and an outside edit to a third, the
//!   commit holds exactly the two;
//! - a file changed by the page and by something else is left out unless
//!   named, and committed when it is;
//! - a commit is refused, staging nothing, while a merge or rebase is in
//!   progress, on a detached HEAD, or when a file changed since it was drawn;
//! - no path pushes, stashes or changes branch;
//! - the count rises with each saved edit and is zero after the commit,
//!   which answers the new commit's short id.

use std::fs;
use std::path::Path;
use std::process::Command;

use print_library::fixture;
use print_library::server::{handle, handle_with_body, Reply, Site};
use serde_json::{json, Value};

const HOST: Option<&str> = Some("127.0.0.1:4926");
const ORIGIN: Option<&str> = Some("http://127.0.0.1:4926");

struct Lib {
    dir: tempfile::TempDir,
    site: Site,
}

fn git(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(repo).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn json_of(r: &Reply) -> Value {
    serde_json::from_slice(&r.body).unwrap_or_else(|_| panic!("{} not JSON: {}", r.status, String::from_utf8_lossy(&r.body)))
}

impl Lib {
    fn new() -> Lib {
        let dir = tempfile::tempdir().unwrap();
        let built = fixture::build(&fixture::shipped(), dir.path()).unwrap();
        // An `origin` the page must never push to.
        let remote = dir.path().join("origin.git");
        git(dir.path(), &["init", "-q", "--bare", remote.to_str().unwrap()]);
        git(&built.main_clone, &["remote", "add", "origin", remote.to_str().unwrap()]);
        git(&built.main_clone, &["push", "-q", "origin", "main"]);
        let site = Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page: dir.path().join("no-page"), port: 4926, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) };
        Lib { dir, site }
    }

    fn repo(&self) -> &Path {
        &self.site.main_clone
    }

    fn send(&self, method: &str, url: &str, body: Value) -> Reply {
        handle_with_body(&self.site, method, url, HOST, ORIGIN, body.to_string().as_bytes())
    }

    fn project(&self, id: &str) -> Value {
        let r = handle(&self.site, "GET", "/api/projects", HOST, None);
        json_of(&r)["projects"].as_array().unwrap().iter().find(|p| p["id"] == id).cloned().unwrap()
    }

    /// A page edit of one write-up field.
    fn edit_title(&self, id: &str, title: &str) {
        let revision = self.project(id)["revision"].clone();
        let r = self.send("PATCH", &format!("/api/writeup/{id}"), json!({ "revision": revision, "field": "title", "value": title }));
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    }

    /// A page rename of one of the herb planter's groups.
    fn rename_group(&self, group: &str, name: &str) {
        let revision = self.project("herb-planter")["tree"]["revision"].clone();
        let r = self.send("PATCH", &format!("/api/projects/herb-planter/groups/{group}"), json!({ "revision": revision, "name": name }));
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    }

    /// An edit by something other than the page.
    fn outside(&self, rel: &str, extra: &str) {
        let path = self.repo().join(rel);
        let mut text = fs::read_to_string(&path).unwrap();
        text.push_str(extra);
        fs::write(path, text).unwrap();
    }

    fn status(&self) -> Value {
        let r = handle(&self.site, "GET", "/api/commit", HOST, None);
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        json_of(&r)
    }

    fn files(&self) -> Vec<(String, bool)> {
        self.status()["files"].as_array().unwrap().iter().map(|f| (f["path"].as_str().unwrap().to_string(), f["mine"].as_bool().unwrap())).collect()
    }

    /// Commits the named files at the revisions the status draws now.
    fn commit(&self, message: &str, paths: &[&str]) -> Reply {
        let status = self.status();
        let picks: Vec<Value> = paths
            .iter()
            .map(|p| {
                let f = status["files"].as_array().unwrap().iter().find(|f| f["path"] == *p);
                json!({ "path": p, "revision": f.map_or(json!("absent"), |f| f["revision"].clone()) })
            })
            .collect();
        self.send("POST", "/api/commit", json!({ "message": message, "files": picks }))
    }

    fn committed(&self) -> Vec<String> {
        let mut v: Vec<String> = git(self.repo(), &["show", "--name-only", "--format=", "HEAD"]).lines().map(str::to_string).collect();
        v.sort();
        v
    }

    fn staged(&self) -> String {
        git(self.repo(), &["diff", "--cached", "--name-only"])
    }

    /// Everything a push, stash or branch change would move.
    fn refs(&self) -> (String, String, String, String) {
        (
            git(self.repo(), &["symbolic-ref", "HEAD"]),
            git(self.repo(), &["for-each-ref", "--format=%(refname)", "refs/heads", "refs/remotes", "refs/stash"]),
            git(&self.dir.path().join("origin.git"), &["rev-parse", "main"]),
            git(self.repo(), &["stash", "list"]),
        )
    }
}

const TOOL_WALL: &str = "projects/tool-wall/README.md";
const SPOOL: &str = "projects/spool-holder/README.md";
const PHONE: &str = "projects/phone-stand/README.md";
const HERB_TREE: &str = "projects/herb-planter/library.yaml";

#[test]
fn the_commit_holds_exactly_the_two_files_the_page_wrote_not_the_outside_edit() {
    let lib = Lib::new();
    let before = lib.refs();
    let head = git(lib.repo(), &["rev-parse", "HEAD"]);
    assert_eq!(lib.files(), vec![], "a fresh fixture has nothing to commit");

    lib.edit_title("tool-wall", "Tool wall, second wall");
    assert_eq!(lib.files().len(), 1, "the count rises with the first saved edit");
    lib.rename_group("g4pl02", "Plain pot");
    assert_eq!(lib.files().len(), 2, "and with the second");
    lib.outside(SPOOL, "\nEdited in an editor, not committed yet.\n");
    assert_eq!(lib.files(), vec![(HERB_TREE.to_string(), true), (TOOL_WALL.to_string(), true)], "an outside-only change is never listed");

    let status = lib.status();
    assert_eq!(status["branch"], "main");
    assert_eq!(status["blocked"], Value::Null);
    assert_eq!(status["message"], "Arranged the groups of herb-planter; Edited the write-up of tool-wall");

    let r = lib.commit("Rename the plain pot; retitle the tool wall", &[TOOL_WALL, HERB_TREE]);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let made = json_of(&r);
    let id = git(lib.repo(), &["rev-parse", "--short", "HEAD"]);
    assert_eq!(made["commit"], id.as_str());
    assert_eq!(made["branch"], "main");
    assert_eq!(made["status"]["files"], json!([]), "the count is back to zero");

    assert_eq!(lib.committed(), vec![HERB_TREE, TOOL_WALL]);
    assert_eq!(git(lib.repo(), &["rev-parse", "HEAD~1"]), head, "one commit, on the branch that was checked out");
    assert_eq!(git(lib.repo(), &["log", "-1", "--format=%an <%ae>%n%B", "HEAD"]), "fixture <fixture@example.invalid>\nRename the plain pot; retitle the tool wall", "the clone's author, the message as typed, nothing added");
    assert_eq!(git(lib.repo(), &["status", "--porcelain"]), format!("M {SPOOL}"), "the outside edit is still there, uncommitted");
    assert_eq!(lib.staged(), "");
    let after = lib.refs();
    assert_eq!((&after.0, &after.2, &after.3), (&before.0, &before.2, &before.3), "no push, branch change or stash");
}

#[test]
fn a_file_changed_by_the_page_and_outside_is_left_out_unless_ticked() {
    let lib = Lib::new();
    // Outside after the page's edit...
    lib.edit_title("tool-wall", "Tool wall, again");
    lib.outside(TOOL_WALL, "\nA line from an editor.\n");
    // ...and outside before the page's edit.
    lib.outside(PHONE, "\nHalf-finished thought.\n");
    lib.edit_title("phone-stand", "Phone stand, third take");
    lib.edit_title("spool-holder", "Spool holder, wall-mounted");
    assert_eq!(lib.files(), vec![(SPOOL.to_string(), true), (PHONE.to_string(), false), (TOOL_WALL.to_string(), false)]);
    assert_eq!(lib.status()["message"], "Edited the write-up of spool-holder", "the message sums up the page's own files");

    // The default: the page's own file alone.
    let r = lib.commit("Spool holder title", &[SPOOL]);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(lib.committed(), vec![SPOOL]);
    assert_eq!(lib.files(), vec![(PHONE.to_string(), false), (TOOL_WALL.to_string(), false)], "the shared ones stay listed");

    // Ticked: it goes in, outside lines and all.
    let r = lib.commit("Tool wall, with the editor's line", &[TOOL_WALL]);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(lib.committed(), vec![TOOL_WALL]);
    assert!(git(lib.repo(), &["show", "HEAD:projects/tool-wall/README.md"]).contains("A line from an editor."));
    assert_eq!(lib.files(), vec![(PHONE.to_string(), false)]);
}

#[test]
fn an_edit_after_a_commit_made_outside_is_the_pages_again() {
    let lib = Lib::new();
    lib.outside(TOOL_WALL, "\nHand edit.\n");
    lib.edit_title("tool-wall", "Tool wall");
    assert_eq!(lib.files(), vec![(TOOL_WALL.to_string(), false)]);
    git(lib.repo(), &["commit", "-q", "-am", "by hand"]);
    assert_eq!(lib.files(), vec![], "committed outside: nothing left to commit");
    lib.edit_title("tool-wall", "Tool wall, clean");
    assert_eq!(lib.files(), vec![(TOOL_WALL.to_string(), true)]);
}

#[test]
fn a_commit_is_refused_while_a_merge_or_rebase_is_in_progress_and_nothing_is_staged() {
    let lib = Lib::new();
    lib.edit_title("tool-wall", "Tool wall, refused");
    let head = git(lib.repo(), &["rev-parse", "HEAD"]);
    let git_dir = lib.repo().join(".git");
    for (mark, word, dir) in [("MERGE_HEAD", "a merge", false), ("rebase-merge", "a rebase", true), ("rebase-apply", "a rebase", true)] {
        let path = git_dir.join(mark);
        if dir {
            fs::create_dir(&path).unwrap();
        } else {
            fs::write(&path, format!("{head}\n")).unwrap();
        }
        let status = lib.status();
        assert!(status["blocked"].as_str().unwrap().starts_with(word), "{mark}: {status}");
        let r = lib.commit("refused", &[TOOL_WALL]);
        assert_eq!(r.status, 409, "{mark}: {}", String::from_utf8_lossy(&r.body));
        assert!(json_of(&r)["error"].as_str().unwrap().contains(word));
        assert_eq!(lib.staged(), "", "{mark}: nothing staged");
        assert_eq!(git(lib.repo(), &["rev-parse", "HEAD"]), head, "{mark}: no commit");
        if dir {
            fs::remove_dir(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
    }
    assert_eq!(lib.commit("now it goes", &[TOOL_WALL]).status, 200);
}

#[test]
fn a_detached_head_is_refused_and_never_moved() {
    let lib = Lib::new();
    lib.edit_title("tool-wall", "Tool wall, detached");
    git(lib.repo(), &["checkout", "-q", "--detach"]);
    let head = git(lib.repo(), &["rev-parse", "HEAD"]);
    let status = lib.status();
    assert_eq!(status["branch"], Value::Null);
    assert!(status["blocked"].as_str().unwrap().contains("detached"));
    assert_eq!(lib.commit("refused", &[TOOL_WALL]).status, 409);
    assert_eq!(git(lib.repo(), &["rev-parse", "HEAD"]), head);
    assert_eq!(lib.staged(), "");
}

#[test]
fn a_file_that_changed_since_it_was_drawn_is_refused_and_nothing_is_staged() {
    let lib = Lib::new();
    lib.edit_title("tool-wall", "Tool wall, drawn");
    let drawn = lib.status()["files"][0]["revision"].clone();
    lib.outside(TOOL_WALL, "\nLanded while the card was open.\n");
    let r = lib.send("POST", "/api/commit", json!({ "message": "stale", "files": [{ "path": TOOL_WALL, "revision": drawn }] }));
    assert_eq!(r.status, 409, "{}", String::from_utf8_lossy(&r.body));
    assert_eq!(json_of(&r)["status"]["files"][0]["mine"], false, "the answer draws it afresh, now shared");
    assert_eq!(lib.staged(), "");
}

#[test]
fn only_files_the_page_changed_can_be_named_and_a_message_is_needed() {
    let lib = Lib::new();
    lib.edit_title("tool-wall", "Tool wall");
    lib.outside(SPOOL, "\nOutside only.\n");
    assert_eq!(lib.commit("sneak it in", &[TOOL_WALL, SPOOL]).status, 422);
    assert_eq!(lib.commit("   ", &[TOOL_WALL]).status, 422);
    assert_eq!(lib.commit("nothing", &[]).status, 422);
    assert_eq!(lib.staged(), "");
    let r = handle_with_body(&lib.site, "POST", "/api/commit", HOST, Some("http://evil.example"), b"{}");
    assert_eq!(r.status, 403, "a commit from another origin is refused");
}

#[test]
fn other_staged_changes_stay_staged_and_out_of_the_commit() {
    let lib = Lib::new();
    lib.outside(SPOOL, "\nStaged by hand.\n");
    git(lib.repo(), &["add", SPOOL]);
    lib.edit_title("tool-wall", "Tool wall");
    assert_eq!(lib.commit("tool wall", &[TOOL_WALL]).status, 200);
    assert_eq!(lib.committed(), vec![TOOL_WALL]);
    assert_eq!(lib.staged(), SPOOL);
}

#[test]
fn a_new_project_and_the_queue_are_committed_too() {
    let lib = Lib::new();
    let r = lib.send("POST", "/api/projects", json!({ "title": "Bench light", "date": "2026-12-17" }));
    assert_eq!(r.status, 201);
    let rows = handle(&lib.site, "GET", "/api/queue", HOST, None);
    let revision = json_of(&rows)["revision"].clone();
    assert_eq!(lib.send("POST", "/api/queue/clear-printed", json!({ "revision": revision })).status, 200);
    let files = lib.files();
    assert_eq!(files, vec![("projects/bench-light/README.md".to_string(), true), ("queue.yaml".to_string(), true)]);
    let message = lib.status()["message"].as_str().unwrap().to_string();
    assert_eq!(message, "Started the project bench-light; Changed the print queue");
    assert_eq!(lib.commit(&message, &["projects/bench-light/README.md", "queue.yaml"]).status, 200);
    assert_eq!(lib.committed(), vec!["projects/bench-light/README.md", "queue.yaml"]);
    assert_eq!(git(lib.repo(), &["status", "--porcelain"]), "");
}

#[test]
fn putting_a_file_back_as_committed_drops_it() {
    let lib = Lib::new();
    let title = lib.project("tool-wall")["title"].as_str().unwrap().to_string();
    lib.edit_title("tool-wall", "Something else");
    assert_eq!(lib.files().len(), 1);
    lib.edit_title("tool-wall", &title);
    assert_eq!(lib.files(), vec![]);
}

#[test]
fn the_ledger_lives_outside_the_notebook_and_survives_a_restart() {
    let lib = Lib::new();
    lib.edit_title("tool-wall", "Tool wall");
    assert!(lib.site.ledger.is_file());
    assert!(!lib.site.ledger.starts_with(lib.repo()));
    assert_eq!(git(lib.repo(), &["status", "--porcelain"]), format!("M {TOOL_WALL}"), "nothing of the ledger's in the notebook");
    let again = lib.site.clone();
    let r = handle(&again, "GET", "/api/commit", HOST, None);
    assert_eq!(json_of(&r)["files"].as_array().unwrap().len(), 1);
}

#[test]
fn a_move_records_every_library_yaml_it_writes() {
    let lib = Lib::new();
    let rev = |id: &str| lib.project(id)["tree"]["revision"].clone();
    let body = json!({
        "from": { "project": "cable-tidy", "revision": rev("cable-tidy") },
        "model": "projects/cable-tidy/base-plate",
        "to": { "project": "herb-planter", "revision": rev("herb-planter"), "group": "g4pl02" },
    });
    let r = lib.send("POST", "/api/move", body);
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let mut on_disk: Vec<String> = git(lib.repo(), &["status", "--porcelain", "--untracked-files=all"]).lines().map(|l| l.trim_start()[2..].trim_start().to_string()).collect();
    on_disk.sort();
    assert!(!on_disk.is_empty());
    let listed: Vec<String> = lib.files().into_iter().map(|(p, mine)| {
        assert!(mine);
        p
    }).collect();
    assert_eq!(listed, on_disk, "every file the move wrote is listed, and nothing else");
}
