// @vitest-environment happy-dom
//
// Supplies (#954): the steps and what is still waited for, then the whole
// page over a stand-in service that refuses a stale revision of either file
// as the real one does.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { Inbox } from "./inbox";
import type { Library, Need, Project, Supply } from "./library";
import { isMet, joinSupplies, stepOf, waitedFor } from "./supplies";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const petg = (more: Partial<Supply> = {}): Supply => ({ id: "s-petg", name: "PETG", state: "ordered", needs_drying: true, dried: false, ...more });
const wick = (more: Partial<Supply> = {}): Supply => ({ id: "s-wick", name: "Wick", state: "ordered", needs_drying: false, dried: false, ...more });
const on = (supply: string, id = `n-${supply}`): Need => ({ id, kind: "supply", text: "", done: false, supply });

const project = (id: string, needs: Need[], revision = "r1"): Project => ({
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
  counts: { models: 1, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [{ path: `projects/${id}/a`, name: "a", folder: `projects/${id}`, formats: [{ ext: "gcode", path: `projects/${id}/a.gcode`, size: 1, modified: null }], preview: null, group: null }],
  sources: [],
  tree: { revision, error: null, needs, groups: [], wanted: [], missing: [] },
});
const library = (projects: Project[], supplies: Supply[], error: string | null = null): Library => joinSupplies({ projects, loose: [], notes: [], supplies: { revision: "s1", error, supplies } });

describe("a supply", () => {
  it("is met on arrival, or once dried when it needs drying", () => {
    const steps = [petg(), petg({ state: "arrived" }), petg({ state: "arrived", dried: true }), wick(), wick({ state: "arrived" })];
    expect(steps.map((s) => [stepOf(s), isMet(s)])).toEqual([
      ["ordered", false],
      ["arrived, not dried", false],
      ["dried", true],
      ["ordered", false],
      ["arrived", true],
    ]);
  });

  it("gives every need naming it its state, and a missing one is unmet", () => {
    const free = project("free", []);
    const lib = library([project("a", [on("s-wick"), on("gone")]), free], [wick({ state: "arrived" })]);
    expect(lib.projects[0].tree.needs!.map((n) => [n.text, n.done])).toEqual([["Wick · arrived", true], ["Missing supply", false]]);
    expect(lib.projects[1]).toBe(free);
    expect(library([project("a", [on("s-wick")])], [], "bad").projects[0].tree.needs![0]).toMatchObject({ done: false, item: null, text: expect.stringContaining("cannot be read") });
  });

  it("is waited for while unmet and named, wherever the need sits", () => {
    const a = project("a", [on("s-petg")]);
    a.tree.groups = [{ id: "g1", name: "Box", kind: "part", parent: null, note: null, state: null, status: null, archived: true }];
    a.models[0] = { ...a.models[0], group: "g1", needs: [on("s-petg")] };
    const waiting = waitedFor(library([a, project("b", [on("s-petg"), on("s-wick")])], [petg(), wick({ state: "arrived" }), wick({ id: "s-unnamed" })]));
    expect(waiting.map((w) => [w.supply.id, w.places.map((p) => [p.label, p.archived])])).toEqual([["s-petg", [["a", false], ["a › a", true], ["b", false]]]]);
  });
});

// --- the whole page --------------------------------------------------------

let supplies: Supply[] = [];
let srev = 1;
let needs: Record<string, Need[]> = {};
let revs: Record<string, number> = {};
let queued: string[] = [];
/** An outside save landing after a write and before its answer is read back. */
let outside: (() => void) | null = null;
let notifyChange: () => void = () => {};
const writes: { method: string; url: string; body: Record<string, unknown> }[] = [];

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const file = () => ({ revision: `s${srev}`, error: null, supplies });
const shown = (id: string) => project(id, needs[id], `${id}${revs[id]}`);
const queue = () => ({ revision: `q${queued.length}`, error: null, rows: queued.map((model) => ({ model, qty: 1, state: "queued", missing: false })) });

let inbox: Inbox | null = null;
async function service(url: string, init: RequestInit = {}): Promise<Response> {
  const method = init.method ?? "GET";
  if (url === "/api/commit") return json({ branch: "main", blocked: null, files: [], message: "" });
  if (url === "/api/inbox") return json(inbox);
  if (url === "/api/inbox/keep") {
    inbox = { items: [], others: [] };
    return json({ model: "projects/a/models/clip/clip", readme: "projects/a/models/clip/README.md", left: [] }, 201);
  }
  if (method === "GET") return json(url === "/api/queue" ? queue() : { projects: Object.keys(needs).map(shown), loose: [], notes: [], supplies: file() });
  const body = JSON.parse(init.body as string) as Record<string, unknown>;
  writes.push({ method, url, body });
  if (url === "/api/queue") {
    queued.push(...(body.models as string[]));
    return json({ queue: queue() }, 201);
  }
  const stale = (name: string) => new Response(`${name} changed on disk since the page read it`, { status: 409 });
  const after = <T,>(answer: T): T => {
    outside?.();
    outside = null;
    return answer;
  };
  if (url.startsWith("/api/supplies/")) {
    if (body.revision !== `s${srev}`) return stale("supplies.yaml");
    const { revision: _, ...patch } = body;
    const id = url.split("/").pop();
    supplies = supplies.map((s) => (s.id === id ? { ...s, ...patch, ...(patch.state === "ordered" ? { dried: false } : {}) } : s) as Supply);
    const revision = after(`s${++srev}`);
    return json({ supplies: file(), revision });
  }
  const [, , , id, , need] = url.split("/");
  if (body.revision !== `${id}${revs[id]}`) return stale("library.yaml");
  if (method === "DELETE") needs[id] = needs[id].filter((n) => n.id !== need);
  const choice = body.supply as { id?: string; name?: string; needs_drying?: boolean; revision?: string } | undefined;
  let made = {};
  if (choice?.name) {
    if (choice.revision !== `s${srev}`) return stale("supplies.yaml");
    supplies = [...supplies, { id: `s-${choice.name}`, name: choice.name, state: "ordered", needs_drying: !!choice.needs_drying, dried: false }];
    made = { supplies_revision: `s${++srev}` };
  }
  if (choice) needs[id] = [...needs[id], on(choice.id ?? `s-${choice.name}`)];
  const revision = after(`${id}${++revs[id]}`);
  return json({ project: shown(id), revision, ...made, ...(choice?.name ? { supplies: file() } : {}) });
}

let root: Root | undefined;
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 10))));
const open = async (search: string) => {
  history.replaceState(null, "", `/${search}`);
  document.body.innerHTML = "<div id=app></div>";
  root = createRoot(document.getElementById("app")!);
  await act(async () => root!.render(<App />));
  await settle();
};
const reopen = async (search: string) => {
  act(() => root?.unmount());
  await open(search);
};
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const all = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
/** The checkbox labelled `label` of the supply `id`, inside `within`. */
const box = (within: string, id: string, label: string) =>
  all(`${within} [data-supply="${id}"] .supply-steps label`)
    .find((l) => l.textContent!.trim() === label)
    ?.querySelector("input");
const click = async (el: HTMLElement) => {
  act(() => el.click());
  await settle();
};
const type = (field: HTMLInputElement, text: string) =>
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
const listed = () => all("[data-supplies] [data-supply]").map((e) => e.dataset.supply);
const readyIds = () => all("[data-project]").map((e) => e.dataset.project);

beforeEach(() => {
  supplies = [petg(), wick()];
  srev = 1;
  needs = { a: [on("s-petg")], b: [on("s-petg")], c: [on("s-wick"), on("gone")] };
  revs = { a: 1, b: 1, c: 1 };
  queued = [];
  outside = null;
  inbox = null;
  writes.length = 0;
  vi.stubGlobal("fetch", vi.fn(service));
  vi.stubGlobal(
    "EventSource",
    class {
      addEventListener(_: string, f: () => void) {
        notifyChange = f;
      }
      close() {}
    },
  );
  vi.stubGlobal("scrollTo", () => {});
  const kept = new Map<string, string>();
  vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) });
});
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("the Supplies list", () => {
  it("follows one supply from ordered to dried, everywhere at once", async () => {
    await open("?ready=1");
    expect(listed()).toEqual(["s-petg", "s-wick"]);
    expect(all(".supply-places")[0].textContent).toBe("Holds upab");
    expect(readyIds()).toEqual([]);
    expect(box("[data-supplies]", "s-petg", "Dried")!.disabled).toBe(true);
    await click(box("[data-supplies]", "s-petg", "Arrived")!);
    expect(listed()).toContain("s-petg");
    expect(readyIds()).toEqual([]);
    await click(box("[data-supplies]", "s-petg", "Dried")!);
    expect(listed()).toEqual(["s-wick"]);
    expect(readyIds()).toEqual(["a", "b"]);
    expect(writes.map((w) => w.body)).toEqual([{ revision: "s1", state: "arrived" }, { revision: "s2", dried: true }]);
  });

  it("has no dried checkbox for one that needs no drying, met on arrival", async () => {
    await open("");
    expect(box("[data-supplies]", "s-wick", "Dried")).toBeUndefined();
    await click(box("[data-supplies]", "s-wick", "Arrived")!);
    expect(listed()).toEqual(["s-petg"]);
  });

  it("links to what a supply holds up", async () => {
    await open("");
    await click(all(".supply-places a")[1]);
    expect(location.search).toContain("project=b");
    expect($('[data-need] [data-supply="s-petg"]')).not.toBeNull();
  });

  it("says a refused write on the front page, and shows what is on disk", async () => {
    await open("");
    supplies = [petg({ name: "By hand" }), wick()];
    srev = 9;
    await click(box("[data-supplies]", "s-petg", "Arrived")!);
    expect($(".notice").textContent).toContain("Not saved — supplies.yaml changed on disk");
    expect(supplies[0].state).toBe("ordered");
    expect($('[data-supplies] [data-supply="s-petg"]').textContent).toContain("By hand");
  });

  it("shares the front page with waiting downloads and the Ready to print filter", async () => {
    const clip = { file: "clip.stl", revision: "i1", size: 1, modified: null, title: "Clip", designer: null, license: null, profile: null, picture: false, problem: null, copies: [], kept: null, search: null };
    inbox = { items: [clip], others: [] };
    await open("?ready=1");
    expect(all("[data-download]")).toHaveLength(1);
    expect(listed()).toEqual(["s-petg", "s-wick"]);
    expect(readyIds()).toEqual([]);
    // Keeping one reads the library again, and the next write still lands.
    await click($('[data-download] button[type="submit"]'));
    expect(all("[data-download]")).toHaveLength(0);
    expect($(".inbox .notice").textContent).toContain("Kept Clip");
    await click(box("[data-supplies]", "s-petg", "Arrived")!);
    await click(box("[data-supplies]", "s-petg", "Dried")!);
    expect(readyIds()).toEqual(["a", "b"]);
    // A refused supply write is said under the inbox, beside the list.
    srev = 9;
    await click(box("[data-supplies]", "s-wick", "Arrived")!);
    expect($(".inbox + .notice").textContent).toContain("Not saved — supplies.yaml changed on disk");
  });

  it("does not send a write on over an outside save behind the one before it", async () => {
    await open("");
    outside = () => {
      srev = 50;
      supplies = supplies.map((s) => (s.id === "s-wick" ? { ...s, name: "By hand" } : s));
    };
    act(() => {
      box("[data-supplies]", "s-petg", "Arrived")!.click();
      box("[data-supplies]", "s-wick", "Arrived")!.click();
    });
    await settle();
    expect(writes.map((w) => w.body.revision)).toEqual(["s1", "s2"]);
    expect(supplies[1]).toMatchObject({ name: "By hand", state: "ordered" });
    expect($(".notice").textContent).toContain("Not saved");
  });

  it("redraws on an outside edit", async () => {
    await open("");
    supplies = [petg({ state: "arrived" }), wick({ state: "arrived" })];
    srev++;
    act(() => notifyChange());
    await act(async () => void (await new Promise((r) => setTimeout(r, 50))));
    expect(listed()).toEqual(["s-petg"]);
    expect($('[data-supply="s-petg"]').textContent).toContain("arrived, not dried");
  });
});

describe("a need for a supply", () => {
  it("is where a met supply is set back, which unticks dried", async () => {
    supplies = [petg({ state: "arrived", dried: true }), wick()];
    await open("?project=a");
    expect($('[data-need="n-s-petg"]').className).toBe("met");
    await click(box("[data-need]", "s-petg", "Arrived")!);
    expect(supplies[0]).toMatchObject({ state: "ordered", dried: false });
    expect($('[data-need="n-s-petg"]').className).toBe("");
    await reopen("");
    expect(listed()).toContain("s-petg");
  });

  it("shows a missing supply as unmet, and can be removed", async () => {
    await open("?project=c");
    const missing = $('[data-need="n-gone"]');
    expect(missing.textContent).toContain("Missing supply");
    expect(missing.className).toBe("");
    expect(missing.querySelector("input")).toBeNull();
    await click(missing.querySelector("button")!);
    expect(needs.c.map((n) => n.supply)).toEqual(["s-wick"]);
  });

  it("picks one still waited for, or makes a new one with its drying", async () => {
    supplies = [petg(), wick(), wick({ id: "s-met", name: "Met", state: "arrived" })];
    needs.c.push(on("s-met"));
    await open("?project=a");
    await click($("[data-pick-supply]"));
    // Not the one it has, nor one that is met.
    expect(all("[data-offer]").map((e) => e.dataset.offer)).toEqual(["s-wick"]);
    await click($('[data-offer="s-wick"]'));
    expect($(".supply-picker")).toBeNull();
    await click($("[data-pick-supply]"));
    type($('[aria-label="Name a new supply"]'), " ASA ");
    await click($(".supply-drying input"));
    await click($(".supply-picker button[type=submit]"));
    expect(writes.map((w) => w.body)).toEqual([
      { revision: "a1", supply: { id: "s-wick" } },
      { revision: "a2", supply: { name: "ASA", needs_drying: true, revision: "s1" } },
    ]);
    expect(all("[data-need] [data-supply]").map((e) => e.dataset.supply)).toEqual(["s-petg", "s-wick", "s-ASA"]);
    // The next write goes on from the revision that made it.
    await click(box("[data-need]", "s-ASA", "Arrived")!);
    expect(writes[2].body).toEqual({ revision: "s2", state: "arrived" });
  });

  it("leaves the list with the last need naming it", async () => {
    needs.b = [];
    await open("?project=a");
    await click($('[aria-label^="Remove the need: PETG"]'));
    await reopen("");
    expect(listed()).toEqual(["s-wick"]);
  });

  it("clears the queue's warning once it is met", async () => {
    supplies = [petg({ state: "arrived" }), wick()];
    await open("?project=a");
    await click($("[data-queue-add]"));
    expect($("[data-queue-warning]").textContent).toContain("PETG · arrived, not dried");
    expect($("[data-queue-row] [data-held]")).not.toBeNull();
    await click(box("[data-need]", "s-petg", "Dried")!);
    expect($("[data-queue-warning]")).toBeNull();
    expect($("[data-queue-row] [data-held]")).toBeNull();
  });
});
