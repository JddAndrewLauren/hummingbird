// Star and archive (#932), decided here and only here. The flags live in
// each project's `library.yaml` (the project's own, each group's, each
// model entry's; see `../../service/src/groups.rs`), and the scan returns
// archived things marked, never dropped.
//
// - **Starred** things come first: projects on the front page in every
//   order (`order.ts`), groups and files among their siblings except
//   iterations, which keep their order (`tree.ts`), and search's hits
//   (`search.ts`). The front page's Starred row lists starred groups and
//   models from every live project (`starredThings`).
// - **Archived** things are hidden: from the grid, the outline, search and
//   every count. Archiving a group hides everything inside it; archiving a
//   project hides it and all it holds. A page that has archived things
//   says how many (`archivedIn`, `archivedProjects`) and can show them,
//   dimmed, each offering Unarchive.
import type { Group, Library, Model, Project } from "./library";

/** Every group that is archived or inside an archived group, by id. */
export function goneGroups(p: Project): Set<string> {
  const byId = new Map(p.tree.groups.map((g) => [g.id, g]));
  const out = new Set<string>();
  for (const g of p.tree.groups) {
    let at: Group | undefined = g;
    for (let steps = 0; at && steps <= byId.size; steps++) {
      if (at.archived) {
        out.add(g.id);
        break;
      }
      at = at.parent ? byId.get(at.parent) : undefined;
    }
  }
  return out;
}

/** Whether a model is hidden: archived itself, or inside an archived group. */
export function modelGone(m: { archived?: boolean; group: string | null }, gone: ReadonlySet<string>): boolean {
  return !!m.archived || (m.group !== null && gone.has(m.group));
}

/** A project's models that are live, in the scan's order. */
export function liveModels(p: Project): Model[] {
  const gone = goneGroups(p);
  return p.models.filter((m) => !modelGone(m, gone));
}

/** How many things inside a project are archived: groups, models and
 * missing entries flagged themselves (what is inside them is not counted
 * again). */
export function archivedIn(p: Project): number {
  return p.tree.groups.filter((g) => g.archived).length + p.models.filter((m) => m.archived).length + p.tree.missing.filter((m) => m.archived).length;
}

/** How many projects are archived. */
export function archivedProjects(projects: readonly Project[]): number {
  return projects.filter((p) => p.tree.archived).length;
}

/** One entry in the front page's Starred row. */
export interface StarredThing {
  kind: "group" | "model";
  name: string;
  project: Project;
  /** A group's id, or a model's path. */
  target: string;
  /** The group it opens in: the group itself, or the model's group. */
  group: string | null;
  /** A group's kind, for its glyph. */
  groupKind?: string;
}

/** Starred groups and models from every live project, live themselves:
 * projects in the scan's order, groups before models, each in file order. */
export function starredThings(library: Library): StarredThing[] {
  const out: StarredThing[] = [];
  for (const p of library.projects) {
    if (p.tree.archived) continue;
    const gone = goneGroups(p);
    for (const g of p.tree.groups) {
      if (g.starred && !gone.has(g.id)) out.push({ kind: "group", name: g.name, project: p, target: g.id, group: g.id, groupKind: g.kind });
    }
    for (const m of p.models) {
      if (m.starred && !modelGone(m, gone)) out.push({ kind: "model", name: m.name, project: p, target: m.path, group: m.group });
    }
  }
  return out;
}

/** Starred first, the rest in their order: a stable partition. */
export function starredFirst<T>(xs: readonly T[], starred: (x: T) => boolean): T[] {
  return [...xs.filter(starred), ...xs.filter((x) => !starred(x))];
}
