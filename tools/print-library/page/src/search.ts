// Search (#928): what the header's search card finds, by name only. A
// project matches on its title, description and tags; a group or a model on its name;
// a note on its title or file name. Every word typed must appear, in any
// order, case ignored. Hits that match by name (a project's title, a
// model's name, a note's title or file) come first, projects, then models,
// then notes, each in the scan's order; projects that match only on their
// description or tags follow them, so Enter opens what was named. Each hit
// says where it lives: a model its
// project (or its loose folder), a note its path. Document text is never
// searched. Since #929 a group matches on its name, after the projects and
// before the models, and says where it lives: its project, then the groups
// above it.
//
// The `/` hotkey follows hummingbird's Recall (client/web's
// `shell/recall-hotkey.ts`): a plain `/`, never while a field has focus.
import type { Library } from "./library";

export type HitKind = "project" | "group" | "model" | "note";

export interface Hit {
  kind: HitKind;
  title: string;
  /** Where it lives, as the row says it. */
  where: string;
  /** What opening it needs: a project's id, a group's id, a model's path, a note's path. */
  target: string;
  /** The project a group or model belongs to; `null` for a loose model, a project or a note. */
  project: string | null;
  /** A group's kind (design, part, ...), which its row shows in place of `group`. */
  groupKind?: string;
}

export function searchLibrary(library: Library, query: string): Hit[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const has = (text: string) => {
    const t = text.toLowerCase();
    return words.every((w) => t.includes(w));
  };
  const projects: Hit[] = [];
  const groups: Hit[] = [];
  const models: Hit[] = [];
  const notes: Hit[] = [];
  const described: Hit[] = [];
  for (const p of library.projects) {
    const hit: Hit = { kind: "project", title: p.title, where: p.path, target: p.id, project: null };
    if (has(p.title)) projects.push(hit);
    else if (has(`${p.title} ${p.description} ${p.tags.join(" ")}`)) described.push(hit);
    const byId = new Map(p.tree.groups.map((g) => [g.id, g]));
    for (const g of p.tree.groups) {
      if (!has(g.name)) continue;
      const above: string[] = [];
      for (let up = g.parent ? byId.get(g.parent) : undefined; up && above.length < byId.size; up = up.parent ? byId.get(up.parent) : undefined) above.unshift(up.name);
      groups.push({ kind: "group", title: g.name, where: [p.title, ...above].join(" › "), target: g.id, project: p.id, groupKind: g.kind });
    }
    for (const m of p.models) {
      if (has(m.name)) models.push({ kind: "model", title: m.name, where: p.title, target: m.path, project: p.id });
    }
  }
  for (const f of library.loose) {
    for (const m of f.models) {
      if (has(m.name)) models.push({ kind: "model", title: m.name, where: f.path, target: m.path, project: null });
    }
  }
  for (const n of library.notes) {
    const file = n.path.slice(n.path.lastIndexOf("/") + 1);
    if (has(`${n.title} ${file}`)) notes.push({ kind: "note", title: n.title, where: n.path, target: n.path, project: null });
  }
  return [...projects, ...groups, ...models, ...notes, ...described];
}

export interface HotkeyInput {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  /** Whether the event's target takes typing: an input, textarea, select or contenteditable. */
  targetIsEditable: boolean;
  isComposing: boolean;
}

export function isSearchHotkey(e: HotkeyInput): boolean {
  return e.key === "/" && !e.isComposing && !e.ctrlKey && !e.metaKey && !e.altKey && !e.targetIsEditable;
}

/** Whether `target` takes typing, for [`isSearchHotkey`]. */
export function isEditable(target: EventTarget | null): boolean {
  if (!target || typeof (target as HTMLElement).tagName !== "string") return false;
  const el = target as HTMLElement;
  return /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) || el.isContentEditable;
}
