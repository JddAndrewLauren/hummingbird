// @vitest-environment happy-dom
//
// The board on the whole page, over a stand-in service that refuses a stale
// revision of any of the three files as the real one does: a card put down
// writes its status and then its column's order, a refused one goes back, and
// the view lives in the URL. happy-dom lays nothing out, so the drag's cards
// are given their places here.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { Project } from "./library";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const LAMP = "project:lamp";
const TRAY = "group:lamp/g1";
const HOOK = "project:hook";
const MODEL = "model:projects/lamp/a";

let status: Record<string, string>;
let tray: string | null;
/** The tray's iteration state, and its one model's status. */
let state: "current" | "superseded" | null;
let model: string | null;
let columns: Record<string, string[]>;
let rev: Record<string, number>;
/** Refuses the next write to this file. */
let refuse: string | null;
let writes: { url: string; body: Record<string, unknown> }[];

const project = (id: string): Project => ({
  id,
  path: `projects/${id}`,
  revision: `${id}-w${rev[`${id}-w`]}`,
  title: id,
  status: status[id],
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: 1, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [{ path: `projects/${id}/a`, name: "a", folder: `projects/${id}`, formats: [{ ext: "gcode", path: `projects/${id}/a.gcode`, size: 1, modified: null }], preview: null, group: null, status: id === "lamp" ? model : null }],
  sources: [],
  tree: { revision: `${id}-t${rev[`${id}-t`]}`, error: null, groups: id === "lamp" ? [{ id: "g1", name: "Tray", kind: state ? "iteration" : "design", parent: null, note: null, state, status: tray }] : [], wanted: [], missing: [] },
});
const json = (body: unknown, code = 200) => new Response(JSON.stringify(body), { status: code, headers: { "content-type": "application/json" } });
const board = () => ({ revision: `board${rev.board}`, error: null, columns });

async function service(url: string, init: RequestInit = {}): Promise<Response> {
  if (url === "/api/commit") return json({ branch: "main", blocked: null, files: [], message: "" });
  if (url === "/api/inbox") return json(null);
  if (url === "/api/queue") return json({ revision: "q", error: null, rows: [] });
  if ((init.method ?? "GET") === "GET") return json(url === "/api/board" ? board() : { projects: ["lamp", "hook"].map(project), loose: [], notes: [] });
  const body = JSON.parse(init.body as string) as Record<string, unknown>;
  writes.push({ url, body });
  const id = url.split("/")[3];
  const file = url === "/api/board" ? "board" : url.startsWith("/api/writeup/") ? `${id}-w` : `${id}-t`;
  if (refuse === file || body.revision !== `${file}${rev[file]}`) {
    refuse = null;
    return new Response(`${file} changed on disk since the page read it`, { status: 409 });
  }
  const revision = `${file}${++rev[file]}`;
  if (file === "board") {
    columns = { ...columns, [body.column as string]: body.cards as string[] };
    return json({ board: board(), revision });
  }
  if (file.endsWith("-w")) status = { ...status, [id]: body.value as string };
  else if (body.model) model = (body.status as string) || null;
  else tray = (body.status as string) || null;
  return json({ project: project(id), revision });
}

let root: Root;
const settle = (ms = 30) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const open = async (search: string) => {
  history.replaceState(null, "", `/${search}`);
  document.body.innerHTML = "<div id=app></div>";
  root = createRoot(document.getElementById("app")!);
  await act(async () => root.render(<App />));
  await settle();
};
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const lane = (c: string) => [...document.querySelectorAll<HTMLElement>(`[data-lane="${c}"] [data-card]`)].map((e) => e.dataset.card);
const press = async (on: string, key: string) => {
  const link = $(`${on} a`);
  act(() => link.focus());
  act(() => void link.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey: true, bubbles: true, cancelable: true })));
};
const sent = () => writes.map((w) => [w.url, w.body.value ?? w.body.status ?? w.body.cards]);

beforeEach(() => {
  status = { lamp: "idea", hook: "printing" };
  tray = state = model = null;
  columns = {};
  rev = { board: 1, "lamp-w": 1, "lamp-t": 1, "hook-w": 1, "hook-t": 1 };
  refuse = null;
  writes = [];
  vi.stubGlobal("fetch", (url: string, init?: RequestInit) => service(url, init));
  // Node's own localStorage stands in front of the DOM's, and is empty.
  const kept = new Map<string, string>();
  vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) });
  vi.stubGlobal("EventSource", class { addEventListener() {} close() {} });
});
afterEach(() => {
  act(() => root.unmount());
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("the board", () => {
  it("is a view of the front page, kept in the URL", async () => {
    await open("?order=most");
    expect($(".board")).toBeNull();
    await act(async () => [...document.querySelectorAll("button")].find((b) => b.textContent === "Board")!.click());
    await settle();
    expect(location.search).toBe("?order=most&view=board");
    expect([lane("idea"), lane("printing")]).toEqual([[LAMP], ["project:hook"]]);
    await act(async () => $(`[data-card="${LAMP}"] a`).click());
    expect(location.search).toContain("project=lamp");
    expect($(".board")).toBeNull();
  });

  it("writes a project's status, then its new column's order", async () => {
    await open("?view=board");
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    // Drawn at once, and still in focus.
    expect(lane("researching")).toEqual([LAMP]);
    expect(document.activeElement?.closest<HTMLElement>("[data-card]")?.dataset.card).toBe(LAMP);
    await settle();
    expect(sent()).toEqual([
      ["/api/writeup/lamp", "researching"],
      ["/api/board", [LAMP]],
    ]);
    expect([lane("idea"), lane("researching")]).toEqual([[], [LAMP]]);
  });

  it("pulls a piece off its card, and puts it back with its button", async () => {
    await open("?view=board");
    await press(`[data-rider="${TRAY}"]`, "ArrowRight");
    await settle();
    expect(lane("researching")).toEqual([TRAY]);
    expect(sent()[0]).toEqual(["/api/projects/lamp/status", "researching"]);
    expect(writes[0].body).toMatchObject({ group: "g1" });
    await act(async () => $(`[data-card="${TRAY}"] .put-back button`).click());
    await settle();
    expect(tray).toBeNull();
    expect($(`[data-card="${LAMP}"] [data-rider="${TRAY}"]`)).not.toBeNull();
    // The button went with the card: the focus is on the piece.
    expect(document.activeElement?.closest<HTMLElement>("[data-rider]")?.dataset.rider).toBe(TRAY);
  });

  it("says a superseded iteration goes off the board, not back on a card", async () => {
    [tray, state] = ["printing", "superseded"];
    await open("?view=board");
    const button = $(`[data-card="${TRAY}"] .put-back button`);
    expect(button.getAttribute("aria-label")).toBe("Take Tray off the board");
    await act(async () => button.click());
    await settle();
    expect(document.querySelector(`[data-card="${TRAY}"], [data-rider="${TRAY}"]`)).toBeNull();
    expect($(".sr-only[role=status]").textContent).toBe("Tray is off the board");
    expect(document.activeElement?.closest<HTMLElement>("[data-card]")?.dataset.card).toBe(LAMP);
  });

  it("saves moves made faster than they are written, in the order made", async () => {
    await open("?view=board");
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    await press(`[data-card="${LAMP}"]`, "ArrowLeft");
    await settle(60);
    expect(status.lamp).toBe("idea");
    expect(lane("idea")).toEqual([LAMP]);
    expect(writes.filter((w) => w.url.startsWith("/api/writeup")).map((w) => w.body.value)).toEqual(["researching", "idea"]);
  });

  it("takes back a move that is refused, and says so", async () => {
    await open("?view=board");
    refuse = "lamp-w";
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    expect(lane("researching")).toEqual([LAMP]);
    await settle();
    expect(lane("idea")).toEqual([LAMP]);
    expect($(".notice").textContent).toContain("Not saved");
    // Nothing is said of a place it does not have.
    expect(writes.map((w) => w.url)).toEqual(["/api/writeup/lamp"]);
  });

  it("leaves the order alone for what was moved on from a refused move", async () => {
    status.hook = "researching";
    columns = { idea: [LAMP], researching: [HOOK] };
    await open("?view=board");
    refuse = "lamp-w";
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    await press(`[data-card="${LAMP}"]`, "ArrowDown");
    await press(`[data-card="${HOOK}"]`, "ArrowDown");
    expect(lane("researching")).toEqual([LAMP, HOOK]);
    await settle(80);
    expect([lane("idea"), lane("researching")]).toEqual([[LAMP], [HOOK]]);
    expect(columns).toEqual({ idea: [LAMP], researching: [HOOK] });
  });

  it("keeps the status, and the next move, when only the place is refused", async () => {
    await open("?view=board");
    refuse = "board";
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    await settle(80);
    expect(writes.filter((w) => w.url.startsWith("/api/writeup")).map((w) => w.body.value)).toEqual(["researching", "designing"]);
    expect(lane("designing")).toEqual([LAMP]);
    refuse = "board";
    await press(`[data-card="${LAMP}"]`, "ArrowRight");
    await settle(80);
    expect(status.lamp).toBe("printing");
    expect(lane("printing")).toContain(LAMP);
    expect($(".notice").textContent).toContain("place in its column was not saved");
  });

  it("reorders a column without writing a status", async () => {
    status.hook = "idea";
    columns = { idea: [LAMP, "project:hook"] };
    await open("?view=board");
    await press('[data-card="project:hook"]', "ArrowUp");
    await settle();
    expect(sent()).toEqual([["/api/board", ["project:hook", LAMP]]]);
    expect(lane("idea")).toEqual(["project:hook", LAMP]);
  });
});

describe("dragging on the board", () => {
  const W = 200;
  const lanes = () => [...document.querySelectorAll("[data-lane]")];
  const place = (e: HTMLElement) => {
    const l = e.closest("[data-lane]");
    return l ? { x: lanes().indexOf(l) * 220, y: 100 * Math.max(0, [...l.querySelectorAll("[data-card]")].indexOf(e.closest("[data-card]")!)) } : { x: 0, y: 0 };
  };
  const layout = () => {
    const get = (name: string, f: (e: HTMLElement) => unknown) => vi.spyOn(HTMLElement.prototype, name as "offsetTop", "get").mockImplementation(function (this: HTMLElement) { return f(this) as number; });
    get("offsetLeft", (e) => place(e).x);
    get("offsetTop", (e) => place(e).y);
    get("offsetWidth", () => W);
    get("offsetHeight", () => 88);
    // happy-dom has no offsetParent at all.
    Object.defineProperty(HTMLElement.prototype, "offsetParent", { configurable: true, get(this: HTMLElement) { return this.closest(".board-columns"); } });
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const board = this.matches(".board, .board-columns");
      const { x, y } = board ? { x: 0, y: 0 } : place(this as HTMLElement);
      return new DOMRect(x, y, board ? 1320 : W, board ? 900 : 88);
    });
  };
  afterEach(() => void delete (HTMLElement.prototype as { offsetParent?: unknown }).offsetParent);
  const pointer = (type: string, on: EventTarget, x: number, y: number, pointerType = "mouse", more: PointerEventInit = {}) =>
    act(async () => void on.dispatchEvent(new PointerEvent(type, { clientX: x, clientY: y, button: 0, buttons: type === "pointerup" ? 0 : 1, pointerType, bubbles: true, cancelable: true, ...more })));
  const carry = async (from: string, x: number, y: number, pointerType = "mouse") => {
    const el = $(from);
    const at = place(el);
    await pointer("pointerdown", el, at.x + 100, at.y + 10, pointerType);
    for (const k of [0.3, 0.6, 1]) await pointer("pointermove", window, at.x + 100 + (x - at.x - 100) * k, at.y + 10 + (y - at.y - 10) * k, pointerType);
    await settle(80);
  };

  it("carries a card to another column", async () => {
    await open("?view=board");
    layout();
    await carry(`[data-card="${LAMP}"]`, 3 * 220 + 100, 200);
    expect($(".board-carried").textContent).toContain("lamp");
    expect($('[data-lane="printing"]').hasAttribute("data-lit")).toBe(true);
    await pointer("pointerup", window, 760, 200);
    expect($(".board-carried")).toBeNull();
    await settle(60);
    expect(lane("printing")).toEqual(["project:hook", LAMP]);
    expect(sent()).toEqual([
      ["/api/writeup/lamp", "printing"],
      ["/api/board", ["project:hook", LAMP]],
    ]);
  });

  it("puts it where it is let go, between two frames too", async () => {
    await open("?view=board");
    layout();
    const el = $(`[data-card="${LAMP}"]`);
    act(() => {
      el.dispatchEvent(new PointerEvent("pointerdown", { clientX: 100, clientY: 10, button: 0, buttons: 1, pointerType: "mouse", bubbles: true }));
      window.dispatchEvent(new PointerEvent("pointermove", { clientX: 300, clientY: 10, buttons: 1 }));
      window.dispatchEvent(new PointerEvent("pointerup", { clientX: 2 * 220 + 100, clientY: 10 }));
    });
    await settle(60);
    expect(lane("designing")).toEqual([LAMP]);
  });

  it("carries nothing with no button down, or for a context menu", async () => {
    await open("?view=board");
    layout();
    const el = $(`[data-card="${LAMP}"]`);
    await pointer("pointerdown", el, 100, 10, "mouse", { ctrlKey: true });
    await pointer("pointermove", window, 400, 10);
    expect($(".board-carried")).toBeNull();
    // A press whose release never came.
    await pointer("pointerdown", el, 100, 10);
    await pointer("pointermove", window, 400, 10, "mouse", { buttons: 0 });
    await pointer("pointermove", window, 500, 10);
    expect($(".board-carried")).toBeNull();
  });

  it("opens nothing when the button comes up after Escape", async () => {
    await open("?view=board");
    layout();
    await carry(`[data-card="${LAMP}"]`, 130, 30);
    await act(async () => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true })));
    await settle(20);
    act(() => {
      window.dispatchEvent(new PointerEvent("pointerup", { clientX: 130, clientY: 30 }));
      $(`[data-card="${LAMP}"] a`).click();
    });
    expect(location.search).toBe("?view=board");
    await settle();
    await act(async () => $(`[data-card="${LAMP}"] a`).click());
    expect(location.search).toContain("project=lamp");
  });

  it("lands two pieces put back in quick succession", async () => {
    [tray, model] = ["printing", "done"];
    await open("?view=board");
    layout();
    for (const key of [TRAY, MODEL]) await act(async () => $(`[data-card="${key}"] .put-back button`).click());
    await settle(700);
    expect([TRAY, MODEL].map((k) => $(`[data-rider="${k}"]`).style.transform)).toEqual(["", ""]);
  });

  it("puts it back on Escape, and lets a finger scroll", async () => {
    await open("?view=board");
    layout();
    await carry(`[data-card="${LAMP}"]`, 760, 200);
    await act(async () => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true })));
    expect($(".board-carried")).toBeNull();
    await pointer("pointerup", window, 760, 200);
    await carry(`[data-card="${LAMP}"]`, 760, 200, "touch");
    expect($(".board-carried")).toBeNull();
    expect(lane("idea")).toEqual([LAMP]);
    expect(writes).toEqual([]);
  });
});
