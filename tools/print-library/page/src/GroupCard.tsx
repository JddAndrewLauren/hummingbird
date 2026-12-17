// A group as a card inside its parent (#929): a strip of up to four
// thumbnails from the models below it, its kind's glyph, its name, the
// iteration's state or the part's status, its description, and what it
// holds. A superseded iteration is struck through. Clicking opens it.
// Since #930 it can be carried onto another place, is a place to land, and
// shows a Move button on hover.
import { FolderInput } from "lucide-react";
import { dragSource, dropTarget, type Drag } from "./drag";
import { count } from "./format";
import { KindIcon, StatePill } from "./kinds";
import { StatusPill } from "./ProjectCard";
import { Thumb } from "./Thumb";
import type { Thing } from "./move";
import { childCounts, modelsBelow, type Node } from "./tree";

export interface GroupCardProps {
  node: Node;
  href: string;
  onOpen: (n: Node) => void;
  /** Opens the Move picker for it (#930); absent, no Move button. */
  onMove?: () => void;
  drag?: Drag;
  /** What it is, when carried. */
  thing?: Thing;
}

export function GroupCard({ node, href, onOpen, onMove, drag, thing }: GroupCardProps) {
  const g = node.group!;
  const drawn = modelsBelow(node).filter((m) => m.preview).slice(0, 4);
  const holds = [...childCounts(node), node.models ? count(node.models, "model") : "no models"];
  if (node.total > node.models) holds.push(`${node.total - node.models} wanted`);
  const land = dropTarget(drag, node);
  return (
    <div className="card-wrap">
    <a
      className={["card interactive group-card", g.state, land.className].filter(Boolean).join(" ")}
      href={href}
      data-group={g.id}
      {...(thing ? dragSource(drag, thing) : {})}
      {...land.props}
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
      </div>
    </a>
    {onMove && <MoveButton name={g.name} onMove={onMove} />}
    </div>
  );
}

/** The Move button a card shows on hover or focus (#930). */
export function MoveButton({ name, onMove }: { name: string; onMove: () => void }) {
  return (
    <span className="card-acts">
      <button type="button" className="iconbtn sm" title="Move to…" aria-label={`Move ${name}`} data-move={name} onClick={onMove}>
        <FolderInput size={15} aria-hidden />
      </button>
    </span>
  );
}
