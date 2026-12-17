// The reader sheet (#928): one notebook document (a write-up or a note) as
// rendered markdown over the page. Its text comes from the doc route
// (`doc.ts`), which serves the main clone only. A relative link to another
// markdown document opens it in this same reader (a history entry, so back
// returns to the one before); a relative image loads through the doc route;
// an external link opens a new tab; anything else stays plain text.
// Raw HTML in a document is never rendered: react-markdown leaves it out.
// Escape, the close button or a click on the scrim closes it.
//
// Since #931 a write-up or a note has Edit, which swaps the rendered
// document for its raw markdown (front matter and all) in a text box; Done
// (or Cmd/Ctrl+Enter) writes it and shows it rendered, Cancel or Escape
// leaves without writing. The text and its revision come from the source
// route (`writes.ts`); a save against a file that changed on disk since is
// refused, writes nothing, and the reader shows the file as it is now, with
// the unsaved text kept beside it to copy from.
import { Check, Pencil, ScrollText, X } from "lucide-react";
import { useEffect, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { bodyOf, resolveImage, resolveLink } from "./doc";
import { readSource, writeSource, WriteRefused, type Editing } from "./writes";

export interface ReaderBodyProps {
  /** The document's repo-relative path, which its links resolve against. */
  path: string;
  /** Its raw text, front matter and all. */
  text: string;
  /** The page's URL for a document opened in the reader. */
  hrefFor: (path: string) => string;
  onOpen: (path: string) => void;
}

/** The rendered document. Pure, so the tests render it without a server. */
export function ReaderBody({ path, text, hrefFor, onOpen }: ReaderBodyProps) {
  const components: Components = {
    a({ href, children }) {
      const to = resolveLink(path, href ?? "");
      if (to.kind === "doc") {
        return (
          <a
            href={hrefFor(to.path)}
            data-doc={to.path}
            onClick={(e) => {
              if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
              e.preventDefault();
              onOpen(to.path);
            }}
          >
            {children}
          </a>
        );
      }
      if (to.kind === "external") {
        return (
          <a href={to.href} target="_blank" rel="noreferrer">
            {children}
          </a>
        );
      }
      return <span className="dead-link">{children}</span>;
    },
    img({ src, alt }) {
      const url = typeof src === "string" ? resolveImage(path, src) : null;
      return url ? <img src={url} alt={alt ?? ""} loading="lazy" /> : <span className="muted">{alt}</span>;
    },
  };
  return (
    <div className="prose">
      <Markdown remarkPlugins={[remarkGfm]} components={components}>
        {bodyOf(text)}
      </Markdown>
    </div>
  );
}

export interface ReaderProps {
  path: string;
  /** What the sheet's header calls it: a note's or project's title, else the path. */
  title: string;
  hrefFor: (path: string) => string;
  onOpen: (path: string) => void;
  onClose: () => void;
  /** Told after the document was written from the editor (#931), so the
   * page can read the library again. */
  onWritten?: (path: string) => void;
  /** Counts the change notices (#935): a new count reads the document again, keeping the old text until it arrives. */
  changes?: number;
}

type Loaded = ({ path: string } & Editing) | { path: string; error: string };

/** A save the service refused because the file changed on disk: what it
 * said, and the text that was not written. */
interface Refused {
  message: string;
  mine: string;
}

export function Reader({ path, title, hrefFor, onOpen, onClose, onWritten, changes = 0 }: ReaderProps) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [draft, setDraft] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [refused, setRefused] = useState<Refused | null>(null);
  // The text and revision the open editor was based on: taken when Edit opens it,
  // never from a later read, so a change notice (#935) that reads the file
  // again while it is open cannot make Done overwrite that change.
  const [base, setBase] = useState<{ revision: string; text: string } | null>(null);
  const editing = draft !== null;

  // A new path closes the editor; a change notice only reads the file again.
  useEffect(() => {
    setDraft(null);
    setError(null);
    setRefused(null);
  }, [path]);
  useEffect(() => {
    let live = true;
    readSource(path).then(
      (doc) => live && setLoaded({ ...doc, path }),
      (e: Error) => live && setLoaded({ path, error: e.message }),
    );
    return () => {
      live = false;
    };
  }, [path, changes]);

  // Escape leaves the editor without saving; with no editor open it closes.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (editing) {
        setDraft(null);
        setError(null);
      } else onClose();
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [onClose, editing]);

  const current = loaded && loaded.path === path ? loaded : null;
  const doc = current && !("error" in current) ? current : null;

  const edit = () => {
    if (!doc) return;
    setRefused(null);
    setError(null);
    setBase({ revision: doc.revision, text: doc.text });
    setDraft(doc.text);
  };
  const done = () => {
    if (!doc || draft === null || saving) return;
    if (draft === (base?.text ?? doc.text)) {
      setDraft(null);
      return;
    }
    setSaving(true);
    setError(null);
    writeSource(path, base?.revision ?? doc.revision, draft).then(
      (written) => {
        setSaving(false);
        setLoaded({ ...doc, ...written });
        setDraft(null);
        onWritten?.(path);
      },
      (e: Error) => {
        setSaving(false);
        if (e instanceof WriteRefused && e.current) {
          // Show the file as it is now, and keep what was typed within reach.
          setLoaded({ ...doc, ...e.current });
          setRefused({ message: e.message, mine: draft });
          setDraft(null);
          onWritten?.(path);
        } else setError(e.message);
      },
    );
  };

  return (
    <div className="scrim" onClick={(e) => e.target === e.currentTarget && !editing && onClose()}>
      <div className="reader" role="dialog" aria-modal="true" aria-label={title} data-reader={path} data-editing={editing || undefined}>
        <header className="reader-head">
          <ScrollText size={18} aria-hidden />
          <div className="reader-title">
            <h2>{title}</h2>
            <span className="hb-meta path">{path}</span>
          </div>
          {editing ? (
            <>
              <button type="button" className="btn" onClick={() => setDraft(null)} disabled={saving}>
                Cancel
              </button>
              <button type="button" className="btn primary" onClick={done} disabled={saving} data-done>
                <Check size={16} aria-hidden />
                {saving ? "Saving" : "Done"}
              </button>
            </>
          ) : (
            doc?.editable && (
              <button type="button" className="btn" onClick={edit} title="Edit the markdown" data-edit>
                <Pencil size={16} aria-hidden />
                Edit
              </button>
            )
          )}
          <button type="button" className="iconbtn" onClick={onClose} title="Close" aria-label="Close" disabled={editing}>
            <X size={18} aria-hidden />
          </button>
        </header>
        <div className="reader-body" key={path}>
          {current === null ? (
            <p className="hb-meta">Reading</p>
          ) : "error" in current ? (
            <p className="empty">Could not open {path} — {current.error}.</p>
          ) : editing ? (
            <div className="raw">
              {error && (
                <p className="notice error" role="alert">
                  Not saved — {error}
                </p>
              )}
              <textarea
                className="raw-text"
                aria-label={`The markdown of ${path}`}
                value={draft}
                spellCheck={false}
                autoFocus
                onChange={(e) => setDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                    e.preventDefault();
                    done();
                  }
                }}
              />
              <span className="hb-meta">Cmd+Enter or Done saves · Escape cancels</span>
            </div>
          ) : (
            <>
              {refused && <RefusedNotice refused={refused} />}
              <ReaderBody path={path} text={current.text} hrefFor={hrefFor} onOpen={onOpen} />
            </>
          )}
        </div>
      </div>
    </div>
  );
}

/** The file changed on disk: nothing was written, the reader shows it as it
 * is now, and the text that was not saved stays readable to copy from. */
export function RefusedNotice({ refused }: { refused: Refused }) {
  return (
    <div className="notice error" role="alert" data-refused>
      <p>
        <b>Not saved.</b> This file changed on disk since it was opened, so nothing was written. Below is the file as it is now.
      </p>
      <details>
        <summary>Your edit, not saved</summary>
        <textarea className="raw-text mine" readOnly value={refused.mine} aria-label="Your edit, not saved" />
      </details>
    </div>
  );
}
