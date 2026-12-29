//! The download inbox: models downloaded from the web, waiting to be kept.
//!
//! The **inbox** is one folder outside the notebook and the synced model
//! folder (the config's `inbox`), itself synced, so every computer's
//! downloads can go there. [`list`] says what waits in it, [`keep`] files one
//! into the library, [`skip`] sets one aside.
//!
//! **What waits**: the model files (`crate::models::is_model`) directly in
//! the folder. Hidden files, links and subfolders are not looked at. Any
//! other file (a zip, say) is named in [`Inbox::others`], so it is not
//! silently passed over. Files with the same bytes are one [`Item`], the
//! rest named in its `copies`; one whose bytes the synced model folder
//! already holds says where (`kept`).
//!
//! **What a 3MF says about itself.** A 3MF is a zip. Its `3D/3dmodel.model`
//! starts with `<metadata name="...">` lines, where the maker site and the
//! slicer put the title, the designer, the license and the print profile's
//! name; [`picture`] finds the picture the slicer stored beside it. All of
//! it is someone else's text: it is squeezed onto one line and cut short
//! before it is shown or written. No file names its public page, so for one
//! that came from MakerWorld [`Item::search`] is a search for it there.
//!
//! A 3MF that does not open, or an STL that stops before its end, is listed
//! with its `problem` and cannot be kept: it is usually one still being
//! downloaded, unpacked or synced. Other formats are not checked.
//!
//! **Keep** makes a new folder, `models/downloaded/<name>/` or
//! `projects/<id>/models/<name>/`, never an existing one (a second gets
//! `<name>-2`), nor a name any other checkout uses there. The file goes in the synced model folder, is read back and
//! compared; then a `README.md` recording where it came from goes in the
//! main clone; only then does the file leave the inbox, with its copies. Any
//! failure before that leaves the inbox as it was and nothing new behind.
//! **Skip** moves the file and its copies to [`SKIPPED`] inside the inbox,
//! which is never listed. Keep takes its files out of the inbox the same way
//! before deleting them, so one the sync replaced meanwhile is seen and put
//! back. Nothing here deletes the only copy of anything.
//!
//! Both name the item's `revision`, so a file replaced since the page drew
//! it is refused, not filed under another's name.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::files::{self, revision, WriteError};
use crate::gather;
use crate::models::is_model;
use crate::new_project::{is_date, slug, taken};
use crate::scan::{self, PROJECTS_DIR};

/// Where Keep puts a download that belongs to no project.
pub const DOWNLOADED_DIR: &str = "models/downloaded";
/// The inbox's own folder for what was skipped.
pub const SKIPPED: &str = "skipped";

/// The longest text taken from a file's metadata, in characters.
const MAX_TEXT: usize = 200;
/// How much of `3D/3dmodel.model` is read looking for metadata: it comes
/// before the mesh, which can be hundreds of megabytes.
const MAX_HEAD: u64 = 1024 * 1024;
/// The largest picture served.
const MAX_PICTURE: u64 = 16 * 1024 * 1024;

/// What waits in the inbox: the inbox route's JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Inbox {
    /// Newest first.
    pub items: Vec<Item>,
    /// Files there that are not models, by name.
    pub others: Vec<String>,
}

/// One download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// Its file name in the inbox.
    pub file: String,
    /// The revision of its bytes (`crate::files::revision`).
    pub revision: String,
    pub size: u64,
    /// Unix seconds.
    pub modified: Option<i64>,
    #[serde(flatten)]
    pub about: About,
    /// Other files in the inbox with the same bytes.
    pub copies: Vec<String>,
    /// The synced model folder's file with the same bytes, repo-relative.
    pub kept: Option<String>,
    /// A search for it on the site it came from.
    pub search: Option<String>,
}

/// What a file says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct About {
    /// The metadata's title, else the file's name in words.
    pub title: String,
    pub designer: Option<String>,
    pub license: Option<String>,
    /// The print profile's name.
    pub profile: Option<String>,
    /// Whether it carries MakerWorld's own ids.
    pub makerworld: bool,
    /// Whether [`picture`] finds one.
    pub picture: bool,
    /// Why it cannot be kept.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    pub file: String,
    pub revision: String,
    /// The page's today, `YYYY-MM-DD`.
    pub date: String,
    /// Replaces the title found in the file.
    #[serde(default)]
    pub title: Option<String>,
    /// Its public page.
    #[serde(default)]
    pub source: Option<String>,
    /// The project it belongs to; none files it under [`DOWNLOADED_DIR`].
    #[serde(default)]
    pub project: Option<String>,
}

/// What Keep made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Kept {
    /// The model's stem, repo-relative.
    pub model: String,
    /// Its README, repo-relative to the main clone.
    pub readme: String,
    /// Files that are kept but could not be taken out of the inbox.
    pub left: Vec<String>,
}

#[derive(Debug)]
pub enum InboxError {
    /// The file is no longer in the inbox.
    Gone,
    /// Its bytes are not the ones the page drew.
    Changed,
    /// The request, or the file, cannot be filed.
    Invalid(String),
    Io(io::Error),
}

impl fmt::Display for InboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InboxError::Gone => f.write_str("that file is no longer in the inbox"),
            InboxError::Changed => f.write_str("that file changed since it was drawn; nothing was done"),
            InboxError::Invalid(why) => f.write_str(why),
            InboxError::Io(e) => write!(f, "filing it failed: {e}"),
        }
    }
}

impl std::error::Error for InboxError {}

impl From<io::Error> for InboxError {
    fn from(e: io::Error) -> Self {
        InboxError::Io(e)
    }
}

/// Everything waiting in `inbox`.
pub fn list(inbox: &Path, models: &Path) -> io::Result<Inbox> {
    let mut found = Vec::new();
    let mut others = Vec::new();
    for (name, path) in entries(inbox)? {
        if !is_model(&name) {
            others.push(name);
            continue;
        }
        // One that went away while it was read is simply not there.
        let (Ok(meta), Ok(facts)) = (fs::metadata(&path), facts(&path)) else { continue };
        found.push((name, meta, facts));
    }
    // The shortest name of a set of copies is the one without a ` (1)`.
    found.sort_by(|a, b| (a.0.len(), &a.0).cmp(&(b.0.len(), &b.0)));
    others.sort();

    let mut items: Vec<Item> = Vec::new();
    for (name, meta, facts) in found {
        if let Some(same) = items.iter_mut().find(|i| i.size == meta.len() && i.revision == facts.revision) {
            same.copies.push(name);
            continue;
        }
        items.push(Item {
            search: facts.about.makerworld.then(|| search_url(&facts.about)),
            about: facts.about,
            revision: facts.revision,
            size: meta.len(),
            modified: scan::mtime(&path_in(inbox, &name)),
            file: name,
            copies: Vec::new(),
            kept: None,
        });
    }
    if !items.is_empty() {
        // Only a synced file of the same size is read.
        scan::walk(models, &mut |file, name| {
            let Ok(size) = fs::metadata(file).map(|m| m.len()) else { return };
            if !is_model(name) || !items.iter().any(|i| i.size == size && i.kept.is_none()) {
                return;
            }
            let Ok(facts) = facts(file) else { return };
            for item in items.iter_mut().filter(|i| i.size == size && i.revision == facts.revision) {
                item.kept = scan::relative(models, file);
            }
        });
    }
    items.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.file.cmp(&b.file)));
    Ok(Inbox { items, others })
}

/// Files `req` into the library. See the module header.
pub fn keep(inbox: &Path, main_clone: &Path, checkouts: &Path, models: &Path, req: &Keep) -> Result<Kept, InboxError> {
    let invalid = |why: &str| InboxError::Invalid(why.to_string());
    if !is_date(&req.date) {
        return Err(invalid("`date` is not a YYYY-MM-DD date"));
    }
    let source = match req.source.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if !is_link(s) => return Err(invalid("the link must be one http or https address")),
        s => s,
    };
    let parent = match &req.project {
        None => DOWNLOADED_DIR.to_string(),
        Some(id) if scan::is_project_id(id) && main_clone.join(PROJECTS_DIR).join(id).join("README.md").is_file() => {
            format!("{PROJECTS_DIR}/{id}/models")
        }
        Some(_) => return Err(invalid("no such project")),
    };
    let path = waiting(inbox, &req.file)?;
    let bytes = fs::read(&path)?;
    if revision(&bytes) != req.revision {
        return Err(InboxError::Changed);
    }
    let mut about = about(&req.file, &bytes);
    if let Some(problem) = about.problem {
        return Err(InboxError::Invalid(problem));
    }
    if let Some(title) = req.title.as_deref().and_then(one_line) {
        about.title = title;
    }
    let ext = req.file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let base = match slug(&about.title) {
        // What `slug` answers when nothing in the title can be in a name.
        s if s == "project" && !about.title.eq_ignore_ascii_case("project") => "model".to_string(),
        s => s,
    };

    let (here, synced) = (main_clone.join(&parent), models.join(&parent));
    // A link in either place could lead the write outside it.
    for (root, dir) in [(main_clone, &here), (models, &synced)] {
        fs::create_dir_all(dir)?;
        if !fs::canonicalize(dir)?.starts_with(fs::canonicalize(root)?) {
            return Err(InboxError::Invalid(format!("{parent} leads outside the library")));
        }
    }
    // A name another checkout uses is taken too, even before gather has copied
    // it: gather would put that model, if newer, in this one's place.
    let others = gather::checkouts(main_clone, checkouts).map_err(|e| io::Error::other(e.to_string()))?;
    let others: Vec<PathBuf> = others.into_iter().map(|c| c.root.join(&parent)).collect();
    let mut n = 1;
    let (name, folder) = loop {
        let name = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        n += 1;
        if taken(&here, &name) || taken(&synced, &name) || others.iter().any(|dir| taken(dir, &name)) {
            continue;
        }
        let folder = synced.join(&name);
        match fs::create_dir(&folder) {
            Ok(()) => break (name, folder),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let file = format!("{name}.{ext}");
    let filed = place(&folder, &file, &bytes, fs::metadata(&path).and_then(|m| m.modified()).ok()).and_then(|()| {
        let text = readme(&about, &req.file, &file, &req.date, source);
        files::create(&here.join(&name), "README.md", &text).map_err(|e| match e {
            WriteError::Io(e) => e,
            e => io::Error::other(e.to_string()),
        })
    });
    if let Err(e) = filed {
        // Both are this call's own: the folder did not exist before it.
        let _ = fs::remove_file(folder.join(&file));
        let _ = fs::remove_dir(&folder);
        return Err(e.into());
    }

    // It is filed: from here on nothing may answer that it was not.
    let left = match same_bytes(inbox, &req.file, &bytes) {
        Ok(names) => names
            .into_iter()
            .filter(|name| set_aside(inbox, name, &bytes).and_then(|aside| aside.map_or(Ok(()), fs::remove_file)).is_err())
            .collect(),
        Err(_) => vec![req.file.clone()],
    };
    // Only when nothing skipped is in it.
    let _ = fs::remove_dir(inbox.join(SKIPPED));
    Ok(Kept { model: format!("{parent}/{name}/{name}"), readme: format!("{parent}/{name}/README.md"), left })
}

/// Sets `file` and its copies aside in the inbox's [`SKIPPED`] folder.
pub fn skip(inbox: &Path, file: &str, base: &str) -> Result<(), InboxError> {
    let bytes = fs::read(waiting(inbox, file)?)?;
    if revision(&bytes) != base {
        return Err(InboxError::Changed);
    }
    for name in same_bytes(inbox, file, &bytes)? {
        if set_aside(inbox, &name, &bytes)?.is_none() && name == file {
            return Err(InboxError::Changed);
        }
    }
    Ok(())
}

/// Moves `name` into [`SKIPPED`] and says where it went. The sync may put
/// another file under the name at any moment, so what was moved is read
/// after the move, once a new file under the old name can no longer reach it:
/// anything but `bytes` goes back to the inbox, and the answer is `None`.
fn set_aside(inbox: &Path, name: &str, bytes: &[u8]) -> io::Result<Option<PathBuf>> {
    let aside = inbox.join(SKIPPED);
    fs::create_dir_all(&aside)?;
    let to = free(&aside, name);
    fs::rename(path_in(inbox, name), &to)?;
    match fs::read(&to) {
        Ok(moved) if moved == bytes => Ok(Some(to)),
        read => {
            fs::rename(&to, free(inbox, name))?;
            read.map(|_| None)
        }
    }
}

/// `name` in `dir`, or `name (2)` and so on when that is taken. The disk is
/// asked too: it may treat two spellings of an accented name as one file, and
/// a rename would replace it.
fn free(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut to = name.to_string();
    let mut n = 2;
    while taken(dir, &to) || fs::symlink_metadata(dir.join(&to)).is_ok() {
        to = format!("{stem} ({n}).{ext}");
        n += 1;
    }
    dir.join(to)
}

/// The path of a file waiting in the inbox; only a name [`list`] would give.
pub fn waiting(inbox: &Path, file: &str) -> Result<PathBuf, InboxError> {
    let known = is_model(file) && entries(inbox)?.iter().any(|(name, _)| name == file);
    known.then(|| path_in(inbox, file)).ok_or(InboxError::Gone)
}

/// The picture a 3MF carries, with its content type: the maker's own first,
/// then the slicer's drawing of the first plate that has one. `None` for any
/// other file.
pub fn picture(path: &Path) -> Option<(&'static str, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let name = picture_name(&zip)?;
    let mut bytes = Vec::new();
    zip.by_name(&name).ok()?.take(MAX_PICTURE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_PICTURE {
        return None;
    }
    // By its bytes, never its name: only these two are ever served.
    let kind = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        _ => return None,
    };
    Some((kind, bytes))
}

fn picture_name<R: Read + io::Seek>(zip: &zip::ZipArchive<R>) -> Option<String> {
    let plates = (1..=36).map(|n| format!("Metadata/plate_{n}.png"));
    ["Auxiliaries/.thumbnails/thumbnail_3mf.png", "Auxiliaries/.thumbnails/thumbnail_middle.png"]
        .into_iter()
        .map(str::to_string)
        .chain(plates)
        .chain(["Metadata/thumbnail.png".to_string()])
        .find(|name| zip.index_for_name(name).is_some())
}

fn path_in(inbox: &Path, name: &str) -> PathBuf {
    inbox.join(name)
}

/// The inbox's visible plain files.
fn entries(inbox: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(inbox)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        // `Icon\r` is the Finder's, for a folder with its own icon.
        if name.starts_with('.') || name == "Icon\r" || crate::watch::is_temp_name(&name) || !entry.file_type()?.is_file() {
            continue;
        }
        out.push((name, entry.path()));
    }
    Ok(out)
}

/// `file` and every other model in the inbox holding exactly `bytes`.
fn same_bytes(inbox: &Path, file: &str, bytes: &[u8]) -> io::Result<Vec<String>> {
    let same = |path: &Path| {
        fs::metadata(path).is_ok_and(|m| m.len() == bytes.len() as u64) && fs::read(path).is_ok_and(|b| b == bytes)
    };
    let mut names: Vec<String> = entries(inbox)?.into_iter().filter(|(name, path)| is_model(name) && same(path)).map(|(name, _)| name).collect();
    names.sort_by_key(|n| n != file);
    Ok(names)
}

/// Writes `bytes` as `name` in `folder`, reads them back, and keeps the
/// download's own time.
fn place(folder: &Path, name: &str, bytes: &[u8], modified: Option<SystemTime>) -> io::Result<()> {
    let path = folder.join(name);
    files::atomic_write(&path, bytes)?;
    if fs::read(&path)? != bytes {
        return Err(io::Error::other("the copy does not match the download"));
    }
    if let Some(at) = modified {
        fs::File::options().write(true).open(&path)?.set_modified(at)?;
    }
    Ok(())
}

/// `s` as plain text in markdown: a file's own words must not become an
/// image, a link or markup in the notebook.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\[]<>`".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The README, in the shape of the notebook's own for a model it did not
/// design.
fn readme(about: &About, from: &str, file: &str, date: &str, source: Option<&str>) -> String {
    let source = match source {
        Some(url) => format!("<{url}>"),
        None if about.makerworld => format!("MakerWorld, page not recorded ([search for it]({}))", search_url(about)),
        None => "not recorded".to_string(),
    };
    let or = |v: &Option<String>| v.as_deref().map_or("not recorded".to_string(), plain);
    let from = one_line(from).unwrap_or_default().replace('`', "'");
    let profile = about.profile.as_ref().map(|p| format!("- **Print profile:** {}\n", plain(p))).unwrap_or_default();
    format!(
        "# {title}\n\n\
         - **Source:** {source}\n\
         - **Author / license:** {designer}, {license}\n\
         - **Downloaded / version:** kept {date}, downloaded as `{from}`\n\
         {profile}\
         - **Files on disk:** `{file}`\n\n\
         ## Print settings\n\n\
         | Setting | Value |\n|---|---|\n| Printer | |\n| Material | |\n| Nozzle / layer height | |\n| Infill | |\n| Supports | |\n| Orientation | |\n\n\
         ## Log\n\n\
         - {date}: Kept from the download inbox.\n",
        title = plain(&about.title),
        designer = or(&about.designer),
        license = or(&about.license),
    )
}

/// What is read from a file's bytes, kept while its size and time stand.
#[derive(Debug, Clone)]
struct Facts {
    revision: String,
    about: About,
}

/// [`Facts`] by path, so a redraw does not read every download again.
fn facts(path: &Path) -> io::Result<Facts> {
    type Known = HashMap<PathBuf, (u64, Option<SystemTime>, Facts)>;
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    let known = KNOWN.get_or_init(Mutex::default);
    let meta = fs::metadata(path)?;
    let stamp = (meta.len(), meta.modified().ok());
    if let Some((size, at, facts)) = known.lock().unwrap_or_else(|e| e.into_inner()).get(path) {
        if (*size, *at) == stamp {
            return Ok(facts.clone());
        }
    }
    let bytes = fs::read(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let facts = Facts { revision: revision(&bytes), about: about(&name, &bytes) };
    known.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), (stamp.0, stamp.1, facts.clone()));
    Ok(facts)
}

fn about(file: &str, bytes: &[u8]) -> About {
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    let named = About { title: one_line(&stem.replace(['+', '_'], " ")).unwrap_or_else(|| "Untitled".to_string()), ..About::default() };
    if bytes.is_empty() {
        return About { problem: Some("the file is empty; it may still be downloading or syncing".to_string()), ..named };
    }
    if ext.eq_ignore_ascii_case("stl") && !whole_stl(bytes) {
        return About { problem: Some("the STL is cut short; it may still be downloading or syncing".to_string()), ..named };
    }
    if !ext.eq_ignore_ascii_case("3mf") {
        return named;
    }
    let Ok(mut zip) = zip::ZipArchive::new(io::Cursor::new(bytes)) else {
        return About { problem: Some("the 3MF does not open; it may still be downloading or syncing".to_string()), ..named };
    };
    let picture = picture_name(&zip).is_some();
    let mut head = Vec::new();
    if let Ok(model) = zip.by_name("3D/3dmodel.model") {
        // A damaged entry gives what could be read before the damage.
        let _ = model.take(MAX_HEAD).read_to_end(&mut head);
    }
    let found = metadata(&String::from_utf8_lossy(&head));
    let get = |key: &str| found.get(key).and_then(|v| one_line(v));
    About {
        title: get("Title").unwrap_or(named.title),
        designer: get("Designer"),
        license: get("License"),
        profile: get("ProfileTitle"),
        makerworld: get("DesignModelId").is_some() || get("DesignProfileId").is_some(),
        picture,
        problem: None,
    }
}

/// Whether an STL reaches its own end: a binary one holds the triangles it
/// counts, a text one closes with `endsolid`.
fn whole_stl(bytes: &[u8]) -> bool {
    let counted = bytes.get(80..84).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as u64);
    if counted.is_some_and(|n| bytes.len() as u64 >= 84 + 50 * n) {
        return true;
    }
    let tail = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(1024)..]).to_ascii_lowercase();
    bytes.trim_ascii_start().starts_with(b"solid") && tail.contains("endsolid")
}

/// The `<metadata name="...">` values before the mesh, unescaped. Not an XML
/// parser: it reads the one flat shape 3MF writers use, and a file written
/// otherwise only loses its title.
fn metadata(xml: &str) -> HashMap<String, String> {
    let head = xml.split("<resources").next().unwrap_or("");
    let mut out = HashMap::new();
    let mut rest = head;
    while let Some(at) = rest.find("<metadata") {
        rest = &rest[at + "<metadata".len()..];
        let Some(end) = rest.find('>') else { break };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        let name = tag.split_once("name=\"").and_then(|(_, r)| r.split_once('"')).map(|(n, _)| n);
        if tag.ends_with('/') {
            continue;
        }
        // Every search moves `rest` past what it read, so none is repeated.
        let Some(close) = after.find("</metadata") else { break };
        rest = &after[close..];
        if let Some(name) = name {
            out.entry(name.to_string()).or_insert_with(|| unescape(&after[..close]));
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest.bytes().take(11).position(|b| b == b';').and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                n => {
                    let n = n.strip_prefix('#')?;
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        let (c, used) = found.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

/// `s` on one line, its spaces single, cut to [`MAX_TEXT`]; `None` if empty.
fn one_line(s: &str) -> Option<String> {
    let line: String = s.replace(char::is_control, " ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect();
    let line = line.trim_end();
    (!line.is_empty()).then(|| line.to_string())
}

/// One plain web address, safe between `<` and `>` in markdown.
fn is_link(s: &str) -> bool {
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    s.len() <= 2000 && rest.is_some_and(|r| !r.is_empty()) && !s.contains(|c: char| c.is_whitespace() || c.is_control() || "<>\"`".contains(c))
}

fn search_url(about: &About) -> String {
    let words = [Some(about.title.as_str()), about.designer.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    let mut url = "https://makerworld.com/en/search/models?keyword=".to_string();
    for b in words.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_is_read_before_the_mesh_and_unescaped() {
        let xml = r#"<model><metadata name="Title">Fan &amp; grille &#8211; v2</metadata>
            <metadata name="Designer"/><metadata name="License" preserve="1">BY-NC</metadata>
            <metadata name="CopyRight"></metadata><resources><metadata name="Late">x</metadata></resources></model>"#;
        let m = metadata(xml);
        assert_eq!(m["Title"], "Fan & grille – v2");
        assert_eq!(m["License"], "BY-NC");
        assert!(!m.contains_key("Designer") && !m.contains_key("Late"));
        assert_eq!(one_line(&m["CopyRight"]), None);
    }

    #[test]
    fn a_crafted_head_is_read_in_one_pass() {
        // Each of these took minutes when every tag or `&` searched the rest.
        let started = std::time::Instant::now();
        assert!(metadata(&"<metadata name=\"a\">".repeat(50_000)).is_empty());
        assert!(metadata(&format!("{}</metadata>", "<metadata>".repeat(100_000))).is_empty());
        assert_eq!(unescape(&"&".repeat(1_000_000)).len(), 1_000_000);
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    }

    #[test]
    fn an_stl_is_whole_when_it_reaches_its_end() {
        let mut binary = vec![b' '; 80];
        binary.extend(2u32.to_le_bytes());
        binary.extend([0; 100]);
        assert!(whole_stl(&binary));
        assert!(!whole_stl(&binary[..150]) && !whole_stl(&binary[..40]));
        // A binary header may start with `solid` too.
        binary[..5].copy_from_slice(b"solid");
        assert!(whole_stl(&binary) && !whole_stl(&binary[..150]));
        let text = "solid clip\n facet normal 0 0 1\n endfacet\nendsolid clip\n";
        assert!(whole_stl(text.as_bytes()) && !whole_stl(&text.as_bytes()[..40]));
    }

    #[test]
    fn a_files_words_are_plain_text_in_the_readme() {
        let about = About { title: "Clip ![x](https://example.invalid/p.png)".into(), designer: Some("<b>`A`".into()), ..About::default() };
        let text = readme(&about, "clip.3mf", "clip.3mf", "2026-12-17", None);
        assert!(text.contains(r"# Clip !\[x\](https://example.invalid/p.png)"), "{text}");
        assert!(text.contains(r"\<b\>\`A\`"), "{text}");
    }

    #[test]
    fn a_file_replaced_meanwhile_goes_back_to_the_inbox() {
        let dir = tempfile::tempdir().unwrap();
        let clip = dir.path().join("clip.stl");
        fs::write(&clip, "the new one").unwrap();
        assert_eq!(set_aside(dir.path(), "clip.stl", b"the kept one").unwrap(), None);
        assert_eq!(fs::read_to_string(&clip).unwrap(), "the new one");
        assert_eq!(fs::read_dir(dir.path().join(SKIPPED)).unwrap().count(), 0);
        // The one that was meant does move.
        let aside = set_aside(dir.path(), "clip.stl", b"the new one").unwrap().unwrap();
        assert!(!clip.exists() && aside == dir.path().join(SKIPPED).join("clip.stl") && aside.exists());
    }

    #[test]
    fn a_stray_ampersand_stays() {
        assert_eq!(unescape("a & b &bogus; &#xzz; é&"), "a & b &bogus; &#xzz; é&");
    }

    #[test]
    fn text_from_a_file_is_one_short_line() {
        assert_eq!(one_line(" a\n# b\t c ").unwrap(), "a # b c");
        assert_eq!(one_line(&"é".repeat(500)).unwrap().chars().count(), MAX_TEXT);
        assert_eq!(one_line(" \n "), None);
    }

    #[test]
    fn a_link_is_one_web_address() {
        assert!(is_link("https://example.invalid/models/12?from=x#y"));
        for bad in ["javascript:alert(1)", "https://", "example.invalid", "https://a b", "https://a>b", "file:///x"] {
            assert!(!is_link(bad), "{bad}");
        }
    }
}
