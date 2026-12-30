// The print queue (#933): what the service's queue routes answer
// (`../../service/src/queue.rs`, the notebook's `queue.yaml`), the writes
// that change it, and the pure reading of it the page draws: which models
// are printable, what is left to print, what a group's "Queue all" adds,
// and the panel's rows in print order, with where a dragged one lands. The
// queue is the library's own; nothing here is a hummingbird item.
//
// Each write names the queue's revision as the page last read it; when the
// file changed on disk since, the service refuses it (`WriteRefused.stale`)
// and the page reloads the queue. Each write answers the queue afresh.
import { createContext } from "react";
import { WriteRefused } from "./api";
import type { Library, Model, Project } from "./library";
import { modelsBelow, pathTo, superseded, type Node, type Tree } from "./tree";

export const STATES = ["queued", "printing", "printed"] as const;
export type State = (typeof STATES)[number];

/** The extensions that make a model printable: meshes and sliced prints. */
export const PRINTABLE = ["stl", "3mf", "obj", "ply", "amf", "gcode", "bgcode"];

/** How long one print of a model takes (`../../service/src/print_time.rs`):
 * read from a sliced file, sliced with the file's own settings, or sliced
 * with stock ones, which makes it a rough guess. */
export type PrintTime =
  | { state: "ready"; seconds: number; basis: "sliced" | "settings" | "defaults" }
  | { state: "pending" }
  | { state: "failed"; why: string };

export interface Row {
  /** Repo-relative stem, as a model's `path`. */
  model: string;
  qty: number;
  state: string;
  /** The model has no file any more; the row is kept. */
  missing: boolean;
  /** A printed row's print, once it has an id: what a test print's verdict
   * names (#955). */
  print?: string;
  /** `null` when the file is gone, or for a printed row never timed. */
  time?: PrintTime | null;
}

export interface Queue {
  /** What a write names, so a file changed on disk since is never overwritten. */
  revision: string;
  /** Why `queue.yaml` cannot be read; while set, writes are refused. */
  error: string | null;
  /** In the file's order; a row's index is what a change names. */
  rows: Row[];
}

export const EMPTY: Queue = { revision: "absent", error: null, rows: [] };

export async function fetchQueue(): Promise<Queue> {
  const res = await fetch("/api/queue", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(`the queue answered ${res.status}`);
  return (await res.json()) as Queue;
}

/** The queue's answer as text, for the live refetch (`live.ts`). */
export async function fetchQueueText(): Promise<string> {
  const res = await fetch("/api/queue", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(`the queue answered ${res.status}`);
  return res.text();
}

async function send(method: "POST" | "PATCH" | "DELETE", url: string, body: object): Promise<Queue> {
  const res = await fetch(url, { method, headers: { "content-type": "application/json", accept: "application/json" }, body: JSON.stringify(body) });
  if (!res.ok) throw new WriteRefused((await res.text()) || `the service answered ${res.status}`, res.status);
  return ((await res.json()) as { queue: Queue }).queue;
}

// Each write names the revision of the queue that was on screen when its
// click happened (`base`), never the one a later refetch brought: a hand
// edit landing between the click and the write is refused, not overwritten.

/** `to` is the index the row has once moved. */
export interface RowChange {
  qty?: number;
  state?: State;
  to?: number;
}

/** Adds each model once: one more on its unprinted row, else a new row. */
export const addToQueue = (base: string, models: string[]) => send("POST", "/api/queue", { revision: base, models });
export const changeRow = (base: string, index: number, change: RowChange) =>
  send("PATCH", `/api/queue/${index}`, { revision: base, ...change });
export const removeRow = (base: string, index: number) => send("DELETE", `/api/queue/${index}`, { revision: base });
export const clearPrinted = (base: string) => send("POST", "/api/queue/clear-printed", { revision: base });

/** The state a click moves a row to: queued, printing, printed, queued. */
export function nextState(state: string): State {
  const i = (STATES as readonly string[]).indexOf(state);
  return STATES[(i + 1) % STATES.length];
}

export function isPrintable(m: Model): boolean {
  return m.formats.some((f) => PRINTABLE.includes(f.ext));
}

const open = (r: Row) => r.state !== "printed";

/** How many prints are left: the quantities of every row not printed. */
export function leftToPrint(rows: readonly Row[]): number {
  return rows.filter(open).reduce((n, r) => n + r.qty, 0);
}

/** The print time left: every row not printed, times its quantity. `rough`
 * when any of it is a guess from stock settings; `untimed` counts the prints
 * with no time (still being worked out, or none to be had). */
export function timeLeft(rows: readonly Row[]): { seconds: number; rough: boolean; untimed: number } {
  const left = { seconds: 0, rough: false, untimed: 0 };
  for (const r of rows.filter(open)) {
    if (r.time?.state === "ready") {
      left.seconds += r.time.seconds * r.qty;
      left.rough ||= r.time.basis === "defaults";
    } else left.untimed += r.qty;
  }
  return left;
}

/** A model's row that is not printed yet, if any: what its button counts. */
export function rowFor(rows: readonly Row[], model: string): Row | undefined {
  return rows.find((r) => r.model === model && open(r));
}

/** How many of `models` are left to print. */
export function queuedAmong(rows: readonly Row[], models: readonly Model[]): number {
  const paths = new Set(models.map((m) => m.path));
  return leftToPrint(rows.filter((r) => paths.has(r.model)));
}

/** What "Queue all" at `node` adds: the printable models below it that are
 * not queued, skipping anything inside a superseded iteration and anything
 * archived or inside something archived (#932), even while the Archived
 * chip shows them. */
export function queueAll(tree: Tree, node: Node, rows: readonly Row[]): Model[] {
  return modelsBelow(node).filter((m) => {
    const at = (m.group && tree.byId.get(m.group)) || tree.root;
    return isPrintable(m) && !rowFor(rows, m.path) && !m.archived && !at.gone && !superseded(at);
  });
}

/** One row as the panel draws it, with where its model sits. */
export interface PanelRow {
  index: number;
  /** The same row across a redraw or a move, unlike its index. */
  key: string;
  row: Row;
  /** `null` for a row whose file is gone. */
  model: Model | null;
  name: string;
  project: Project | null;
  /** The project's title, or a loose model's folder. */
  home: string;
  /** The groups down to the model's own, outermost first. */
  path: string[];
}

/** Printing first, then queued, printed last; otherwise the file's order. */
const RANK: Record<string, number> = { printing: 0, queued: 1, printed: 2 };
const rank = (r: PanelRow) => RANK[r.row.state] ?? 1;

/**
 * The panel's rows in print order. A row goes to the project whose scan
 * lists its model (or, its file gone, whose `library.yaml` lists it, in the
 * group the entry names), else to the project its path names, at that
 * project's top level; one in no project is named by its folder.
 */
export function panelRows(library: Library, trees: (p: Project) => Tree, rows: readonly Row[]): PanelRow[] {
  const seen = new Map<string, number>();
  return rows
    .map((row, index): PanelRow => {
      const name = row.model.slice(row.model.lastIndexOf("/") + 1);
      // The project whose scan lists the model owns the row (a model can be
      // placed in a project other than the one its folder names); only a row
      // no project lists falls back to the project its path names.
      let project: Project | null = null;
      let model: Model | null = null;
      for (const p of library.projects) {
        model = p.models.find((m) => m.path === row.model) ?? null;
        if (model) {
          project = p;
          break;
        }
      }
      if (!project) project = library.projects.find((p) => p.tree.missing.some((m) => m.path === row.model)) ?? null;
      if (!project) project = library.projects.find((p) => row.model.startsWith(`${p.path}/`)) ?? null;
      if (!project && !row.missing) model = library.loose.flatMap((f) => f.models).find((m) => m.path === row.model) ?? null;
      const folder = row.model.includes("/") ? row.model.slice(0, row.model.lastIndexOf("/")) : "";
      // A missing row takes the group its library.yaml entry names, if any.
      const placed = model ? model.group : (project?.tree.missing.find((m) => m.path === row.model)?.group ?? null);
      const node = project && placed ? trees(project).byId.get(placed) : undefined;
      // A model can have printed rows beside its unprinted one, and a move
      // can cross them in the file: a print goes by its id, and only rows
      // alike in all but place are told apart by their order.
      const kin = `${row.model}#${open(row) ? "open" : (row.print ?? "printed")}`;
      const nth = seen.get(kin) ?? 0;
      seen.set(kin, nth + 1);
      return {
        index,
        key: `${kin}#${nth}`,
        row,
        model,
        name: model?.name ?? name,
        project,
        home: project ? project.title : folder || "the folder's top level",
        path: node ? pathTo(node).slice(1).map((n) => n.name) : [],
      };
    })
    .sort((a, b) => rank(a) - rank(b));
}

/** Whether `r` may be dropped beside `over`: only among rows drawn together,
 * since the printing rows stay first and the printed ones last. */
export const canLand = (r: PanelRow, over: PanelRow): boolean => r.index !== over.index && rank(r) === rank(over);

/** The index `r` moves to when dropped just before or `after` the row
 * `over`; `null` when it may not land there or would not move. */
export function landing(list: readonly PanelRow[], r: PanelRow, over: PanelRow, after: boolean): number | null {
  if (!canLand(r, over)) return null;
  const at = (x: PanelRow) => list.findIndex((y) => y.index === x.index);
  if (at(over) === at(r) + (after ? -1 : 1)) return null;
  const to = over.index + (after ? 1 : 0);
  return to > r.index ? to - 1 : to;
}

/** The index `r` moves to one place up (-1) or down (1), if it can. */
export function nudge(list: readonly PanelRow[], r: PanelRow, by: -1 | 1): number | null {
  const over = list[list.findIndex((y) => y.index === r.index) + by];
  return over ? landing(list, r, over, by === 1) : null;
}

/** What the page's parts read of the queue. Absent, no queue is drawn. */
export interface QueueApi {
  rows: readonly Row[];
  /** The revision of the queue drawn now: a click passes it to `add`. */
  revision: string;
  /** Adds models against `base`; resolves when saved. */
  add: (models: string[], base: string) => Promise<void>;
}

export const QueueContext = createContext<QueueApi | null>(null);
