// Where the page is, kept in the URL so a link, a reload and the browser's
// back button all land in the same place (#927): `?project=<id>` opens a
// project, `&group=<id>` one of its groups (#929), `&model=<path>` opens a
// model's viewer over whatever is beneath it (a project, or the front page
// for a loose model), `&doc=<path>` opens a document in the reader over the
// same (#928), and `?order=` stays the front page's order (#926).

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
