// Inside one project (#927, #929): the breadcrumbs across the top, the
// outline of its groups on the left, and on the right the open level: the
// project's top level (the write-up's header, with a way to read the whole
// write-up in the reader, #928) or a group (its
// name, description, kind, status (a part's, or one given on the board) and an iteration's state, each
// edited in place). Under either: its child groups as cards, sectioned by
// kind with the kind's one-line meaning, then the files directly in it,
// the wanted models (no file yet) and the entries whose file is gone.
// Since #932 the project, each group and each model can be starred and
// archived (`onFlag`): from the project's and a group's header and from
// each card. Archived things are left out unless the Archived chip beside
// the breadcrumbs shows them, dimmed (`flags.ts` decides the rest).
// Since #930 each group, model and wanted model can be moved: a Move button
// among a card's actions (and a group's header's) opens the picker, and a
// card carried onto a row of the outline or another group's card lands
// there (`drag.ts`).
//
// Under either head sits what it needs (#953, `NeedsList`): its own needs,
// edited in place, and for a group the unmet ones it inherits.
//
// Either head carries "Queue all N" (#933) when the level has printable
// models below it that are not queued.
// Pure: it draws what it is given, so the tests render it without a server;
// `onEdit` absent draws it read-only, `onFlag` absent draws no star or
// archive, and `onMove` absent offers no move.
//
// Since #931 the write-up's header is edited where it is shown too
// (`onEditWriteup`): its title, status, tags, description and next step.
// Click, type, Enter or click away to save, Escape to cancel; the status is
// a choice from the write-up's vocabulary and the next step a markdown text
// box (Cmd/Ctrl+Enter or click away saves it). Each save names the
// write-up's revision as it was when its field opened (or, for the status,
// when it was chosen), moved on only by this page's own writes
// (`useWriteupBase`): so a change made on disk while a field is open is
// refused, never overwritten, and saving two fields in a row is not.
import { BookOpen, ChevronRight, FilePlus2, FileX2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { Acts, ArchivedChip, MoveActs, WithActs } from "./Acts";
import type { FlagTarget, GroupPatch } from "./api";
import type { Drag } from "./drag";
import { dragSource } from "./drag";
import { archivedIn } from "./flags";
import { Editable } from "./Editable";
import { count } from "./format";
import { GroupCard } from "./GroupCard";
import { KindIcon, StatePill } from "./kinds";
import type { Missing, Model, Project, Wanted } from "./library";
import { ModelGrid } from "./ModelCard";
import { NeedsList, type NeedWrites } from "./NeedsList";
import { inherited, needsBelow, ownNeeds } from "./needs";
import { testable } from "./test-prints";
import { canMove, groupThing, modelThing, wantedThing, type Thing } from "./move";
import { QueueAll } from "./QueueButton";
import { Outline } from "./Outline";
import { StatusPill } from "./ProjectCard";
import { buildTree, KIND_WORDS, KINDS, nodeFor, PART_STATUSES, pathTo, type Node, type Tree } from "./tree";
import { parseTags, tagsText, type WriteupEdit } from "./writes";

/** The write-up's status vocabulary, in the order the choice offers it: the
 * list a part's status uses too (the service's `groups::STATUSES`). */
export const STATUSES = PART_STATUSES;

export interface ProjectPageProps {
  project: Project;
  homeHref: string;
  onHome: () => void;
  modelHref: (m: Model) => string;
  onModel: (m: Model) => void;
  /** The open group's id; absent or `null` is the project's top level. */
  group?: string | null;
  groupHref?: (id: string | null) => string;
  onGroup?: (id: string | null) => void;
  /** Saves a change to a group; absent, nothing is editable. */
  /** `revision` is the one a text edit started from (#935); absent, the project's current one. */
  onEdit?: (id: string, patch: GroupPatch, revision?: string) => Promise<void>;
  /** A write's outcome worth saying, above the page. */
  notice?: string | null;
  /** The page's URL for the write-up open in the reader, and opening it (#928). */
  readHref?: string;
  onRead?: () => void;
  /** Stars or archives the project, a group or a model (#932); absent, no actions are drawn. */
  onFlag?: (target: FlagTarget, flags: { starred?: boolean; archived?: boolean }) => void;
  /** The writes on the needs of the project itself (`{}`) or a group
   * (#953); absent, needs are read-only. */
  needWrites?: (target: FlagTarget) => NeedWrites;
  /** Whether archived things are shown, and switching it (#932). */
  showArchived?: boolean;
  onShowArchived?: () => void;
  /** Moves a group or a model to a group of this project (`null`: its top
   * level) (#930); with `onPickMove`, absent offers no move. */
  onMove?: (thing: Thing, dest: string | null) => void;
  /** Opens the Move picker for a group, a model or a wanted model. */
  onPickMove?: (thing: Thing) => void;
  /** Saves one field of the write-up (#931); absent, nothing is editable.
   * It rejects when the write is refused, and the field puts its old text
   * back. */
  onEditWriteup?: WriteupSave;
}

/** One thing's actions: star and archive (with `onFlag`) and Move (with
 * `move`); nothing when neither is offered. */
function actsOf(onFlag: ProjectPageProps["onFlag"], what: string, target: FlagTarget, x: { starred?: boolean; archived?: boolean }, move?: () => void): ReactNode {
  if (!onFlag) return move ? <MoveActs what={what} onMove={move} /> : undefined;
  return <Acts what={what} starred={!!x.starred} archived={!!x.archived} onStar={(starred) => onFlag(target, { starred })} onArchive={(archived) => onFlag(target, { archived })} onMove={move} />;
}

const nothing = () => {};
const plain = (e: React.MouseEvent) => !(e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0);

export function ProjectPage({ project: p, homeHref, onHome, modelHref, onModel, group = null, groupHref = (id) => (id ? `?project=${encodeURIComponent(p.id)}&group=${encodeURIComponent(id)}` : `?project=${encodeURIComponent(p.id)}`), onGroup = nothing, onEdit, onEditWriteup, notice = null, readHref, onRead, onFlag, needWrites, showArchived = false, onShowArchived = nothing, onMove, onPickMove }: ProjectPageProps) {
  const tree = useMemo(() => buildTree(p, showArchived), [p, showArchived]);
  const node = nodeFor(tree, group);
  const crumbs = pathTo(node);
  const [open, setOpen] = useState<Set<string>>(() => new Set(crumbs.map((n) => n.id ?? "")));
  // Opening a group unfolds the outline down to it.
  useEffect(() => {
    setOpen((was) => (crumbs.every((n) => was.has(n.id ?? "")) ? was : new Set([...was, ...crumbs.map((n) => n.id ?? "")])));
  }, [node]);
  const toggle = (id: string) =>
    setOpen((was) => {
      const next = new Set(was);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const hrefOf = (n: Node) => groupHref(n.id);
  const openNode = (n: Node) => onGroup(n.id);
  const [carried, setCarried] = useState<Thing | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const movable = !p.tree.error && onMove && onPickMove;
  const drag: Drag | undefined = movable
    ? {
        carried,
        over,
        start: (t) => setCarried(t),
        end: () => {
          setCarried(null);
          setOver(null);
        },
        can: (n) => !!carried && canMove(carried, p, tree, n),
        hover: (n) => setOver(n ? (n.id ?? "") : null),
        drop: (n) => {
          if (carried) onMove(carried, n.id);
          setCarried(null);
          setOver(null);
        },
      }
    : undefined;
  const pickMove = movable ? onPickMove : undefined;

  return (
    <div className="project-page" data-project-page={p.id}>
      <div className="crumbs-row">
      <nav className="crumbs" aria-label="Breadcrumb">
        <a
          href={homeHref}
          onClick={(e) => {
            if (!plain(e)) return;
            e.preventDefault();
            onHome();
          }}
        >
          Projects
        </a>
        {crumbs.map((n, i) => (
          <span key={n.id ?? ""} className="crumb">
            <ChevronRight size={14} aria-hidden />
            {i === crumbs.length - 1 ? (
              <b aria-current="page">{n.name}</b>
            ) : (
              <a
                href={hrefOf(n)}
                onClick={(e) => {
                  if (!plain(e)) return;
                  e.preventDefault();
                  openNode(n);
                }}
              >
                {n.name}
              </a>
            )}
          </span>
        ))}
      </nav>
      <ArchivedChip count={archivedIn(p)} on={showArchived} onToggle={onShowArchived} />
      </div>
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      {p.tree.error && (
        <p className="notice" role="status">
          This project’s library.yaml cannot be read — {p.tree.error}. Its models are shown at the top level, and nothing is written to it until it is fixed by hand.
        </p>
      )}

      <div className="split">
        <Outline root={tree.root} current={node} open={open} onToggle={toggle} href={hrefOf} onOpen={openNode} drag={drag} />
        <div className="level" data-level={node.id ?? ""}>
          {node.group ? (
            <GroupHead node={node} revision={p.tree.revision} onEdit={onEdit} acts={actsOf(onFlag, "group", { group: node.group.id }, node, pickMove && (() => pickMove(groupThing(p, node))))} extra={<QueueAll tree={tree} node={node} />} />
          ) : (
            <WriteupHead project={p} readHref={readHref} onRead={onRead} acts={actsOf(onFlag, "project", {}, p.tree)} extra={<QueueAll tree={tree} node={node} />} onEdit={onEditWriteup} />
          )}
          <NeedsList key={node.id ?? ""} needs={node.needs} inherited={inherited(node)} revision={p.tree.revision} writes={needWrites?.(node.id === null ? {} : { group: node.id })} testable={testable(tree, p)} onModel={onModel} />
          <Level tree={tree} node={node} hrefOf={hrefOf} onOpen={openNode} modelHref={modelHref} onModel={onModel} onFlag={onFlag} project={p} drag={drag} onPickMove={pickMove} />
        </div>
      </div>
    </div>
  );
}

/** Saves one write-up field against `revision`, answering the revision the
 * write left behind. */
export type WriteupSave = (edit: WriteupEdit, revision: string) => Promise<string>;

/**
 * Wraps `onEdit` so each save names the revision its edit began on, moved
 * on through this page's own writes and nothing else (#931 review). A
 * write from revision A that leaves B is remembered as A -> B, so an edit
 * opened on A and saved after it (before the reload draws B) is sent as B.
 * A revision the page did not write itself is never followed, so an edit
 * opened before an outside change still names the old one and is refused.
 * The revision a write leaves is the newest, so any link out of it is
 * dropped: after A -> B -> A (an edit and its undo), A is where the file
 * is, not a step on the way to B.
 */
export function useWriteupBase(onEdit: WriteupSave | undefined) {
  const next = useRef(new Map<string, string>());
  if (!onEdit) return undefined;
  return async (edit: WriteupEdit, from: string): Promise<void> => {
    let revision = from;
    const seen = new Set([revision]);
    for (let r = next.current.get(revision); r !== undefined && !seen.has(r); r = next.current.get(r)) {
      seen.add(r);
      revision = r;
    }
    const written = await onEdit(edit, revision);
    if (written !== revision) {
      next.current.set(revision, written);
      next.current.delete(written);
    }
  };
}

function WriteupHead({ project: p, readHref, onRead, acts, extra, onEdit }: { project: Project; readHref?: string; onRead?: () => void; acts?: ReactNode; extra?: ReactNode; onEdit?: WriteupSave }) {
  const save = useWriteupBase(onEdit);
  return (
    <section className="project-head">
      {save && <Editable as="h2" label="Title" className="project-title" value={p.title} placeholder="Name this project" base={p.revision} onSave={(value, from) => save({ field: "title", value }, from ?? p.revision)} />}
      <div className="tags">
        {acts}
        {p.tree.archived && <span className="tag">archived</span>}
        {onEdit ? (
          <select
            className={`pill sel st-${p.status && (STATUSES as readonly string[]).includes(p.status) ? p.status : "none"}`}
            aria-label="Status"
            title="The project's status"
            value={p.status ?? ""}
            onChange={(e) => save!({ field: "status", value: e.target.value }, p.revision).catch(nothing)}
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
          <TagsField tags={p.tags} base={p.revision} onSave={(tags, from) => save!({ field: "tags", value: tags }, from)} />
        ) : (
          p.tags.map((t) => (
            <span key={t} className="tag">
              {t}
            </span>
          ))
        )}
        {extra}
      </div>
      {onEdit ? (
        <Editable label="Description" className="lead" value={p.description} placeholder="Add a description" base={p.revision} onSave={(value, from) => save!({ field: "description", value }, from ?? p.revision)} />
      ) : (
        p.description && <p className="lead">{p.description}</p>
      )}
      {readHref && onRead && (
        <a
          className="btn"
          href={readHref}
          data-read={p.path}
          onClick={(e) => {
            if (!plain(e)) return;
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
          <Editable label="Next step" multiline value={p.next_step} placeholder="What to do next — markdown" base={p.revision} onSave={(value, from) => save!({ field: "next_step", value }, from ?? p.revision)} />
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
  );
}

/** A group's own header: everything on it is edited where it is shown. */
function GroupHead({ node, revision, onEdit, acts, extra }: { node: Node; revision: string; onEdit?: ProjectPageProps["onEdit"]; acts?: ReactNode; extra?: ReactNode }) {
  const g = node.group!;
  const edit = onEdit ? (patch: GroupPatch, from?: string) => onEdit(g.id, patch, from) : null;
  return (
    <section className="group-head">
      <div className="head-row">
        <KindIcon kind={node.kind} size={20} />
        {edit ? <Editable as="h2" label="Name" value={g.name} placeholder="Name this group" base={revision} onSave={(name, from) => edit({ name }, from)} /> : <h2>{g.name}</h2>}
        {edit ? (
          <select className="tag sel" aria-label="Kind" title="What kind of group this is" value={node.kind} onChange={(e) => edit({ kind: e.target.value as GroupPatch["kind"] }).catch(nothing)}>
            {KINDS.map((k) => (
              <option key={k} value={k}>
                {k}
              </option>
            ))}
          </select>
        ) : (
          <span className="tag">{node.kind}</span>
        )}
        {(node.kind === "part" || g.status) &&
          (edit ? (
            <select className={`pill sel st-${g.status ?? "none"}`} aria-label="Status" title="Its own status" value={g.status ?? ""} onChange={(e) => edit({ status: e.target.value }).catch(nothing)}>
              <option value="">no status</option>
              {PART_STATUSES.map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
          ) : (
            g.status && <StatusPill status={g.status} />
          ))}
        {node.kind === "iteration" && g.state && <StatePill state={g.state} />}
        {node.kind === "iteration" && g.state !== "current" && edit && (
          <button type="button" className="btn sm" onClick={() => edit({ state: "current" }).catch(nothing)} title="Make this the current iteration; the others become superseded">
            Make current
          </button>
        )}
        {node.gone && <span className="tag">{node.archived ? "archived" : "inside something archived"}</span>}
        {extra}
        {acts}
      </div>
      {edit ? (
        <Editable label="Description" multiline className="muted note" value={g.note ?? ""} placeholder="Add a description" base={revision} onSave={(note, from) => edit({ note }, from)} />
      ) : (
        g.note && <p className="muted note">{g.note}</p>
      )}
    </section>
  );
}

interface LevelProps {
  tree: Tree;
  node: Node;
  hrefOf: (n: Node) => string;
  onOpen: (n: Node) => void;
  modelHref: (m: Model) => string;
  onModel: (m: Model) => void;
  onFlag?: ProjectPageProps["onFlag"];
  project: Project;
  drag?: Drag;
  onPickMove?: (thing: Thing) => void;
}

/** The open level's contents: child groups by kind, then its own files. */
function Level({ tree, node, hrefOf, onOpen, modelHref, onModel, onFlag, project, drag, onPickMove }: LevelProps) {
  const drawn = node.files.filter((m) => m.preview).length;
  const extra = node.wanted.length + node.missing.length;
  const fileWords = [
    count(node.files.length, "model"),
    ...(node.files.length > 0 && drawn < node.files.length ? [`${node.files.length - drawn} without a preview`] : []),
    ...(node.wanted.length ? [`${node.wanted.length} wanted`] : []),
    ...(node.missing.length ? [`${node.missing.length} missing`] : []),
  ];
  return (
    <>
      {KINDS.filter((k) => node.children.some((c) => c.kind === k)).map((k) => {
        const cs = node.children.filter((c) => c.kind === k);
        const w = KIND_WORDS[k];
        return (
          <section key={k} className="sect" data-kind={k}>
            <span className="hb-meta">
              {cs.length} {cs.length === 1 ? w.one : w.many}
              {w.meaning && ` — ${w.meaning}`}
            </span>
            <div className="group-grid">
              {cs.map((c) => (
                <GroupCard key={c.id} node={c} href={hrefOf(c)} onOpen={onOpen} drag={drag} thing={groupThing(project, c)} held={needsBelow(c, tree)} acts={actsOf(onFlag, "group", { group: c.id! }, c, onPickMove && (() => onPickMove(groupThing(project, c))))} />
              ))}
            </div>
          </section>
        );
      })}
      {(node.files.length > 0 || extra > 0 || node.children.length === 0) && (
        <section className="sect" data-files>
          <span className="hb-meta">{fileWords.join(" · ")}</span>
          {node.files.length + extra === 0 ? (
            <p className="empty">{node.id === null ? "No model files for this project in the synced model folder." : "Nothing in here yet. New adds a group or a model here."}</p>
          ) : (
            <>
              {node.files.length > 0 && (
                <ModelGrid
                  models={node.files}
                  hrefFor={modelHref}
                  onOpen={onModel}
                  drag={drag}
                  thingOf={(m) => modelThing(project, m)}
                  heldOf={(m) => ownNeeds(tree, m)}
                  actsFor={(m) => actsOf(onFlag, "model", { model: m.path }, m, onPickMove && (() => onPickMove(modelThing(project, m))))}
                />
              )}
              {extra > 0 && (
                <div className="models">
                  {node.wanted.map((w) => (
                    <WantedCard
                      key={w.id}
                      wanted={w}
                      acts={onPickMove && <MoveActs what="wanted model" onMove={() => onPickMove(wantedThing(project, w))} />}
                      carry={dragSource(drag, wantedThing(project, w))}
                    />
                  ))}
                  {node.missing.map((m) => (
                    <MissingCard key={m.path} missing={m} />
                  ))}
                </div>
              )}
            </>
          )}
        </section>
      )}
    </>
  );
}

function WantedCard({ wanted: w, acts, carry }: { wanted: Wanted; acts?: ReactNode; carry?: object }) {
  return (
    <WithActs acts={acts}>
    <div className="card model-card wanted" data-wanted={w.id} {...carry}>
      <div className="thumb">
        <div className="none">
          <FilePlus2 size={24} aria-hidden />
          <span className="hb-meta">no file yet</span>
        </div>
      </div>
      <div className="info">
        <div className="name">{w.name}</div>
        {w.source ? (
          <a className="hb-meta path" href={w.source} target="_blank" rel="noreferrer noopener">
            {w.source.replace(/^https?:\/\//, "")}
          </a>
        ) : (
          <span className="hb-meta">Own design</span>
        )}
      </div>
    </div>
    </WithActs>
  );
}

function MissingCard({ missing: m }: { missing: Missing }) {
  return (
    <div className="card model-card missing" data-missing={m.path} title={m.path}>
      <div className="thumb">
        <div className="none">
          <FileX2 size={24} aria-hidden />
          <span className="hb-meta">file is gone</span>
        </div>
      </div>
      <div className="info">
        <div className="name">{m.name}</div>
        <span className="hb-meta">missing — kept in library.yaml</span>
      </div>
    </div>
  );
}

/** The tags as chips, edited as one comma-separated line: click (or Enter)
 * to edit, Enter or click away to save, Escape to cancel. */
export function TagsField({ tags, base, onSave }: { tags: string[]; base: string; onSave: (tags: string[], from: string) => Promise<void> }) {
  const [draft, setDraft] = useState<string | null>(null);
  // The revision the field opened on (#931 review): see `useWriteupBase`.
  const opened = useRef(base);
  const open = () => {
    opened.current = base;
    setDraft(tagsText(tags));
  };
  const field = useRef<HTMLInputElement>(null);
  const editing = draft !== null;
  useEffect(() => {
    if (editing) field.current?.focus();
  }, [editing]);
  const save = () => {
    if (draft === null) return;
    const next = parseTags(draft);
    setDraft(null);
    if (tagsText(next) !== tagsText(tags)) onSave(next, opened.current).catch(nothing);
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
      onClick={open}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          open();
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
