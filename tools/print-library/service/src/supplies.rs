//! Supplies (#954): materials and parts being waited for, shared by every
//! project, in `supplies.yaml` at the root of the notebook's **main clone**.
//!
//! One delivery can hold up several projects, so it is listed once here and
//! each need waiting on it only names its id (`crate::needs`). The format,
//! version 1, is documented in `../README.md` ("supplies.yaml").
//!
//! **Steps.** A supply is `ordered`, then `arrived`; one that needs drying
//! is then `dried` or not. It is met when it has arrived and, if it needs
//! drying, is dried. The page works that out (`page/src/supplies.ts`); what
//! is kept true here is that `dried` is only ever set on a supply that has
//! arrived and needs drying: going back to ordered, arriving, and no longer
//! needing drying all clear it.
//!
//! **Only what is waited for is kept.** This is no inventory: every write
//! first drops the supplies no need names, in any project's `library.yaml`
//! (archived things included). If any of those files cannot be read, what
//! it names is unknown and nothing is dropped ([`named`]).
//!
//! **Tolerant reading.** A supply is held as the mapping it was read as, so
//! what a write did not touch goes back key for key. A null reads as absent;
//! an id or name written as a bare number or `true` reads as that text; a
//! state this version does not know reads as ordered. Only a supply with no
//! id makes the file unreadable: nothing could name it.
//!
//! **Safe writes**, by `queue.yaml`'s rules (`crate::queue`): every write
//! names the revision it was based on, and is refused, writing nothing, when
//! the file has another ([`WriteError::Stale`]) or cannot be read
//! ([`WriteError::Broken`]); a write is a temporary file renamed over the
//! old one. Making a supply together with the need that names it writes two
//! files, both or neither (`crate::needs::add`).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_yaml_ng::{Mapping, Value};

use crate::files::{self, BothError, Prepared, Torn};
use crate::groups::{self, revision, Read, Wrote};
use crate::scan;

/// The file's name at the main clone's root.
pub const FILE: &str = "supplies.yaml";

/// The one version this tool reads and writes.
pub const VERSION: u32 = 1;

/// The revision of a notebook with no `supplies.yaml`.
pub const ABSENT: &str = "absent";

pub const ORDERED: &str = "ordered";
pub const ARRIVED: &str = "arrived";

/// The longest name a supply takes, in characters.
const MAX_NAME: usize = 200;

/// `supplies.yaml`, version 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuppliesFile {
    pub version: u32,
    #[serde(default, deserialize_with = "list")]
    pub supplies: Vec<Supply>,
    /// Keys this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for SuppliesFile {
    fn default() -> Self {
        SuppliesFile { version: VERSION, supplies: Vec::new(), extra: BTreeMap::new() }
    }
}

/// A bare `supplies:` left by a hand edit is an empty list.
fn list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Supply>, D::Error> {
    Ok(Option::<Vec<Supply>>::deserialize(d)?.unwrap_or_default())
}

/// One supply, as the file holds it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Supply(Mapping);

impl<'de> Deserialize<'de> for Supply {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let supply = Supply(Mapping::deserialize(d)?);
        if supply.id().is_empty() {
            return Err(D::Error::custom("a supply has no `id`"));
        }
        Ok(supply)
    }
}

impl Supply {
    fn new(id: &str, name: String, needs_drying: bool) -> Self {
        let mut s = Supply(Mapping::new());
        s.set("id", id.into());
        s.set("name", name.into());
        s.set("state", ORDERED.into());
        s.set("needs_drying", needs_drying.into());
        s.set("dried", false.into());
        s
    }

    fn set(&mut self, key: &str, value: Value) {
        self.0.insert(key.into(), value);
    }

    fn text(&self, key: &str) -> String {
        self.0.get(key).and_then(scalar).unwrap_or_default()
    }

    /// `yes` and `on` are text in YAML 1.2, and still mean it.
    fn flag(&self, key: &str) -> bool {
        matches!(self.text(key).to_ascii_lowercase().as_str(), "true" | "yes" | "on")
    }

    pub fn id(&self) -> String {
        self.text("id")
    }

    fn arrived(&self) -> bool {
        self.text("state") == ARRIVED
    }

    fn view(&self) -> SupplyView {
        let (arrived, needs_drying) = (self.arrived(), self.flag("needs_drying"));
        SupplyView {
            id: self.id(),
            name: self.text("name"),
            state: if arrived { ARRIVED } else { ORDERED }.into(),
            needs_drying,
            dried: arrived && needs_drying && self.flag("dried"),
        }
    }
}

/// A scalar as the text a hand edit meant by it; `None` for a null or for
/// anything that is not one value.
pub(crate) fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// What the scan reports of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Supplies {
    /// What a write must name: [`ABSENT`] or the bytes' revision.
    pub revision: String,
    /// Why the file could not be read; while set, writes are refused.
    pub error: Option<String>,
    /// In the file's order, those no need names any more included.
    pub supplies: Vec<SupplyView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SupplyView {
    pub id: String,
    pub name: String,
    /// [`ORDERED`] or [`ARRIVED`].
    pub state: String,
    pub needs_drying: bool,
    /// Only ever true once arrived, on one that needs drying.
    pub dried: bool,
}

/// Parses a file's text. `Err` says why it cannot be used.
pub fn parse(text: &str) -> Result<SuppliesFile, String> {
    let file: SuppliesFile = serde_yaml_ng::from_str(text).map_err(|e| format!("{FILE} does not parse: {e}"))?;
    if file.version != VERSION {
        return Err(format!("{FILE} is version {}; this tool reads version {VERSION}", file.version));
    }
    Ok(file)
}

/// The file's bytes, `None` when there is none.
fn bytes(main_clone: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(main_clone.join(FILE)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn parse_bytes(bytes: Option<&[u8]>) -> Result<SuppliesFile, String> {
    match bytes {
        None => Ok(SuppliesFile::default()),
        Some(b) => parse(std::str::from_utf8(b).map_err(|_| format!("{FILE} is not UTF-8"))?),
    }
}

fn revision_of(bytes: Option<&[u8]>) -> String {
    bytes.map_or_else(|| ABSENT.to_string(), revision)
}

/// Reads the supplies in `main_clone`. A file that cannot be read at all is
/// reported as one that does not parse is, so the scan still answers.
pub fn read(main_clone: &Path) -> Supplies {
    let bytes = match bytes(main_clone) {
        Ok(b) => b,
        Err(e) => return Supplies { revision: "unreadable".into(), error: Some(format!("{FILE}: {e}")), supplies: vec![] },
    };
    let revision = revision_of(bytes.as_deref());
    match parse_bytes(bytes.as_deref()) {
        Ok(file) => Supplies { revision, error: None, supplies: file.supplies.iter().map(Supply::view).collect() },
        Err(error) => Supplies { revision, error: Some(error), supplies: vec![] },
    }
}

/// A write refused, or failed.
#[derive(Debug)]
pub enum WriteError {
    /// The file changed on disk since the revision the write named.
    Stale,
    /// The file on disk cannot be read; it must be fixed by hand.
    Broken(String),
    /// The supply named is not in the file, or no need names it any more.
    NoSupply(String),
    /// The request itself is wrong.
    Invalid(String),
    Io(io::Error),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Stale => write!(f, "{FILE} changed on disk since the page read it; nothing was written"),
            WriteError::Broken(e) => write!(f, "{e}; fix it by hand, nothing was written"),
            WriteError::NoSupply(id) => write!(f, "no supply `{id}` is being waited for"),
            WriteError::Invalid(m) => write!(f, "{m}"),
            WriteError::Io(e) => write!(f, "writing {FILE}: {e}"),
        }
    }
}

impl From<io::Error> for WriteError {
    fn from(e: io::Error) -> Self {
        WriteError::Io(e)
    }
}

/// Changes to one supply; an absent field is left alone.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SupplyPatch {
    pub name: Option<String>,
    pub state: Option<String>,
    pub needs_drying: Option<bool>,
    pub dried: Option<bool>,
}

/// Changes supply `id` in place.
pub fn update(main_clone: &Path, base: &str, id: &str, patch: SupplyPatch) -> Result<Wrote<()>, WriteError> {
    if patch.name.is_none() && patch.state.is_none() && patch.needs_drying.is_none() && patch.dried.is_none() {
        return Err(WriteError::Invalid("name `name`, `state`, `needs_drying` or `dried`".into()));
    }
    let (made, revision, write) = prepare(main_clone, base, |file| {
        let supply = file.supplies.iter_mut().find(|s| s.id() == id).ok_or_else(|| WriteError::NoSupply(id.to_string()))?;
        if let Some(name) = &patch.name {
            supply.set("name", clean_name(name)?.into());
        }
        if let Some(state) = &patch.state {
            if state != ORDERED && state != ARRIVED {
                return Err(WriteError::Invalid(format!("`{state}` is not a state; one of {ORDERED}, {ARRIVED}")));
            }
            if state == ORDERED || !supply.arrived() {
                supply.set("dried", false.into());
            }
            supply.set("state", state.as_str().into());
        }
        if let Some(needs) = patch.needs_drying {
            if !needs || !supply.flag("needs_drying") {
                supply.set("dried", false.into());
            }
            supply.set("needs_drying", needs.into());
        }
        if let Some(dried) = patch.dried {
            if dried && !(supply.arrived() && supply.flag("needs_drying")) {
                return Err(WriteError::Invalid("only a supply that has arrived and needs drying can be dried".into()));
            }
            supply.set("dried", dried.into());
        }
        Ok(())
    })?
    .at(main_clone.join(FILE));
    match files::write_all(&[write]) {
        Ok(()) => Ok(Wrote { made, revision }),
        // One file has nothing to put back, so it is never torn.
        Err(BothError::Io(e) | BothError::Torn(Torn { cause: e, .. })) => Err(WriteError::Io(e)),
    }
}

/// The file with a new supply, ordered, at its end; answers the supply's id.
/// Nothing is written: `crate::needs::add` writes it with the need's file.
pub(crate) fn prepare_new(main_clone: &Path, base: &str, name: &str, needs_drying: bool) -> Result<Prepared<String>, WriteError> {
    prepare(main_clone, base, |file| {
        let name = clean_name(name)?;
        let id = groups::fresh_id('s', |id| file.supplies.iter().any(|s| s.id() == id));
        file.supplies.push(Supply::new(&id, name, needs_drying));
        Ok(id)
    })
}

/// Refuses an id that is not in the file.
pub(crate) fn check(main_clone: &Path, id: &str) -> Result<(), WriteError> {
    let file = parse_bytes(bytes(main_clone)?.as_deref()).map_err(WriteError::Broken)?;
    if file.supplies.iter().any(|s| s.id() == id) {
        Ok(())
    } else {
        Err(WriteError::NoSupply(id.to_string()))
    }
}

/// Every supply id a need names, in any folder under `projects/`, whatever
/// the need's kind and whether or not it is shown. `None` when a
/// `library.yaml` cannot be read, so what it names is not known.
fn named(main_clone: &Path) -> Option<HashSet<String>> {
    let mut out = HashSet::new();
    for entry in fs::read_dir(main_clone.join(scan::PROJECTS_DIR)).ok()? {
        let dir = entry.ok()?.path();
        if !dir.is_dir() {
            continue;
        }
        match groups::read(&dir).ok()? {
            Read::Absent => {}
            Read::Broken { .. } => return None,
            Read::Ok { file, .. } => out.extend(file.all_needs().filter_map(|n| n.supply())),
        }
    }
    Some(out)
}

/// Reads the file once, checks `base` against it, drops what no need names,
/// applies `change` and answers the new text. Nothing is written.
fn prepare<T>(main_clone: &Path, base: &str, change: impl FnOnce(&mut SuppliesFile) -> Result<T, WriteError>) -> Result<Prepared<T>, WriteError> {
    let original = bytes(main_clone)?;
    if revision_of(original.as_deref()) != base {
        return Err(WriteError::Stale);
    }
    let mut file = parse_bytes(original.as_deref()).map_err(WriteError::Broken)?;
    if let Some(named) = named(main_clone) {
        file.supplies.retain(|s| named.contains(&s.id()));
    }
    let made = change(&mut file)?;
    let text = serde_yaml_ng::to_string(&file).map_err(|e| WriteError::Io(io::Error::other(e)))?;
    Ok(Prepared { made, text, original })
}

fn clean_name(name: &str) -> Result<String, WriteError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(WriteError::Invalid("a supply needs a name".into()));
    }
    if name.chars().count() > MAX_NAME || name.contains(['\n', '\r']) {
        return Err(WriteError::Invalid(format!("a supply's name is one line of at most {MAX_NAME} characters")));
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn views(yaml: &str) -> Vec<SupplyView> {
        parse(yaml).unwrap().supplies.iter().map(Supply::view).collect()
    }

    #[test]
    fn another_version_bad_yaml_or_a_supply_with_no_id_is_refused() {
        assert!(parse("version: 2\n").unwrap_err().contains("version 2"));
        assert!(parse("supplies: [\n").is_err());
        assert!(parse("supplies: []\n").is_err(), "the version is required");
        assert!(parse("version: 1\nsupplies:\n  - {id: null, name: x}\n").unwrap_err().contains("no `id`"));
    }

    #[test]
    fn a_hand_edit_reads_as_what_it_meant() {
        assert!(views("version: 1\nsupplies:\n").is_empty());
        let v = views("version: 1\nsupplies:\n  - {id: 12, name: 3000, state: arrived, needs_drying: yes, dried: true}\n  - {id: true, name: null, state: null, needs_drying: null, dried: null}\n  - {id: s3, name: x, state: shipped, dried: true}\n");
        let as_tuple: Vec<_> = v.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.state.as_str(), s.needs_drying, s.dried)).collect();
        assert_eq!(as_tuple, [("12", "3000", ARRIVED, true, true), ("true", "", ORDERED, false, false), ("s3", "x", ORDERED, false, false)]);
    }
}
