//! Editing one field of a write-up in place (#931): the title, the status,
//! the tags, the description or the next step.
//!
//! Each edit rewrites only its own part of the file and leaves every other
//! byte as it was: comments, key order, blank lines, other sections, a
//! missing final newline and the line endings (a CRLF file gets CRLF in
//! whatever is written). Where each field lives follows the notebook's
//! project template, and `crate::writeup` reads them from the same places:
//!
//! - **title**: the first `# ` heading before any `## ` section. Its line is
//!   replaced; with none, one is put at the top of the body.
//! - **status**, **tags**: their `key:` line in the front matter. Only the
//!   value is replaced: the spacing after the colon, the spacing before a
//!   trailing `# comment` and the comment itself are kept. A key that is not
//!   there is added as the front matter's last line; a write-up with no
//!   front matter gets one holding just that key. Tags are written inline,
//!   `[a, b]`.
//! - **description**: the lead paragraph, the first run of text lines after
//!   the title and before the first `## `, as `writeup::parse` reads it.
//!   It is written as one line. `<!-- -->` comment lines inside the
//!   paragraph are kept, after it.
//! - **next step**: the text under `## Next step`, up to the next `## `. The
//!   blank lines that opened and closed the old text are kept in number. A
//!   write-up without the section gets it at its end.
//!
//! Some files cannot be edited safely this way, and the edit is refused
//! ([`EditError`]) rather than guessed at: a front matter that is never
//! closed (a new key cannot be placed), tags written as a block list, a
//! value with a line break where one line is all there is, a next step
//! holding a `## ` line (it would start a new section), a description with no
//! title above it. The raw editor in the reader covers all of these.

use std::fmt;

/// The write-up's status vocabulary, in the order the page offers it: the
/// one list, which a part's status shares (#929).
pub use crate::groups::STATUSES;

/// The section the next step lives in.
pub const NEXT_STEP: &str = "Next step";

/// One field's new value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    Title(String),
    Status(String),
    Tags(Vec<String>),
    Description(String),
    NextStep(String),
}

/// Why an edit was refused. Nothing is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditError(pub String);

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EditError {}

fn refuse<T>(why: impl Into<String>) -> Result<T, EditError> {
    Err(EditError(why.into()))
}

/// Applies `field` to the write-up `text`.
pub fn apply(text: &str, field: &Field) -> Result<String, EditError> {
    let (bom, rest) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let mut doc = Doc::new(rest);
    match field {
        Field::Title(title) => doc.set_title(&one_line("title", title)?)?,
        Field::Status(status) => {
            if !STATUSES.contains(&status.as_str()) {
                return refuse(format!("`{status}` is not a status: one of {}", STATUSES.join(", ")));
            }
            doc.set_key("status", status)?
        }
        Field::Tags(tags) => {
            let mut clean = Vec::new();
            for tag in tags {
                let t = one_line("tag", tag)?;
                if t.is_empty() {
                    continue;
                }
                if t.contains([',', '[', ']', '#', '"', '\'']) {
                    return refuse(format!("the tag `{t}` holds a character a tag list cannot: , [ ] # or a quote"));
                }
                if !clean.contains(&t) {
                    clean.push(t);
                }
            }
            doc.set_key("tags", &format!("[{}]", clean.join(", ")))?
        }
        Field::Description(text) => {
            let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if joined.starts_with('#') || joined.starts_with("<!--") {
                return refuse("a description cannot start with a heading or a comment");
            }
            doc.set_description(&joined)?
        }
        Field::NextStep(text) => doc.set_section(NEXT_STEP, text)?,
    }
    Ok(format!("{bom}{}", doc.lines.concat()))
}

/// Sets the front matter's `key` to `value` only when the key is already
/// there (a new project's date, `crate::new_project`); otherwise the text
/// comes back as it was.
pub fn set_if_present(text: &str, key: &str, value: &str) -> String {
    let (bom, rest) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let mut doc = Doc::new(rest);
    let to = match doc.front() {
        Front::Ok { close } => close,
        Front::Malformed { body } => body,
        Front::Missing => return text.to_string(),
    };
    if doc.key_line(key, 1, to).is_none() || doc.set_key(key, value).is_err() {
        return text.to_string();
    }
    format!("{bom}{}", doc.lines.concat())
}

fn one_line(what: &str, value: &str) -> Result<String, EditError> {
    if value.contains(['\n', '\r']) {
        return refuse(format!("a {what} is one line"));
    }
    Ok(value.trim().to_string())
}

/// A file as lines, each with its own terminator (`\n`, `\r\n`, or none
/// for a last line without one), so joining them gives the file back.
struct Doc {
    lines: Vec<String>,
    /// The file's line ending: CRLF when its first line ends so.
    eol: &'static str,
}

/// A line without its terminator.
fn content(line: &str) -> &str {
    line.strip_suffix("\r\n").or_else(|| line.strip_suffix('\n')).unwrap_or(line)
}

fn terminator(line: &str) -> &str {
    &line[content(line).len()..]
}

fn blank(line: &str) -> bool {
    content(line).trim().is_empty()
}

fn is_section(line: &str) -> bool {
    content(line).starts_with("## ")
}

/// The front matter's shape: where its fields are and where the body starts.
enum Front {
    /// `---` ... `---`: fields on lines `1..close`, body from `close + 1`.
    Ok { close: usize },
    /// No front matter: the body is the whole file.
    Missing,
    /// Opened and never closed: fields on lines `1..body`.
    Malformed { body: usize },
}

impl Doc {
    fn new(text: &str) -> Doc {
        let lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
        let eol = if lines.first().is_some_and(|l| l.ends_with("\r\n")) { "\r\n" } else { "\n" };
        Doc { lines, eol }
    }

    fn front(&self) -> Front {
        // As `writeup::parse` reads it: the file must start with a `---` line.
        if self.lines.first().map(|l| content(l)) != Some("---") || terminator(&self.lines[0]).is_empty() {
            return Front::Missing;
        }
        // A `# ` line inside a closed front matter is a comment, never the
        // title (`writeup::closing` decides it for both).
        if let Some(i) = crate::writeup::closing(self.lines.iter().skip(1).map(|l| content(l))) {
            return Front::Ok { close: i + 1 };
        }
        let body = (1..self.lines.len()).find(|&i| content(&self.lines[i]).starts_with("# "));
        Front::Malformed { body: body.unwrap_or(self.lines.len()) }
    }

    fn body_start(&self) -> usize {
        match self.front() {
            Front::Ok { close } => close + 1,
            Front::Missing => 0,
            Front::Malformed { body } => body,
        }
    }

    /// The title line's index: the first `# ` before any `## `.
    fn title(&self) -> Option<usize> {
        for i in self.body_start()..self.lines.len() {
            if is_section(&self.lines[i]) {
                return None;
            }
            if content(&self.lines[i]).starts_with("# ") {
                return Some(i);
            }
        }
        None
    }

    /// Makes sure line `i` ends with a terminator, so a line can follow it.
    fn terminate(&mut self, i: usize) {
        if terminator(&self.lines[i]).is_empty() {
            self.lines[i].push_str(self.eol);
        }
    }

    fn set_title(&mut self, title: &str) -> Result<(), EditError> {
        if title.is_empty() {
            return refuse("a title cannot be empty");
        }
        match self.title() {
            Some(i) => {
                let end = terminator(&self.lines[i]).to_string();
                self.lines[i] = format!("# {title}{end}");
            }
            None => {
                let at = self.body_start();
                let mut add = vec![format!("# {title}{}", self.eol)];
                if self.lines.get(at).is_some_and(|l| !blank(l)) {
                    add.push(self.eol.to_string());
                }
                if at > 0 {
                    self.terminate(at - 1);
                }
                self.lines.splice(at..at, add);
            }
        }
        Ok(())
    }

    /// The line in `from..to` holding `key:`.
    fn key_line(&self, key: &str, from: usize, to: usize) -> Option<usize> {
        (from..to).find(|&i| {
            let c = content(&self.lines[i]);
            c.split_once(':').is_some_and(|(k, _)| k.trim_end() == key)
        })
    }

    fn set_key(&mut self, key: &str, value: &str) -> Result<(), EditError> {
        let (from, to) = match self.front() {
            Front::Ok { close } => (1, close),
            Front::Malformed { body } => (1, body),
            Front::Missing => {
                let eol = self.eol;
                self.lines.splice(0..0, [format!("---{eol}"), format!("{key}: {value}{eol}"), format!("---{eol}")]);
                return Ok(());
            }
        };
        let Some(i) = self.key_line(key, from, to) else {
            if matches!(self.front(), Front::Malformed { .. }) {
                return refuse("the front matter is never closed (no `---` after it), so a new key has nowhere to go; fix it in the raw editor");
            }
            let line = format!("{key}: {value}{}", self.eol);
            self.lines.insert(to, line);
            return Ok(());
        };
        let line = self.lines[i].clone();
        let c = content(&line);
        let colon = c.find(':').expect("found by its colon");
        let after = &c[colon + 1..];
        // A key with an empty value followed by indented lines is a block (a
        // YAML list or map): one line cannot replace it.
        if after.trim().is_empty() && self.lines.get(i + 1).is_some_and(|n| i + 1 < to && content(n).starts_with([' ', '\t', '-'])) {
            return refuse(format!("`{key}` is written as a block over several lines; edit it in the raw editor"));
        }
        let comment_at = after.find(" #").unwrap_or(after.len());
        let (value_part, comment) = after.split_at(comment_at);
        let lead_len = value_part.len() - value_part.trim_start().len();
        // An empty value gets one space after the colon; a written one keeps
        // its spacing, `key:value` included.
        let lead = if value_part.trim().is_empty() { if lead_len == 0 { " " } else { &value_part[..lead_len] } } else { &value_part[..lead_len] };
        let trail = &value_part[value_part.trim_end().len().max(lead_len)..];
        self.lines[i] = format!("{}:{lead}{value}{trail}{comment}{}", &c[..colon], terminator(&line));
        Ok(())
    }

    fn set_description(&mut self, text: &str) -> Result<(), EditError> {
        let Some(title) = self.title() else {
            return refuse("the write-up has no `# ` title for a description to sit under; add one first");
        };
        // The lead paragraph, as `writeup::parse` finds it.
        let mut lead: Vec<usize> = Vec::new();
        let mut i = title + 1;
        while i < self.lines.len() && !is_section(&self.lines[i]) {
            let t = content(&self.lines[i]).trim();
            if t.is_empty() {
                if !lead.is_empty() {
                    break;
                }
            } else if !t.starts_with("<!--") {
                lead.push(i);
            }
            i += 1;
        }
        let eol = self.eol;
        match (lead.first().copied(), lead.last().copied()) {
            (Some(first), Some(last)) => {
                let end = terminator(&self.lines[last]).to_string();
                let comments: Vec<String> = (first..=last).filter(|j| !lead.contains(j)).map(|j| self.lines[j].clone()).collect();
                let mut new: Vec<String> = Vec::new();
                if !text.is_empty() {
                    new.push(format!("{text}{}", if comments.is_empty() { end.as_str() } else { eol }));
                }
                new.extend(comments);
                // An emptied description takes the blank line after it along,
                // so no double gap is left.
                let mut to = last + 1;
                if text.is_empty() && new.is_empty() && self.lines.get(to).is_some_and(|l| blank(l)) {
                    to += 1;
                }
                self.lines.splice(first..to, new);
            }
            _ if text.is_empty() => {}
            _ => {
                self.terminate(title);
                let mut add = vec![eol.to_string(), format!("{text}{eol}")];
                if self.lines.get(title + 1).is_some_and(|l| !blank(l)) {
                    add.push(eol.to_string());
                }
                self.lines.splice(title + 1..title + 1, add);
            }
        }
        Ok(())
    }

    fn set_section(&mut self, heading: &str, text: &str) -> Result<(), EditError> {
        let eol = self.eol;
        let body: Vec<String> = {
            let normal = text.replace("\r\n", "\n");
            let trimmed = normal.trim_end().trim_start_matches('\n');
            if trimmed.trim().is_empty() {
                Vec::new()
            } else {
                trimmed.split('\n').map(|l| format!("{}{eol}", l.trim_end())).collect()
            }
        };
        if body.iter().any(|l| is_section(l)) {
            return refuse("a line starting with `## ` would start a new section; use the raw editor to add one");
        }
        let start = self.body_start();
        let found = (start..self.lines.len()).find(|&i| is_section(&self.lines[i]) && content(&self.lines[i])[3..].trim() == heading);
        let Some(h) = found else {
            if body.is_empty() {
                return Ok(());
            }
            let mut add = Vec::new();
            if let Some(last) = self.lines.len().checked_sub(1) {
                self.terminate(last);
                if !blank(&self.lines[last]) {
                    add.push(eol.to_string());
                }
            }
            add.push(format!("## {heading}{eol}"));
            add.push(eol.to_string());
            add.extend(body);
            self.lines.extend(add);
            return Ok(());
        };
        let end = (h + 1..self.lines.len()).find(|&i| is_section(&self.lines[i])).unwrap_or(self.lines.len());
        let at_end = end == self.lines.len();
        let region = &self.lines[h + 1..end];
        let has_text = region.iter().any(|l| !blank(l));
        let (before, after) = if has_text {
            (region.iter().take_while(|l| blank(l)).count(), region.iter().rev().take_while(|l| blank(l)).count())
        } else {
            (1, usize::from(!at_end))
        };
        // The file's last line keeps having (or lacking) a final newline.
        let unterminated = at_end && region.last().is_some_and(|l| terminator(l).is_empty() && !blank(l));
        let mut new: Vec<String> = Vec::new();
        if body.is_empty() {
            if !at_end {
                new.push(eol.to_string());
            }
        } else {
            new.extend(std::iter::repeat_n(eol.to_string(), before));
            new.extend(body);
            new.extend(std::iter::repeat_n(eol.to_string(), after));
            if unterminated && after == 0 {
                if let Some(last) = new.last_mut() {
                    let keep = content(last).len();
                    last.truncate(keep);
                }
            }
        }
        self.terminate(h);
        self.lines.splice(h + 1..end, new);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writeup::parse;

    const HERB: &str = "---\nstatus: designing   # still drawing\nstarted: 2026-05-02\ntags: [garden, kitchen]\n---\n# Herb planter\n\nA planter for\nthe sill.\n\nA second paragraph.\n\n## Goal\n\nThree pots.\n\n## Next step\n\nPrint the pot.\n\n## Log\n\n- 2026-05-02: Started.\n";

    fn edit(text: &str, field: Field) -> String {
        apply(text, &field).unwrap()
    }

    /// The lines of `a` and `b` that differ, side by side.
    fn changed(a: &str, b: &str) -> Vec<(String, String)> {
        let (a, b): (Vec<&str>, Vec<&str>) = (a.split_inclusive('\n').collect(), b.split_inclusive('\n').collect());
        assert_eq!(a.len(), b.len(), "the line count changed:\n{}\n---\n{}", a.concat(), b.concat());
        a.iter().zip(&b).filter(|(x, y)| x != y).map(|(x, y)| (x.to_string(), y.to_string())).collect()
    }

    #[test]
    fn changing_the_status_rewrites_one_line_and_keeps_its_comment() {
        let out = edit(HERB, Field::Status("printing".into()));
        assert_eq!(changed(HERB, &out), [("status: designing   # still drawing\n".into(), "status: printing   # still drawing\n".into())]);
        assert_eq!(parse(&out).status.as_deref(), Some("printing"));
    }

    /// A closed front matter that opens with a `# ` comment line (#931 review).
    const COMMENTED: &str = "---\n# notebook fields\nstatus: idea\n# tags below\ntags: [a]\n---\n# Real title\n\nLead.\n\n## Goal\n\nG.\n\n## Next step\n\nOld step.\n";

    #[test]
    fn a_comment_line_in_closed_front_matter_survives_every_field_edit() {
        let one = |f: Field, from: &str, to: &str| {
            let out = edit(COMMENTED, f);
            assert_eq!(out, COMMENTED.replacen(from, to, 1), "only `{from}` changes");
            let w = parse(&out);
            assert_eq!(w.front_matter, crate::writeup::FrontMatter::Ok);
            out
        };
        assert_eq!(parse(&one(Field::Title("New".into()), "# Real title\n", "# New\n")).title.as_deref(), Some("New"));
        assert_eq!(parse(&one(Field::Status("printing".into()), "status: idea\n", "status: printing\n")).status.as_deref(), Some("printing"));
        assert_eq!(parse(&one(Field::Tags(vec!["b".into(), "c".into()]), "tags: [a]\n", "tags: [b, c]\n")).tags, ["b", "c"]);
        assert_eq!(parse(&one(Field::Description("D.".into()), "\nLead.\n", "\nD.\n")).description, "D.");
        assert_eq!(parse(&one(Field::NextStep("New step.".into()), "Old step.\n", "New step.\n")).next_step, "New step.");
        let w = parse(COMMENTED);
        assert_eq!((w.title.as_deref(), w.status.as_deref(), w.tags.len()), (Some("Real title"), Some("idea"), 1), "the reader agrees");
    }

    #[test]
    fn an_unclosed_front_matter_still_ends_at_its_title_even_with_a_rule_further_down() {
        let text = "---\nstatus: idea\n# Lamp shade\n\nA shade.\n\n---\n\n## Research\n";
        let out = edit(text, Field::Description("B.".into()));
        assert_eq!(out, text.replacen("A shade.", "B.", 1));
        assert_eq!(parse(&out).title.as_deref(), Some("Lamp shade"));
    }

    #[test]
    fn a_status_off_the_vocabulary_is_refused() {
        assert!(apply(HERB, &Field::Status("someday".into())).is_err());
    }

    #[test]
    fn tags_are_written_inline_on_their_own_line() {
        let out = edit(HERB, Field::Tags(vec!["garden".into(), " windowsill ".into(), "".into(), "garden".into()]));
        assert_eq!(changed(HERB, &out), [("tags: [garden, kitchen]\n".into(), "tags: [garden, windowsill]\n".into())]);
        assert!(apply(HERB, &Field::Tags(vec!["a,b".into()])).is_err());
    }

    #[test]
    fn a_missing_key_is_added_at_the_end_of_the_front_matter() {
        let text = "---\nstarted: 2026-01-01\n---\n# T\n";
        assert_eq!(edit(text, Field::Status("idea".into())), "---\nstarted: 2026-01-01\nstatus: idea\n---\n# T\n");
    }

    #[test]
    fn a_writeup_with_no_front_matter_gets_one() {
        let text = "# Drawer labels\n\nSnap-in labels.\n";
        let out = edit(text, Field::Status("idea".into()));
        assert_eq!(out, format!("---\nstatus: idea\n---\n{text}"));
        let w = parse(&out);
        assert_eq!((w.status.as_deref(), w.title.as_deref(), w.description.as_str()), (Some("idea"), Some("Drawer labels"), "Snap-in labels."));
    }

    #[test]
    fn an_unclosed_front_matter_edits_a_key_it_has_and_refuses_a_new_one() {
        let text = "---\nstatus: researching\ntags: [lighting, lithophane\n# Lamp shade\n\nA shade.\n";
        let out = edit(text, Field::Status("designing".into()));
        assert_eq!(changed(text, &out).len(), 1);
        assert!(apply(text, &Field::Title("Hall lamp".into())).is_ok());
        assert!(apply("---\nstarted: x\n# T\n", &Field::Status("idea".into())).is_err());
    }

    #[test]
    fn a_block_list_is_refused_not_flattened() {
        let text = "---\ntags:\n  - a\n  - b\n---\n# T\n";
        assert!(apply(text, &Field::Tags(vec!["c".into()])).is_err());
    }

    #[test]
    fn the_title_replaces_its_heading_line() {
        let out = edit(HERB, Field::Title("Windowsill planter".into()));
        assert_eq!(changed(HERB, &out), [("# Herb planter\n".into(), "# Windowsill planter\n".into())]);
        assert!(apply(HERB, &Field::Title("  ".into())).is_err());
        assert!(apply(HERB, &Field::Title("two\nlines".into())).is_err());
    }

    #[test]
    fn a_missing_title_is_added_at_the_top_of_the_body() {
        assert_eq!(edit("---\nstatus: idea\n---\nSome text.\n", Field::Title("T".into())), "---\nstatus: idea\n---\n# T\n\nSome text.\n");
        assert_eq!(edit("", Field::Title("T".into())), "# T\n");
    }

    #[test]
    fn the_description_replaces_the_lead_paragraph_only() {
        let out = edit(HERB, Field::Description("A stackable\n planter.".into()));
        let expected = HERB.replace("A planter for\nthe sill.\n", "A stackable planter.\n");
        assert_eq!(out, expected);
        assert_eq!(parse(&out).description, "A stackable planter.");
    }

    #[test]
    fn a_missing_description_goes_under_the_title() {
        let text = "# T\n## Goal\n\nG.\n";
        let out = edit(text, Field::Description("New lead.".into()));
        assert_eq!(out, "# T\n\nNew lead.\n\n## Goal\n\nG.\n");
        assert_eq!(parse(&out).description, "New lead.");
        assert!(apply("No title.\n", &Field::Description("x".into())).is_err());
    }

    #[test]
    fn an_emptied_description_leaves_one_gap() {
        let text = "# T\n\nLead.\n\n## Goal\n";
        assert_eq!(edit(text, Field::Description("".into())), "# T\n\n## Goal\n");
    }

    #[test]
    fn comments_in_the_lead_survive() {
        let text = "# T\n\n<!-- before -->\nOld\n<!-- inside -->\nlead.\n\n## Goal\n";
        assert_eq!(edit(text, Field::Description("New.".into())), "# T\n\n<!-- before -->\nNew.\n<!-- inside -->\n\n## Goal\n");
    }

    #[test]
    fn the_next_step_replaces_its_section_and_nothing_else() {
        let out = edit(HERB, Field::NextStep("Print the 110 mm pot.\r\n\r\nThen wait a week.  \n".into()));
        assert_eq!(out, HERB.replace("Print the pot.\n", "Print the 110 mm pot.\n\nThen wait a week.\n"));
        assert_eq!(parse(&out).next_step, "Print the 110 mm pot.\n\nThen wait a week.");
    }

    #[test]
    fn a_next_step_at_the_end_keeps_the_missing_final_newline() {
        let text = "# T\n\n## Next step\n\nOld.";
        assert_eq!(edit(text, Field::NextStep("New.".into())), "# T\n\n## Next step\n\nNew.");
        let text = "# T\n\n## Next step\n\nOld.\n";
        assert_eq!(edit(text, Field::NextStep("New.".into())), "# T\n\n## Next step\n\nNew.\n");
    }

    #[test]
    fn a_tight_section_stays_tight() {
        let text = "# T\n## Next step\nOld.\n## Log\n- x\n";
        assert_eq!(edit(text, Field::NextStep("New.".into())), "# T\n## Next step\nNew.\n## Log\n- x\n");
    }

    #[test]
    fn a_missing_next_step_is_appended() {
        let text = "# T\n\n## Goal\n\nG.";
        assert_eq!(edit(text, Field::NextStep("Do it.".into())), "# T\n\n## Goal\n\nG.\n\n## Next step\n\nDo it.\n");
        assert_eq!(edit(text, Field::NextStep("".into())), text);
    }

    #[test]
    fn an_emptied_next_step_keeps_its_heading() {
        let out = edit(HERB, Field::NextStep("".into()));
        assert_eq!(out, HERB.replace("## Next step\n\nPrint the pot.\n\n", "## Next step\n\n"));
        assert_eq!(parse(&out).next_step, "");
    }

    #[test]
    fn a_next_step_cannot_open_a_section() {
        assert!(apply(HERB, &Field::NextStep("Fine.\n## Sneaky".into())).is_err());
    }

    #[test]
    fn crlf_files_stay_crlf_and_round_trip() {
        let crlf = HERB.replace('\n', "\r\n");
        for field in [
            Field::Status("done".into()),
            Field::Tags(vec!["x".into()]),
            Field::Title("New".into()),
            Field::Description("New lead.".into()),
            Field::NextStep("One.\nTwo.".into()),
        ] {
            let out = edit(&crlf, field.clone());
            assert!(!out.replace("\r\n", "").contains('\n'), "{field:?} wrote a bare LF:\n{out:?}");
            assert_eq!(out.replace("\r\n", "\n"), edit(HERB, field));
        }
    }

    #[test]
    fn unusual_formatting_round_trips_an_edit() {
        // Odd spacing, a comment line in the front matter, keys out of order,
        // a byte-order mark, tabs, trailing spaces, an HTML comment, a fenced
        // block holding a front-matter look-alike, and no final newline.
        let odd = "\u{feff}---\n#a comment line\ntags:[a,b]    # keep me\nstatus:idea\n  extra: kept\n---\n\n\n#  Odd   title  \n\t\nLead\twith a tab.   \n\n<!-- a note to self -->\n\n## Goal\n\n```yaml\n---\nstatus: fake\n---\n```\n\n## Next step\n\n\n\nOld step.\n\n\n## Log\n- 2026-01-01: x";
        let out = edit(odd, Field::Status("done".into()));
        assert_eq!(changed(odd, &out), [("status:idea\n".into(), "status:done\n".into())]);
        let out = edit(odd, Field::Tags(vec!["c".into()]));
        assert_eq!(changed(odd, &out), [("tags:[a,b]    # keep me\n".into(), "tags:[c]    # keep me\n".into())]);
        let out = edit(odd, Field::NextStep("New step.".into()));
        assert_eq!(out, odd.replace("\n\n\n\nOld step.\n\n\n", "\n\n\n\nNew step.\n\n\n"));
        let out = edit(odd, Field::Description("Plain lead.".into()));
        assert_eq!(out, odd.replace("Lead\twith a tab.   \n", "Plain lead.\n"));
        let out = edit(odd, Field::Title("Even".into()));
        assert_eq!(out, odd.replace("#  Odd   title  \n", "# Even\n"));
        assert!(out.starts_with('\u{feff}'));
    }

    #[test]
    fn an_edit_that_changes_nothing_returns_the_same_bytes() {
        assert_eq!(edit(HERB, Field::Status("designing".into())), HERB);
        assert_eq!(edit(HERB, Field::NextStep("Print the pot.".into())), HERB);
    }
}
