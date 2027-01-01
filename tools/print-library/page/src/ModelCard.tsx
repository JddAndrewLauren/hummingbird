// One model on a project page or in a loose folder (#927): its thumbnail,
// its name and its formats. Clicking it opens the viewer. Since #932 a
// starred model shows the star, an archived one is drawn dimmed, and
// `acts` (star, archive and, since #930, Move) hangs on its corner. Since
// #930 a project's model can be carried onto a group. Since #933 a
// printable model's card carries "Add to queue" under its link. Since #953
// it shows the unmet needs set on the model itself (`heldOf`); what it
// inherits is on the page's head and in the viewer. A model given a status
// of its own on the board shows it.
import type { ReactNode } from "react";
import { StarMark, WithActs } from "./Acts";
import { dragSource, type Drag } from "./drag";
import { formatList, type Model } from "./library";
import type { Thing } from "./move";
import { CardNeeds } from "./NeedsList";
import type { Held } from "./needs";
import { StatusPill } from "./ProjectCard";
import { QueueButton } from "./QueueButton";
import { Thumb } from "./Thumb";

export interface DragProps {
  drag?: Drag;
  /** What a model is, when carried (#930). */
  thingOf?: (m: Model) => Thing;
}

export function ModelCard({ model, href, onOpen, acts, drag, thingOf, held = [] }: { model: Model; href: string; onOpen: (model: Model) => void; acts?: ReactNode; held?: readonly Held[] } & DragProps) {
  return (
    <WithActs acts={acts} archived={model.archived}>
      <div className={`card interactive model-card${model.archived ? " arch" : ""}`} data-model={model.path} {...(thingOf ? dragSource(drag, thingOf(model)) : {})}>
        <a
          className="open"
          href={href}
          onClick={(e) => {
            if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
            e.preventDefault();
            onOpen(model);
          }}
        >
          <Thumb model={model} />
          <div className="info">
            <div className="name">
              <StarMark on={model.starred} />
              {model.name}
            </div>
            <div className="hb-meta">
              {model.archived ? "archived · " : ""}
              {formatList(model)}
            </div>
            {model.status && (
              <div>
                <StatusPill status={model.status} />
              </div>
            )}
            <CardNeeds held={held} />
          </div>
        </a>
        <div className="q-slot">
          <QueueButton model={model} sm />
        </div>
      </div>
    </WithActs>
  );
}

export function ModelGrid({ models, hrefFor, onOpen, actsFor, heldOf, ...carry }: { models: readonly Model[]; hrefFor: (m: Model) => string; onOpen: (m: Model) => void; actsFor?: (m: Model) => ReactNode; heldOf?: (m: Model) => readonly Held[] } & DragProps) {
  return (
    <div className="models">
      {models.map((m) => (
        <ModelCard key={m.path} model={m} href={hrefFor(m)} onOpen={onOpen} acts={actsFor?.(m)} held={heldOf?.(m)} {...carry} />
      ))}
    </div>
  );
}
