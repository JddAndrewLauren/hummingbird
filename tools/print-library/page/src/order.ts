// The front page's three orders (#926), decided here and only here.
//
// - **Nearest the printer**: by status, `printing` first and `shelved` last
//   (`NEAREST_THE_PRINTER`); a missing or unknown status sits with `idea`.
//   Ties go to the project with more in it.
// - **Most in it**: by `weight`, the project's models, sources, log entries
//   and links, plus a point per hundred words of write-up.
// - **Recent**: by `changed`, newest first; a project with no history last.
//
// Every order ends on the title, so the same scan always draws the same grid.
// A starred project (#932) comes first in every order.
import type { Project } from "./library";

export type Order = "nearest" | "most" | "recent";

export const ORDERS: { id: Order; label: string }[] = [
  { id: "nearest", label: "Nearest the printer" },
  { id: "most", label: "Most in it" },
  { id: "recent", label: "Recent" },
];

/** The write-up's status vocabulary, nearest the printer first. */
export const NEAREST_THE_PRINTER = ["printing", "designing", "researching", "idea", "done", "shelved"] as const;

export function isOrder(value: string | null): value is Order {
  return ORDERS.some((o) => o.id === value);
}

export function statusRank(status: string | null): number {
  const i = NEAREST_THE_PRINTER.indexOf((status ?? "") as (typeof NEAREST_THE_PRINTER)[number]);
  return i >= 0 ? i : NEAREST_THE_PRINTER.indexOf("idea");
}

export function weight(p: Project): number {
  const c = p.counts;
  return c.models + c.sources + c.log + c.links + p.words / 100;
}

export function sortProjects(projects: readonly Project[], order: Order): Project[] {
  const byTitle = (a: Project, b: Project) => a.title.localeCompare(b.title);
  const byWeight = (a: Project, b: Project) => weight(b) - weight(a);
  const cmp: (a: Project, b: Project) => number =
    order === "nearest"
      ? (a, b) => statusRank(a.status) - statusRank(b.status) || byWeight(a, b)
      : order === "most"
        ? byWeight
        : (a, b) => (b.changed ?? -Infinity) - (a.changed ?? -Infinity);
  const star = (p: Project) => (p.tree.starred ? 0 : 1);
  return [...projects].sort((a, b) => star(a) - star(b) || cmp(a, b) || byTitle(a, b));
}
