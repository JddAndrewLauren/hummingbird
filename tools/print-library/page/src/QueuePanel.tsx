// The print queue docked on the right (#933): one list in print order, each
// row with its thumbnail, name, project and the groups down to it, a
// quantity stepper, its state (a click cycles queued, printing, printed)
// and remove. Printing sorts first and printed last, struck through; "Clear
// printed" removes the printed rows. A row whose model file is gone is kept
// and says so. While a row's write is in flight its controls are disabled,
// so a second click cannot race the first.
// A row is dragged above or below another in the same part of the list, or
// moved with the arrow keys on its grip; one move is written at a time, and
// a drag names the queue as it was drawn when it began.
// Since #953 a row whose model has unmet needs says it is not ready, and
// what it waits for (`needs.ts`). Since #955 a printed row asks whether it
// passed, once for each test need still waiting on that print.
// Each row says how long it takes to print, its quantity included, and the
// header how long everything left takes; `~` marks a time from stock
// settings, not the file's own.
// It draws what it is given; only what is being dragged is its own.
import { FileX2, GripVertical, Hourglass, Minus, Plus, X } from "lucide-react";
import { useEffect, useState } from "react";
import type { Library, Model, Project } from "./library";
import { holding, needText, type Held } from "./needs";
import { canLand, landing, leftToPrint, nextState, nudge, panelRows, timeLeft, type PanelRow, type Queue, type RowChange } from "./queue";
import { count, printTime } from "./format";
import { Verdict } from "./TestPrint";
import { liveTests, waits, type SetTest } from "./test-prints";
import { Thumb } from "./Thumb";
import type { Tree } from "./tree";

export interface QueuePanelProps {
  library: Library;
  queue: Queue;
  trees: (p: Project) => Tree;
  /** Absent, nothing is editable (the file cannot be read). */
  /** Each resolves once its write has landed or been refused, and is
   * handed the revision of the queue drawn when it was clicked. */
  onChange?: (index: number, change: RowChange, base: string) => Promise<void>;
  onRemove?: (index: number, base: string) => Promise<void>;
  onClear?: (base: string) => void;
  /** Says whether a test print passed (#955). */
  onVerdict?: (test: SetTest, passed: boolean, base: string) => Promise<void>;
  projectHref: (p: Project, group: string | null) => string;
  onProject: (p: Project, group: string | null) => void;
  onModel: (m: Model) => void;
  notice?: string | null;
}

const plain = (e: React.MouseEvent) => !(e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0);

export function QueuePanel({ library, queue, trees, onChange, onRemove, onClear, onVerdict, projectHref, onProject, onModel, notice = null }: QueuePanelProps) {
  const list = panelRows(library, trees, queue.rows);
  const homes = new Set(list.map((r) => r.project?.id ?? r.home)).size;
  const tests = liveTests(library);
  const left = timeLeft(queue.rows);
  /** The row being dragged, and the queue it was picked up from. */
  const [carried, setCarried] = useState<{ r: PanelRow; base: string } | null>(null);
  const [over, setOver] = useState<{ key: string; after: boolean } | null>(null);
  /** The row whose move is being written, by key. */
  const [moving, setMoving] = useState<string | null>(null);
  const move = (r: PanelRow, to: number | null, base: string) => {
    if (!onChange || to === null || moving !== null) return;
    setMoving(r.key);
    onChange(r.index, { to }, base).finally(() => setMoving(null));
  };
  const letGo = () => {
    setCarried(null);
    setOver(null);
  };
  // A row taken away while it is dragged never says its drag ended.
  const lost = carried !== null && (!onChange || !list.some((r) => r.key === carried.r.key));
  useEffect(() => {
    if (lost) letGo();
  }, [lost]);
  const below = (e: React.DragEvent) => {
    const box = e.currentTarget.getBoundingClientRect();
    return e.clientY > box.top + box.height / 2;
  };
  /** What makes a row carriable, and a place to land while one is carried. */
  const dragProps = (r: PanelRow): RowDrag | undefined => {
    if (!onChange) return undefined;
    const lands = carried !== null && canLand(carried.r, r);
    return {
      mark: carried?.r.key === r.key ? " carried" : lands && over?.key === r.key ? (over.after ? " drop-after" : " drop-before") : "",
      onNudge: (by) => move(r, nudge(list, r, by), queue.revision),
      moving: moving === r.key,
      props: {
        draggable: true,
        onDragStart: (e) => {
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", r.name);
          setCarried({ r, base: queue.revision });
        },
        onDragEnd: letGo,
        ...(lands && {
          onDragOver: (e: React.DragEvent) => {
            e.preventDefault();
            e.dataTransfer.dropEffect = "move";
            const after = below(e);
            if (over?.key !== r.key || over.after !== after) setOver({ key: r.key, after });
          },
          onDragLeave: (e: React.DragEvent) => {
            if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) setOver(null);
          },
          onDrop: (e: React.DragEvent) => {
            e.preventDefault();
            move(carried.r, landing(list, carried.r, r, below(e)), carried.base);
            letGo();
          },
        }),
      },
    };
  };
  return (
    <aside className="queue" aria-label="Print queue" data-queue>
      <header className="queue-head">
        <h2>Print queue</h2>
        <span className="hb-meta">
          {`${leftToPrint(queue.rows)} to print · ${count(homes, "project")}`}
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
      {list.length === 0 && !queue.error && <p className="empty queue-empty">Nothing queued. Open a project and add a model.</p>}
      {list.length > 0 && (
        <section className="card q-list" aria-label="In print order">
          {list.map((r) => (
            <QueueRow key={r.key} r={r} held={r.project && r.model ? holding(trees(r.project), r.model) : []} base={queue.revision} drag={dragProps(r)} projectHref={projectHref} onProject={onProject} onChange={onChange} onRemove={onRemove} onModel={onModel} asks={onVerdict && tests.filter((t) => waits(t.need, r.row))} onVerdict={onVerdict} />
          ))}
        </section>
      )}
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

/** A row's part in dragging: its class while one is carried, its handlers,
 * and the grip's arrow keys. */
interface RowDrag {
  mark: string;
  /** Its move is being written: its other controls wait. */
  moving: boolean;
  onNudge: (by: -1 | 1) => void;
  props: React.HTMLAttributes<HTMLDivElement>;
}

function QueueRow({ r, held, base, drag, projectHref, onProject, onChange, onRemove, onModel, asks = [], onVerdict }: { r: PanelRow; drag?: RowDrag; projectHref: QueuePanelProps["projectHref"]; onProject: QueuePanelProps["onProject"]; asks?: readonly SetTest[]; onVerdict?: QueuePanelProps["onVerdict"]; held: readonly Held[]; base: string; onChange?: QueuePanelProps["onChange"]; onRemove?: QueuePanelProps["onRemove"]; onModel: (m: Model) => void }) {
  const { row, model, index, project } = r;
  const [writing, setBusy] = useState(false);
  const busy = writing || !!drag?.moving;
  const run = (write: () => Promise<void>) => {
    setBusy(true);
    write().finally(() => setBusy(false));
  };
  const change = onChange && !busy ? (c: RowChange) => run(() => onChange(index, c, base)) : null;
  const remove = onRemove && !busy ? () => run(() => onRemove(index, base)) : null;
  const [top, ...rest] = r.path;
  const link = (p: Project, group: string | null, text: string) => (
    <a
      href={projectHref(p, group)}
      onClick={(e) => {
        if (!plain(e)) return;
        e.preventDefault();
        onProject(p, group);
      }}
    >
      {text}
    </a>
  );
  const sub = rest.map((n) => ` › ${n.name}`).join("") + (row.missing ? " · file is gone — kept in queue.yaml" : "");
  return (
    <div className={`q-row ${row.state}${row.missing ? " missing" : ""}${drag?.mark ?? ""}`} data-queue-row={row.model} data-state={row.state} {...drag?.props} draggable={drag && !busy}>
      {drag && (
        // Not a <button>: Firefox starts no drag from one.
        <span
          className="grip"
          role="button"
          tabIndex={0}
          title="Drag to reorder, or press the up and down arrows"
          aria-label={`Reorder ${r.name}: up and down arrows move it`}
          onKeyDown={(e) => {
            if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
            e.preventDefault();
            if (!busy) drag.onNudge(e.key === "ArrowUp" ? -1 : 1);
          }}
        >
          <GripVertical size={14} aria-hidden />
        </span>
      )}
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
      <span className="hb-meta sub">
        {project ? link(project, null, r.home) : r.home}
        {project && top && <> › {link(project, top.id, top.name)}</>}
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
