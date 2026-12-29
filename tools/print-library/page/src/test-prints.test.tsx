// @vitest-environment happy-dom
//
// Test prints (#955): what they hold and what stays exempt, where one
// stands, and the whole page over a stand-in service: from need to queue to
// printed to a verdict, on the need and on its queue row.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { Library, Model, Need, Project } from "./library";
import { holding, isReady, needText, projectNeeds, queueWarning } from "./needs";
import type { Row } from "./queue";
import { joinTests, stageOf, testable } from "./test-prints";
import { buildTree } from "./tree";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const PIECE = "projects/shelf/piece";
const test = (more: Partial<Need> = {}): Need => ({ id: "t1", kind: "test", text: "Fits the rail", done: false, model: PIECE, ...more });
const other = (text: string): Need => ({ id: `o-${text}`, kind: "other", text, done: false });
const model = (path: string, more: Partial<Model> = {}): Model => ({
  path,
  name: path.slice(path.lastIndexOf("/") + 1),
  folder: "projects/shelf",
  formats: [{ ext: "gcode", path: `${path}.gcode`, size: 1, modified: null }],
  preview: null,
  group: null,
  ...more,
});
const project = (id: string, needs: Need[], models: Model[], revision = "r1"): Project => ({
  id,
  path: `projects/${id}`,
  revision: "w",
  title: id,
  status: "designing",
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: models.length, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models,
  sources: [],
  tree: { revision, error: null, needs, groups: [], wanted: [], missing: [] },
});
const library = (...projects: Project[]): Library => ({ projects, loose: [], notes: [] });
const row = (state: string, more: Partial<Row> = {}): Row => ({ model: PIECE, qty: 1, state, missing: false, ...more });
const FULL = "projects/shelf/full";
const shelf = (needs: Need[], piece: Partial<Model> = {}) => project("shelf", needs, [model(FULL), model(PIECE, piece)]);
const held = (p: Project, path: string) => holding(buildTree(p), p.models.find((m) => m.path === path)!).map((h) => needText(h.need));

describe("what a test print holds", () => {
  it("is everything but models that are tests, which every other need still holds", () => {
    const supply: Need = { id: "s", kind: "supply", text: "PETG · ordered", done: false };
    const p = joinTests(library(shelf([test(), test({ id: "t2", model: FULL, text: "", done: true }), test({ id: "t3", model: "projects/shelf/gone" }), other("Measure"), supply], { needs: [test({ id: "t4", model: FULL })] }))).projects[0];
    expect(held(p, PIECE)).toEqual(["Measure", "PETG · ordered"]);
    const plain = joinTests(library(shelf([test()]))).projects[0];
    expect(held(plain, FULL)).toEqual(["Test print: piece — Fits the rail"]);
    expect(queueWarning([plain], [PIECE])).toBeNull();
    expect(queueWarning([plain], [FULL])?.held).toBe(1);
  });

  it("does not make a project ready by the piece alone, until it passed", () => {
    // On the project, and on the full print's own entry, where nothing holds the piece at all.
    const own = (done: boolean) => project("shelf", [], [model(FULL, { needs: [test({ done })] }), model(PIECE)]);
    for (const make of [(done: boolean) => shelf([test({ done })]), own]) {
      expect(isReady(joinTests(library(make(false))).projects[0])).toBe(false);
      expect(isReady(joinTests(library(make(true))).projects[0])).toBe(true);
    }
    // The only printable model is the piece itself.
    expect(isReady(joinTests(library(project("shelf", [test({ done: true })], [model(PIECE)]))).projects[0])).toBe(true);
  });

  it("finds its model in another project or a loose folder, and exempts it there", () => {
    const [asks, jigs] = joinTests(library(project("shelf", [test()], [model(FULL)]), project("jigs", [test({ id: "t9", model: FULL }), other("Glue")], [model(PIECE)]))).projects;
    expect(asks.tree.needs![0].piece?.path).toBe(PIECE);
    expect(held(jigs, PIECE)).toEqual(["Glue"]);
    const loose = joinTests({ ...library(project("shelf", [test()], [])), loose: [{ path: "misc", models: [model(PIECE)] }] });
    expect(loose.projects[0].tree.needs![0].piece?.path).toBe(PIECE);
  });

  it("says its file is gone and stays unmet", () => {
    const p = joinTests(library(project("shelf", [test()], [model(FULL)]))).projects[0];
    expect(p.tree.needs![0].piece).toBeNull();
    expect(projectNeeds(p).map((h) => needText(h.need))).toEqual(["Test print: piece (its file is gone) — Fits the rail"]);
    expect(isReady(p)).toBe(false);
  });

  it("counts for nothing while it is archived, and leaves untouched projects as they were", () => {
    const p = shelf([other("Measure")]);
    p.tree.groups = [{ id: "g", name: "Old", kind: "part", parent: null, note: null, state: null, status: null, archived: true, needs: [test()] }];
    const plain = project("plain", [], []);
    const joined = joinTests(library(p, plain)).projects;
    expect(joined[0].models.some((m) => m.testPiece)).toBe(false);
    expect(joined[1]).toBe(plain);
  });

  it("can be any live printable model but the one it is set on", () => {
    const p = project("shelf", [], [model(FULL), model(PIECE), model("projects/shelf/old", { archived: true }), model("projects/shelf/cad", { formats: [{ ext: "step", path: "x.step", size: 1, modified: null }] })]);
    expect(testable(buildTree(p, true), p, FULL).map((m) => m.path)).toEqual([PIECE]);
  });
});

describe("where a test print stands", () => {
  it("is read from the queue's rows of its model", () => {
    const failed = test({ failed: ["p1"] });
    const cases: [Need, Row[], string][] = [
      [test(), [], "to print"],
      [test(), [row("queued", { model: FULL })], "to print"],
      [test(), [row("queued")], "queued"],
      [test(), [row("printing")], "printing"],
      [test(), [row("printed")], "verdict"],
      [test({ done: true }), [row("printed")], "passed"],
      [failed, [row("printed", { print: "p1" })], "to print"],
      [failed, [row("printed", { print: "p1" }), row("queued")], "queued"],
      [failed, [row("printed", { print: "p1" }), row("printed", { print: "p2" })], "verdict"],
      [failed, [row("printed")], "verdict"],
    ];
    for (const [need, rows, stage] of cases) expect(stageOf(need, rows)).toBe(stage);
  });
});

let rev = 1;
let qrev = 1;
let prints = 0;
let needs: Need[] = [];
let rows: Row[] = [];
let files: Model[] = [];
let sent: { method: string; url: string; body: Record<string, unknown> }[] = [];

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const queue = () => ({ revision: `q${qrev}`, error: null, rows });
const drawn = () => project("shelf", needs, files, `r${rev}`);

/** The service, refusing a stale revision as the real one does. */
async function service(url: string, init: RequestInit = {}): Promise<Response> {
  const method = init.method ?? "GET";
  if (url === "/api/commit") return json({ branch: "main", blocked: null, files: [], message: "" });
  if (url === "/api/inbox") return json(null);
  if (method === "GET") return json(url === "/api/queue" ? queue() : library(drawn()));
  const body = JSON.parse(init.body as string) as Record<string, unknown>;
  sent.push({ method, url, body });
  const stale = () => new Response("it changed on disk since the page read it", { status: 409 });
  if (url.startsWith("/api/queue")) {
    if (body.revision !== `q${qrev}`) return stale();
    qrev++;
    if (url.endsWith("clear-printed")) rows = rows.filter((r) => r.state !== "printed");
    else if (method === "POST") rows = [...rows, ...(body.models as string[]).map((m) => row("queued", { model: m }))];
    else {
      const i = Number(url.split("/").pop());
      const state = body.state as string;
      rows = rows.map((r, j) => (j === i ? { ...r, state, print: state === "printed" ? `p${++prints}` : undefined } : r));
    }
    return json({ queue: queue() });
  }
  const fail = url.endsWith("/fail");
  if (body.revision !== `r${rev}` || (fail && body.queue !== `q${qrev}`)) return stale();
  rev++;
  const id = url.split("/needs/")[1]?.split("/")[0];
  if (fail) needs = needs.map((n) => (n.id === id ? { ...n, done: false, failed: rows.filter((r) => r.model === n.model && r.print).map((r) => r.print!) } : n));
  else if (method === "POST") needs = [...needs, test({ id: `t${rev}`, model: body.test as string, text: body.text as string })];
  else needs = needs.map((n) => (n.id === id ? { ...n, ...("done" in body ? { done: body.done as boolean } : {}), ...("text" in body ? { text: body.text as string } : {}) } : n));
  return json({ project: drawn(), revision: `r${rev}`, ...(fail ? { queue: queue() } : {}) });
}

let root: Root;
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 10))));
const open = async (search: string) => {
  history.replaceState(null, "", `/${search}`);
  document.body.innerHTML = "<div id=app></div>";
  root = createRoot(document.getElementById("app")!);
  await act(async () => root.render(<App />));
  await settle();
};
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel);
const click = async (sel: string) => {
  const at = $(sel);
  if (!at) throw new Error(`nothing at ${sel}`);
  act(() => at.click());
  await settle();
};
const type = (sel: string, text: string) =>
  act(() => {
    const field = $<HTMLInputElement | HTMLSelectElement>(sel)!;
    const proto = field instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(field, text);
    field.dispatchEvent(new Event(field instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  });
const stage = () => $("[data-need][data-stage]")!.dataset.stage;
const PILL = "[data-queue-row] button.pill";

describe("a test print on the page", () => {
  beforeEach(() => {
    rev = 1;
    qrev = 1;
    prints = 0;
    needs = [test()];
    rows = [];
    files = [model(FULL), model(PIECE)];
    sent = [];
    vi.stubGlobal("fetch", vi.fn(service));
    vi.stubGlobal("EventSource", class { addEventListener() {} close() {} });
    vi.stubGlobal("scrollTo", () => {});
    const kept = new Map<string, string>();
    vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) });
  });
  afterEach(() => {
    act(() => root.unmount());
    document.body.innerHTML = "";
    vi.unstubAllGlobals();
  });

  it("is picked from the project's models and opens its viewer", async () => {
    needs = [];
    await open("?project=shelf");
    await click("[data-pick-test]");
    type("[data-test-picker] select", PIECE);
    type("[data-test-picker] input", "Fits the rail");
    await click("[data-test-picker] button[type=submit]");
    expect(sent[0].body).toEqual({ revision: "r1", test: PIECE, text: "Fits the rail" });
    expect($("[data-test-picker]")).toBeNull();
    expect(stage()).toBe("to print");
    await click("[data-need] .as-link");
    expect(new URLSearchParams(location.search).get("model")).toBe(PIECE);
  });

  it("goes from need to queue to printed; a fail stops asking until a reprint; a pass makes it ready", async () => {
    await open("?project=shelf");
    await click(`[data-need] [data-queue-add]`);
    expect($("[data-queue-warning]")).toBeNull();
    expect(stage()).toBe("queued");
    await click(PILL);
    expect(stage()).toBe("printing");
    expect($("[data-queue-ask]")).toBeNull();
    await click(PILL);
    expect(stage()).toBe("verdict");
    expect(needs[0].done).toBe(false);
    expect($("[data-need]")!.textContent).toContain("Did it pass?");
    expect($("[data-queue-ask]")!.textContent).toContain("Did it pass?");

    await click('[data-queue-ask] [data-verdict="failed"]');
    expect(needs[0]).toMatchObject({ done: false, failed: ["p1"] });
    expect(stage()).toBe("to print");
    expect($("[data-queue-ask]")).toBeNull();
    expect($("[data-need]")!.textContent).not.toContain("Did it pass?");

    await click(`[data-need] [data-queue-add]`);
    expect(stage()).toBe("queued");
    await click(`[data-queue-row][data-state="queued"] button.pill`);
    await click(`[data-queue-row][data-state="printing"] button.pill`);
    expect(stage()).toBe("verdict");
    expect(document.querySelectorAll("[data-queue-ask]")).toHaveLength(1);
    await click('[data-queue-ask] [data-verdict="passed"]');
    expect(stage()).toBe("passed");
    expect($("[data-queue-ask]")).toBeNull();
    act(() => root.unmount());
    await open("?ready=1");
    expect($('[data-project="shelf"]')).not.toBeNull();
  });

  it("takes a verdict with no row, or with its file gone, and a pass back", async () => {
    files = [model(FULL)];
    await open("?project=shelf");
    expect($("[data-need]")!.textContent).toContain("Its file is gone");
    expect($("[data-need] [data-queue-add]")).toBeNull();
    await click('[data-need] [data-verdict="passed"]');
    expect(stage()).toBe("passed");
    await click('[data-need] [data-verdict="unset"]');
    expect(stage()).toBe("to print");
    await click('[data-need] [data-verdict="failed"]');
    expect($("[data-need]")!.textContent).toContain("failed, to print again");
    expect(needs[0].done).toBe(false);
  });

  it("refuses a fail over a queue that changed since, and redraws it", async () => {
    rows = [row("printed", { print: "p1" })];
    await open("?project=shelf");
    qrev = 9;
    rows = [row("printed", { print: "p1" }), row("printed", { print: "p2" })];
    await click('[data-queue-ask] [data-verdict="failed"]');
    expect(needs[0].failed).toBeUndefined();
    expect($(".queue .notice")!.textContent).toContain("Not saved");
    expect(document.querySelectorAll("[data-queue-ask]")).toHaveLength(2);
    await click('[data-queue-ask] [data-verdict="failed"]');
    expect(needs[0].failed).toEqual(["p1", "p2"]);
    expect($(".queue .notice")).toBeNull();
  });
});
