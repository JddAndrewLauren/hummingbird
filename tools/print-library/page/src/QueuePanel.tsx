// The print queue docked on the right (#933), as plan #924 records it: rows
// grouped by project, each project group folding, sub-headed by the
// model's top-level group, each row with its thumbnail, name, the rest of
// its path, a quantity stepper, its state (a click cycles queued, printing,
// printed) and remove. Printing sorts first and printed last, struck
// through; "Clear printed" removes the printed rows. A row whose model file
// is gone is kept and says so. While a row's write is in flight its
// controls are disabled, so a second click cannot race the first.
// Since #953 a row whose model has unmet needs says it is not ready, and
// what it waits for (`needs.ts`). Since #955 a printed row asks whether it
// passed, once for each test need still waiting on that print.
// Each row says how long it takes to print, its quantity included, and the
// header how long everything left takes; `~` marks a time from stock
// settings, not the file's own.
// Pure: it draws what it is given; the folded groups are the caller's, so
// they stay folded while the queue is written and redrawn.
import { ChevronDown, ChevronRight, FileX2, Hourglass, Minus, Plus, X } from "lucide-react";
import { useState } from "react";
import { KindIcon } from "./kinds";
import type { Library, Model, Project } from "./library";
import { holding, needText, type Held } from "./needs";
import { StatusPill } from "./ProjectCard";
import { leftToPrint, nextState, panelGroups, timeLeft, type PanelRow, type Queue, type State } from "./queue";
import { count, printTime } from "./format";
import { Verdict } from "./TestPrint";
import { liveTests, waits, type SetTest } from "./test-prints";
import { Thumb } from "./Thumb";
import type { Tree } from "./tree";

export interface QueuePanelProps {
  library: Library;
  queue: Queue;
  trees: (p: Project) => Tree;
  /** The project groups folded shut, by key. */
  folded: ReadonlySet<string>;
  onFold: (key: string) => void;
  /** Absent, nothing is editable (the file cannot be read). */
  /** Each resolves once its write has landed or been refused, and is
   * handed the revision of the queue drawn when it was clicked. */
  onChange?: (index: number, change: { qty?: number; state?: State }, base: string) => Promise<void>;
  onRemove?: (index: number, base: string) => Promise<void>;
  onClear?: (base: string) => void;
  /** Says whether a test print passed (#955). */
  onVerdict?: (test: SetTest, passed: boolean, base: string) => Promise<void>;
  projectHref: (p: Project, group: string | null) => string;
  onProject: (p: Project, group: string | null) => void;
  onModel: (m: Model) => void;
  notice?: string | null;
}

/** The tally's order: what is on the printer first. */
const ORDER = ["printing", "queued", "printed"];
const plain = (e: React.MouseEvent) => !(e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0);

export function QueuePanel({ library, queue, trees, folded, onFold, onChange, onRemove, onClear, onVerdict, projectHref, onProject, onModel, notice = null }: QueuePanelProps) {
  const groups = panelGroups(library, trees, queue.rows);
  const tests = liveTests(library);
  const left = timeLeft(queue.rows);
  const link = (p: Project, group: string | null) => (e: React.MouseEvent) => {
    if (!plain(e)) return;
    e.preventDefault();
    onProject(p, group);
  };
  return (
    <aside className="queue" aria-label="Print queue" data-queue>
      <header className="queue-head">
        <h2>Print queue</h2>
        <span className="hb-meta">
          {`${leftToPrint(queue.rows)} to print · ${count(groups.length, "project")}`}
        </span>
        {left.seconds > 0 && (
          <span className="hb-meta" data-time-left>
            {`${printTime(left.seconds, left.rough)} of printing${left.untimed ? ` · ${left.untimed} not timed` : ""}`}
          </span>
        )}
      </header>
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      {queue.error && (
        <p className="notice" role="status">
          queue.yaml cannot be read — {queue.error}. Nothing is written to it until it is fixed by hand.
        </p>
      )}
      {groups.length === 0 && !queue.error && <p className="empty queue-empty">Nothing queued. Open a project and add a model.</p>}
      {groups.map((g) => {
        const shut = folded.has(g.key);
        const all = g.subs.flatMap((s) => s.rows);
        const tally = ORDER.filter((s) => all.some((r) => r.row.state === s)).map((s) => `${all.filter((r) => r.row.state === s).reduce((n, r) => n + r.row.qty, 0)} ${s}`);
        return (
          <section key={g.key} className="card q-group" data-queue-group={g.key} data-folded={shut || undefined}>
            <header>
              <button type="button" className="iconbtn sm" onClick={() => onFold(g.key)} aria-expanded={!shut} title={shut ? "Expand" : "Collapse"} aria-label={`${shut ? "Expand" : "Collapse"} ${g.title}`}>
                {shut ? <ChevronRight size={16} aria-hidden /> : <ChevronDown size={16} aria-hidden />}
              </button>
              {g.project ? (
                <a href={projectHref(g.project, null)} onClick={link(g.project, null)}>
                  {g.title}
                </a>
              ) : (
                <span className="path">{g.title}</span>
              )}
              {g.project && <StatusPill status={g.project.status} />}
              <span className="hb-meta tally">{tally.join(" · ")}</span>
            </header>
            {!shut &&
              g.subs.map((s) => (
                <div key={s.group?.id ?? ""} className="q-sub-block">
                  {s.group && g.project && (
                    <a className="q-sub hb-meta" href={projectHref(g.project, s.group.id)} onClick={link(g.project, s.group.id)} data-queue-sub={s.group.id}>
                      <KindIcon kind={s.group.kind} size={13} />
                      {`${s.group.name} · ${s.rows.reduce((n, r) => n + r.row.qty, 0)}`}
                    </a>
                  )}
                  {s.rows.map((r) => (
                    <QueueRow key={r.index} r={r} held={g.project && r.model ? holding(trees(g.project), r.model) : []} base={queue.revision} onChange={onChange} onRemove={onRemove} onModel={onModel} asks={onVerdict && tests.filter((t) => waits(t.need, r.row))} onVerdict={onVerdict} />
                  ))}
                </div>
              ))}
          </section>
        );
      })}
      <footer>
        <button type="button" className="btn sm" disabled={!onClear || !queue.rows.some((r) => r.state === "printed")} onClick={() => onClear?.(queue.revision)}>
          Clear printed
        </button>
      </footer>
    </aside>
  );
}

const BASIS = {
  sliced: "from the sliced file",
  settings: "sliced with the file's own print settings",
  defaults: "a rough guess: the file has no print settings, so it was sliced with stock ones (0.20 mm, PLA, supports where needed)",
};

/** The row's whole print time, its quantity included; how it was found is in its title. */
function RowTime({ row: { time, qty } }: { row: PanelRow["row"] }) {
  if (!time) return null;
  const [text, title] =
    time.state === "ready"
      ? [printTime(time.seconds * qty, time.basis === "defaults"), `${qty > 1 ? `${printTime(time.seconds)} each, ` : ""}${BASIS[time.basis]}`]
      : time.state === "pending"
        ? ["timing…", "Slicing it to find the print time"]
        : ["no time", time.why];
  return (
    <span className="hb-meta time" data-time={time.state} title={title}>
      {text}
    </span>
  );
}

function QueueRow({ r, held, base, onChange, onRemove, onModel, asks = [], onVerdict }: { r: PanelRow; asks?: readonly SetTest[]; onVerdict?: QueuePanelProps["onVerdict"]; held: readonly Held[]; base: string; onChange?: QueuePanelProps["onChange"]; onRemove?: QueuePanelProps["onRemove"]; onModel: (m: Model) => void }) {
  const { row, model, index } = r;
  const [busy, setBusy] = useState(false);
  const run = (write: () => Promise<void>) => {
    setBusy(true);
    write().finally(() => setBusy(false));
  };
  const change = onChange && !busy ? (c: { qty?: number; state?: State }) => run(() => onChange(index, c, base)) : null;
  const remove = onRemove && !busy ? () => run(() => onRemove(index, base)) : null;
  const sub = row.missing ? "file is gone — kept in queue.yaml" : r.rest.join(" › ") || (model ? model.formats.map((f) => f.ext.toUpperCase()).join(" · ") : "");
  return (
    <div className={`q-row ${row.state}${row.missing ? " missing" : ""}`} data-queue-row={row.model} data-state={row.state}>
      {model ? (
        <button type="button" className="q-thumb" onClick={() => onModel(model)} title={`Open ${r.name}`} aria-label={`Open ${r.name}`}>
          <Thumb model={model} />
        </button>
      ) : (
        <div className="q-thumb">
          <div className="thumb">
            <FileX2 size={18} aria-hidden />
          </div>
        </div>
      )}
      <span className="n">{r.name}</span>
      <span className="hb-meta sub" title={sub}>
        {sub}
      </span>
      {held.length > 0 && (
        <span className="held" data-held={held.length} title={held.map((h) => `${needText(h.need)} (${h.where.name})`).join("\n")}>
          <Hourglass size={13} aria-hidden />
          <span>Not ready — {held.map((h) => needText(h.need)).join(", ")}</span>
        </span>
      )}
      <div className="qty" role="group" aria-label="Quantity">
        <button type="button" disabled={!change || row.qty <= 1} onClick={() => change?.({ qty: row.qty - 1 })} title="One fewer" aria-label="One fewer">
          <Minus size={13} aria-hidden />
        </button>
        <b data-qty>{row.qty}</b>
        <button type="button" disabled={!change} onClick={() => change?.({ qty: row.qty + 1 })} title="One more" aria-label="One more">
          <Plus size={13} aria-hidden />
        </button>
      </div>
      <RowTime row={row} />
      <button type="button" className={`pill qs-${row.state}`} disabled={!change} onClick={() => change?.({ state: nextState(row.state) })} title="Queued, printing, printed">
        {row.state}
      </button>
      <button type="button" className="iconbtn sm" disabled={!remove} onClick={() => remove?.()} title="Remove" aria-label={`Remove ${r.name}`}>
        <X size={14} aria-hidden />
      </button>
      {onVerdict &&
        asks.map((t) => (
          <div key={`${t.project.id}|${JSON.stringify(t.target)}|${t.need.id}`} className="q-ask" data-queue-ask={t.need.id}>
            <span>
              <b>Did it pass?</b> {t.need.text || `Test print for ${t.project.title}`}
            </span>
            <Verdict name={r.name} onPass={() => onVerdict(t, true, base)} onFail={() => onVerdict(t, false, base)} />
          </div>
        ))}
    </div>
  );
}
