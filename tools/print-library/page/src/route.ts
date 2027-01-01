// Where the page is, kept in the URL so a link, a reload and the browser's
// back button all land in the same place (#927): `?project=<id>` opens a
// project, `&group=<id>` one of its groups (#929), `&model=<path>` opens a
// model's viewer over whatever is beneath it (a project, or the front page
// for a loose model), `&doc=<path>` opens a document in the reader over the
// same (#928), `?order=` stays the front page's order (#926), and
// `?ready=1` keeps its Ready to print filter on (#953), and `?view=board`
// draws the front page as the board (`BoardView.tsx`).

export interface Route {
  project: string | null;
  /** A group inside the project; absent or `null` is its top level. */
  group?: string | null;
  model: string | null;
  /** The document open in the reader; left out, it is closed. */
  doc?: string | null;
}

export function parseRoute(search: string): Route {
  const q = new URLSearchParams(search);
  const group = q.get("group");
  return { project: q.get("project") || null, ...(group ? { group } : {}), model: q.get("model") || null, doc: q.get("doc") || null };
}

/** Whether the front page shows only what is ready to print (#953). */
export function parseReady(search: string): boolean {
  return new URLSearchParams(search).get("ready") === "1";
}

/** The URL of `current` with the Ready to print filter on or off. */
export function readyHref(current: string, ready: boolean): string {
  const url = new URL(current);
  if (ready) url.searchParams.set("ready", "1");
  else url.searchParams.delete("ready");
  return url.pathname + url.search;
}

/** The front page's two views: the cards in a grid, or the board. */
export type View = "cards" | "board";

export function parseView(search: string): View {
  return new URLSearchParams(search).get("view") === "board" ? "board" : "cards";
}

/** The URL of `current` showing `view`. */
export function viewHref(current: string, view: View): string {
  const url = new URL(current);
  if (view === "board") url.searchParams.set("view", "board");
  else url.searchParams.delete("view");
  return url.pathname + url.search;
}

/** The URL for `route`, keeping every other parameter of `current`. */
export function routeHref(current: string, route: Route): string {
  const url = new URL(current);
  for (const key of ["project", "group", "model", "doc"] as const) {
    const value = route[key];
    if (value) url.searchParams.set(key, value);
    else url.searchParams.delete(key);
  }
  return url.pathname + url.search;
}
