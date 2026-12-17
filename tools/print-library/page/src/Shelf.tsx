// The front page's body (#926): the order chips over a grid of project cards.
// Pure: it draws what it is given, so the tests render it without a server.
import type { Project } from "./library";
import { ORDERS, sortProjects, type Order } from "./order";
import { ProjectCard } from "./ProjectCard";

export interface ShelfProps {
  projects: readonly Project[];
  order: Order;
  onOrder: (order: Order) => void;
  /** Milliseconds, for "changed N ago". */
  now: number;
}

export function Shelf({ projects, order, onOrder, now }: ShelfProps) {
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
            <ProjectCard key={p.id} project={p} now={now} />
          ))}
        </div>
      )}
    </>
  );
}
