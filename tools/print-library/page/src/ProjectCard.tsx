// One project's card on the front page (#926): title and status, the
// write-up's lead paragraph, the counts, the six-tick bar for which of the
// write-up's growth sections exist, the word count and when it last changed.
// Look and feel follow the front page plan #924 records, on the design system's
// tokens. Since #927 it opens the project, and a strip of up to four
// thumbnails tops it, the fourth saying how many more there are. Since #932
// a starred project shows the star beside its title, an archived one is
// drawn dimmed, the strip skips archived models, and `acts` (star and
// archive) hangs on its corner. Since #933 it says how many of its models
// are in the print queue. Since #953 it shows the unmet needs of everything
// live inside it (`needs.ts`).
import { Box, FileCode, Link, ScrollText } from "lucide-react";
import type { ComponentType, ReactNode } from "react";
import { StarMark, WithActs } from "./Acts";
import { liveModels } from "./flags";
import { ago, count, GROWTH } from "./format";
import type { Project } from "./library";
import { CardNeeds } from "./NeedsList";
import { projectNeeds } from "./needs";
import { InQueue } from "./QueueButton";
import { Thumb } from "./Thumb";
import { NEAREST_THE_PRINTER } from "./order";

export function StatusPill({ status }: { status: string | null }) {
  const known = status !== null && (NEAREST_THE_PRINTER as readonly string[]).includes(status);
  return <span className={`pill st-${known ? status : "none"}`}>{status ?? "no status"}</span>;
}

type Stat = [ComponentType<{ size?: number; "aria-hidden"?: boolean }>, number, string, string?];

/** Up to four models with a preview, the fourth carrying how many more. */
export function Strip({ project: p }: { project: Project }) {
  const live = liveModels(p);
  const drawn = live.filter((m) => m.preview).slice(0, 4);
  if (drawn.length === 0) return null;
  const rest = live.length - drawn.length;
  return (
    <div className="strip" aria-hidden>
      {drawn.map((m, i) => (
        <Thumb key={m.path} model={m} more={i === 3 && rest > 0 ? rest + 1 : undefined} />
      ))}
    </div>
  );
}

export interface ProjectCardProps {
  project: Project;
  now: number;
  href: string;
  onOpen: (project: Project) => void;
  /** Its star and archive buttons (#932). */
  acts?: ReactNode;
}

export function ProjectCard({ project: p, now, href, onOpen, acts }: ProjectCardProps) {
  const have = GROWTH.filter((g) => p.sections.includes(g)).length;
  const stats: Stat[] = (
    [
      [Box, p.counts.models, "model"],
      [FileCode, p.counts.sources, "source"],
      [ScrollText, p.counts.log, "log entry", "log entries"],
      [Link, p.counts.links, "link"],
    ] as Stat[]
  ).filter((s) => s[1] > 0);
  return (
    <WithActs acts={acts} archived={p.tree.archived}>
    <a
      className={`card interactive project-card${p.tree.archived ? " arch" : ""}`}
      data-project={p.id}
      href={href}
      onClick={(e) => {
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        onOpen(p);
      }}
    >
      <Strip project={p} />
      <div className="body">
      <div className="head">
        <h3>
          <StarMark on={p.tree.starred} />
          {p.title}
        </h3>
        {p.tree.archived && <span className="tag">archived</span>}
        <StatusPill status={p.status} />
      </div>
      {p.description && <p className="clamp2">{p.description}</p>}
      {stats.length > 0 && (
        <div className="stats">
          {stats.map(([Icon, n, one, many]) => (
            <span key={one} title={count(n, one, many)}>
              <Icon size={14} aria-hidden />
              <b>{n}</b> {n === 1 ? one : (many ?? `${one}s`)}
            </span>
          ))}
        </div>
      )}
      <div className="depth" title={GROWTH.map((g) => `${p.sections.includes(g) ? "●" : "○"} ${g}`).join("   ")}>
        <div className="ticks" role="img" aria-label={`${have} of ${GROWTH.length} sections`}>
          {GROWTH.map((g) => (
            <i key={g} className={p.sections.includes(g) ? "on" : undefined} />
          ))}
        </div>
        <span className="hb-meta">
          {have ? `${have} of ${GROWTH.length} sections` : "a seed, the write-up only"} · {count(p.words, "word")} · changed{" "}
          {ago(p.changed, now)}
        </span>
      </div>
      <CardNeeds held={projectNeeds(p)} />
      <InQueue models={liveModels(p)} />
      </div>
    </a>
    </WithActs>
  );
}
