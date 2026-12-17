// The print library's one screen (#926): the header over the project grid,
// or (#927) over one project's models, with the viewer sheet over either.
// Where the page is lives in the URL (`route.ts`): opening a project or a
// model pushes a history entry, so the browser's back button, the wordmark
// and the breadcrumb all return; the order is kept there too (`?order=`).
// Closing the viewer goes back to the entry beneath it, so the page under
// the sheet is exactly where it was.
//
// Outside edits redraw the page in place (#935, `live.ts`): each change
// notice refetches the scan and replaces `library` and nothing else, so the
// route, scroll, open sheets and anything being typed stay where they are.
import { useCallback, useEffect, useState } from "react";
import { count } from "./format";
import { Header } from "./Header";
import { findModel, type Library, type Model, type Project } from "./library";
import { createRefresher, fetchScanText, watchChanges } from "./live";
import { isOrder, type Order } from "./order";
import { ProjectPage } from "./ProjectPage";
import { parseRoute, routeHref, type Route } from "./route";
import { Shelf } from "./Shelf";
import { applyTheme, initialTheme, type Theme } from "./theme";
import { Viewer } from "./Viewer";

function orderFromUrl(): Order {
  const v = new URLSearchParams(location.search).get("order");
  return isOrder(v) ? v : "nearest";
}

/** Set on history entries this page pushed, so closing can go back. */
const PUSHED = "print-library";

export function App() {
  const [library, setLibrary] = useState<Library | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [order, setOrder] = useState<Order>(orderFromUrl);
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [route, setRoute] = useState<Route>(() => parseRoute(location.search));

  useEffect(() => {
    const refresh = createRefresher(
      fetchScanText,
      (text) => {
        setLibrary(JSON.parse(text) as Library);
        setError(null);
      },
      (e) => setError(e.message),
    );
    void refresh();
    return watchChanges(() => void refresh());
  }, []);
  useEffect(() => applyTheme(theme, false), [theme]);
  useEffect(() => {
    const pop = () => setRoute(parseRoute(location.search));
    addEventListener("popstate", pop);
    return () => removeEventListener("popstate", pop);
  }, []);

  const href = useCallback((to: Route) => routeHref(location.href, to), []);
  const go = useCallback(
    (to: Route) => {
      history.pushState(PUSHED, "", href(to));
      setRoute(to);
      if (!to.model) scrollTo(0, 0);
    },
    [href],
  );
  const home = useCallback(() => go({ project: null, model: null }), [go]);
  const closeModel = useCallback(() => {
    if (history.state === PUSHED) history.back();
    else {
      const to = { ...route, model: null };
      history.replaceState(null, "", href(to));
      setRoute(to);
    }
  }, [route, href]);

  const chooseOrder = (o: Order) => {
    setOrder(o);
    const url = new URL(location.href);
    url.searchParams.set("order", o);
    history.replaceState(history.state, "", url);
  };
  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    applyTheme(next, true);
    setTheme(next);
  };

  const project: Project | null = (library && route.project && library.projects.find((p) => p.id === route.project)) || null;
  const found = library && route.model ? findModel(library, route.model) : null;
  const openModel = (m: Model) => go({ project: route.project, model: m.path });
  const modelHref = (m: Model) => href({ project: route.project, model: m.path });
  const homeHref = href({ project: null, model: null });

  const totalModels = library
    ? library.projects.reduce((n, p) => n + p.models.length, 0) + library.loose.reduce((n, f) => n + f.models.length, 0)
    : 0;
  const badge = !library
    ? null
    : project
      ? count(project.models.length, "model")
      : `${count(library.projects.length, "project")} · ${count(totalModels, "model")}`;

  return (
    <div className="screen">
      <Header title={project ? project.title : "Projects"} badge={badge} homeHref={homeHref} onHome={home} theme={theme} onTheme={toggleTheme} />
      <main className="main">
        {error ? (
          <p className="empty">Could not read the notebook — {error}.</p>
        ) : library === null ? (
          <p className="hb-meta">Reading the notebook</p>
        ) : route.project && !project ? (
          <p className="empty">
            No project named “{route.project}” in the notebook.{" "}
            <a
              href={homeHref}
              onClick={(e) => {
                e.preventDefault();
                home();
              }}
            >
              All projects
            </a>
          </p>
        ) : project ? (
          <ProjectPage project={project} homeHref={homeHref} onHome={home} modelHref={modelHref} onModel={openModel} />
        ) : (
          <Shelf
            projects={library.projects}
            loose={library.loose}
            order={order}
            onOrder={chooseOrder}
            now={Date.now()}
            projectHref={(p) => href({ project: p.id, model: null })}
            onProject={(p) => go({ project: p.id, model: null })}
            modelHref={modelHref}
            onModel={openModel}
          />
        )}
      </main>
      {found && <Viewer model={found.model} project={found.project} now={Date.now()} onClose={closeModel} />}
    </div>
  );
}
