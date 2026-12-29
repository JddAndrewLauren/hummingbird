//! How long each queued model takes to print.
//!
//! No model file in the notebook carries a time: a 3MF saved from a slicer
//! holds its settings, not its slice. So while `serve` runs, a worker
//! ([`start`]) slices each queued model with Bambu Studio's command line
//! (no window opens) and keeps the time it answers.
//!
//! **What is sliced** ([`time_model`]), the first of these a model has:
//! 1. G-code, or a 3MF saved with every plate sliced: the time is read, not sliced;
//! 2. a 3MF with print settings: sliced with those ([`Basis::Settings`]);
//! 3. a 3MF without them, an STL or an OBJ: sliced with stock ones
//!    ([`PRINTER`], [`PROCESS`], [`FILAMENT`], tree supports where the part
//!    needs them), lying as the file has it ([`Basis::Defaults`]). The page
//!    marks these times as rough.
//!
//! A time is for one print of the file, warm-up included; every plate of a
//! 3MF counts.
//!
//! **Where times are kept.** [`CACHE_FILE`], beside the commit's ledger:
//! outside the notebook, never committed, safe to delete. An entry holds
//! the model's [`fingerprint`], so a file saved again is sliced again. A
//! model that could not be sliced is kept too, with why, and tried again
//! when its file changes or the service restarts.
//!
//! The worker wakes on the change notices the pages get (`crate::watch`),
//! slices one model at a time at low priority, and sends a notice after
//! each, so a time appears on an open page by itself. It also looks once a
//! minute, for a cache deleted meanwhile.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::queue::{self, Queue};
use crate::watch::Hub;

/// The cache's name, beside the commit's ledger.
pub const CACHE_FILE: &str = "print-times.json";
/// Where Bambu Studio is installed.
pub const APP: &str = "/Applications/BambuStudio.app/Contents";

/// The stock profiles a model with no settings of its own is sliced with.
pub const PRINTER: &str = "Bambu Lab X2D 0.4 nozzle";
pub const PROCESS: &str = "0.20mm Standard @BBL X2D";
pub const FILAMENT: &str = "Bambu PLA Basic @BBL X2D 0.4 nozzle";
const PLATE: &str = "Textured PEI Plate";
/// The printer's bed, in millimetres each way.
const BED: f32 = 256.0;

/// Part of every fingerprint: raise it when the settings above or the way a
/// time is found change, so kept times are found again.
const RULES: u32 = 1;
/// Why a part the slicer finds no place for on the bed has no time.
const NO_FIT: &str = "it does not fit on the printer's bed as it lies";
/// How often the worker looks at the queue unasked: the cache can be deleted,
/// or written by another copy of the service, with no notice to wake it.
const IDLE: Duration = Duration::from_secs(60);
/// The longest one slice may take.
const LIMIT: Duration = Duration::from_secs(600);

/// What a time was worked out from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    /// Read from a file that was already sliced.
    Sliced,
    /// Sliced with the file's own print settings.
    Settings,
    /// Sliced with the stock settings.
    Defaults,
}

/// What the page is told about one row's time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum PrintTime {
    /// One print of the file takes this long.
    Ready { seconds: u64, basis: Basis },
    /// Not worked out yet.
    Pending,
    Failed { why: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    fingerprint: String,
    time: PrintTime,
}

/// By model stem.
type Cache = BTreeMap<String, Entry>;

/// The cache's path, given the commit ledger's.
pub fn cache_path(ledger: &Path) -> PathBuf {
    ledger.with_file_name(CACHE_FILE)
}

/// A missing or unreadable cache is an empty one: it only saves work.
fn load(cache: &Path) -> Cache {
    fs::read(cache).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(cache: &Path, entries: &Cache) -> io::Result<()> {
    let dir = cache.parent().ok_or_else(|| io::Error::other("the cache has no folder"))?;
    let tmp = tempfile::Builder::new().prefix(".print-times.").tempfile_in(dir)?;
    fs::write(tmp.path(), serde_json::to_vec_pretty(entries)?)?;
    tmp.persist(cache).map_err(|e| e.error)?;
    Ok(())
}

/// The model's printable files as they are now: each one's extension, size
/// and modification time.
fn fingerprint(models: &Path, model: &str) -> String {
    let mut files: Vec<String> = queue::printable_files(models, model)
        .into_iter()
        .filter_map(|(ext, path)| {
            let meta = fs::metadata(path).ok()?;
            let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
            Some(format!("{ext}:{}:{at}", meta.len()))
        })
        .collect();
    files.sort();
    format!("{RULES};{}", files.join(";"))
}

/// Fills in each row's time from the cache at `cache`. A row whose file is
/// gone has none, nor does a printed one that was never timed.
pub fn fill(queue: &mut Queue, models: &Path, cache: &Path) {
    let entries = load(cache);
    for row in queue.rows.iter_mut().filter(|r| !r.missing) {
        let known = entries.get(&row.model).filter(|e| e.fingerprint == fingerprint(models, &row.model));
        row.time = match known {
            Some(e) => Some(e.time.clone()),
            None if row.state == "printed" => None,
            None => Some(PrintTime::Pending),
        };
    }
}

/// Times the first queued model that has no time, with the slicer in `app`.
/// Answers whether there was one.
pub fn time_next(main_clone: &Path, models: &Path, cache: &Path, app: &Path) -> io::Result<bool> {
    let mut queue = queue::read(main_clone, models)?;
    fill(&mut queue, models, cache);
    let Some(row) = queue.rows.iter().find(|r| r.time == Some(PrintTime::Pending)) else { return Ok(false) };
    // Taken first: a file saved during the slice no longer matches it.
    let fingerprint = fingerprint(models, &row.model);
    let time = match time_model(models, &row.model, app) {
        Ok((seconds, basis)) => PrintTime::Ready { seconds, basis },
        Err(why) => PrintTime::Failed { why },
    };
    let mut entries = load(cache);
    entries.insert(row.model.clone(), Entry { fingerprint, time });
    save(cache, &entries)?;
    Ok(true)
}

/// Starts the worker; it runs until the process ends.
pub fn start(main_clone: PathBuf, models: PathBuf, cache: PathBuf, app: PathBuf, hub: Arc<Hub>) {
    let notices = hub.subscribe();
    thread::spawn(move || {
        // A failure may have been the slicer's (not installed, say), so each
        // start tries again.
        let mut entries = load(&cache);
        entries.retain(|_, e| !matches!(e.time, PrintTime::Failed { .. }));
        if let Err(e) = save(&cache, &entries) {
            eprintln!("print-library: keeping print times: {e}");
        }
        loop {
            // Drained before the queue is read, so no change is missed.
            while notices.try_recv().is_ok() {}
            match time_next(&main_clone, &models, &cache, &app) {
                Ok(true) => {
                    hub.publish();
                    continue;
                }
                Ok(false) => {
                    if notices.recv_timeout(IDLE) == Err(RecvTimeoutError::Disconnected) {
                        return;
                    }
                }
                Err(e) => {
                    eprintln!("print-library: timing the queue: {e}");
                    if notices.recv().is_err() {
                        return;
                    }
                }
            }
        }
    });
}

/// How long one print of `model` takes, in seconds, and what that is from.
/// `Err` says why there is no answer.
fn time_model(models: &Path, model: &str, app: &Path) -> Result<(u64, Basis), String> {
    let files = queue::printable_files(models, model);
    let file = |ext: &str| files.iter().find(|(e, _)| e == ext).map(|(_, p)| p);
    if let Some(seconds) = file("gcode").and_then(|p| gcode_time(p)) {
        return Ok((seconds, Basis::Sliced));
    }
    let mut bare = None;
    if let Some(path) = file("3mf") {
        match read_3mf(path) {
            Some(Project { seconds: Some(s), .. }) => return Ok((s, Basis::Sliced)),
            Some(Project { settings: true, .. }) => return Ok((slice(app, path, Setup::Own)?, Basis::Settings)),
            Some(_) => bare = Some(path),
            // One that does not open leaves the model's other files.
            None => {}
        }
    }
    let path = bare
        .or_else(|| file("stl"))
        .or_else(|| file("obj"))
        .ok_or_else(|| "none of its files can be sliced here".to_string())?;
    let seconds = slice(app, path, Setup::Stock { arrange: true }).or_else(|why| {
        if why != NO_FIT {
            return Err(why);
        }
        // Bambu Studio will not arrange a part nearly as big as the bed,
        // though it slices one already in the middle of it. Only an STL is
        // moved here, so a 3MF's own STL stands in for it.
        let dir = tempfile::tempdir().map_err(|_| why.clone())?;
        let placed = dir.path().join("placed.stl");
        let stl = file("stl").and_then(|p| fs::read(p).ok()).and_then(centred).ok_or(why.clone())?;
        fs::write(&placed, stl).map_err(|_| why.clone())?;
        slice(app, &placed, Setup::Stock { arrange: false }).map_err(|_| why)
    })?;
    Ok((seconds, Basis::Defaults))
}

/// A binary STL moved to the middle of the bed, resting on it. `None` for
/// any other file, and for a part bigger than the bed.
fn centred(mut stl: Vec<u8>) -> Option<Vec<u8>> {
    let count = u32::from_le_bytes(stl.get(80..84)?.try_into().ok()?) as usize;
    if count == 0 || stl.len() != 84 + 50 * count {
        return None;
    }
    // Each triangle is a normal, then three corners of three floats.
    let corners = (0..count).flat_map(|t| (0..9).map(move |i| (84 + 50 * t + 12 + 4 * i, i % 3)));
    let read = |stl: &[u8], at: usize| f32::from_le_bytes(stl[at..at + 4].try_into().expect("four bytes"));
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (at, axis) in corners.clone() {
        let v = read(&stl, at);
        low[axis] = low[axis].min(v);
        high[axis] = high[axis].max(v);
    }
    if (0..2).any(|a| high[a] - low[a] > BED) {
        return None;
    }
    let shift = [(BED - low[0] - high[0]) / 2.0, (BED - low[1] - high[1]) / 2.0, -low[2]];
    for (at, axis) in corners {
        let v = read(&stl, at) + shift[axis];
        stl[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    Some(stl)
}

/// What a slice is given besides the file.
enum Setup {
    /// Nothing: a 3MF with its own settings and placing.
    Own,
    /// The stock settings, the parts arranged on the bed or left where they are.
    Stock { arrange: bool },
}

struct Project {
    /// Every plate's time, if the file was saved with all of them sliced.
    seconds: Option<u64>,
    /// It holds print settings.
    settings: bool,
}

fn read_3mf(path: &Path) -> Option<Project> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut text = |name: &str| {
        let mut text = String::new();
        if let Ok(entry) = zip.by_name(name) {
            let _ = entry.take(16 * 1024 * 1024).read_to_string(&mut text);
        }
        text
    };
    let info = text("Metadata/slice_info.config");
    // Only a sliced plate has a time, so one with parts and none is unsliced.
    let filled = text("Metadata/model_settings.config").split("<plate>").skip(1).filter(|p| p.contains("<model_instance>")).count();
    let plates: Vec<u64> = info
        .split("key=\"prediction\" value=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next()?.parse().ok())
        .collect();
    let settings = zip.index_for_name("Metadata/project_settings.config").is_some();
    Some(Project { seconds: Some(plates.iter().sum()).filter(|s| *s > 0 && plates.len() >= filled), settings })
}

/// The time a slicer wrote in its G-code's comments: Bambu Studio's and
/// OrcaSlicer's `total estimated time: 1h 2m 3s`, or PrusaSlicer's
/// `estimated printing time (normal mode) = 1h 2m 3s`.
fn gcode_time(path: &Path) -> Option<u64> {
    const MARKS: [&str; 2] = ["total estimated time: ", "estimated printing time (normal mode) = "];
    let reader = BufReader::new(fs::File::open(path).ok()?);
    reader.split(b'\n').map_while(Result::ok).filter(|l| l.starts_with(b";")).find_map(|line| {
        let line = String::from_utf8_lossy(&line);
        MARKS.iter().find_map(|m| duration(line.split_once(m)?.1))
    })
}

/// `1d 2h 3m 4s` in seconds, any part absent.
fn duration(text: &str) -> Option<u64> {
    let mut total = 0;
    for part in text.split_whitespace() {
        let (n, unit) = part.split_at_checked(part.len() - 1)?;
        let scale = match unit {
            "d" => 86_400,
            "h" => 3_600,
            "m" => 60,
            "s" => 1,
            _ => return None,
        };
        total += n.parse::<u64>().ok()? * scale;
    }
    Some(total).filter(|t| *t > 0)
}

/// Slices every plate of `path` and answers the total time in seconds.
fn slice(app: &Path, path: &Path, setup: Setup) -> Result<u64, String> {
    let binary = app.join("MacOS/BambuStudio");
    if !binary.is_file() {
        return Err("Bambu Studio is not installed".into());
    }
    let work = tempfile::tempdir().map_err(|e| format!("no temporary folder: {e}"))?;
    let mut command = Command::new("/usr/bin/nice");
    command
        .arg(&binary)
        .arg("--datadir")
        .arg(work.path().join("data"))
        .args(["--allow-newer-file", "--allow-mix-temp", "--orient", "0", "--debug", "1", "--outputdir"])
        .arg(work.path());
    if let Setup::Stock { arrange } = setup {
        let [printer, process, filament] = stock_settings(app, work.path())?;
        command
            .args(["--arrange", if arrange { "1" } else { "0" }, "--load-settings", &format!("{printer};{process}")])
            .args(["--load-filaments", &filament]);
    }
    let mut child = command
        .args(["--slice", "0"])
        .arg(path)
        .current_dir(work.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Bambu Studio did not start: {e}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < LIMIT => thread::sleep(Duration::from_millis(50)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match other {
                    Err(e) => format!("waiting for Bambu Studio: {e}"),
                    _ => format!("slicing took over {} minutes", LIMIT.as_secs() / 60),
                });
            }
        }
    };
    let result: Value = fs::read(work.path().join("result.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if !status.success() {
        let said = result["error_string"].as_str().unwrap_or("it gave no reason");
        if said.contains("no object fully inside it") {
            return Err(NO_FIT.into());
        }
        return Err(format!("Bambu Studio could not slice it: {said}"));
    }
    let plates = result["sliced_plates"].as_array().map(Vec::as_slice).unwrap_or_default();
    let seconds: f64 = plates.iter().filter_map(|p| p["total_predication"].as_f64()).sum(); // its spelling
    if seconds < 1.0 {
        return Err("Bambu Studio sliced it but gave no time".into());
    }
    Ok(seconds.round() as u64)
}

/// Writes the stock printer, process and filament settings into `dir` and
/// answers their paths.
fn stock_settings(app: &Path, dir: &Path) -> Result<[String; 3], String> {
    let profiles = app.join("Resources/profiles/BBL");
    let mut process = profile(&profiles.join("process"), PROCESS)?;
    for (key, value) in [("enable_support", "1"), ("support_type", "tree(auto)"), ("curr_bed_type", PLATE)] {
        process.insert(key.into(), json!(value));
    }
    let write = |name: &str, settings: Map<String, Value>| {
        let path = dir.join(name);
        fs::write(&path, Value::Object(settings).to_string()).map_err(|e| format!("writing {name}: {e}"))?;
        Ok::<_, String>(path.to_string_lossy().into_owned())
    };
    Ok([
        write("machine.json", profile(&profiles.join("machine"), PRINTER)?)?,
        write("process.json", process)?,
        write("filament.json", profile(&profiles.join("filament"), FILAMENT)?)?,
    ])
}

/// A Bambu Studio profile with everything it inherits and includes: its
/// command line does not look those up.
fn profile(folder: &Path, name: &str) -> Result<Map<String, Value>, String> {
    let read = |name: &str| -> Option<Map<String, Value>> { serde_json::from_slice(&fs::read(folder.join(format!("{name}.json"))).ok()?).ok() };
    let own = read(name).ok_or_else(|| format!("Bambu Studio has no profile called {name}"))?;
    let mut out = match own.get("inherits").and_then(Value::as_str).filter(|p| !p.is_empty()) {
        Some(parent) => profile(folder, parent)?,
        None => Map::new(),
    };
    for include in own.get("include").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        // An include may name a file of another folder; those are not needed.
        if folder.join(format!("{include}.json")).is_file() {
            let about = ["name", "type", "from", "instantiation", "inherits", "include"];
            out.extend(profile(folder, include)?.into_iter().filter(|(k, _)| !about.contains(&k.as_str())));
        }
    }
    out.extend(own.into_iter().filter(|(k, _)| k != "inherits" && k != "include"));
    out.insert("from".into(), json!("system"));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration("3h 43m 14s"), Some(13_394));
        assert_eq!(duration("1d 2h"), Some(93_600));
        assert_eq!(duration("59s\r"), Some(59));
        assert_eq!(duration("soon"), None);
        assert_eq!(duration("1é"), None);
        assert_eq!(duration(""), None);
    }

    #[test]
    fn a_part_is_centred_on_the_bed_unless_it_is_too_big() {
        let stl = |corners: [[f32; 3]; 3]| {
            let mut b = vec![0; 80];
            b.extend(1u32.to_le_bytes());
            b.extend([0; 12]);
            b.extend(corners.iter().flatten().flat_map(|v| v.to_le_bytes()));
            b.extend([0; 2]);
            b
        };
        let got = centred(stl([[0.0, -10.0, 5.0], [250.0, 0.0, 5.0], [0.0, 10.0, 9.0]])).unwrap();
        assert_eq!(got, stl([[3.0, 118.0, 0.0], [253.0, 128.0, 0.0], [3.0, 138.0, 4.0]]));
        assert_eq!(centred(stl([[0.0, 0.0, 0.0], [257.0, 0.0, 0.0], [0.0, 1.0, 0.0]])), None);
        assert_eq!(centred(b"solid text".to_vec()), None);
    }

    #[test]
    fn a_profile_carries_what_it_inherits_and_includes() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, v: Value| fs::write(dir.path().join(format!("{name}.json")), v.to_string()).unwrap();
        put("base", json!({ "name": "base", "a": "1", "b": "1", "c": "1" }));
        put("extra", json!({ "name": "extra", "b": "2", "c": "2" }));
        put("top", json!({ "name": "top", "inherits": "base", "include": ["extra", "elsewhere"], "c": "3" }));
        let got = Value::Object(profile(dir.path(), "top").unwrap());
        assert_eq!(got, json!({ "name": "top", "from": "system", "a": "1", "b": "2", "c": "3" }));
        assert!(profile(dir.path(), "none").unwrap_err().contains("none"));
    }
}
