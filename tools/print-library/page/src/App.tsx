// The print library's one screen (#926): the header over the project grid,
// or (#927) over one project's models, with the viewer sheet over either.
// Where the page is lives in the URL (`route.ts`): opening a project or a
// model pushes a history entry, so the browser's back button, the wordmark
// and the breadcrumb all return; the order is kept there too (`?order=`).
// Closing the viewer goes back to the entry beneath it, so the page under
// the sheet is exactly where it was. The reader (#928) is the same: a
// document opens over the page (`&doc=`), and closing it goes back.
// Search (#928) opens from the header's button or the `/` key, and what it
// picks is opened the same ways the page's own links open things.
// Since #929 a group inside the project is in the URL too (`&group=`), and
// the page writes: New (the header's button, or `c`) and the group's
// in-place edits go through `api.ts`, and each answers the project afresh,
// which replaces the old one here, so the outline, breadcrumbs and cards
// redraw without a reload. A write refused because the file changed on
// disk reloads the library and says so. Since #932 the project, a group
// and a model are starred and archived through the same writes (`onFlag`),
// from cards, headers and the viewer; archiving the page being looked at
// steps out to its parent, unless archived things are being shown. Whether
// they are is one switch for the page, the Archived chip's. Since #930 a
// group, a model or a wanted model is moved through the Move picker (in
// search's slot) or by dragging, and a move answers each project it wrote;
// moving the page that is open (a group, or a model in the viewer) to
// another project takes the page with it. A loose model moves into a
// project from its viewer.
//
// Since #931 the write-up writes too: a project's write-up fields are edited
// on its page, the reader's Edit writes a document's markdown, and New on
// the front page starts a project. After each of those the library is read
// again; a refused one reads it again too and says so above the page.
//
// The print queue (#933) docks on the right, beside the column holding the
// header and the page; the header's button opens and closes it, kept in the
// browser. The queue is read from its own route and handed to the cards and
// the viewer through `QueueContext`; its writes answer the queue afresh, and
// one refused because `queue.yaml` changed on disk reloads it and says so.
//
// Outside edits redraw the page in place (#935, `live.ts`): each change
// notice refetches the scan and replaces `library` and nothing else, so the
// route, scroll, open sheets, the Archived switch and anything being typed
// stay where they are, stars and archive flags changed on disk are drawn
// afresh, and an open reader reads its document again. The queue is
// refetched on the same notice, so a hand edit of `queue.yaml` shows up
// too, and each queue write names the revision drawn when it was clicked.
//
// Needs (#953) are written through `treeWrite`, which runs a project's
// `library.yaml` writes one at a time (`own-writes.ts`). Queuing something
// with unmet needs adds it and then says what they are (`needs.ts`), for as
// long as they are unmet. The front page's Ready to print filter lives in
// the URL (`?ready=1`).
//
// Supplies (#954) come with the scan, and `library` here is always the scan
// joined with them (`joinSupplies`), so one change to a supply redraws every
// need, card, filter and warning at once. Their writes go through the same
// one-at-a-time rule, and one that makes a supply with its need runs in both
// files' turns.
//
// Test prints (#955) are joined to their models the same way (`joinTests`).
// Passed is a need's write; Failed also reads the queue it judges, so its
// answer brings the queue with it, and a stale one reloads both.
//
// The front page is also a board (`?view=board`, `BoardView.tsx`). A card put
// down there is a status write (the write-up's or `library.yaml`'s) and then
// its column's order (`board.yaml`), which is read only while the board is
// open.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Acts, MoveActs } from "./Acts";
import { fetchBoard, saveColumn, type Board, type Item, type Move } from "./board";
import { BoardView } from "./BoardView";
import { CommitControl } from "./CommitControl";
import { addNeed, addSupplyNeed, addTestNeed, changeNeed, changeSupply, createGroup, createWanted, failNeed, moveThing, removeNeed, setFlags, setStatus, updateGroup, WriteRefused, type FlagTarget, type GroupPatch, type Moved, type SuppliesWritten, type Written } from "./api";
import { starredThings, type StarredThing } from "./flags";
import { count } from "./format";
import { Header } from "./Header";
import { InboxSection } from "./InboxSection";
import { NewCard, type NewRequest } from "./NewCard";
import { fetchLibrary, findModel, type Library, type Model, type Project } from "./library";
import { NeedsList, QueueWarningNote, type NeedWrites } from "./NeedsList";
import { inheritedByModel, queueWarning } from "./needs";
import { BOARD, OwnWrites, SUPPLIES, writeupOf } from "./own-writes";
import { looseThing, modelThing, type Thing } from "./move";
import { MoveCard } from "./MoveCard";
import { createRefresher, fetchScanText, watchChanges } from "./live";
import { Reader } from "./Reader";
import { SearchCard } from "./SearchCard";
import { isEditable, isSearchHotkey, type Hit } from "./search";
import { isOrder, type Order } from "./order";
import { ProjectPage } from "./ProjectPage";
import { QueuePanel } from "./QueuePanel";
import { addToQueue, changeRow, clearPrinted, fetchQueue, fetchQueueText, leftToPrint, QueueContext, removeRow, type Queue, type QueueApi } from "./queue";
import { parseReady, parseRoute, parseView, readyHref, routeHref, viewHref, type Route, type View } from "./route";
import { Shelf } from "./Shelf";
import { joinSupplies, SuppliesContext, waitedFor, type Place, type SuppliesApi } from "./supplies";
import { joinTests, testable, type SetTest } from "./test-prints";
import { applyTheme, initialTheme, type Theme } from "./theme";
import { buildTree, nodeFor, pathTo, type Tree } from "./tree";
import { Viewer } from "./Viewer";
import { NewProjectCard } from "./NewProjectCard";
import { ViewSwitch } from "./ViewSwitch";
import { createProject, editField, WriteRefused as MarkdownRefused, type WriteupEdit } from "./writes";

function orderFromUrl(): Order {
  const v = new URLSearchParams(location.search).get("order");
  return isOrder(v) ? v : "nearest";
}

/** Set on history entries this page pushed, so closing can go back. */
const PUSHED = "print-library";
/** A reader entry's state: how many documents deep the reader is, so
 * closing it goes back past all of them at once. */
const DOC_ENTRY = /^print-library:doc:(\d+)$/;
const docEntry = (depth: number) => `print-library:doc:${depth}`;

/** Whether the queue's panel is open, kept in this browser. */
const QUEUE_OPEN = "print-library:queue-open";
function initialQueueOpen(): boolean {
  try {
    return localStorage.getItem(QUEUE_OPEN) !== "false";
  } catch {
    return true;
  }
}
function docDepth(): number {
  const m = typeof history.state === "string" ? DOC_ENTRY.exec(history.state) : null;
  return m ? Number(m[1]) : 0;
}

export function App() {
  /** As the service answered it; everything drawn reads `library`. */
  const [scanned, setLibrary] = useState<Library | null>(null);
  const library = useMemo(() => scanned && joinTests(joinSupplies(scanned)), [scanned]);
  const [error, setError] = useState<string | null>(null);
  const [order, setOrder] = useState<Order>(orderFromUrl);
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [route, setRoute] = useState<Route>(() => parseRoute(location.search));
  const [searching, setSearching] = useState(false);
  const [adding, setAdding] = useState(false);
  const [creating, setCreating] = useState(false);
  /** What the last write came to, when it is worth saying (#931). */
  const [notice, setNotice] = useState<string | null>(null);
  const [changes, setChanges] = useState(0);
  const [showArchived, setShowArchived] = useState(false);
  const [moving, setMoving] = useState<Thing | null>(null);
  const [queue, setQueue] = useState<Queue | null>(null);
  const [queueOpen, setQueueOpen] = useState(initialQueueOpen);
  const [queueNotice, setQueueNotice] = useState<string | null>(null);
  /** The models last added to the queue, while any of them is held (#953). */
  const [warned, setWarned] = useState<string[] | null>(null);
  const warning = useMemo(() => library && warned && queueWarning(library.projects, warned), [library, warned]);
  useEffect(() => {
    if (warned && library && !warning) setWarned(null);
  }, [warned, library, warning]);
  const [ready, setReady] = useState(() => parseReady(location.search));
  const [view, setView] = useState(() => parseView(location.search));
  const [board, setBoard] = useState<Board | null>(null);
  const own = useRef(new OwnWrites());

  /** Draws the library as just read from disk. */
  const draw = useCallback((read: Library) => {
    for (const p of read.projects) {
      own.current.saw(p.id, p.tree.revision);
      own.current.saw(writeupOf(p.id), p.revision);
    }
    if (read.supplies) own.current.saw(SUPPLIES, read.supplies.revision);
    setLibrary(read);
  }, []);
  // One refresher for the change notices (#935) and the page's own writes
  // (#931): it reads the scan, and redraws only when it changed.
  const refresh = useMemo(
    () =>
      createRefresher(
        fetchScanText,
        (text) => {
          draw(JSON.parse(text) as Library);
          setError(null);
        },
        (e) => setError(e.message),
      ),
    [],
  );
  const reload = refresh;
  useEffect(() => {
    const refreshQueue = createRefresher(
      fetchQueueText,
      (text) => setQueue(JSON.parse(text) as Queue),
      (e) => setQueueNotice(`Could not read the queue — ${e.message}.`),
    );
    void refresh();
    void refreshQueue();
    return watchChanges(() => {
      setChanges((n) => n + 1);
      void refresh();
      void refreshQueue();
    });
  }, [refresh]);
  useEffect(() => applyTheme(theme, false), [theme]);
  useEffect(() => {
    const pop = () => {
      setRoute(parseRoute(location.search));
      setReady(parseReady(location.search));
      setView(parseView(location.search));
    };
    addEventListener("popstate", pop);
    return () => removeEventListener("popstate", pop);
  }, []);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const hotkey = isSearchHotkey({
        key: e.key,
        ctrlKey: e.ctrlKey,
        metaKey: e.metaKey,
        altKey: e.altKey,
        targetIsEditable: isEditable(e.target),
        isComposing: e.isComposing,
      });
      if (!hotkey) return;
      e.preventDefault();
      setSearching(true);
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);

  const href = useCallback((to: Route) => routeHref(location.href, to), []);
  const go = useCallback(
    (to: Route, state: string = PUSHED) => {
      history.pushState(state, "", href(to));
      setRoute(to);
      if (!to.model && !to.doc) scrollTo(0, 0);
    },
    [href],
  );
  const home = useCallback(() => go({ project: null, model: null }), [go]);
  const openGroup = useCallback((group: string | null) => go({ project: route.project, group, model: null }), [go, route.project]);
  useEffect(() => setNotice(null), [route.project, route.group, route.model]);
  const closeModel = useCallback(() => {
    if (history.state === PUSHED) history.back();
    else {
      const to = { ...route, model: null };
      history.replaceState(null, "", href(to));
      setRoute(to);
    }
  }, [route, href]);
  // Closing the reader closes every document opened in it: back past each
  // entry this page pushed for one, or, with none, drop `doc` in place.
  const closeDoc = useCallback(() => {
    const depth = docDepth();
    if (depth > 0) history.go(-depth);
    else {
      const to = { ...route, doc: null };
      history.replaceState(null, "", href(to));
      setRoute(to);
    }
  }, [route, href]);
  const docHref = useCallback((path: string) => href({ project: route.project, group: route.group, model: null, doc: path }), [route.project, route.group, href]);
  const openDoc = useCallback(
    (path: string) => go({ project: route.project, group: route.group, model: null, doc: path }, docEntry(route.doc ? docDepth() + 1 : 1)),
    [route.project, route.group, route.doc, go],
  );

  /** Saves a write-up field; `drawn` settles once the page shows it. */
  const saveField = (p: Project, edit: WriteupEdit, revision: string) =>
    editField(p, revision, edit).then(
      (written) => {
        setNotice(null);
        return { revision: written.revision, drawn: reload() };
      },
      (e: Error) => {
        if (e instanceof MarkdownRefused && e.stale) {
          setNotice("Not saved — the write-up changed on disk since it was read, so nothing was written. The page now shows it as it is on disk.");
          reload();
        } else setNotice(`Not saved — ${e.message}`);
        throw e;
      },
    );
  const editWriteup = (p: Project) => (edit: WriteupEdit, revision: string) => saveField(p, edit, revision).then((done) => done.revision);
  const create = (title: string) =>
    createProject(title).then(async ({ id }) => {
      await reload();
      setCreating(false);
      setNotice(null);
      go({ project: id, model: null });
    });

  const pick = (hit: Hit) => {
    setSearching(false);
    if (hit.kind === "project") go({ project: hit.target, model: null });
    else if (hit.kind === "group") go({ project: hit.project, group: hit.target, model: null });
    else if (hit.kind === "model") {
      // The model's project goes beneath its viewer, so closing it lands there.
      if (hit.project !== route.project) go({ project: hit.project, model: null });
      go({ project: hit.project, model: hit.target });
    }
    else openDoc(hit.target);
  };

  const chooseOrder = (o: Order) => {
    setOrder(o);
    const url = new URL(location.href);
    url.searchParams.set("order", o);
    history.replaceState(history.state, "", url);
  };
  const toggleReady = () => {
    setReady(!ready);
    history.replaceState(history.state, "", readyHref(location.href, !ready));
  };
  const chooseView = (v: View) => {
    setView(v);
    history.pushState(PUSHED, "", viewHref(location.href, v));
  };
  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    applyTheme(next, true);
    setTheme(next);
  };

  const project: Project | null = (library && route.project && library.projects.find((p) => p.id === route.project)) || null;

  /** Runs a write; swaps the answer in, or reloads after a refusal. */
  const write = async <T extends Written | Moved | SuppliesWritten>(run: () => Promise<T>): Promise<T> => {
    try {
      const done = await run();
      const fresh = "projects" in done ? done.projects : "project" in done ? [done.project] : [];
      const supplies = "supplies" in done ? done.supplies : undefined;
      setLibrary((lib) => lib && { ...lib, supplies: supplies ?? lib.supplies, projects: lib.projects.map((p) => fresh.find((f) => f.id === p.id) ?? p) });
      if ("queue" in done && done.queue) setQueue(done.queue);
      setNotice(null);
      return done;
    } catch (e) {
      const stale = e instanceof WriteRefused && e.stale;
      setNotice(stale ? `Not saved — ${(e as Error).message}. Reloaded what is on disk.` : `Not saved — ${(e as Error).message}.`);
      if (stale) fetchLibrary().then(draw, () => {});
      throw e;
    }
  };
  const editGroup = async (id: string, patch: GroupPatch, revision?: string) => {
    if (project) await treeWrite(project, revision ?? project.tree.revision, (rev) => updateGroup(project, id, patch, rev));
  };
  /** Runs a write to one project's `library.yaml` after the page's own
   * earlier ones, so a save and the click that caused it both land (#953). */
  const treeWrite = async (p: Project, base: string, run: (revision: string) => Promise<Written>) => {
    await own.current.run(p.id, base, (rev) => write(() => run(rev)), (done) => done.revision);
  };
  const needWrites =
    (p: Project) =>
    (target: FlagTarget): NeedWrites => ({
      add: (text, base) => treeWrite(p, base, (rev) => addNeed(p, target, text, rev)),
      addSupply: (choice, base, suppliesBase) =>
        treeWrite(p, base, (rev) =>
          "id" in choice
            ? addSupplyNeed(p, target, choice, rev, suppliesBase)
            : own.current.run(SUPPLIES, suppliesBase, (from) => addSupplyNeed(p, target, choice, rev, from), (done) => done.supplies_revision ?? suppliesBase),
        ),
      addTest: (model, text, base) => treeWrite(p, base, (rev) => addTestNeed(p, target, model, text, rev)),
      fail: (id, base, queueBase) =>
        treeWrite(p, base, (rev) => failNeed(p, target, id, rev, queueBase)).catch((e) => {
          if (e instanceof WriteRefused && e.stale) fetchQueue().then(setQueue, () => {});
          throw e;
        }),
      change: (id, patch, base) => treeWrite(p, base, (rev) => changeNeed(p, target, id, patch, rev)),
      remove: (id, base) => treeWrite(p, base, (rev) => removeNeed(p, target, id, rev)),
    });
  const suppliesApi: SuppliesApi | null = useMemo(
    () =>
      library?.supplies
        ? {
            file: library.supplies,
            waiting: waitedFor(library),
            change: library.supplies.error
              ? undefined
              : async (id, patch, base) => {
                  await own.current.run(SUPPLIES, base, (rev) => write(() => changeSupply(id, patch, rev)), (done) => done.revision);
                },
          }
        : null,
    [library],
  );
  const placeRoute = (p: Place): Route => ({ project: p.project.id, group: p.group, model: p.model?.path ?? null });
  const openPlace = (p: Place) => {
    go({ ...placeRoute(p), model: null });
    if (p.model) go(placeRoute(p));
  };
  const add = async (r: NewRequest) => {
    if (!project) return;
    await write(() => (r.what === "group" ? createGroup(project, { name: r.name, kind: r.kind, parent: r.parent }) : createWanted(project, { name: r.name, source: r.source, group: r.group })));
    setAdding(false);
    const dest = r.what === "group" ? r.parent : r.group;
    if (dest !== (route.group ?? null)) openGroup(dest);
  };
  const tree = useMemo(() => (project ? buildTree(project, showArchived) : null), [project, showArchived]);

  /** Stars or archives (#932); archiving what is being looked at steps out of it. */
  const flag = async (p: Project, target: FlagTarget, flags: { starred?: boolean; archived?: boolean }) => {
    try {
      await write(() => setFlags(p, target, flags));
    } catch {
      return;
    }
    if (!flags.archived || showArchived) return;
    if ("model" in target) {
      if (route.model === target.model) closeModel();
    } else if ("group" in target) {
      const at = route.project === p.id ? buildTree(p, true).byId.get(route.group ?? "") : undefined;
      const above = at ? pathTo(at) : [];
      const i = above.findIndex((n) => n.id === target.group);
      if (i > 0) openGroup(above[i - 1].id);
    } else if (route.project === p.id) home();
  };
  const actsFor = (p: Project) => (
    <Acts what="project" starred={!!p.tree.starred} archived={!!p.tree.archived} onStar={(starred) => flag(p, {}, { starred })} onArchive={(archived) => flag(p, {}, { archived })} />
  );
  const starredHref = (s: StarredThing) => href({ project: s.project.id, group: s.group, model: s.kind === "model" ? s.target : null });
  const openStarred = (s: StarredThing) => {
    go({ project: s.project.id, group: s.group, model: null });
    if (s.kind === "model") go({ project: s.project.id, group: s.group, model: s.target });
  };
  /** Moves `thing` to `group` (`null`: the top level) in project `toId`. */
  const move = async (thing: Thing, toId: string, group: string | null) => {
    setMoving(null);
    const to = library?.projects.find((p) => p.id === toId);
    if (!to) return;
    let done: Moved;
    try {
      done = await write(() => moveThing(thing, to, group));
    } catch {
      return;
    }
    if (toId === thing.project) return;
    // The page that is open went to another project: follow it there.
    const follow = (r: Route, state: unknown) => {
      history.replaceState(state, "", href(r));
      setRoute(r);
    };
    if (thing.kind === "model" && route.model === thing.path) follow({ project: toId, group, model: thing.path }, null);
    else if (thing.kind === "group" && route.project === thing.project && route.group && done.ids[route.group]) follow({ project: toId, group: done.ids[route.group], model: null }, history.state);
  };

  useEffect(() => {
    if (view !== "board") return;
    let live = true;
    const take = (b: Board) => {
      if (!live) return;
      own.current.saw(BOARD, b.revision);
      setBoard(b);
    };
    fetchBoard().then(take, (e: Error) => take({ revision: "", error: e.message, columns: {} }));
    return () => {
      live = false;
    };
  }, [view, changes]);
  /** The board's moves, saved one after another: a later one is told from
   * what an earlier one leaves, and their orders land in the order made. A
   * move made while an earlier one was in flight (`before`) was drawn as if
   * that were saved; if it is refused, a move of the same card goes back with
   * it, and another card's keeps it out of the column it never reached. */
  const boardMoves = useRef<{ tail: Promise<unknown>; flying: { key: string; refused: boolean }[] }>({ tail: Promise.resolve(), flying: [] });
  const moveCard = (item: Item, move: Move): Promise<void> => {
    const q = boardMoves.current;
    const before = q.flying;
    const mine = { key: move.key, refused: false };
    q.flying = [...before, mine];
    const done = q.tail.then(() => {
      const back = new Set(before.filter((m) => m.refused).map((m) => m.key));
      if (back.has(move.key)) throw new Error("the move before it was refused");
      return saveMove(item, { ...move, cards: move.cards.filter((k) => !back.has(k)) });
    });
    q.tail = done
      .catch(() => void (mine.refused = true))
      .then(() => void (q.flying = q.flying.filter((m) => m !== mine)));
    return done;
  };
  /** Saves a card put down on the board: its status, when that changed, then
   * its column's order. Settles once both are drawn; only a refused status
   * refuses the move. */
  const saveMove = async (item: Item, { from, to, cards }: Move) => {
    const p = item.project;
    // Moved within its column, a card keeps the status it has, or has none.
    const stays = from === to;
    if (!stays && item.kind === "project") {
      const done = await own.current.run(writeupOf(p.id), p.revision, (rev) => saveField(p, { field: "status", value: to ?? "" }, rev), (d) => d.revision);
      await done.drawn;
    } else if (!stays) {
      await treeWrite(p, p.tree.revision, (rev) => setStatus(p, item.model ? { model: item.model.path } : { group: item.node.id! }, to ?? "", rev));
    }
    if (!to || !board || board.error) return;
    try {
      const done = await own.current.run(BOARD, board.revision, (rev) => saveColumn(rev, to, cards), (d) => d.revision);
      setBoard(done.board);
    } catch (e) {
      setNotice(`The card's place in its column was not saved — ${(e as Error).message}.`);
      await fetchBoard().then(setBoard, () => {});
    }
  };
  const itemRoute = (i: Item): Route => ({ project: i.kind === "model" ? null : i.project.id, group: i.kind === "group" ? i.node.id : null, model: i.model?.path ?? null });

  /** Runs a queue write; swaps the answer in, or reloads after a refusal. */
  const queueWrite = async (run: () => Promise<Queue>): Promise<void> => {
    try {
      setQueue(await run());
      setQueueNotice(null);
    } catch (e) {
      const stale = e instanceof WriteRefused && e.stale;
      setQueueNotice(stale ? `Not saved — ${(e as Error).message}. Reloaded what is on disk.` : `Not saved — ${(e as Error).message}.`);
      if (stale) fetchQueue().then(setQueue, () => {});
      throw e;
    }
  };
  const quiet = (p: Promise<void>): Promise<void> => p.catch(() => {});
  /** Adds, whatever the models need, then says what is unmet (#953). */
  const queueAdd = async (models: string[], base: string) => {
    setWarned(null);
    await queueWrite(() => addToQueue(base, models));
    setWarned(models);
  };
  /** A test print's verdict from its queue row (#955), said there if refused. */
  const verdict = async (t: SetTest, passed: boolean, base: string) => {
    const writes = needWrites(t.project)(t.target);
    const revision = t.project.tree.revision;
    try {
      await (passed ? writes.change(t.need.id, { done: true }, revision) : writes.fail(t.need.id, revision, base));
      setQueueNotice(null);
    } catch (e) {
      setQueueNotice(`Not saved — ${(e as Error).message}.`);
    }
  };
  const queueApi: QueueApi | null = queue && !queue.error ? { rows: queue.rows, revision: queue.revision, add: queueAdd } : null;
  const trees = useMemo(() => {
    const cache = new WeakMap<Project, Tree>();
    return (p: Project) => {
      let t = cache.get(p);
      if (!t) cache.set(p, (t = buildTree(p)));
      return t;
    };
  }, []);
  const toggleQueue = () => {
    const next = !queueOpen;
    setQueueOpen(next);
    try {
      localStorage.setItem(QUEUE_OPEN, String(next));
    } catch {
      /* kept for this visit only */
    }
  };
  // `c` opens New (inside a project its groups', on the front page a new
  // project's, #931), unless something is being typed.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key !== "c" || e.isComposing || e.metaKey || e.ctrlKey || e.altKey || !library || route.model || route.doc || searching) return;
      if (isEditable(e.target) || (route.project && !project)) return;
      e.preventDefault();
      if (project) setAdding(true);
      else setCreating(true);
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [library, project, route.project, route.model, route.doc, searching]);
  const found = library && route.model ? findModel(library, route.model) : null;
  const openModel = (m: Model) => go({ project: route.project, group: route.group, model: m.path });
  const modelHref = (m: Model) => href({ project: route.project, group: route.group, model: m.path });
  const homeHref = href({ project: null, model: null });
  const docTitle = (path: string) =>
    library?.notes.find((n) => n.path === path)?.title ?? library?.projects.find((p) => `${p.path}/README.md` === path)?.title ?? path;

  // Counts are of live things (#932): archived projects and models are left out.
  const liveProjects = library ? library.projects.filter((p) => !p.tree.archived) : [];
  const totalModels = library ? liveProjects.reduce((n, p) => n + p.counts.models, 0) + library.loose.reduce((n, f) => n + f.models.length, 0) : 0;
  const badge = !library
    ? null
    : project
      ? count(project.counts.models, "model")
      : `${count(liveProjects.length, "project")} · ${count(totalModels, "model")}`;

  const views = <ViewSwitch view={view} onView={chooseView} />;
  const boarding = view === "board" && !route.project;

  return (
    <QueueContext.Provider value={queueApi}>
    <SuppliesContext.Provider value={suppliesApi}>
    <div className={`screen${queueOpen ? " with-queue" : ""}`}>
      <div className={`col${boarding ? " boarding" : ""}`}>
      <Header
        title={project ? project.title : "Projects"}
        badge={badge}
        homeHref={homeHref}
        onHome={home}
        theme={theme}
        onTheme={toggleTheme}
        onSearch={() => setSearching(true)}
        onNew={project ? () => setAdding(true) : library ? () => setCreating(true) : undefined}
        queue={queue ? { open: queueOpen, left: leftToPrint(queue.rows), onToggle: toggleQueue } : undefined}
        commit={<CommitControl changes={changes} />}
      />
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
            readHref={docHref(`${project.path}/README.md`)}
            onRead={() => openDoc(`${project.path}/README.md`)}
            onEditWriteup={editWriteup(project)}
            onFlag={project.tree.error ? undefined : (target, flags) => void flag(project, target, flags)}
            showArchived={showArchived}
            onShowArchived={() => setShowArchived((v) => !v)}
            needWrites={project.tree.error ? undefined : needWrites(project)}
            onMove={(thing, dest) => void move(thing, project.id, dest)}
            onPickMove={setMoving}
          />
        ) : view === "board" ? (
          board ? (
            <BoardView projects={library.projects} order={board} hrefOf={(i) => href(itemRoute(i))} onOpen={(i) => go(itemRoute(i))} onMove={moveCard} notice={notice} views={views} />
          ) : (
            <p className="hb-meta">Reading the board</p>
          )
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
            starred={starredThings(library)}
            starredHref={starredHref}
            onStarred={openStarred}
            showArchived={showArchived}
            onShowArchived={() => setShowArchived((v) => !v)}
            ready={ready}
            onReady={toggleReady}
            actsFor={(p) => (p.tree.error ? null : actsFor(p))}
            inbox={
              <InboxSection
                changes={changes}
                projects={liveProjects}
                modelHref={(path) => href({ project: null, model: path })}
                onModel={(path) => go({ project: null, model: path })}
                onKept={reload}
              />
            }
            looseActsFor={(m) => <MoveActs what="model" onMove={() => setMoving(looseThing(m))} />}
            placeHref={(p) => href(placeRoute(p))}
            onPlace={openPlace}
            notice={notice}
            views={views}
          />
        )}
      </main>
      </div>
      {queueOpen && library && queue && (
        <QueuePanel
          library={library}
          queue={queue}
          trees={trees}
          onChange={queue.error ? undefined : (i, change, base) => quiet(queueWrite(() => changeRow(base, i, change)))}
          onRemove={queue.error ? undefined : (i, base) => quiet(queueWrite(() => removeRow(base, i)))}
          onClear={queue.error ? undefined : (base) => void quiet(queueWrite(() => clearPrinted(base)))}
          onVerdict={queue.error ? undefined : verdict}
          projectHref={(p, group) => href({ project: p.id, group, model: null })}
          onProject={(p, group) => go({ project: p.id, group, model: null })}
          onModel={openModel}
          notice={queueNotice}
        />
      )}
      {adding && project && tree && !project.tree.error && <NewCard root={tree.root} at={nodeFor(tree, route.group)} onAdd={add} onClose={() => setAdding(false)} />}
      {found && (
        <Viewer
          model={found.model}
          project={found.project}
          now={Date.now()}
          onClose={closeModel}
          notice={notice}
          needs={
            found.project && (
              <NeedsList
                key={found.model.path}
                needs={found.model.needs ?? []}
                inherited={inheritedByModel(trees(found.project), found.model)}
                revision={found.project.tree.revision}
                writes={found.project.tree.error ? undefined : needWrites(found.project)({ model: found.model.path })}
                testable={testable(trees(found.project), found.project, found.model.path)}
                onModel={openModel}
              />
            )
          }
          actions={
            found.project ? (
              found.project.tree.error ? undefined : (
                <Acts
                  what="model"
                  starred={!!found.model.starred}
                  archived={!!found.model.archived}
                  onStar={(starred) => flag(found.project!, { model: found.model.path }, { starred })}
                  onArchive={(archived) => flag(found.project!, { model: found.model.path }, { archived })}
                  onMove={() => setMoving(modelThing(found.project!, found.model))}
                />
              )
            ) : (
              <MoveActs what="model" onMove={() => setMoving(looseThing(found.model))} />
            )
          }
        />
      )}
      {warning && <QueueWarningNote warning={warning} onClose={() => setWarned(null)} />}
      {moving && library && <MoveCard library={library} thing={moving} onPick={(place) => void move(moving, place.project.id, place.group)} onClose={() => setMoving(null)} />}
      {route.doc && <Reader path={route.doc} title={docTitle(route.doc)} hrefFor={docHref} onOpen={openDoc} onClose={closeDoc} changes={changes} onWritten={reload} />}
      {creating && <NewProjectCard onCreate={create} onClose={() => setCreating(false)} />}
      {searching && <SearchCard library={library} onPick={pick} onClose={() => setSearching(false)} />}
    </div>
    </SuppliesContext.Provider>
    </QueueContext.Provider>
  );
}
