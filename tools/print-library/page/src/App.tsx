// The print library's one screen (#926): the header over the project grid.
// The order is kept in the URL (`?order=recent`), so a link opens the page
// in the order it was shared in.
import { useEffect, useState } from "react";
import { Header } from "./Header";
import { fetchProjects, type Project } from "./library";
import { isOrder, type Order } from "./order";
import { Shelf } from "./Shelf";
import { applyTheme, initialTheme, type Theme } from "./theme";

function orderFromUrl(): Order {
  const v = new URLSearchParams(location.search).get("order");
  return isOrder(v) ? v : "nearest";
}

export function App() {
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [order, setOrder] = useState<Order>(orderFromUrl);
  const [theme, setTheme] = useState<Theme>(initialTheme);

  useEffect(() => {
    fetchProjects().then(setProjects, (e: Error) => setError(e.message));
  }, []);
  useEffect(() => applyTheme(theme, false), [theme]);

  const chooseOrder = (o: Order) => {
    setOrder(o);
    const url = new URL(location.href);
    url.searchParams.set("order", o);
    history.replaceState(null, "", url);
  };
  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    applyTheme(next, true);
    setTheme(next);
  };

  return (
    <div className="screen">
      <Header
        projects={projects?.length ?? null}
        models={projects ? projects.reduce((n, p) => n + p.counts.models, 0) : null}
        theme={theme}
        onTheme={toggleTheme}
      />
      <main className="main">
        {error ? (
          <p className="empty">Could not read the notebook — {error}.</p>
        ) : projects === null ? (
          <p className="hb-meta">Reading the notebook</p>
        ) : (
          <Shelf projects={projects} order={order} onOrder={chooseOrder} now={Date.now()} />
        )}
      </main>
    </div>
  );
}
