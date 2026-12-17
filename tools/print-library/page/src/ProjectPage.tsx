// Inside one project (#927): the breadcrumb back to the front page, the
// write-up's header (status, tags, description, next step; read-only for
// now) and every model as a card in one flat list (groups are a later
// slice). Pure: it draws what it is given, so the tests render it without
// a server.
import { ChevronRight } from "lucide-react";
import { count } from "./format";
import type { Model, Project } from "./library";
import { ModelGrid } from "./ModelCard";
import { StatusPill } from "./ProjectCard";

export interface ProjectPageProps {
  project: Project;
  homeHref: string;
  onHome: () => void;
  modelHref: (m: Model) => string;
  onModel: (m: Model) => void;
}

export function ProjectPage({ project: p, homeHref, onHome, modelHref, onModel }: ProjectPageProps) {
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
        <div className="tags">
          <StatusPill status={p.status} />
          {p.tags.map((t) => (
            <span key={t} className="tag">
              {t}
            </span>
          ))}
        </div>
        {p.description && <p className="lead">{p.description}</p>}
        {p.next_step && (
          <div className="card accent next-step">
            <span className="hb-meta">Next step</span>
            <p>{p.next_step}</p>
          </div>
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
