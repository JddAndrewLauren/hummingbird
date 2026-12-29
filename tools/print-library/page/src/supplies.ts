// Supplies (#954): the notebook's `supplies.yaml` (`../../service/src/supplies.rs`),
// decided here and only here: which step a supply is at, whether it is met,
// what a need for one says, and which supplies are still being waited for.
//
// - **Steps**: ordered, then arrived; one that needs drying is met once it
//   is dried too, any other on arrival (`isMet`).
// - **A need never holds a supply's state**, only its id. `joinSupplies`
//   fills each such need's `text` and `done` from the supply when the page
//   reads the library, so everything that reads needs (`needs.ts`: cards,
//   the Ready to print filter, the queue) follows one change to the supply.
//   A need naming a supply that is not in the file, or a file that cannot be
//   read, says so and is unmet.
// - **Still waited for** (`waitedFor`): not met, and named by a need. One no
//   need names stays in the file until its next write and is not listed.
import { createContext } from "react";
import type { SupplyPatch } from "./api";
import type { Library, Model, Need, Project, Supplies, Supply } from "./library";
import { buildTree, nodeFor } from "./tree";

export const isMet = (s: Supply): boolean => s.state === "arrived" && (!s.needs_drying || s.dried);

/** A supply's current step, in words. */
export function stepOf(s: Supply): string {
  if (s.state !== "arrived") return "ordered";
  if (!s.needs_drying) return "arrived";
  return s.dried ? "dried" : "arrived, not dried";
}

export const supplyName = (s: Supply): string => s.name || "Unnamed supply";

/** The library with every need for a supply reading its state from it. A
 * project with none is the same object, so what is cached by it holds. */
export function joinSupplies(library: Library): Library {
  const file = library.supplies;
  const byId = new Map<string, Supply>();
  for (const s of file?.supplies ?? []) if (!byId.has(s.id)) byId.set(s.id, s);
  const join = (n: Need): Need => {
    if (n.kind !== "supply") return n;
    const item = byId.get(n.supply ?? "") ?? null;
    const text = item ? `${supplyName(item)} · ${stepOf(item)}` : file?.error ? "Supply unknown — supplies.yaml cannot be read" : "Missing supply";
    return { ...n, item, text, done: item !== null && isMet(item) };
  };
  const waits = (needs?: Need[]) => !!needs?.some((n) => n.kind === "supply");
  const on = <T extends { needs?: Need[] }>(x: T): T => (waits(x.needs) ? { ...x, needs: x.needs!.map(join) } : x);
  const projects = library.projects.map((p) => {
    if (!waits(p.tree.needs) && !p.tree.groups.some((g) => waits(g.needs)) && !p.models.some((m) => waits(m.needs))) return p;
    return { ...p, tree: { ...on(p.tree), groups: p.tree.groups.map(on) }, models: p.models.map(on) };
  });
  return { ...library, projects };
}

/** Somewhere a need for a supply is set. */
export interface Place {
  project: Project;
  /** The group it is on, or the one its model is in. */
  group: string | null;
  model: Model | null;
  /** `Herb planter › Reservoir`. */
  label: string;
  /** Archived, or inside something archived: it holds nothing up. */
  archived: boolean;
}

export interface Waiting {
  supply: Supply;
  places: Place[];
}

/** Every supply still being waited for, in the file's order, with where. */
export function waitedFor(library: Library): Waiting[] {
  const places = new Map<string, Place[]>();
  const add = (needs: readonly Need[] | undefined, place: Omit<Place, "label">, name?: string) => {
    for (const n of needs ?? []) {
      if (n.kind !== "supply" || !n.supply) continue;
      const at = places.get(n.supply) ?? [];
      places.set(n.supply, [...at, { ...place, label: name === undefined ? place.project.title : `${place.project.title} › ${name}` }]);
    }
  };
  for (const p of library.projects) {
    const tree = buildTree(p, true);
    add(p.tree.needs, { project: p, group: null, model: null, archived: tree.root.gone });
    for (const g of p.tree.groups) add(g.needs, { project: p, group: g.id, model: null, archived: nodeFor(tree, g.id).gone }, g.name);
    for (const m of p.models) add(m.needs, { project: p, group: m.group, model: m, archived: !!m.archived || nodeFor(tree, m.group).gone }, m.name);
  }
  return (library.supplies?.supplies ?? []).flatMap((supply) => {
    const at = places.get(supply.id);
    return at && !isMet(supply) ? [{ supply, places: at }] : [];
  });
}

/** What the page's parts read of the supplies. Absent, none are offered and
 * those shown are read-only. */
export interface SuppliesApi {
  file: Supplies;
  waiting: readonly Waiting[];
  /** Changes one against `base`, the revision its edit began on; rejects
   * when it is refused. Absent while the file cannot be read. */
  change?: (id: string, patch: SupplyPatch, base: string) => Promise<void>;
}

export const SuppliesContext = createContext<SuppliesApi | null>(null);
