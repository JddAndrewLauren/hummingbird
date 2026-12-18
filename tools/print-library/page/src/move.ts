// Moving a group or a model (#930): what can go where, and the places the
// Move picker offers. Pure, so the picker, the drag targets and the tests
// all read one rule. The service decides again and refuses what breaks it
// (`../../service/src/moves.rs`); nothing here moves a file on disk.
//
// A group cannot go into itself or anything below it, and nothing is
// offered the place it already is. A project whose `library.yaml` cannot be
// read is never a destination (the service refuses every write to it).
// The picker lists every place in every project, the thing's own project
// first, each project's top level and then its groups in outline order.
// A wanted model moves as a model does. A model in a loose folder belongs
// to no project (`project` null), so every project's places are offered.
import type { Library, Model, Project, Wanted } from "./library";
import { buildTree, descend, pathTo, type Node, type Tree } from "./tree";

/**
 * What is being moved, the project it is in now, and `revision`: that
 * project's `library.yaml` revision **when the move began** (the picker
 * opened, the drag started). The move is sent against it, never against a
 * revision refetched since (#935's live refresh), so an outside edit landing
 * meanwhile makes the service refuse the move instead of writing over it.
 */
export type Thing =
  | { kind: "group"; project: string; revision: string; id: string; name: string }
  | { kind: "model"; project: string | null; revision: string | null; path: string; name: string; group: string | null }
  | { kind: "wanted"; project: string; revision: string; id: string; name: string; group: string | null };

export const groupThing = (project: Project, node: Node): Thing => ({ kind: "group", project: project.id, revision: project.tree.revision, id: node.id!, name: node.name });
export const modelThing = (project: Project, m: Model): Thing => ({ kind: "model", project: project.id, revision: project.tree.revision, path: m.path, name: m.name, group: m.group });
export const wantedThing = (project: Project, w: Wanted): Thing => ({ kind: "wanted", project: project.id, revision: project.tree.revision, id: w.id, name: w.name, group: w.group });
/** A model in a loose folder: in no project. */
export const looseThing = (m: Model): Thing => ({ kind: "model", project: null, revision: null, path: m.path, name: m.name, group: null });

/** Whether `thing` may move to `dest` (a node of `tree`, `project`'s). */
export function canMove(thing: Thing, project: Project, tree: Tree, dest: Node): boolean {
  if (project.tree.error) return false;
  if (thing.project !== project.id) return true;
  if (thing.kind !== "group") return (thing.group ?? null) !== dest.id;
  const self = tree.byId.get(thing.id);
  if (!self) return false;
  if (pathTo(dest).includes(self)) return false;
  return (self.parent ?? tree.root) !== dest;
}

/** One place the picker offers. */
export interface Place {
  project: Project;
  /** The group, or `null` for the project's top level. */
  group: string | null;
  name: string;
  /** Its kind, or `project` for a top level. */
  kind: string;
  /** Depth below the project's top level, which is 0. */
  depth: number;
  /** The names from the project down to it, both included. */
  path: string[];
}

/** Every place `thing` can go whose names hold every word of `query`. */
export function destinations(library: Library, thing: Thing, query = ""): Place[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const own = library.projects.filter((p) => p.id === thing.project);
  const out: Place[] = [];
  for (const project of [...own, ...library.projects.filter((p) => p.id !== thing.project)]) {
    if (project.tree.error) continue;
    const tree = buildTree(project);
    for (const [node, depth] of descend(tree.root)) {
      if (!canMove(thing, project, tree, node)) continue;
      const path = pathTo(node).map((n) => n.name);
      const text = path.join(" ").toLowerCase();
      if (!words.every((w) => text.includes(w))) continue;
      out.push({ project, group: node.id, name: node.name, kind: node.kind === "root" ? "project" : node.kind, depth, path });
    }
  }
  return out;
}

/** Where `thing` is now, as the picker says it: `Herb planter › Self-watering`. */
export function whereNow(library: Library, thing: Thing): string {
  if (thing.project === null) return `a loose folder, ${thing.kind === "model" ? thing.path.slice(0, Math.max(0, thing.path.lastIndexOf("/"))) : ""}`;
  const project = library.projects.find((p) => p.id === thing.project);
  if (!project) return thing.project;
  const tree = buildTree(project);
  const at = thing.kind === "group" ? tree.byId.get(thing.id)?.parent : thing.group ? tree.byId.get(thing.group) : tree.root;
  return pathTo(at ?? tree.root)
    .map((n) => n.name)
    .join(" › ");
}
