//! The automatic gather: while `serve` runs, a model file made in any
//! checkout is copied to the synced model folder by itself.
//!
//! It watches the main clone and the checkouts folder and runs the whole
//! gather (its rules and guarantees unchanged) once at start, for
//! whatever was made while the app was off, and then once per run of
//! changes. The copies land in the synced model folder, which
//! `crate::watch` already watches, so an open page redraws with no wiring
//! between the two. The synced folder is never watched here, so a gather
//! cannot set off another.
//!
//! **Why the wait is short.** A checkout is often removed minutes after its
//! last export, and git never held its model files. A file modified within the
//! quiet window may be half written, so it is left for another gather one
//! window later ([`gather_settled`] says why a half copy would be kept).
//!
//! **What counts** ([`wants_gather`]): a model file that exists, or a folder
//! that exists (one renamed into place is reported without the files in it).
//! Never anything inside a `.git` folder, and never a file going away:
//! gather deletes nothing.
//!
//! **Failures.** A checkout removed while gather walks it fails that run, so
//! a failed run is tried again, waiting twice as long each time up to
//! [`RETRY_CAP`], until one succeeds. A copy that fails holds back only
//! itself: the rest of the run is still copied. The log names each new failure once.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};

use crate::config::Config;
use crate::gather::{gather_settled, Action, Mode};
use crate::models::is_model;
use crate::watch::{Coalescer, Roots};

/// How long the checkouts must stay quiet before a gather.
pub const QUIET: Duration = Duration::from_secs(1);
/// The longest a gather waits while changes keep arriving.
pub const CAP: Duration = Duration::from_secs(5);
/// The longest wait between tries while gathers keep failing.
pub const RETRY_CAP: Duration = Duration::from_secs(60);

/// A running automatic gather. Dropping it stops the OS watcher; its thread
/// ends with it.
pub struct AutoGather {
    _watcher: notify::RecommendedWatcher,
}

/// Whether one raw event may have brought a model file.
pub fn wants_gather(roots: &Roots, event: &notify::Event) -> bool {
    // An event with no path (an overflow, "rescan everything") always counts.
    if event.paths.is_empty() || event.need_rescan() {
        return true;
    }
    if matches!(event.kind, notify::EventKind::Access(_)) {
        return false;
    }
    event.paths.iter().any(|path| {
        let model = path.file_name().is_some_and(|name| is_model(&name.to_string_lossy()));
        roots.relevant(path) && (path.is_dir() || (model && path.is_file()))
    })
}

/// Gathers now, then after every run of changes in `config`'s checkouts.
/// `config` must have passed its check, which keeps the synced model folder
/// apart from every checkout.
pub fn start(config: Config) -> notify::Result<AutoGather> {
    start_with(config, QUIET, CAP)
}

/// [`start`] with its timings given, for the tests.
pub fn start_with(config: Config, quiet: Duration, cap: Duration) -> notify::Result<AutoGather> {
    let folders = [config.main_clone.as_path(), config.checkouts.as_path()];
    let roots = Roots::new(&folders);
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    // Watching starts before the first gather, so nothing falls between.
    for folder in folders {
        watcher.watch(folder, RecursiveMode::Recursive)?;
    }
    thread::spawn(move || {
        let mut run = Coalescer::new(quiet, cap);
        let mut failing: Option<Failing> = None;
        if attempt(&config, quiet, &mut failing) {
            run.note(Instant::now());
        }
        loop {
            let retry = failing.as_ref().map(|f| f.retry_at);
            let next = match run.deadline().into_iter().chain(retry).min() {
                Some(due) => rx.recv_timeout(due.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match next {
                // A watcher error may hide a change, so it counts as one.
                Ok(Err(_)) => run.note(Instant::now()),
                Ok(Ok(event)) if wants_gather(&roots, &event) => run.note(Instant::now()),
                Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            let due = run.take(now) || failing.as_ref().is_some_and(|f| now >= f.retry_at);
            if due && attempt(&config, quiet, &mut failing) {
                run.note(Instant::now());
            }
        }
    });
    Ok(AutoGather { _watcher: watcher })
}

/// The gathers that have failed since the last one that worked.
struct Failing {
    message: String,
    wait: Duration,
    retry_at: Instant,
}

/// One gather, logged when it copied something or newly failed. Returns
/// whether it left out a file that may still be being written.
fn attempt(config: &Config, quiet: Duration, failing: &mut Option<Failing>) -> bool {
    match gather_settled(config, Mode::Copy, quiet) {
        Ok(report) => {
            for e in &report.entries {
                match e.action {
                    Action::Copy => println!("print-library: gathered {}  from {}", e.path, e.from),
                    Action::Update => println!("print-library: gathered {}  from {} (replaced an older copy)", e.path, e.from),
                    Action::Same | Action::LeftAlone => {}
                }
            }
            if report.failed.is_empty() {
                if failing.take().is_some() {
                    println!("print-library: the automatic gather works again");
                }
            } else {
                failed(failing, quiet, report.failed.join("; "));
            }
            !report.unsettled.is_empty()
        }
        Err(e) => {
            failed(failing, quiet, e.to_string());
            false
        }
    }
}

/// Schedules the next try, and logs `message` unless the last try said it.
fn failed(failing: &mut Option<Failing>, quiet: Duration, message: String) {
    if failing.as_ref().is_none_or(|f| f.message != message) {
        eprintln!("print-library: the automatic gather failed and will be tried again: {message}");
    }
    let wait = failing.as_ref().map_or(quiet, |f| (f.wait * 2).min(RETRY_CAP));
    *failing = Some(Failing { message, wait, retry_at: Instant::now() + wait });
}
