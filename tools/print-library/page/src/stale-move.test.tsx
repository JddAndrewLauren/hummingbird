// @vitest-environment happy-dom
//
// A move is sent against the revision it began on (#930, under #935's live
// refresh). The Move picker opens with the thing as the page drew it; if a
// change notice refetches the library while the picker is open, the move
// must still name the source revision it started from, so the service sees
// the outside change and refuses (409) instead of writing over it.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { moveThing, WriteRefused } from "./api";
import type { Group, Project } from "./library";
import type { Thing } from "./move";
import { ProjectPage } from "./ProjectPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const g = (id: string, name: string, kind: string, parent: string | null): Group => ({ id, name, kind, parent, note: null, state: null, status: null });
const project = (id: string, revision: string, groups: Group[]): Project => ({
  id,
  path: `projects/${id}`,
  title: id,
  status: null,
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  revision: "w1",
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [],
  sources: [],
  tree: { revision, error: null, groups, wanted: [{ id: "w1", name: "Wick clip", source: null, group: "pot" }], missing: [] },
});
const herb = (revision: string) => project("herb-planter", revision, [g("sw", "Self-watering", "design", null), g("pot", "Pot", "part", "sw")]);
const cable = project("cable-tidy", "c1", [g("clips", "Clips", "part", null)]);

let root: Root | null = null;
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("a move", () => {
  it("names the source revision from when the picker opened, after a refetch redrew the page", async () => {
    const picked: Thing[] = [];
    const draw = (p: Project) => <ProjectPage project={p} homeHref="/" onHome={() => {}} modelHref={() => "#"} onModel={() => {}} group="pot" onMove={() => {}} onPickMove={(t) => picked.push(t)} />;
    const el = document.createElement("div");
    document.body.append(el);
    root = createRoot(el);
    act(() => root!.render(draw(herb("r1"))));
    // Move on the wanted model's card opens the picker on what the page drew: r1.
    act(() => (el.querySelector('[aria-label="Move this wanted model"]') as HTMLButtonElement).click());
    // An outside edit: the live refresh redraws the page at r2 while the picker is open.
    act(() => root!.render(draw(herb("r2"))));
    expect(picked).toHaveLength(1);
    expect(picked[0]).toMatchObject({ kind: "wanted", id: "w1", revision: "r1" });

    const sent: unknown[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init: RequestInit) => {
        sent.push(JSON.parse(init.body as string));
        return new Response("library.yaml changed on disk since the page read it", { status: 409 });
      }),
    );
    const refused = await moveThing(picked[0], cable, "clips").catch((e) => e);
    expect(sent).toEqual([{ from: { project: "herb-planter", revision: "r1" }, wanted: "w1", to: { project: "cable-tidy", revision: "c1", group: "clips" } }]);
    expect(refused).toBeInstanceOf(WriteRefused);
    expect((refused as WriteRefused).stale).toBe(true);
  });

  it("of a loose model names no source project", async () => {
    const sent: unknown[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init: RequestInit) => {
        sent.push(JSON.parse(init.body as string));
        return new Response(JSON.stringify({ projects: [], ids: {} }), { status: 200 });
      }),
    );
    await moveThing({ kind: "model", project: null, revision: null, path: "misc/cube", name: "cube", group: null }, cable, null);
    expect(sent).toEqual([{ model: "misc/cube", to: { project: "cable-tidy", revision: "c1", group: null } }]);
  });
});
