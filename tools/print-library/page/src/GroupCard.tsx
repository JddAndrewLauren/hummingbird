// A group as a card inside its parent (#929): a strip of up to four
// thumbnails from the models below it, its kind's glyph, its name, the
// iteration's state or the part's status, its description, and what it
// holds, and (#933) how many below it are in the print queue. A superseded
// iteration is struck through. Clicking opens it.
import { count } from "./format";
import { KindIcon, StatePill } from "./kinds";
import { StatusPill } from "./ProjectCard";
import { InQueue } from "./QueueButton";
import { Thumb } from "./Thumb";
import { childCounts, modelsBelow, type Node } from "./tree";

export function GroupCard({ node, href, onOpen }: { node: Node; href: string; onOpen: (n: Node) => void }) {
  const g = node.group!;
  const drawn = modelsBelow(node).filter((m) => m.preview).slice(0, 4);
  const holds = [...childCounts(node), node.models ? count(node.models, "model") : "no models"];
  if (node.total > node.models) holds.push(`${node.total - node.models} wanted`);
  return (
    <a
      className={`card interactive group-card ${g.state ?? ""}`}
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
          <h3>{g.name}</h3>
          {g.state ? <StatePill state={g.state} /> : g.status ? <StatusPill status={g.status} /> : null}
        </div>
        {g.note && <p className="clamp2">{g.note}</p>}
        <span className="hb-meta">{holds.join(" · ")}</span>
        <InQueue models={modelsBelow(node)} />
      </div>
    </a>
  );
}
