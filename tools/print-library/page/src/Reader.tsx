// The reader sheet (#928): one notebook document (a write-up or a note) as
// rendered markdown over the page. Its text comes from the doc route
// (`doc.ts`), which serves the main clone only. A relative link to another
// markdown document opens it in this same reader (a history entry, so back
// returns to the one before); a relative image loads through the doc route;
// an external link opens a new tab; anything else stays plain text.
// Raw HTML in a document is never rendered: react-markdown leaves it out.
// Escape, the close button or a click on the scrim closes it.
import { ScrollText, X } from "lucide-react";
import { useEffect, useState } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { bodyOf, fetchDoc, resolveImage, resolveLink } from "./doc";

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
  /** Counts the change notices (#935): a new count reads the document again, keeping the old text until it arrives. */
  changes?: number;
}

type Loaded = { path: string; text: string } | { path: string; error: string };

export function Reader({ path, title, hrefFor, onOpen, onClose, changes = 0 }: ReaderProps) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);

  useEffect(() => {
    let live = true;
    fetchDoc(path).then(
      (text) => live && setLoaded({ path, text }),
      (e: Error) => live && setLoaded({ path, error: e.message }),
    );
    return () => {
      live = false;
    };
  }, [path, changes]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [onClose]);

  const current = loaded && loaded.path === path ? loaded : null;
  return (
    <div className="scrim" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="reader" role="dialog" aria-modal="true" aria-label={title} data-reader={path}>
        <header className="reader-head">
          <ScrollText size={18} aria-hidden />
          <div className="reader-title">
            <h2>{title}</h2>
            <span className="hb-meta path">{path}</span>
          </div>
          <button type="button" className="iconbtn" onClick={onClose} title="Close" aria-label="Close">
            <X size={18} aria-hidden />
          </button>
        </header>
        <div className="reader-body" key={path}>
          {current === null ? (
            <p className="hb-meta">Reading</p>
          ) : "error" in current ? (
            <p className="empty">Could not open {path} — {current.error}.</p>
          ) : (
            <ReaderBody path={path} text={current.text} hrefFor={hrefFor} onOpen={onOpen} />
          )}
        </div>
      </div>
    </div>
  );
}
