//! The file watcher and the change notices it pushes to open pages (#935).
//!
//! `serve` watches these folders, recursively: the notebook's **main clone**,
//! the **synced model folder** and, when one is configured, the **inbox**.
//! Every change the OS reports there is filtered by [`relevant`], and a run of relevant changes becomes **one
//! notice** ([`Coalescer`]): a checkout or a gather run that touches hundreds
//! of files redraws an open page once, not hundreds of times.
//!
//! A notice says only "something changed" and carries a sequence number; the
//! page answers it by refetching the scan (`GET /api/projects`), so the scan
//! stays the one place that decides what a project holds. Notices reach the
//! pages through the [`Hub`], which `server` streams to each open page as
//! server-sent events on `GET /api/events`.
//!
//! **What counts.** Anything in any of them (a write-up, a `library.yaml`,
//! the queue file, a note, a source, a model file arriving or leaving),
//! except:
//!
//! - anything inside a `.git` folder: git's own bookkeeping, which a fetch or
//!   a `git status` rewrites without changing a project;
//! - editor and tool temp files ([`is_temp_name`]): vim's swap files and its
//!   `4913` probe, emacs's lock and autosave files, backups ending in `~`,
//!   `.DS_Store`, and any `.tmp` (gather's and the safe writes' own
//!   copy-then-rename temporaries among them; the rename that follows is the
//!   change that counts).
//!
//! **The app's own writes.** A write made from the page changes files too,
//! so it is followed by a notice like any other, and the page refetches and
//! draws again. That draw shows what the write's own answer already put on
//! the page, so nothing visible moves (`page/src/live.ts` says why).
//!
//! **Long runs.** A run of changes longer than [`CAP`] (a large gather, a
//! slow checkout) sends a notice every [`CAP`] while it lasts, not one in
//! total, so the page shows progress.

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};

/// How long the folders must stay quiet before a notice goes out.
pub const QUIET: Duration = Duration::from_millis(200);
/// The longest a notice waits while changes keep arriving, so a long run
/// still shows progress.
pub const CAP: Duration = Duration::from_secs(2);

/// Whether a file name is an editor's or a tool's temporary file.
pub fn is_temp_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.ends_with('~')
        || name == "4913"
        || name == ".DS_Store"
        || name.starts_with(".#")
        || (name.len() > 1 && name.starts_with('#') && name.ends_with('#'))
        || [".swp", ".swo", ".swx", ".tmp"].iter().any(|ext| lower.ends_with(ext))
}

/// The folders being watched, as given and as the OS names them (macOS
/// reports `/private/var/...` for a folder given as `/var/...`).
#[derive(Debug, Clone)]
pub struct Roots {
    roots: Vec<PathBuf>,
}

impl Roots {
    pub fn new(folders: &[&Path]) -> Roots {
        let mut roots = Vec::new();
        for folder in folders {
            roots.push(folder.to_path_buf());
            if let Ok(canonical) = folder.canonicalize() {
                if !roots.contains(&canonical) {
                    roots.push(canonical);
                }
            }
        }
        Roots { roots }
    }

    /// Whether a change at `path` should reach the page. A path outside every
    /// root (which the watcher should never report) does not count.
    pub fn relevant(&self, path: &Path) -> bool {
        let Some(rel) = self.roots.iter().find_map(|root| path.strip_prefix(root).ok()) else {
            return false;
        };
        let names: Vec<_> = rel
            .components()
            .filter_map(|c| match c {
                Component::Normal(name) => Some(name.to_string_lossy()),
                _ => None,
            })
            .collect();
        if names.iter().any(|n| n == ".git") {
            return false;
        }
        names.last().is_none_or(|name| !is_temp_name(name))
    }
}

/// Whether one raw event should reach the page.
pub fn relevant(roots: &Roots, event: &notify::Event) -> bool {
    // An event with no path (an overflow, "rescan everything") always counts.
    if event.paths.is_empty() || event.need_rescan() {
        return true;
    }
    if matches!(event.kind, notify::EventKind::Access(_)) {
        return false;
    }
    event.paths.iter().any(|p| roots.relevant(p))
}

/// Folds a run of changes into one notice: the notice is due once [`QUIET`]
/// has passed with no change, or [`CAP`] since the run's first change.
#[derive(Debug, Clone)]
pub struct Coalescer {
    quiet: Duration,
    cap: Duration,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Coalescer {
    pub fn new(quiet: Duration, cap: Duration) -> Coalescer {
        Coalescer { quiet, cap, first: None, last: None }
    }

    /// A relevant change happened at `now`.
    pub fn note(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    /// When the pending notice is due; `None` when nothing is pending.
    pub fn deadline(&self) -> Option<Instant> {
        Some((self.last? + self.quiet).min(self.first? + self.cap))
    }

    /// Whether a notice is due at `now`; if so the run ends here.
    pub fn take(&mut self, now: Instant) -> bool {
        match self.deadline() {
            Some(due) if now >= due => {
                self.first = None;
                self.last = None;
                true
            }
            _ => false,
        }
    }
}

/// The open pages' subscriptions. Each [`Hub::subscribe`] is one page's
/// stream; a page that went away is dropped at the next notice.
#[derive(Debug, Default)]
pub struct Hub {
    inner: Mutex<HubState>,
}

#[derive(Debug, Default)]
struct HubState {
    seq: u64,
    pages: Vec<Sender<u64>>,
}

impl Hub {
    pub fn subscribe(&self) -> Receiver<u64> {
        let (tx, rx) = mpsc::channel();
        self.inner.lock().expect("hub lock").pages.push(tx);
        rx
    }

    /// Sends one notice to every open page; returns its sequence number.
    pub fn publish(&self) -> u64 {
        let mut state = self.inner.lock().expect("hub lock");
        state.seq += 1;
        let seq = state.seq;
        state.pages.retain(|page| page.send(seq).is_ok());
        seq
    }

    /// How many pages are listening.
    pub fn pages(&self) -> usize {
        self.inner.lock().expect("hub lock").pages.len()
    }
}

/// A running watch. Dropping it stops the OS watcher; its thread ends with
/// it.
pub struct Watch {
    _watcher: notify::RecommendedWatcher,
}

/// Starts watching `folders` recursively, publishing one notice to `hub` per
/// run of relevant changes.
pub fn start(folders: &[&Path], hub: Arc<Hub>) -> notify::Result<Watch> {
    start_with(folders, hub, QUIET, CAP)
}

/// [`start`] with its timings given, for the tests.
pub fn start_with(folders: &[&Path], hub: Arc<Hub>, quiet: Duration, cap: Duration) -> notify::Result<Watch> {
    let roots = Roots::new(folders);
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    for folder in folders {
        watcher.watch(folder, RecursiveMode::Recursive)?;
    }
    thread::spawn(move || {
        let mut run = Coalescer::new(quiet, cap);
        loop {
            let next = match run.deadline() {
                Some(due) => rx.recv_timeout(due.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match next {
                // A watcher error (an unreadable folder, say) may hide a
                // change, so it counts as one.
                Ok(Err(_)) => run.note(Instant::now()),
                Ok(Ok(event)) if relevant(&roots, &event) => run.note(Instant::now()),
                Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if run.take(Instant::now()) {
                hub.publish();
            }
        }
    });
    Ok(Watch { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_names() {
        for name in [".README.md.swp", "x.swo", "4913", "notes.md~", ".#README.md", "#README.md#", ".DS_Store", ".box.stl.gather-12.tmp"] {
            assert!(is_temp_name(name), "{name}");
        }
        for name in ["README.md", "library.yaml", "queue.yaml", "supplies.yaml", "box.stl", "#", "tmp", "swp.md"] {
            assert!(!is_temp_name(name), "{name}");
        }
    }

    #[test]
    fn git_and_temp_paths_do_not_count() {
        let roots = Roots::new(&[Path::new("/n"), Path::new("/m")]);
        assert!(roots.relevant(Path::new("/n/projects/a/README.md")));
        assert!(roots.relevant(Path::new("/n/queue.yaml")));
        assert!(roots.relevant(Path::new("/m/projects/a/box.stl")));
        assert!(roots.relevant(Path::new("/n/projects/a")), "a folder arriving or leaving counts");
        assert!(!roots.relevant(Path::new("/n/.git/index")));
        assert!(!roots.relevant(Path::new("/n/.git")));
        assert!(!roots.relevant(Path::new("/n/.git/refs/heads/main.lock")));
        assert!(!roots.relevant(Path::new("/n/projects/a/.README.md.swp")));
        assert!(!roots.relevant(Path::new("/elsewhere/README.md")));
    }

    #[test]
    fn a_run_is_one_notice_after_the_quiet() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut c = Coalescer::new(ms(200), ms(2000));
        assert!(!c.take(t0));
        for i in 0..100 {
            c.note(t0 + ms(i));
            assert!(!c.take(t0 + ms(i)));
        }
        assert!(!c.take(t0 + ms(250)));
        assert!(c.take(t0 + ms(300)));
        assert!(!c.take(t0 + ms(400)), "the run ended with its notice");
    }

    #[test]
    fn a_long_run_is_capped() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut c = Coalescer::new(ms(200), ms(2000));
        let mut notices = 0;
        for i in (0..5000).step_by(50) {
            c.note(t0 + ms(i));
            notices += usize::from(c.take(t0 + ms(i)));
        }
        assert_eq!(notices, 2, "one notice per two seconds of steady change");
    }

    #[test]
    fn the_hub_drops_a_page_that_went_away() {
        let hub = Hub::default();
        let kept = hub.subscribe();
        drop(hub.subscribe());
        assert_eq!(hub.pages(), 2);
        assert_eq!(hub.publish(), 1);
        assert_eq!(hub.pages(), 1);
        assert_eq!(kept.try_recv(), Ok(1));
    }
}
