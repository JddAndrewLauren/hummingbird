// A group as a card inside its parent (#929): a strip of up to four
// thumbnails from the models below it, its kind's glyph, its name, the
// iteration's state or the part's status, its description, and what it
// holds, and (#933) how many below it are in the print queue. A superseded
// iteration is struck through. Clicking opens it. Since #932 a starred
// group shows the star, an archived one is drawn dimmed, and `acts` (star
// and archive) hangs on its corner.
import type { ReactNode } from "react";
import { StarMark, WithActs } from "./Acts";
import { count } from "./format";
import { KindIcon, StatePill } from "./kinds";
import { StatusPill } from "./ProjectCard";
import { InQueue } from "./QueueButton";
import { Thumb } from "./Thumb";
import { childCounts, modelsBelow, type Node } from "./tree";

export function GroupCard({ node, href, onOpen, acts }: { node: Node; href: string; onOpen: (n: Node) => void; acts?: ReactNode }) {
  const g = node.group!;
  const drawn = modelsBelow(node).filter((m) => m.preview).slice(0, 4);
  const holds = [...childCounts(node), node.models ? count(node.models, "model") : "no models"];
  if (node.total > node.models) holds.push(`${node.total - node.models} wanted`);
  return (
    <WithActs acts={acts} archived={node.archived}>
    <a
      className={`card interactive group-card ${g.state ?? ""}${node.archived ? " arch" : ""}`}
      href={href}
      data-group={g.id}
      onClick={(e) => {
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        onOpen(node);
      }}
    >
      {drawn.length > 0 && (
        <div className="strip" aria-hidden>
          {drawn.map((m) => (
            <Thumb key={m.path} model={m} />
          ))}
        </div>
      )}
      <div className="body">
        <div className="head">
          <KindIcon kind={node.kind} />
          <h3>
            <StarMark on={node.starred} />
            {g.name}
          </h3>
          {node.archived && <span className="tag">archived</span>}
          {g.state ? <StatePill state={g.state} /> : g.status ? <StatusPill status={g.status} /> : null}
        </div>
        {g.note && <p className="clamp2">{g.note}</p>}
        <span className="hb-meta">{holds.join(" · ")}</span>
        <InQueue models={modelsBelow(node).filter((m) => !m.archived)} />
      </div>
    </a>
    </WithActs>
  );
}
