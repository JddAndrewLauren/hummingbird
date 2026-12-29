// Needs on the page (#953): the list edited in place on a project's top
// level, a group's page and a model's viewer (`NeedsList`), the line a card
// shows (`CardNeeds`), and the warning after something held is queued
// (`QueueWarningNote`). What is unmet and what it holds is `needs.ts`'s.
//
// In the list each need has a checkbox (met needs stay, ticked), its text
// (click to reword) and remove; under it, one box adds a need, beside the
// "Needs measurements" preset. A need of a kind this page does not know is
// shown and not changed. Below come the unmet needs inherited from above,
// each naming where it is set. Each write names the `library.yaml` revision
// its edit began on; the page (or the viewer) says why one was refused.
import { Hourglass, Plus, X } from "lucide-react";
import { useState } from "react";
import type { NeedPatch } from "./api";
import { Editable } from "./Editable";
import { count } from "./format";
import type { Need } from "./library";
import { heldKey, isEditableNeed, needText, PRESET, type Held, type QueueWarning } from "./needs";

/** The writes on one project's, group's or model's needs; each rejects
 * when it is refused. */
export interface NeedWrites {
  add: (text: string, revision: string) => Promise<void>;
  change: (id: string, patch: NeedPatch, revision: string) => Promise<void>;
  remove: (id: string, revision: string) => Promise<void>;
}

export interface NeedsListProps {
  needs: readonly Need[];
  inherited?: readonly Held[];
  /** The `library.yaml` revision drawn now. */
  revision: string;
  /** Absent, the list is read-only, and an empty one is not drawn. */
  writes?: NeedWrites;
}

const nothing = () => {};

export function NeedsList({ needs, inherited = [], revision, writes }: NeedsListProps) {
  const [draft, setDraft] = useState("");
  const [adding, setAdding] = useState(false);
  if (!writes && needs.length + inherited.length === 0) return null;
  const add = (text: string, typed: boolean) => {
    if (!writes || adding || !text.trim()) return;
    setAdding(true);
    writes
      .add(text, revision)
      .then(() => typed && setDraft(""))
      .catch(nothing)
      .finally(() => setAdding(false));
  };
  return (
    <section className="needs" aria-label="Needs" data-needs>
      <span className="hb-meta">Needs</span>
      {needs.length > 0 && (
        <ul>
          {needs.map((n) => {
            const edit = isEditableNeed(n) ? writes : undefined;
            return (
              <li key={n.id} className={n.done ? "met" : undefined} data-need={n.id}>
                <input
                  type="checkbox"
                  aria-label={`Met: ${needText(n)}`}
                  title={edit ? (n.done ? "Met. Untick if it is not" : "Tick when it is met") : undefined}
                  checked={n.done}
                  disabled={!edit}
                  onChange={(e) => edit?.change(n.id, { done: e.target.checked }, revision).catch(nothing)}
                />
                {edit ? (
                  <Editable label="Need" className="need-text" value={n.text} placeholder="What it is waiting for" base={revision} onSave={(text, from) => edit.change(n.id, { text }, from ?? revision)} />
                ) : (
                  <span className="need-text">{needText(n)}</span>
                )}
                {edit && (
                  <button type="button" className="iconbtn sm" title="Remove this need" aria-label={`Remove the need: ${needText(n)}`} onClick={() => edit.remove(n.id, revision).catch(nothing)}>
                    <X size={14} aria-hidden />
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {writes && (
        <form
          className="need-add"
          onSubmit={(e) => {
            e.preventDefault();
            add(draft, true);
          }}
        >
          <label className="field">
            <input
              aria-label="Add a need"
              placeholder="What is it waiting for?"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                // Escape clears what is typed before it closes anything.
                if (e.key !== "Escape" || !draft) return;
                e.stopPropagation();
                setDraft("");
              }}
            />
          </label>
          <button type="submit" className="btn" disabled={adding || !draft.trim()}>
            Add
          </button>
          <button type="button" className="chip" disabled={adding} onClick={() => add(PRESET, false)}>
            <Plus size={14} aria-hidden />
            {PRESET}
          </button>
        </form>
      )}
      {inherited.length > 0 && (
        <div className="needs-above" data-inherited>
          <span className="hb-meta">Also waiting on</span>
          <HeldList held={inherited} />
        </div>
      )}
    </section>
  );
}

/** Unmet needs, each naming where it is set. */
function HeldList({ held }: { held: readonly Held[] }) {
  return (
    <ul>
      {held.map((h) => (
        <li key={heldKey(h)}>
          <Hourglass size={14} aria-hidden />
          <span className="need-text">
            {needText(h.need)} <span className="muted">— set on {h.where.kind === "project" ? `the project, ${h.where.name}` : h.where.name}</span>
          </span>
        </li>
      ))}
    </ul>
  );
}

/** How many needs a card names before it only counts them. */
const NAMED = 2;

/** A card's unmet needs: the first two by text, then how many more. */
export function CardNeeds({ held }: { held: readonly Held[] }) {
  if (held.length === 0) return null;
  const more = held.length - NAMED;
  return (
    <span className="card-needs" data-card-needs={held.length} title={held.map((h) => `${needText(h.need)} (${h.where.name})`).join("\n")}>
      {held.slice(0, NAMED).map((h) => (
        <span key={heldKey(h)} className="line">
          <Hourglass size={14} aria-hidden />
          <span>{needText(h.need)}</span>
        </span>
      ))}
      {more > 0 && <span className="hb-meta">{`+${more} more`}</span>}
    </span>
  );
}

/** Said after something held was queued: it was added, and what it waits
 * for. It stays until it is closed or something else is queued. */
export function QueueWarningNote({ warning: w, onClose }: { warning: QueueWarning; onClose: () => void }) {
  return (
    <div className="card queue-warning" role="status" data-queue-warning>
      <header>
        <h3>{w.added === 1 ? "Added, but it is not ready to print" : `Added ${count(w.added, "model")}, ${w.held === w.added ? "none" : `${w.held} of them not`} ready to print`}</h3>
        <button type="button" className="iconbtn sm" onClick={onClose} title="Close" aria-label="Close the warning">
          <X size={14} aria-hidden />
        </button>
      </header>
      <HeldList held={w.needs} />
    </div>
  );
}
