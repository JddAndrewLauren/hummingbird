// The board: what is on it and where, decided here and only here. One column
// per status of the write-up's vocabulary, and a card for every live project
// and for every **piece** (a group or a model) that has a status of its own.
//
// - **A card's column is its status**: a project's from its write-up, a
//   piece's from `library.yaml`. A missing or unknown one sits with `idea`,
//   as it does in the front page's order.
// - **A piece with no status rides** on the nearest thing above it that has
//   a card, in the end its project (`Card.riders`). Pulled off and put down
//   in a column it takes that status and is a card; put back on the card it
//   came off (`Card.home`) it gives it up.
// - **Left out**: whatever is archived, and a superseded iteration with what
//   is in it, each unless it has a status of its own. Such a piece, put back,
//   leaves the board (`Card.unseen`).
// - **Order** within a column is the notebook's `board.yaml`
//   (`../../service/src/board.rs`). A card it does not place under its column
//   comes first, so nothing new hides under a long column; those go nearest
//   the printer first, each project followed by its pieces.
// - **A move** in flight (`Move`) is drawn as if saved until its writes
//   answer, so a card stays where it was put down.
import { WriteRefused } from "./api";
import type { Model, Project } from "./library";
import { sortProjects } from "./order";
import { buildTree, modelsBelow, PART_STATUSES, type Node } from "./tree";

export const COLUMNS = PART_STATUSES;
export type Column = (typeof COLUMNS)[number];

/** What can be picked up: a project, or a piece of one. */
export interface Item {
  /** Unique on the board, and its name in `board.yaml`. */
  key: string;
  kind: "project" | "group" | "model";
  project: Project;
  /** The project's root, the group, or the group holding the model. */
  node: Node;
  /** Only for a model. */
  model: Model | null;
  name: string;
  /** The pieces riding on it, in the project's order. */
  riders: Item[];
}

export interface Card extends Item {
  column: Column;
  /** The card a piece goes back onto; `null` for a project. */
  home: string | null;
  /** How many of its pieces have a card of their own. */
  away: number;
  /** Put back, it would be drawn nowhere. */
  unseen: boolean;
}

/** A card put down, until its writes answer. */
export interface Move {
  key: string;
  /** The column it was drawn in, or `null` for a piece that rode on a card. */
  from: Column | null;
  /** Its new column, or `null` for a piece put back on its home. */
  to: Column | null;
  /** The new column's cards, top first; empty when put back. */
  cards: string[];
}

export type Order = Partial<Record<string, string[]>>;
export type Columns = Record<Column, Card[]>;

export const projectKey = (id: string) => `project:${id}`;
const groupKey = (project: string, id: string) => `group:${project}/${id}`;
const modelKey = (path: string) => `model:${path}`;

const isColumn = (v: string | null | undefined): v is Column => (COLUMNS as readonly string[]).includes(v ?? "");
export const columnOf = (status: string | null | undefined): Column => (isColumn(status) ? status : "idea");

/** A project's cards, its own first; `moved` holds the statuses in flight. */
export function cardsOf(p: Project, moved: ReadonlyMap<string, Column | null> = new Map()): Card[] {
  const out: Card[] = [];
  const add = (item: Item, column: Column, home: Card | null, unseen = false): Card => {
    const card = { ...item, column, home: home?.key ?? null, away: 0, unseen };
    if (home) home.away++;
    out.push(card);
    return card;
  };
  const status = (key: string, own: string | null | undefined) => (moved.has(key) ? moved.get(key) : own) || null;
  /** Inside a superseded iteration, `riders` is `null`: nothing rides. */
  const pieces = (node: Node, host: Card, riders: Item[] | null) => {
    for (const c of node.children) {
      const item: Item = { key: groupKey(p.id, c.id!), kind: "group", project: p, node: c, model: null, name: c.name, riders: [] };
      const own = status(item.key, c.group!.status);
      const shown = c.group!.state === "superseded" ? null : riders;
      if (own) {
        const card = add(item, columnOf(own), host, !shown);
        pieces(c, card, card.riders);
      } else {
        shown?.push(item);
        pieces(c, host, shown && item.riders);
      }
    }
    for (const m of node.files) {
      const item: Item = { key: modelKey(m.path), kind: "model", project: p, node, model: m, name: m.name, riders: [] };
      const own = status(item.key, m.status);
      if (own) add(item, columnOf(own), host, !riders);
      else riders?.push(item);
    }
  };
  const { root } = buildTree(p);
  const key = projectKey(p.id);
  const card = add({ key, kind: "project", project: p, node: root, model: null, name: p.title, riders: [] }, columnOf(status(key, p.status)), null);
  pieces(root, card, card.riders);
  return out;
}

/** Every column's cards, top first. */
export function layOut(projects: readonly Project[], order: Order, moves: readonly Move[] = []): Columns {
  const places: Order = { ...order };
  const moved = new Map<string, Column | null>();
  for (const m of moves) {
    moved.set(m.key, m.to);
    for (const c of Object.keys(places)) places[c] = places[c]!.filter((k) => k !== m.key);
    if (m.to) places[m.to] = m.cards;
  }
  const all = sortProjects(projects.filter((p) => !p.tree.archived), "nearest").flatMap((p) => cardsOf(p, moved));
  const column = (c: Column): Card[] => {
    const at = new Map((places[c] ?? []).map((key, i) => [key, i]));
    const rank = (card: Card) => at.get(card.key) ?? -1;
    return all.filter((card) => card.column === c).sort((a, b) => rank(a) - rank(b));
  };
  return Object.fromEntries(COLUMNS.map((c) => [c, column(c)])) as Columns;
}

/** The card or rider `key` names, and the card it is or rides on. */
export function find(columns: Columns, key: string): { item: Item; card: Card } | null {
  const among = (items: readonly Item[]): Item | null => {
    for (const r of items) {
      const hit = r.key === key ? r : among(r.riders);
      if (hit) return hit;
    }
    return null;
  };
  for (const c of COLUMNS) {
    for (const card of columns[c]) {
      const item = card.key === key ? card : among(card.riders);
      if (item) return { item, card };
    }
  }
  return null;
}

/** The move that puts `key` in `to` with `index` cards above it, itself not
 * counted; `null` when it is there already. */
export function putDown(columns: Columns, key: string, to: Column, index: number): Move | null {
  const was = columns[to].map((c) => c.key);
  const cards = was.filter((k) => k !== key);
  cards.splice(index, 0, key);
  if (cards.length === was.length && cards.every((k, i) => k === was[i])) return null;
  const at = find(columns, key);
  return { key, from: at && at.card.key === key ? at.card.column : null, to, cards };
}

/** The move that puts `key` back on its home; `null` when it rides already. */
export function putBack(columns: Columns, key: string): Move | null {
  const at = find(columns, key);
  return at && at.card.key === key && at.card.home ? { key, from: at.card.column, to: null, cards: [] } : null;
}

/** The model whose picture stands for a piece. */
export const faceOf = (item: Item): Model | null => item.model ?? modelsBelow(item.node).find((m) => m.preview && !m.archived) ?? null;

/** The notebook's `board.yaml`, as the service answers it. */
export interface Board {
  /** What a write names, so a file changed on disk since is never overwritten. */
  revision: string;
  /** Why it cannot be read; while set, places are not saved. */
  error: string | null;
  columns: Order;
}

export async function fetchBoard(): Promise<Board> {
  const res = await fetch("/api/board", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(`the board answered ${res.status}`);
  return (await res.json()) as Board;
}

/** Saves one column's order against `revision`; answers the board afresh and
 * the revision the write itself left. */
export async function saveColumn(revision: string, column: Column, cards: string[]): Promise<{ board: Board; revision: string }> {
  const res = await fetch("/api/board", { method: "PATCH", headers: { "content-type": "application/json", accept: "application/json" }, body: JSON.stringify({ revision, column, cards }) });
  if (!res.ok) throw new WriteRefused((await res.text()) || `the service answered ${res.status}`, res.status);
  return (await res.json()) as { board: Board; revision: string };
}
