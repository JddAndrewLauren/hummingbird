// Test prints (#955), decided here and only here: where a test stands, which
// printed rows still wait for a verdict on it, and which models are tests.
// A test print is a need of kind `test` naming a model by its stem
// (`../../service/src/needs.rs`); what it holds up is `needs.ts`'s.
//
// - **Where it stands** (`stageOf`) is read from the queue, never kept:
//   passed, else a printed row waiting for a verdict, else printing, else
//   queued, else to print. Printed alone meets nothing.
// - **A verdict is about prints.** The service gives each printed row a
//   `print` id, and failing a test remembers the ids it judged (`failed`), so
//   those rows stop asking and a later print asks (`waits`).
// - **The model is found by its stem**, in whatever project (or loose
//   folder) it is now: `joinTests` fills in `piece` when the page reads the
//   library, `null` when its file is gone, and marks every model a live test
//   names (`testPiece`), which no test need holds (`needs.ts`).
import type { FlagTarget } from "./api";
import type { Library, Model, Need, Project } from "./library";
import { isPrintable, type Row } from "./queue";
import { buildTree, nodeFor, type Tree } from "./tree";

export const isTest = (n: Need): boolean => n.kind === "test";

export type Stage = "passed" | "verdict" | "printing" | "queued" | "to print";

/** Whether `row` is a print of the test's model with no verdict on it yet. */
export const waits = (n: Need, row: Row): boolean => isTest(n) && !n.done && row.model === n.model && row.state === "printed" && !(row.print && n.failed?.includes(row.print));

export function stageOf(n: Need, rows: readonly Row[]): Stage {
  if (n.done) return "passed";
  if (rows.some((r) => waits(n, r))) return "verdict";
  const open = rows.filter((r) => r.model === n.model && r.state !== "printed");
  if (open.some((r) => r.state === "printing")) return "printing";
  return open.length > 0 ? "queued" : "to print";
}

/** The test's model by name: the model's own, else its stem's last part. */
export const pieceName = (n: Need): string => n.piece?.name ?? n.model?.slice(n.model.lastIndexOf("/") + 1) ?? "";

/** A test need, and where it is set. */
export interface SetTest {
  project: Project;
  target: FlagTarget;
  need: Need;
}

/** Every test need that counts: none on or inside something archived. */
export function liveTests(library: Library): SetTest[] {
  return library.projects.flatMap((project) => {
    if (!hasTests(project)) return [];
    const tree = buildTree(project, true);
    const on = (needs: readonly Need[] | undefined, target: FlagTarget, gone: boolean) => (gone ? [] : (needs ?? []).filter(isTest).map((need) => ({ project, target, need })));
    return [
      ...on(project.tree.needs, {}, tree.root.gone),
      ...project.tree.groups.flatMap((g) => on(g.needs, { group: g.id }, nodeFor(tree, g.id).gone)),
      ...project.models.flatMap((m) => on(m.needs, { model: m.path }, !!m.archived || nodeFor(tree, m.group).gone)),
    ];
  });
}

const some = (needs?: readonly Need[]) => !!needs?.some(isTest);
const hasTests = (p: Project) => some(p.tree.needs) || p.tree.groups.some((g) => some(g.needs)) || p.models.some((m) => some(m.needs));

/** The library with every test need's model found, and every model a live
 * test names marked. A project neither touches is the same object. */
export function joinTests(library: Library): Library {
  if (!library.projects.some(hasTests)) return library;
  const models = new Map<string, Model>();
  for (const m of [...library.projects.flatMap((p) => p.models), ...library.loose.flatMap((f) => f.models)]) if (!models.has(m.path)) models.set(m.path, m);
  const pieces = new Set(liveTests(library).map((t) => t.need.model));
  const on = <T extends { needs?: Need[] }>(x: T): T => (some(x.needs) ? { ...x, needs: x.needs!.map((n) => (isTest(n) ? { ...n, piece: models.get(n.model ?? "") ?? null } : n)) } : x);
  const projects = library.projects.map((p) => {
    if (!hasTests(p) && !p.models.some((m) => pieces.has(m.path))) return p;
    return { ...p, tree: { ...on(p.tree), groups: p.tree.groups.map(on) }, models: p.models.map((m) => (pieces.has(m.path) ? { ...on(m), testPiece: true } : on(m))) };
  });
  return { ...library, projects };
}

/** The models a new test print can name: the project's printable ones, none
 * archived, and not the model the need would sit on (`self`). */
export function testable(tree: Tree, p: Project, self?: string): { path: string; label: string }[] {
  return p.models.flatMap((m) => {
    const at = nodeFor(tree, m.group);
    return isPrintable(m) && !m.archived && !at.gone && m.path !== self ? [{ path: m.path, label: at.id === null ? m.name : `${m.name} — ${at.name}` }] : [];
  });
}
