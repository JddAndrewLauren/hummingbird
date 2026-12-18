// The queue's controls away from its panel (#933), each reading the queue
// from `QueueContext` so the cards that carry them need no new props, and
// each drawing nothing where no queue is provided (the tests' bare renders):
//
// - `QueueButton`: "Add to queue" on a printable model's card and in the
//   viewer; once queued it says so and adds one more.
// - `QueueAll`: a group's (or the project's top level's) "Queue all N",
//   for the printable models below it not queued yet, superseded iterations
//   skipped.
// - `InQueue`: how many of a project's or a group's are left to print.
import { Check, Plus, Printer } from "lucide-react";
import { useContext, useState } from "react";
import type { Model } from "./library";
import { isPrintable, QueueContext, queueAll, queuedAmong, rowFor } from "./queue";
import type { Node, Tree } from "./tree";

export function QueueButton({ model, sm = false }: { model: Model; sm?: boolean }) {
  const queue = useContext(QueueContext);
  const [busy, setBusy] = useState(false);
  if (!queue) return null;
  if (!isPrintable(model)) return <span className="hb-meta">Not printable as it is</span>;
  const row = rowFor(queue.rows, model.path);
  const add = () => {
    setBusy(true);
    queue.add([model.path], queue.revision).finally(() => setBusy(false)).catch(() => {});
  };
  return (
    <button
      type="button"
      className={`btn${sm ? " sm" : ""} q-add${row ? " queued" : ""}`}
      data-queue-add={model.path}
      disabled={busy}
      onClick={add}
      title={row ? "In the print queue: add one more" : "Add to the print queue"}
    >
      {row ? <Check size={15} aria-hidden /> : <Plus size={15} aria-hidden />}
      {row ? `In the queue · ${row.qty}` : "Add to queue"}
    </button>
  );
}

export function QueueAll({ tree, node }: { tree: Tree; node: Node }) {
  const queue = useContext(QueueContext);
  const [busy, setBusy] = useState(false);
  const models = queue ? queueAll(tree, node, queue.rows) : [];
  if (!queue || models.length === 0) return null;
  const add = () => {
    setBusy(true);
    queue.add(models.map((m) => m.path), queue.revision).finally(() => setBusy(false)).catch(() => {});
  };
  return (
    <button type="button" className="btn sm" data-queue-all={models.length} disabled={busy} onClick={add} title="The printable models below here that are not queued, skipping superseded iterations">
      <Plus size={14} aria-hidden />
      {`Queue all ${models.length}`}
    </button>
  );
}

export function InQueue({ models }: { models: readonly Model[] }) {
  const queue = useContext(QueueContext);
  const n = queue ? queuedAmong(queue.rows, models) : 0;
  if (n === 0) return null;
  return (
    <span className="in-queue" data-in-queue={n}>
      <Printer size={14} aria-hidden />
      {`${n} in the queue`}
    </span>
  );
}
