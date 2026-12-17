// The front page's body (#926): the order chips over a grid of project cards,
// then (#927) the loose model folders: model files in the synced folder that
// belong to no project, each folder's models as cards that open the viewer.
// Pure: it draws what it is given, so the tests render it without a server.
import type { LooseFolder, Model, Project } from "./library";
import { ModelGrid } from "./ModelCard";
import { ORDERS, sortProjects, type Order } from "./order";
import { ProjectCard } from "./ProjectCard";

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
}

const nothing = () => {};

export function Shelf({ projects, order, onOrder, now, loose = [], projectHref = (p) => `?project=${encodeURIComponent(p.id)}`, onProject = nothing, modelHref = () => "#", onModel = nothing }: ShelfProps) {
  return (
    <>
      <div className="order-bar" role="group" aria-label="Order">
        <span className="hb-meta">Order</span>
        {ORDERS.map((o) => (
          <button key={o.id} type="button" className={`chip${o.id === order ? " on" : ""}`} aria-pressed={o.id === order} onClick={() => onOrder(o.id)}>
            {o.label}
          </button>
        ))}
      </div>
      {projects.length === 0 ? (
        <p className="empty">The notebook has no projects: no folder under projects/ holds a README.md.</p>
      ) : (
        <div className="grid">
          {sortProjects(projects, order).map((p) => (
            <ProjectCard key={p.id} project={p} now={now} href={projectHref(p)} onOpen={onProject} />
          ))}
        </div>
      )}
      {loose.length > 0 && (
        <section className="loose">
          <h2>Loose model folders</h2>
          <p className="empty">Model files in the synced model folder that sit under no project.</p>
          {loose.map((f) => (
            <div className="sect" key={f.path} data-loose={f.path}>
              <span className="hb-meta path">{f.path || "the folder's top level"}</span>
              <ModelGrid models={f.models} hrefFor={modelHref} onOpen={onModel} />
            </div>
          ))}
        </section>
      )}
    </>
  );
}
