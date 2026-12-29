// Needs on the page (#953): the list edited in place on a project's top
// level, a group's page and a model's viewer (`NeedsList`), the line a card
// shows (`CardNeeds`), and the warning after something held is queued
// (`QueueWarningNote`). What is unmet and what it holds is `needs.ts`'s.
//
// In the list each need has a checkbox (met needs stay, ticked), its text
// (click to reword) and remove; under it, one box adds a need, beside the
// "Needs measurements" preset. A need of a kind this page does not know is
// shown and not changed. A need for a supply (#954) shows the supply, whose
// name, step and drying are changed right there for everything waiting on it
// (`SupplyControls`); "A supply" offers those still being waited for, or a
// new one. A test print (#955) shows its model, where it stands and its
// verdict (`TestPrint.tsx`); "A test print" picks a model of the project.
// Below come the unmet needs inherited from above,
// each naming where it is set. Each write names the `library.yaml` revision
// its edit began on; the page (or the viewer) says why one was refused.
import { FlaskConical, Hourglass, Package, Plus, X } from "lucide-react";
import { useContext, useState } from "react";
import type { NeedPatch, SupplyChoice } from "./api";
import { Editable } from "./Editable";
import { count } from "./format";
import type { Model, Need } from "./library";
import { heldKey, isEditableNeed, needText, PRESET, type Held, type QueueWarning } from "./needs";
import { stepOf, SuppliesContext, supplyName } from "./supplies";
import { SupplyControls } from "./SupplyControls";
import { TestNeed, TestPicker } from "./TestPrint";
import { isTest } from "./test-prints";

/** The writes on one project's, group's or model's needs; each rejects
 * when it is refused. */
export interface NeedWrites {
  add: (text: string, revision: string) => Promise<void>;
  /** Adds a need for a supply (#954), a new one made against `suppliesRevision`. */
  addSupply: (choice: SupplyChoice, revision: string, suppliesRevision: string) => Promise<void>;
  /** Adds a test print of `model`, a stem (#955). */
  addTest: (model: string, text: string, revision: string) => Promise<void>;
  /** Says a test print failed, judging the prints in the queue drawn. */
  fail: (id: string, revision: string, queueRevision: string) => Promise<void>;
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
  /** The models a test print can be picked from (#955); none, none is offered. */
  testable?: readonly { path: string; label: string }[];
  /** Opens a test print's model. */
  onModel?: (m: Model) => void;
}

const nothing = () => {};

export function NeedsList({ needs, inherited = [], revision, writes, testable = [], onModel }: NeedsListProps) {
  const [draft, setDraft] = useState("");
  const [adding, setAdding] = useState(false);
  const [picking, setPicking] = useState<"supply" | "test" | null>(null);
  const pick = (what: "supply" | "test") => setPicking(picking === what ? null : what);
  const supplies = useContext(SuppliesContext);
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
  const removal = (n: Need) =>
    writes && (
      <button type="button" className="iconbtn sm" title="Remove this need" aria-label={`Remove the need: ${needText(n)}`} onClick={() => writes.remove(n.id, revision).catch(nothing)}>
        <X size={14} aria-hidden />
      </button>
    );
  return (
    <section className="needs" aria-label="Needs" data-needs>
      <span className="hb-meta">Needs</span>
      {needs.length > 0 && (
        <ul>
          {needs.map((n) => {
            if (n.kind === "supply") {
              return (
                <li key={n.id} className={n.done ? "met" : undefined} data-need={n.id}>
                  <Package size={16} aria-hidden />
                  {n.item ? (
                    <SupplyControls supply={n.item} readOnly={!writes} />
                  ) : (
                    <span className="need-text">
                      {needText(n)}
                      {!supplies?.file.error && <span className="muted"> — supplies.yaml has no {n.supply ? `“${n.supply}”` : "supply for this need"}</span>}
                    </span>
                  )}
                  {removal(n)}
                </li>
              );
            }
            if (isTest(n)) return <TestNeed key={n.id} need={n} revision={revision} writes={writes} onModel={onModel} removal={removal(n)} />;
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
                {edit && removal(n)}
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
          {supplies?.change && (
            <button type="button" className={`chip${picking === "supply" ? " on" : ""}`} aria-expanded={picking === "supply"} data-pick-supply onClick={() => pick("supply")}>
              <Package size={14} aria-hidden />A supply
            </button>
          )}
          {testable.length > 0 && (
            <button type="button" className={`chip${picking === "test" ? " on" : ""}`} aria-expanded={picking === "test"} data-pick-test onClick={() => pick("test")}>
              <FlaskConical size={14} aria-hidden />A test print
            </button>
          )}
        </form>
      )}
      {writes && picking === "test" && testable.length > 0 && <TestPicker models={testable} onPick={(model, text) => writes.addTest(model, text, revision).then(() => setPicking(null))} onClose={() => setPicking(null)} />}
      {writes && supplies?.change && picking === "supply" && (
        <SupplyPicker
          has={needs.flatMap((n) => (n.kind === "supply" && n.supply ? [n.supply] : []))}
          onPick={(choice) => writes.addSupply(choice, revision, supplies.file.revision).then(() => setPicking(null))}
          onClose={() => setPicking(null)}
        />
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

/** What a new need waits on (#954): a supply already waited for, one click
 * each, or a new one by name. `has` are those already waited on here. */
function SupplyPicker({ has, onPick, onClose }: { has: readonly string[]; onPick: (choice: SupplyChoice) => Promise<void>; onClose: () => void }) {
  const waiting = (useContext(SuppliesContext)?.waiting ?? []).filter((w) => !has.includes(w.supply.id));
  const [name, setName] = useState("");
  const [drying, setDrying] = useState(false);
  const [busy, setBusy] = useState(false);
  const pick = (choice: SupplyChoice) => {
    if (busy) return;
    setBusy(true);
    // Picking closes this; only a refusal leaves it open to try again.
    onPick(choice).catch(() => setBusy(false));
  };
  return (
    <form
      className="supply-picker"
      aria-label="Wait on a supply"
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onClose();
      }}
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) pick({ name: name.trim(), needs_drying: drying });
      }}
    >
      {waiting.length > 0 && (
        <div className="supply-offers">
          <span className="hb-meta">Already waited for</span>
          {waiting.map(({ supply: s }) => (
            <button key={s.id} type="button" className="chip" disabled={busy} data-offer={s.id} onClick={() => pick({ id: s.id })}>
              <Plus size={14} aria-hidden />
              {supplyName(s)} · {stepOf(s)}
            </button>
          ))}
        </div>
      )}
      <div className="need-add">
        <label className="field">
          <input autoFocus aria-label="Name a new supply" placeholder="Name a new supply" value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="supply-drying">
          <input type="checkbox" checked={drying} onChange={(e) => setDrying(e.target.checked)} />
          Needs drying
        </label>
        <button type="submit" className="btn" disabled={busy || !name.trim()}>
          Add supply
        </button>
      </div>
    </form>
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
