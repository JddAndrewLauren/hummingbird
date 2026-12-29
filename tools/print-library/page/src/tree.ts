// A project's groups as a tree (#929), built from the scan's `tree` (the
// project's `library.yaml`, see `../../service/src/groups.rs`) and its
// models. Pure, so the outline, the breadcrumbs, the cards and New's
// default all read one structure and are tested without a server.
//
// The root is the project's top level: an unplaced model, wanted model or
// group sits there. Order is the file's order (display order), groups and
// files alike, except that starred groups and files come first among their
// siblings, iterations excepted (#932). Archived groups, models and missing
// entries are left out of their parent unless `showArchived`; a node is
// still reachable by id (`byId`) either way. Counts are of live things
// only: an archived group still counts what it holds, its parent does not
// count it.
import type { Group, Missing, Model, Need, Project, Wanted } from "./library";

export const KINDS = ["design", "part", "variation", "iteration", "group"] as const;
export type Kind = (typeof KINDS)[number];

/** Each kind's words: one, many, and the one-line meaning its section shows. */
export const KIND_WORDS: Record<Kind, { one: string; many: string; meaning: string }> = {
  design: { one: "design", many: "designs", meaning: "alternative takes on the whole thing" },
  part: { one: "part", many: "parts", meaning: "printed together" },
  variation: { one: "variation", many: "variations", meaning: "pick the one that fits" },
  iteration: { one: "iteration", many: "iterations", meaning: "the latest replaces the earlier" },
  group: { one: "group", many: "groups", meaning: "" },
};

/** The write-up's status vocabulary, which a part's status shares. */
export const PART_STATUSES = ["idea", "researching", "designing", "printing", "done", "shelved"] as const;

export function isKind(v: string): v is Kind {
  return (KINDS as readonly string[]).includes(v);
}

export interface Node {
  /** `null` for the project's top level. */
  id: string | null;
  group: Group | null;
  name: string;
  kind: Kind | "root";
  parent: Node | null;
  children: Node[];
  /** Models directly in it, in the scan's order. */
  files: Model[];
  wanted: Wanted[];
  missing: Missing[];
  /** Its own needs (#953). */
  needs: Need[];
  /** Its own flags (#932). */
  starred: boolean;
  archived: boolean;
  /** Archived, or inside something archived. */
  gone: boolean;
  /** Live models with a file, at any depth below and in it. */
  models: number;
  /** That, plus wanted models: the outline's count. */
  total: number;
}

export interface Tree {
  root: Node;
  byId: Map<string, Node>;
}

export function buildTree(p: Project, showArchived = false): Tree {
  const flags = (x: { starred?: boolean; archived?: boolean }) => ({ starred: !!x.starred, archived: !!x.archived, gone: !!x.archived });
  const root: Node = { id: null, group: null, name: p.title, kind: "root", parent: null, children: [], files: [], wanted: [], missing: [], needs: p.tree.needs ?? [], ...flags(p.tree), models: 0, total: 0 };
  const byId = new Map<string, Node>();
  for (const g of p.tree.groups) {
    byId.set(g.id, { id: g.id, group: g, name: g.name, kind: isKind(g.kind) ? g.kind : "group", parent: null, children: [], files: [], wanted: [], missing: [], needs: g.needs ?? [], ...flags(g), models: 0, total: 0 });
  }
  const at = (id: string | null | undefined) => (id && byId.get(id)) || root;
  for (const g of p.tree.groups) {
    const node = byId.get(g.id)!;
    node.parent = at(g.parent);
    node.parent.children.push(node);
  }
  for (const m of p.models) at(m.group).files.push(m);
  for (const w of p.tree.wanted) at(w.group).wanted.push(w);
  for (const m of p.tree.missing) at(m.group).missing.push(m);
  const shown = <T extends { archived?: boolean }>(xs: T[]) => (showArchived ? xs : xs.filter((x) => !x.archived));
  const starFirst = <T,>(xs: T[], starred: (x: T) => boolean) => [...xs.filter(starred), ...xs.filter((x) => !starred(x))];
  const tally = (n: Node) => {
    const live = n.files.filter((m) => !m.archived).length;
    n.models = live;
    n.total = live + n.wanted.length;
    for (const c of n.children) {
      c.gone = c.archived || n.gone;
      tally(c);
      if (c.archived) continue;
      n.models += c.models;
      n.total += c.total;
    }
    n.children = starFirst(shown(n.children), (c) => c.starred && c.kind !== "iteration");
    n.files = starFirst(shown(n.files), (m) => !!m.starred);
    n.missing = shown(n.missing);
  };
  tally(root);
  return { root, byId };
}

/** The node for `id`, the root when it names nothing. */
export function nodeFor(tree: Tree, id: string | null | undefined): Node {
  return (id && tree.byId.get(id)) || tree.root;
}

/** From the top level down to `node`, both included. */
export function pathTo(node: Node): Node[] {
  const out: Node[] = [];
  for (let n: Node | null = node; n; n = n.parent) out.unshift(n);
  return out;
}

/** Every model with a file in and below `node`, depth first. */
export function modelsBelow(node: Node): Model[] {
  return [...node.files, ...node.children.flatMap(modelsBelow)];
}

/** Every node, depth first, with its depth: the destinations New offers. */
export function descend(node: Node, depth = 0): [Node, number][] {
  return [[node, depth], ...node.children.flatMap((c) => descend(c, depth + 1))];
}

/** A superseded iteration, or anything inside one. */
export function superseded(node: Node): boolean {
  return pathTo(node).some((n) => n.group?.state === "superseded");
}

/** `3 variations`, `1 part`: what a node holds, kind by kind. */
export function childCounts(node: Node): string[] {
  return KINDS.flatMap((k) => {
    const n = node.children.filter((c) => c.kind === k).length;
    return n ? [`${n} ${n === 1 ? KIND_WORDS[k].one : KIND_WORDS[k].many}`] : [];
  });
}

/** Where an empty level leads: design, then part, variation, iteration. */
const NEXT_LEVEL: Record<Kind | "root", Kind | "model"> = {
  root: "design",
  design: "part",
  part: "variation",
  variation: "iteration",
  iteration: "model",
  group: "group",
};

export interface NewDefault {
  what: "group" | "model";
  /** The kind a new group takes; meaningful when `what` is `group`. */
  kind: Kind;
}

/**
 * What New offers first at `node`: whatever kind the level already holds
 * most of (a design beside designs; ties go to the earlier kind); a model
 * where files already are; in an empty group, the next level down.
 */
export function newDefault(node: Node): NewDefault {
  if (node.children.length > 0) {
    let best: Kind = "group";
    let most = 0;
    for (const k of KINDS) {
      const n = node.children.filter((c) => c.kind === k).length;
      if (n > most) [best, most] = [k, n];
    }
    return { what: "group", kind: best };
  }
  if (node.files.length + node.wanted.length + node.missing.length > 0) return { what: "model", kind: "group" };
  const next = NEXT_LEVEL[node.kind];
  return next === "model" ? { what: "model", kind: "group" } : { what: "group", kind: next };
}
