// One model on a project page or in a loose folder (#927): its thumbnail,
// its name and its formats. Clicking it opens the viewer.
import { formatList, type Model } from "./library";
import { Thumb } from "./Thumb";

export function ModelCard({ model, href, onOpen }: { model: Model; href: string; onOpen: (model: Model) => void }) {
  return (
    <a
      className="card interactive model-card"
      href={href}
      data-model={model.path}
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
  );
}

export function ModelGrid({ models, hrefFor, onOpen }: { models: readonly Model[]; hrefFor: (m: Model) => string; onOpen: (m: Model) => void }) {
  return (
    <div className="models">
      {models.map((m) => (
        <ModelCard key={m.path} model={m} href={hrefFor(m)} onOpen={onOpen} />
      ))}
    </div>
  );
}
