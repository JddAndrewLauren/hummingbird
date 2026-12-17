// Where the page is, kept in the URL so a link, a reload and the browser's
// back button all land in the same place (#927): `?project=<id>` opens a
// project, `&model=<path>` opens a model's viewer over whatever is beneath
// it (a project, or the front page for a loose model), and `?order=` stays
// the front page's order (#926).

export interface Route {
  project: string | null;
  model: string | null;
}

export function parseRoute(search: string): Route {
  const q = new URLSearchParams(search);
  return { project: q.get("project") || null, model: q.get("model") || null };
}

/** The URL for `route`, keeping every other parameter of `current`. */
export function routeHref(current: string, route: Route): string {
  const url = new URL(current);
  for (const key of ["project", "model"] as const) {
    const value = route[key];
    if (value) url.searchParams.set(key, value);
    else url.searchParams.delete(key);
  }
  return url.pathname + url.search;
}
