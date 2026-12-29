// @vitest-environment happy-dom
//
// Needs on the whole page (#953), over a stand-in service: rewording one
// need and ticking another in one gesture both land, queuing something held
// adds it and says why it is not ready, and the Ready to print filter
// survives a reload.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { Need, Project } from "./library";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let rev = 1;
let needs: Need[] = [];
let queued: string[] = [];
/** An outside save landing after a write and before the service reads the
 * project back for its answer. */
let outside: (() => void) | null = null;
const writes: { method: string; url: string; body: Record<string, unknown> }[] = [];

const project = (id: string, own: Need[], revision: string): Project => ({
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
  tree: { revision, error: null, needs: own, groups: [], wanted: [], missing: [] },
});
const waiting = () => project("waiting", needs, `r${rev}`);
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const queue = () => ({ revision: `q${queued.length}`, error: null, rows: queued.map((model) => ({ model, qty: 1, state: "queued", missing: false })) });

/** The service, refusing a stale revision as the real one does. */
async function service(url: string, init: RequestInit = {}): Promise<Response> {
  const method = init.method ?? "GET";
  if (url === "/api/commit") return json({ branch: "main", blocked: null, files: [], message: "" });
  if (url === "/api/inbox") return json(null);
  if (method === "GET") return json(url === "/api/queue" ? queue() : { projects: [waiting(), project("free", [], "f1")], loose: [], notes: [] });
  const body = JSON.parse(init.body as string) as Record<string, unknown>;
  writes.push({ method, url, body });
  if (url === "/api/queue") {
    queued.push(...(body.models as string[]));
    return json({ queue: queue() }, 201);
  }
  if (body.revision !== `r${rev}`) return new Response("library.yaml changed on disk since the page read it", { status: 409 });
  rev++;
  const id = url.split("/needs/")[1];
  if (method === "POST") needs = [...needs, { id: `n${rev}`, kind: "other", text: body.text as string, done: false }];
  else if (method === "DELETE") needs = needs.filter((n) => n.id !== id);
  else needs = needs.map((n) => (n.id === id ? { ...n, ...(body.text ? { text: body.text as string } : {}), ...("done" in body ? { done: body.done as boolean } : {}) } : n));
  const revision = `r${rev}`;
  outside?.();
  outside = null;
  return json({ project: waiting(), revision });
}

let root: Root;
const open = async (search: string) => {
  history.replaceState(null, "", `/${search}`);
  document.body.innerHTML = "<div id=app></div>";
  root = createRoot(document.getElementById("app")!);
  await act(async () => root.render(<App />));
  await settle();
};
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 10))));
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const type = (field: HTMLInputElement, text: string) =>
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });

beforeEach(() => {
  rev = 1;
  needs = [
    { id: "n-a", kind: "other", text: "Pick a colour", done: false },
    { id: "n-b", kind: "other", text: "Hear from Sam", done: false },
  ];
  queued = [];
  outside = null;
  writes.length = 0;
  vi.stubGlobal("fetch", vi.fn(service));
  vi.stubGlobal("EventSource", class { addEventListener() {} close() {} });
  vi.stubGlobal("scrollTo", () => {});
  // Node's own localStorage stands in front of the DOM's, and is empty.
  const kept = new Map<string, string>();
  vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) });
});
afterEach(() => {
  act(() => root.unmount());
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("needs on the page", () => {
  it("saves a reworded need and the tick that ended the edit, both", async () => {
    await open("?project=waiting");
    act(() => $('[data-need="n-a"] .need-text').click());
    type($('[data-need="n-a"] input.need-text'), "Pick two colours");
    act(() => {
      $('[data-need="n-a"] input.need-text').dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
      $('[data-need="n-b"] input[type=checkbox]').click();
    });
    await settle();
    expect(writes.map((w) => w.body)).toEqual([
      { revision: "r1", text: "Pick two colours" },
      { revision: "r2", done: true },
    ]);
    expect(needs.map((n) => [n.text, n.done])).toEqual([["Pick two colours", false], ["Hear from Sam", true]]);
    expect($<HTMLInputElement>('[data-need="n-b"] input').checked).toBe(true);
  });

  it("does not send a write on over an outside save that landed behind the one before it", async () => {
    await open("?project=waiting");
    outside = () => {
      rev = 50;
      needs = needs.map((n) => (n.id === "n-b" ? { ...n, text: "Hear from Sam by hand" } : n));
    };
    act(() => {
      $('[data-need="n-a"] input[type=checkbox]').click();
      $('[data-need="n-b"] input[type=checkbox]').click();
    });
    await settle();
    // The second names what this page's own write left, never the outside revision.
    expect(writes.map((w) => w.body.revision)).toEqual(["r1", "r2"]);
    expect(needs[1]).toMatchObject({ text: "Hear from Sam by hand", done: false });
    expect($(".notice").textContent).toContain("Not saved");
  });

  it("adds by text and by the preset, and removes", async () => {
    await open("?project=waiting");
    type($('[aria-label="Add a need"]'), "Order inserts");
    act(() => $<HTMLButtonElement>(".need-add button[type=submit]").click());
    await settle();
    expect($<HTMLInputElement>('[aria-label="Add a need"]').value).toBe("");
    act(() => $<HTMLButtonElement>(".need-add .chip").click());
    await settle();
    act(() => $<HTMLButtonElement>('[aria-label="Remove the need: Pick a colour"]').click());
    await settle();
    expect(needs.map((n) => n.text)).toEqual(["Hear from Sam", "Order inserts", "Needs measurements"]);
  });

  it("refuses over an outside change, and shows what is on disk", async () => {
    await open("?project=waiting");
    rev = 7;
    needs = [{ id: "n-a", kind: "other", text: "Edited by hand", done: false }];
    act(() => $('[data-need="n-b"] input[type=checkbox]').click());
    await settle();
    expect(needs).toHaveLength(1);
    expect($(".notice").textContent).toContain("Not saved");
    expect($('[data-need="n-a"]').textContent).toContain("Edited by hand");
  });

  it("queues what is held and says what it waits for; what is free, without a word", async () => {
    await open("?project=waiting");
    act(() => $<HTMLButtonElement>("[data-queue-add]").click());
    await settle();
    expect(queued).toEqual(["projects/waiting/a"]);
    expect($("[data-queue-warning]").textContent).toContain("Pick a colour");
    expect($("[data-queue-row] [data-held]").textContent).toContain("Not ready");
    act(() => root.unmount());
    await open("?project=free");
    act(() => $<HTMLButtonElement>("[data-queue-add]").click());
    await settle();
    expect(queued).toHaveLength(2);
    expect($("[data-queue-warning]")).toBeNull();
  });

  it("keeps the Ready to print filter over a reload", async () => {
    await open("");
    const ids = () => [...document.querySelectorAll<HTMLElement>("[data-project]")].map((e) => e.dataset.project);
    expect(ids()).toHaveLength(2);
    act(() => $("[data-ready-chip]").click());
    expect(ids()).toEqual(["free"]);
    const url = location.search;
    act(() => root.unmount());
    await open(url);
    expect(ids()).toEqual(["free"]);
  });
});
