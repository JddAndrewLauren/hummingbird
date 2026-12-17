// One model on a project page or in a loose folder (#927): its thumbnail,
// its name and its formats. Clicking it opens the viewer. Since #932 a
// starred model shows the star, an archived one is drawn dimmed, and
// `acts` (star and archive) hangs on its corner. Since #933 a printable
// model's card carries "Add to queue" under its link.
import type { ReactNode } from "react";
import { StarMark, WithActs } from "./Acts";
import { formatList, type Model } from "./library";
import { QueueButton } from "./QueueButton";
import { Thumb } from "./Thumb";

export function ModelCard({ model, href, onOpen, acts }: { model: Model; href: string; onOpen: (model: Model) => void; acts?: ReactNode }) {
  return (
    <WithActs acts={acts} archived={model.archived}>
      <div className={`card interactive model-card${model.archived ? " arch" : ""}`} data-model={model.path}>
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
          </div>
        </a>
        <div className="q-slot">
          <QueueButton model={model} sm />
        </div>
      </div>
    </WithActs>
  );
}

export function ModelGrid({ models, hrefFor, onOpen, actsFor }: { models: readonly Model[]; hrefFor: (m: Model) => string; onOpen: (m: Model) => void; actsFor?: (m: Model) => ReactNode }) {
  return (
    <div className="models">
      {models.map((m) => (
        <ModelCard key={m.path} model={m} href={hrefFor(m)} onOpen={onOpen} acts={actsFor?.(m)} />
      ))}
    </div>
  );
}
