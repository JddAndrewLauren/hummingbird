// One model on a project page or in a loose folder (#927): its thumbnail,
// its name and its formats. Clicking it opens the viewer. Since #930 a
// project's model can be carried onto a group, and shows a Move button on
// hover.
import type { Drag } from "./drag";
import { dragSource } from "./drag";
import { MoveButton } from "./GroupCard";
import { formatList, type Model } from "./library";
import type { Thing } from "./move";
import { Thumb } from "./Thumb";

export interface MoveProps {
  /** Opens the Move picker for a model; absent, no Move button. */
  onMove?: (m: Model) => void;
  drag?: Drag;
  /** What a model is, when carried. */
  thingOf?: (m: Model) => Thing;
}

export function ModelCard({ model, href, onOpen, onMove, drag, thingOf }: { model: Model; href: string; onOpen: (model: Model) => void } & MoveProps) {
  return (
    <div className="card-wrap">
    <a
      className="card interactive model-card"
      href={href}
      data-model={model.path}
      {...(thingOf ? dragSource(drag, thingOf(model)) : {})}
      onClick={(e) => {
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        onOpen(model);
      }}
    >
      <Thumb model={model} />
      <div className="info">
        <div className="name">{model.name}</div>
        <div className="hb-meta">{formatList(model)}</div>
      </div>
    </a>
    {onMove && <MoveButton name={model.name} onMove={() => onMove(model)} />}
    </div>
  );
}

export function ModelGrid({ models, hrefFor, onOpen, ...move }: { models: readonly Model[]; hrefFor: (m: Model) => string; onOpen: (m: Model) => void } & MoveProps) {
  return (
    <div className="models">
      {models.map((m) => (
        <ModelCard key={m.path} model={m} href={hrefFor(m)} onOpen={onOpen} {...move} />
      ))}
    </div>
  );
}
