// The print library's one screen (#926): the header over the project grid,
// or (#927) over one project's models, with the viewer sheet over either.
// Where the page is lives in the URL (`route.ts`): opening a project or a
// model pushes a history entry, so the browser's back button, the wordmark
// and the breadcrumb all return; the order is kept there too (`?order=`).
// Closing the viewer goes back to the entry beneath it, so the page under
// the sheet is exactly where it was. Since #929 a group inside the project
// is in the URL too (`&group=`), and the page writes: New (the header's
// button, or `c`) and the group's in-place edits go through `api.ts`, and
// each answers the project afresh, which replaces the old one here, so the
// outline, breadcrumbs and cards redraw without a reload. A write refused
// because the file changed on disk reloads the library and says so.
import { useCallback, useEffect, useMemo, useState } from "react";
import { createGroup, createWanted, updateGroup, WriteRefused, type GroupPatch, type Written } from "./api";
import { count } from "./format";
import { Header } from "./Header";
import { NewCard, type NewRequest } from "./NewCard";
import { fetchLibrary, findModel, type Library, type Model, type Project } from "./library";
import { isOrder, type Order } from "./order";
import { ProjectPage } from "./ProjectPage";
import { parseRoute, routeHref, type Route } from "./route";
import { Shelf } from "./Shelf";
import { applyTheme, initialTheme, type Theme } from "./theme";
import { buildTree, nodeFor } from "./tree";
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
  const [adding, setAdding] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    fetchLibrary().then(setLibrary, (e: Error) => setError(e.message));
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
  const openGroup = useCallback((group: string | null) => go({ project: route.project, group, model: null }), [go, route.project]);
  useEffect(() => setNotice(null), [route.project, route.group]);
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

  /** Runs a write; swaps the answer in, or reloads after a refusal. */
  const write = async (run: () => Promise<Written>): Promise<Written> => {
    try {
      const done = await run();
      setLibrary((lib) => lib && { ...lib, projects: lib.projects.map((p) => (p.id === done.project.id ? done.project : p)) });
      setNotice(null);
      return done;
    } catch (e) {
      const stale = e instanceof WriteRefused && e.stale;
      setNotice(stale ? `Not saved — ${(e as Error).message}. Reloaded what is on disk.` : `Not saved — ${(e as Error).message}.`);
      if (stale) fetchLibrary().then(setLibrary, () => {});
      throw e;
    }
  };
  const editGroup = async (id: string, patch: GroupPatch) => {
    if (project) await write(() => updateGroup(project, id, patch));
  };
  const add = async (r: NewRequest) => {
    if (!project) return;
    await write(() => (r.what === "group" ? createGroup(project, { name: r.name, kind: r.kind, parent: r.parent }) : createWanted(project, { name: r.name, source: r.source, group: r.group })));
    setAdding(false);
    const dest = r.what === "group" ? r.parent : r.group;
    if (dest !== (route.group ?? null)) openGroup(dest);
  };
  const tree = useMemo(() => (project ? buildTree(project) : null), [project]);

  // `c` opens New inside a project, unless something is being typed.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "c" || e.metaKey || e.ctrlKey || e.altKey || !project || route.model) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName))) return;
      e.preventDefault();
      setAdding(true);
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [project, route.model]);
  const found = library && route.model ? findModel(library, route.model) : null;
  const openModel = (m: Model) => go({ project: route.project, group: route.group, model: m.path });
  const modelHref = (m: Model) => href({ project: route.project, group: route.group, model: m.path });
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
      <Header title={project ? project.title : "Projects"} badge={badge} homeHref={homeHref} onHome={home} theme={theme} onTheme={toggleTheme} onNew={project ? () => setAdding(true) : undefined} />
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
          <ProjectPage
            project={project}
            homeHref={homeHref}
            onHome={home}
            modelHref={modelHref}
            onModel={openModel}
            group={route.group}
            groupHref={(group) => href({ project: project.id, group, model: null })}
            onGroup={openGroup}
            onEdit={project.tree.error ? undefined : editGroup}
            notice={notice}
          />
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
      {adding && project && tree && !project.tree.error && <NewCard root={tree.root} at={nodeFor(tree, route.group)} onAdd={add} onClose={() => setAdding(false)} />}
      {found && <Viewer model={found.model} project={found.project} now={Date.now()} onClose={closeModel} />}
    </div>
  );
}
