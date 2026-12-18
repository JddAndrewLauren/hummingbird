//! Reading one project's write-up (its `README.md`): the front matter, the
//! title, the description and the `## ` sections.
//!
//! The notebook is edited by hand, so nothing here fails. A write-up with no
//! front matter, or with front matter that is never closed or holds a line
//! that does not parse, still yields everything that could be read (#926):
//! a field that cannot be read is `None` or empty, never an error.
//!
//! The front matter is the small YAML subset the notebook uses, read line by
//! line rather than by a YAML parser, so one bad line costs only that line:
//!
//! ```text
//! ---
//! status: designing        # a comment after the value is dropped
//! started: 2026-05-02
//! tags: [garden, kitchen]
//! ---
//! ```
//!
//! The **next step** is the text under `## Next step`, its lines joined
//! with single newlines between paragraphs kept, trimmed; empty when the
//! section is missing or empty.
//!
//! A fence that is never closed is **malformed**: its `key: value` lines up to
//! the title (`# `) are still read, and the body starts at the title.

use serde::Serialize;

/// Whether the write-up's front matter could be read whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FrontMatter {
    /// Opened and closed with `---`.
    Ok,
    /// The write-up does not start with `---`.
    Missing,
    /// Opened but never closed; what could be read was kept.
    Malformed,
}

/// What a write-up says, as far as it could be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writeup {
    pub front_matter: FrontMatter,
    /// `status:`, as written. `None` when absent or empty.
    pub status: Option<String>,
    /// `tags: [a, b]`. Empty when absent or when the list is not closed.
    pub tags: Vec<String>,
    /// The first `# ` heading, if any.
    pub title: Option<String>,
    /// The paragraph after the title and before the first `## `, joined to
    /// one line. Empty when there is none.
    pub description: String,
    /// Each `## ` heading, in order.
    pub sections: Vec<String>,
    /// Whitespace-separated words in the body (everything after the front
    /// matter).
    pub words: usize,
    /// Lines `- YYYY-MM-DD: ...` under `## Log`.
    pub log_entries: usize,
    /// Bulleted links (`- [label](url)` or `- http...`) under `## Links`.
    pub links: usize,
    /// The text under `## Next step`, trimmed. Empty when there is none.
    pub next_step: String,
}

/// Reads a write-up's text. Never fails.
pub fn parse(text: &str) -> Writeup {
    // A byte-order mark is not part of the text (#931: the editor keeps it).
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let (front_matter, fields, body) = split_front_matter(&text);
    let mut status = None;
    let mut tags = Vec::new();
    for (key, value) in fields {
        match key.as_str() {
            "status" if !value.is_empty() => status = Some(value),
            "tags" => tags = parse_list(&value).unwrap_or_default(),
            _ => {}
        }
    }

    let mut title = None;
    let mut lead: Vec<&str> = Vec::new();
    let mut lead_done = false;
    let mut sections = Vec::new();
    let mut current: Option<String> = None;
    let mut log_entries = 0;
    let mut links = 0;
    let mut next_step: Vec<&str> = Vec::new();
    for line in body.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            current = Some(h.trim().to_string());
            sections.push(h.trim().to_string());
            lead_done = true;
            continue;
        }
        if title.is_none() && current.is_none() {
            if let Some(h) = line.strip_prefix("# ") {
                title = Some(h.trim().to_string());
                continue;
            }
        }
        match current.as_deref() {
            None if title.is_some() && !lead_done => {
                let t = line.trim();
                if t.is_empty() {
                    if !lead.is_empty() {
                        lead_done = true;
                    }
                } else if !t.starts_with("<!--") {
                    lead.push(t);
                }
            }
            Some("Log") if is_log_entry(line) => log_entries += 1,
            Some("Links") if is_link(line) => links += 1,
            Some("Next step") => next_step.push(line.trim_end()),
            _ => {}
        }
    }

    Writeup {
        front_matter,
        status,
        tags,
        title,
        description: lead.join(" "),
        sections,
        words: body.split_whitespace().count(),
        log_entries,
        links,
        next_step: next_step.join("\n").trim().to_string(),
    }
}

/// Where the front matter closes: the index, among `lines` (the lines after
/// the opening `---`, without their terminators), of its closing `---`, or
/// `None` when it is never closed. The editor (`crate::edit`) asks the same
/// question, so the two always agree on where the body starts.
///
/// A `# ` line is a YAML comment when the front matter closes after it, and
/// the title of a front matter that is never closed otherwise: the first
/// `---` after a `# ` line closes the front matter only when every line
/// from the `# ` line to it could be front matter (a `key: value`, a
/// comment, an indented or `- ` line, or a blank). So a title, a blank and
/// prose followed by a `---` rule further down still read as a body under
/// an unclosed front matter, as they did before.
pub(crate) fn closing<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let mut hash = false;
    for (i, line) in lines.into_iter().enumerate() {
        if line.trim_end() == "---" {
            return Some(i);
        }
        if line.starts_with("# ") {
            hash = true;
        } else if hash && !(line.trim().is_empty() || line.starts_with('#') || line.starts_with([' ', '\t']) || line.starts_with("- ") || field(line).is_some()) {
            return None;
        }
    }
    None
}

/// Splits off the front matter: its kind, its `key: value` pairs, and the body.
fn split_front_matter(text: &str) -> (FrontMatter, Vec<(String, String)>, &str) {
    let Some(rest) = text.strip_prefix("---\n") else {
        return (FrontMatter::Missing, Vec::new(), text);
    };
    let closed = closing(rest.split_inclusive('\n').map(|l| l.trim_end_matches('\n'))).is_some();
    let mut fields = Vec::new();
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        if bare.trim_end() == "---" {
            return (FrontMatter::Ok, fields, &rest[offset + line.len()..]);
        }
        if bare.starts_with("# ") && !closed {
            // Never closed: the title starts the body.
            return (FrontMatter::Malformed, fields, &rest[offset..]);
        }
        if let Some(pair) = field(bare) {
            fields.push(pair);
        }
        offset += line.len();
    }
    // Never closed and no title: nothing is body.
    (FrontMatter::Malformed, fields, "")
}

/// `key: value  # comment` -> `(key, value)`; `None` for a line without a key.
fn field(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    if key.is_empty() || key.contains(char::is_whitespace) {
        return None;
    }
    let value = match value.find(" #") {
        Some(i) => &value[..i],
        None => value,
    };
    Some((key.to_string(), value.trim().to_string()))
}

/// `[a, b]` -> `["a", "b"]`; `None` when the brackets are not both there.
fn parse_list(value: &str) -> Option<Vec<String>> {
    let inner = value.strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .map(|t| t.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
            .filter(|t| !t.is_empty())
            .collect(),
    )
}

fn is_log_entry(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("- ") else { return false };
    let b = rest.as_bytes();
    b.len() >= 11
        && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
        && b[10] == b':'
}

fn is_link(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("- ") else { return false };
    (rest.starts_with('[') && rest.contains("](")) || rest.starts_with("http://") || rest.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = "---\nstatus: designing   # still drawing\nstarted: 2026-05-02\ntags: [garden, kitchen]\n---\n# Herb planter\n\nA planter for\nthe sill.\n\nA second paragraph.\n\n## Goal\n\nThree pots.\n\n## Log\n\n- 2026-05-02: Started.\n- 2026-05-19: Printed.\n- not a date: skipped\n\n## Links\n\n- [Wicking](https://example.com/a): why\n- https://example.com/b\n- plain text\n";

    #[test]
    fn reads_a_whole_writeup() {
        let w = parse(FULL);
        assert_eq!(w.front_matter, FrontMatter::Ok);
        assert_eq!(w.status.as_deref(), Some("designing"));
        assert_eq!(w.tags, ["garden", "kitchen"]);
        assert_eq!(w.title.as_deref(), Some("Herb planter"));
        assert_eq!(w.description, "A planter for the sill.");
        assert_eq!(w.sections, ["Goal", "Log", "Links"]);
        assert_eq!(w.log_entries, 2);
        assert_eq!(w.links, 2);
        assert!(w.words > 20);
    }

    #[test]
    fn no_front_matter_still_reads_the_rest() {
        let w = parse("# Drawer labels\n\nSnap-in labels.\n");
        assert_eq!(w.front_matter, FrontMatter::Missing);
        assert_eq!(w.status, None);
        assert!(w.tags.is_empty());
        assert_eq!(w.title.as_deref(), Some("Drawer labels"));
        assert_eq!(w.description, "Snap-in labels.");
    }

    #[test]
    fn an_unclosed_fence_keeps_what_could_be_read() {
        let w = parse("---\nstatus: researching\ntags: [lighting, lithophane\n# Lamp shade\n\nA shade.\n\n## Research\n\nWhite filament.\n");
        assert_eq!(w.front_matter, FrontMatter::Malformed);
        assert_eq!(w.status.as_deref(), Some("researching"));
        assert!(w.tags.is_empty(), "an unterminated list is dropped, not guessed at");
        assert_eq!(w.title.as_deref(), Some("Lamp shade"));
        assert_eq!(w.description, "A shade.");
        assert_eq!(w.sections, ["Research"]);
    }

    #[test]
    fn an_unclosed_fence_with_no_title_yields_an_empty_body() {
        let w = parse("---\nstatus: idea\n");
        assert_eq!(w.front_matter, FrontMatter::Malformed);
        assert_eq!(w.status.as_deref(), Some("idea"));
        assert_eq!(w.title, None);
        assert_eq!(w.words, 0);
    }

    #[test]
    fn garbage_lines_and_empty_status_are_ignored() {
        let w = parse("---\nthis line has no key\nstatus:\n---\nno title here\n");
        assert_eq!(w.front_matter, FrontMatter::Ok);
        assert_eq!(w.status, None);
        assert_eq!(w.title, None);
        assert_eq!(w.description, "");
    }

    #[test]
    fn the_next_step_is_the_text_under_its_heading() {
        let w = parse("# T\n\n## Next step\n\nPrint the pot.\n\nThen wait a week.\n\n## After\n\nNot this.\n");
        assert_eq!(w.next_step, "Print the pot.\n\nThen wait a week.");
        assert_eq!(parse(FULL).next_step, "");
        assert_eq!(parse("# T\n\n## Next step\n").next_step, "");
    }

    #[test]
    fn crlf_is_read_like_lf() {
        let w = parse("---\r\nstatus: done\r\n---\r\n# T\r\n\r\nD.\r\n");
        assert_eq!(w.status.as_deref(), Some("done"));
        assert_eq!(w.description, "D.");
    }
}
