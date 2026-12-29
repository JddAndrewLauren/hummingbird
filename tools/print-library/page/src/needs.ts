// Needs (#953), decided here and only here: which unmet needs hold a model,
// what a card shows, and whether a project is ready to print. The cards, the
// front page's Ready to print filter, the queue's warning and its rows all
// read this file. The needs themselves live in each project's `library.yaml`
// (on the project, a group or a model's entry; `../../service/src/needs.rs`).
//
// - **A need for a supply** (#954) has the supply's state: `supplies.ts`
//   fills in its `done` and `text` before anything here reads it.
// - **A test print** (#955) is met once the operator says it passed. A model
//   a live test names (`testPiece`, `test-prints.ts`) is held by no test
//   need, or it could never be printed; every other need still holds it.
// - **Unmet** is `done` being false, whatever the kind: a kind this page
//   does not know still holds, and is shown by its text.
// - **A model is held** by its own unmet needs, those of every group above
//   it, and the project's (`holding`).
// - **Not counted**: needs on anything archived or inside something
//   archived (an archived project included). A project's card also leaves
//   out needs on or inside a superseded iteration; a group's card does not.
// - **Ready to print**: a project that is not archived, done or shelved and
//   has a live printable model, not in a superseded iteration, that nothing
//   holds (`isReady`), test needs included: the piece still to be tested can
//   be printed, but does not make its project ready. A project whose `library.yaml` cannot be read is not
//   called ready: what it needs is unknown.
import type { Model, Need, Project } from "./library";
import { isPrintable } from "./queue";
import { isTest, pieceName } from "./test-prints";
import { buildTree, nodeFor, pathTo, superseded, type Node, type Tree } from "./tree";

/** The one-click need, still an ordinary free-form one. */
export const PRESET = "Needs measurements";

/** An unmet need, and where it is set. */
export interface Held {
  need: Need;
  where: { kind: "project" | "group" | "model"; id: string; name: string };
}

/** Whether it is reworded and ticked itself: only the free-form kind is. */
export const isEditableNeed = (n: Need): boolean => n.kind === "other";

/** What a need is called: its text, or its kind when a file gives none. A
 * test print is called by its model, then what it checks. */
export function needText(n: Need): string {
  if (!isTest(n)) return n.text || `${n.kind} need`;
  const name = `Test print: ${pieceName(n) || "no model named"}${n.piece === null ? " (its file is gone)" : ""}`;
  return n.text ? `${name} — ${n.text}` : name;
}

const unmet = (needs: readonly Need[], where: Held["where"]): Held[] => needs.filter((n) => !n.done).map((need) => ({ need, where }));

const ofNode = (n: Node): Held[] => unmet(n.needs, { kind: n.group ? "group" : "project", id: n.id ?? "", name: n.name });

/** The unmet needs set on a model itself; none while it is not live. */
export function ownNeeds(tree: Tree, m: Model): Held[] {
  return m.archived || nodeFor(tree, m.group).gone ? [] : unmet(m.needs ?? [], { kind: "model", id: m.path, name: m.name });
}

/** The unmet needs `node` inherits: those of the groups above it, nearest
 * first, then the project's. */
export function inherited(node: Node): Held[] {
  return node.gone ? [] : pathTo(node).slice(0, -1).reverse().flatMap(ofNode);
}

const above = (tree: Tree, m: Model): Held[] => {
  const at = nodeFor(tree, m.group);
  return m.archived || at.gone ? [] : [...ofNode(at), ...inherited(at)];
};

/** Leaves out the test needs, for a model that is a test itself. */
const forPiece = (m: Model, held: Held[]): Held[] => (m.testPiece ? held.filter((h) => !isTest(h.need)) : held);

/** The unmet needs a model inherits: its group's, and what that inherits. */
export const inheritedByModel = (tree: Tree, m: Model): Held[] => forPiece(m, above(tree, m));

/** Every unmet need holding a model: its own, then what it inherits. */
export const holding = (tree: Tree, m: Model): Held[] => forPiece(m, [...ownNeeds(tree, m), ...above(tree, m)]);

/** The unmet needs on `node` and everything live below it, its own first. */
export function needsBelow(node: Node, tree: Tree, skip: (n: Node) => boolean = () => false): Held[] {
  if (node.gone || skip(node)) return [];
  return [...ofNode(node), ...node.files.flatMap((m) => ownNeeds(tree, m)), ...node.children.flatMap((c) => needsBelow(c, tree, skip))];
}

const counted = (tree: Tree): Held[] => needsBelow(tree.root, tree, (n) => n.group?.state === "superseded");

/** What a project's card shows. */
export const projectNeeds = (p: Project): Held[] => counted(buildTree(p));

/** Whether a project is ready to print (see the module header). */
export function isReady(p: Project): boolean {
  if (p.tree.archived || p.tree.error || p.status === "done" || p.status === "shelved") return false;
  const tree = buildTree(p);
  const untested = new Set(counted(tree).flatMap((h) => (isTest(h.need) ? [h.need.model] : [])));
  return p.models.some((m) => {
    const at = nodeFor(tree, m.group);
    return isPrintable(m) && !m.archived && !at.gone && !superseded(at) && !untested.has(m.path) && ownNeeds(tree, m).length + above(tree, m).length === 0;
  });
}

/** What adding `models` (stems) to the queue should warn of: how many of
 * them are held, and each need holding any of them, once. `null` when
 * nothing holds them. A model in no project has no needs. */
export interface QueueWarning {
  added: number;
  held: number;
  needs: Held[];
}

export function queueWarning(projects: readonly Project[], models: readonly string[]): QueueWarning | null {
  const needs = new Map<string, Held>();
  let held = 0;
  for (const p of projects) {
    const mine = p.models.filter((m) => models.includes(m.path));
    if (mine.length === 0) continue;
    const tree = buildTree(p);
    for (const m of mine) {
      const by = holding(tree, m);
      if (by.length > 0) held++;
      for (const h of by) needs.set(`${p.id}|${heldKey(h)}`, h);
    }
  }
  return held === 0 ? null : { added: models.length, held, needs: [...needs.values()] };
}

/** Unique within a project: ids are only unique where a need sits. */
export const heldKey = (h: Held): string => `${h.where.kind}|${h.where.id}|${h.need.id}`;
