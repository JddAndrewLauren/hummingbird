// Inside one project (#927): the breadcrumb back to the front page, the
// write-up's header (title, status, tags, description, next step), a way
// to read the whole write-up in the reader (#928), and every model as a
// card in one flat list (groups are a later slice). Since #931 each of the
// header's fields is edited where it is shown (`onEdit`): click, type,
// Enter or click away to save, Escape to cancel; the status is a choice
// from the write-up's vocabulary and the next step a markdown text box
// (Cmd/Ctrl+Enter or click away saves it). Pure: it draws what it is given,
// so the tests render it without a server; `onEdit` absent draws it
// read-only.
import { BookOpen, ChevronRight } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Editable } from "./Editable";
import { count } from "./format";
import type { Model, Project } from "./library";
import { ModelGrid } from "./ModelCard";
import { StatusPill } from "./ProjectCard";
import { parseTags, tagsText, type WriteupEdit } from "./writes";

/** The write-up's status vocabulary, in the order the choice offers it (the
 * service's `edit::STATUSES`; the front page orders by the same six words). */
export const STATUSES = ["idea", "researching", "designing", "printing", "done", "shelved"] as const;

export interface ProjectPageProps {
  project: Project;
  homeHref: string;
  onHome: () => void;
  modelHref: (m: Model) => string;
  onModel: (m: Model) => void;
  /** The page's URL for the write-up open in the reader, and opening it (#928). */
  readHref?: string;
  onRead?: () => void;
  /** Saves one field of the write-up (#931); absent, nothing is editable.
   * It rejects when the write is refused, and the field puts its old text
   * back. */
  onEdit?: (edit: WriteupEdit) => Promise<void>;
}

const nothing = () => {};

export function ProjectPage({ project: p, homeHref, onHome, modelHref, onModel, readHref, onRead, onEdit }: ProjectPageProps) {
  const drawn = p.models.filter((m) => m.preview).length;
  return (
    <div className="project-page" data-project-page={p.id}>
      <nav className="crumbs" aria-label="Breadcrumb">
        <a
          href={homeHref}
          onClick={(e) => {
            if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
            e.preventDefault();
            onHome();
          }}
        >
          Projects
        </a>
        <ChevronRight size={14} aria-hidden />
        <b aria-current="page">{p.title}</b>
      </nav>

      <section className="project-head">
        {onEdit && <Editable as="h2" label="Title" className="project-title" value={p.title} placeholder="Name this project" onSave={(value) => onEdit({ field: "title", value })} />}
        <div className="tags">
          {onEdit ? (
            <select
              className={`pill sel st-${p.status && (STATUSES as readonly string[]).includes(p.status) ? p.status : "none"}`}
              aria-label="Status"
              title="The project's status"
              value={p.status ?? ""}
              onChange={(e) => onEdit({ field: "status", value: e.target.value }).catch(nothing)}
            >
              {p.status === null && <option value="">no status</option>}
              {p.status !== null && !(STATUSES as readonly string[]).includes(p.status) && <option value={p.status}>{p.status}</option>}
              {STATUSES.map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
          ) : (
            <StatusPill status={p.status} />
          )}
          {onEdit ? (
            <TagsField tags={p.tags} onSave={(tags) => onEdit({ field: "tags", value: tags })} />
          ) : (
            p.tags.map((t) => (
              <span key={t} className="tag">
                {t}
              </span>
            ))
          )}
        </div>
        {onEdit ? (
          <Editable label="Description" className="lead" value={p.description} placeholder="Add a description" onSave={(value) => onEdit({ field: "description", value })} />
        ) : (
          p.description && <p className="lead">{p.description}</p>
        )}
        {readHref && onRead && (
          <a
            className="btn"
            href={readHref}
            data-read={p.path}
            onClick={(e) => {
              if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
              e.preventDefault();
              onRead();
            }}
          >
            <BookOpen size={16} aria-hidden />
            Read the whole project
          </a>
        )}
        {onEdit ? (
          <div className="card accent next-step">
            <span className="hb-meta">Next step</span>
            <Editable label="Next step" multiline value={p.next_step} placeholder="What to do next — markdown" onSave={(value) => onEdit({ field: "next_step", value })} />
          </div>
        ) : (
          p.next_step && (
            <div className="card accent next-step">
              <span className="hb-meta">Next step</span>
              <p>{p.next_step}</p>
            </div>
          )
        )}
      </section>

      <section className="sect">
        <span className="hb-meta">
          {count(p.models.length, "model")}
          {p.models.length > 0 && drawn < p.models.length ? ` · ${p.models.length - drawn} without a preview` : ""}
        </span>
        {p.models.length === 0 ? (
          <p className="empty">No model files for this project in the synced model folder.</p>
        ) : (
          <ModelGrid models={p.models} hrefFor={modelHref} onOpen={onModel} />
        )}
      </section>
    </div>
  );
}

/** The tags as chips, edited as one comma-separated line: click (or Enter)
 * to edit, Enter or click away to save, Escape to cancel. */
export function TagsField({ tags, onSave }: { tags: string[]; onSave: (tags: string[]) => Promise<void> }) {
  const [draft, setDraft] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const editing = draft !== null;
  useEffect(() => {
    if (editing) field.current?.focus();
  }, [editing]);
  const save = () => {
    if (draft === null) return;
    const next = parseTags(draft);
    setDraft(null);
    if (tagsText(next) !== tagsText(tags)) onSave(next).catch(nothing);
  };
  if (editing) {
    return (
      <input
        ref={field}
        className="ed-field tags-field"
        aria-label="Tags"
        placeholder="Tags, separated by commas"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            setDraft(null);
          } else if (e.key === "Enter") {
            e.preventDefault();
            save();
          }
        }}
      />
    );
  }
  return (
    <span
      className={`ed tags-ed ${tags.length ? "" : "ph"}`}
      role="button"
      tabIndex={0}
      title="Edit tags"
      aria-label={`Tags: ${tags.length ? tagsText(tags) : "none"}. Edit`}
      onClick={() => setDraft(tagsText(tags))}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          setDraft(tagsText(tags));
        }
      }}
    >
      {tags.length
        ? tags.map((t) => (
            <span key={t} className="tag">
              {t}
            </span>
          ))
        : "Add tags"}
    </span>
  );
}
