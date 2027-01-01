// The front page's body (#926): the order chips over a grid of project cards,
// then (#927) the loose model folders: model files in the synced folder that
// belong to no project, each folder's models as cards that open the viewer.
// Since #932 starred projects come first, a Starred row under the order
// chips links to every starred group and model, and archived projects are
// left out unless the Archived chip shows them, dimmed.
// Since #930 a loose model's card carries Move (`looseActsFor`), into a
// project's group.
// Since #953 the Ready to print chip keeps only the projects `needs.ts`
// calls ready, and leaves the loose folders out.
// Since #954 the supplies still being waited for are listed above the grid
// (`SuppliesList`), and a refused write is said above the order (`notice`).
// The download inbox (`InboxSection`) sits above it all when something
// waits, whatever the filter; the notice goes under it, by what it is about.
// The order bar starts with the switch to the front page's other view, the
// board (`views`, `ViewSwitch`).
// Pure: it draws what it is given, so the tests render it without a server.
import { Box, Printer } from "lucide-react";
import type { ReactNode } from "react";
import { ArchivedChip } from "./Acts";
import { archivedProjects, type StarredThing } from "./flags";
import { KindIcon } from "./kinds";
import type { LooseFolder, Model, Project } from "./library";
import { isKind, type Kind } from "./tree";
import { ModelGrid } from "./ModelCard";
import { isReady } from "./needs";
import { ORDERS, sortProjects, type Order } from "./order";
import { ProjectCard } from "./ProjectCard";
import type { Place } from "./supplies";
import { SuppliesList } from "./SupplyControls";

export interface ShelfProps {
  projects: readonly Project[];
  order: Order;
  onOrder: (order: Order) => void;
  /** Milliseconds, for "changed N ago". */
  now: number;
  loose?: readonly LooseFolder[];
  projectHref?: (p: Project) => string;
  onProject?: (p: Project) => void;
  modelHref?: (m: Model) => string;
  onModel?: (m: Model) => void;
  /** The Starred row (#932): starred groups and models, and opening one. */
  starred?: readonly StarredThing[];
  starredHref?: (s: StarredThing) => string;
  onStarred?: (s: StarredThing) => void;
  /** Whether archived projects are shown, and switching it (#932). */
  showArchived?: boolean;
  onShowArchived?: () => void;
  /** Whether only what is ready to print is shown, and switching it (#953). */
  ready?: boolean;
  onReady?: () => void;
  /** A project card's star and archive buttons (#932). */
  actsFor?: (p: Project) => ReactNode;
  /** A loose model's actions: Move into a project (#930). */
  looseActsFor?: (m: Model) => ReactNode;
  /** Where something waiting on a supply is, and opening it (#954). */
  placeHref?: (p: Place) => string;
  onPlace?: (p: Place) => void;
  /** A write's outcome worth saying. */
  notice?: string | null;
  /** The download inbox. */
  inbox?: ReactNode;
  /** The switch between this view and the board. */
  views?: ReactNode;
}

const nothing = () => {};

export function Shelf({ projects, order, onOrder, now, loose = [], projectHref = (p) => `?project=${encodeURIComponent(p.id)}`, onProject = nothing, modelHref = () => "#", onModel = nothing, starred = [], starredHref = () => "#", onStarred = nothing, showArchived = false, onShowArchived = nothing, ready = false, onReady = nothing, actsFor, looseActsFor, placeHref = () => "#", onPlace = nothing, notice = null, inbox, views }: ShelfProps) {
  const printable = projects.filter(isReady);
  const shown = ready ? printable : showArchived ? projects : projects.filter((p) => !p.tree.archived);
  return (
    <>
      {inbox}
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      <div className="order-bar" role="group" aria-label="Order">
        {views}
        <span className="hb-meta">Order</span>
        {ORDERS.map((o) => (
          <button key={o.id} type="button" className={`chip${o.id === order ? " on" : ""}`} aria-pressed={o.id === order} onClick={() => onOrder(o.id)}>
            {o.label}
          </button>
        ))}
        <span className="spacer" />
        <button type="button" className={`chip${ready ? " on" : ""}`} aria-pressed={ready} data-ready-chip onClick={onReady} title={ready ? "Show every project" : "Show only projects with something printable that is waiting on nothing"}>
          <Printer size={14} aria-hidden />
          Ready to print · {printable.length}
        </button>
        <ArchivedChip count={archivedProjects(projects)} on={showArchived} onToggle={onShowArchived} />
      </div>
      {starred.length > 0 && (
        <div className="order-bar starred-row" aria-label="Starred">
          <span className="hb-meta">Starred</span>
          {starred.map((s) => (
            <a
              key={`${s.project.id}:${s.target}`}
              className="chip"
              href={starredHref(s)}
              data-starred-thing={s.target}
              title={`${s.project.title}`}
              onClick={(e) => {
                if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
                e.preventDefault();
                onStarred(s);
              }}
            >
              {s.kind === "group" ? <KindIcon kind={isKind(s.groupKind ?? "") ? (s.groupKind as Kind) : "group"} size={14} /> : <Box size={14} aria-hidden />}
              {s.name}
              <span className="hb-meta">{s.project.title}</span>
            </a>
          ))}
        </div>
      )}
      <SuppliesList placeHref={placeHref} onPlace={onPlace} />
      {projects.length === 0 ? (
        <p className="empty">The notebook has no projects: no folder under projects/ holds a README.md.</p>
      ) : shown.length === 0 && ready ? (
        <p className="empty">Nothing is ready to print. The Ready to print chip shows every project again.</p>
      ) : shown.length === 0 ? (
        <p className="empty">Every project is archived. The Archived chip shows them.</p>
      ) : (
        <div className="grid">
          {sortProjects(shown, order).map((p) => (
            <ProjectCard key={p.id} project={p} now={now} href={projectHref(p)} onOpen={onProject} acts={actsFor?.(p)} />
          ))}
        </div>
      )}
      {loose.length > 0 && !ready && (
        <section className="loose">
          <h2>Loose model folders</h2>
          <p className="empty">Model files in the synced model folder that sit under no project.</p>
          {loose.map((f) => (
            <div className="sect" key={f.path} data-loose={f.path}>
              <span className="hb-meta path">{f.path || "the folder's top level"}</span>
              <ModelGrid models={f.models} hrefFor={modelHref} onOpen={onModel} actsFor={looseActsFor} />
            </div>
          ))}
        </section>
      )}
    </>
  );
}
