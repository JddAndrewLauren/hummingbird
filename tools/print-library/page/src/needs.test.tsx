// Needs (#953): what counts, what holds a model, which projects are ready,
// and how the cards, the lists, the queue's rows and its warning draw them.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Group, Library, Model, Need, Project } from "./library";
import { holding, isReady, needsBelow, needText, projectNeeds, queueWarning, type Held } from "./needs";
import { CardNeeds, NeedsList, QueueWarningNote } from "./NeedsList";
import { ProjectPage } from "./ProjectPage";
import { QueuePanel } from "./QueuePanel";
import { parseReady, readyHref, routeHref } from "./route";
import { Shelf } from "./Shelf";
import { buildTree, nodeFor } from "./tree";

const need = (text: string, more: Partial<Need> = {}): Need => ({ id: `n-${text}`, kind: "other", text, done: false, ...more });
const g = (id: string, name: string, kind: string, parent: string | null, more: Partial<Group> = {}): Group => ({ id, name, kind, parent, note: null, state: null, status: null, ...more });
const model = (name: string, group: string | null, needs?: Need[], more: Partial<Model> = {}): Model => ({
  path: `projects/planter/${name}`,
  name,
  folder: "projects/planter",
  formats: [{ ext: "stl", path: `projects/planter/${name}.stl`, size: 1, modified: null }],
  preview: null,
  group,
  needs,
  ...more,
});

interface Shape {
  needs?: Need[];
  groups?: Group[];
  models?: Model[];
  status?: string | null;
  archived?: boolean;
  error?: string;
}
const project = ({ needs, groups = [], models = [], status = "designing", archived, error }: Shape, id = "planter"): Project => ({
  id,
  path: `projects/${id}`,
  revision: "r0",
  title: id,
  status,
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
  tree: { revision: "r1", error: error ?? null, archived, needs, groups, wanted: [], missing: [] },
});
const texts = (held: readonly Held[]) => held.map((h) => needText(h.need));

const pot = (more: Partial<Group> = {}) => g("pot", "Pot", "part", "sw", { needs: [need("measure")], ...more });
const nested = () =>
  project({
    needs: [need("colour"), need("met already", { done: true })],
    groups: [g("sw", "Self-watering", "design", null, { needs: [need("wick")] }), pot(), g("tray", "Tray", "part", "sw")],
    models: [model("pot-90", "pot", [need("shelf")]), model("tray-1", "tray"), model("bare", null)],
  });

describe("what holds a model", () => {
  it("is its own needs, every group's above it and the project's, each naming where it is set", () => {
    const p = nested();
    const tree = buildTree(p);
    expect(holding(tree, p.models[0]).map((h) => [needText(h.need), h.where.kind, h.where.name])).toEqual([
      ["shelf", "model", "pot-90"],
      ["measure", "group", "Pot"],
      ["wick", "group", "Self-watering"],
      ["colour", "project", "planter"],
    ]);
    expect(texts(holding(tree, p.models[2]))).toEqual(["colour"]);
  });

  it("counts a kind it does not know unless done, by its text or its kind", () => {
    const p = project({ needs: [need("ASA, black", { kind: "supply" }), need("", { kind: "odd" }), need("x", { kind: "later", done: true })], models: [model("a", null)] });
    expect(texts(holding(buildTree(p), p.models[0]))).toEqual(["ASA, black", "odd need"]);
  });
});

describe("what a card counts", () => {
  it("covers everything live inside, and a group itself and below", () => {
    const p = nested();
    const tree = buildTree(p);
    expect(texts(projectNeeds(p))).toEqual(["colour", "wick", "measure", "shelf"]);
    expect(texts(needsBelow(nodeFor(tree, "pot"), tree))).toEqual(["measure", "shelf"]);
    expect(texts(needsBelow(nodeFor(tree, "tray"), tree))).toEqual([]);
  });

  it("leaves out archived things and anything inside them, even while they are shown", () => {
    const p = nested();
    p.tree.groups[1] = pot({ archived: true });
    expect(texts(projectNeeds(p))).toEqual(["colour", "wick"]);
    const shown = buildTree(p, true);
    expect(texts(needsBelow(nodeFor(shown, "sw"), shown))).toEqual(["wick"]);
    expect(holding(shown, p.models[0])).toEqual([]);
    p.tree.archived = true;
    expect(projectNeeds(p)).toEqual([]);
  });

  it("leaves a superseded iteration out of the project's card, not out of the group's", () => {
    const p = project({
      groups: [g("tray", "Tray", "part", null), g("v1", "v1", "iteration", "tray", { state: "superseded", needs: [need("old")] }), g("v2", "v2", "iteration", "tray", { state: "current", needs: [need("new")] })],
      models: [model("tray-v1", "v1", [need("older")])],
    });
    expect(texts(projectNeeds(p))).toEqual(["new"]);
    const tree = buildTree(p);
    expect(texts(needsBelow(nodeFor(tree, "tray"), tree))).toEqual(["old", "older", "new"]);
  });

  it("names the first two and counts the rest", () => {
    const html = renderToStaticMarkup(<CardNeeds held={projectNeeds(nested())} />);
    expect(html).toContain("<span>colour</span>");
    expect(html).toContain("<span>wick</span>");
    expect(html).not.toContain("<span>measure</span>");
    expect(html).toContain("+2 more");
    expect(renderToStaticMarkup(<CardNeeds held={[]} />)).toBe("");
  });

  it("is drawn on group and model cards, and gone once ticked", () => {
    const page = (p: Project, group: string | null) =>
      renderToStaticMarkup(<ProjectPage project={p} homeHref="?" onHome={() => {}} modelHref={() => "?"} onModel={() => {}} group={group} />);
    const card = (html: string, attr: string) => html.slice(html.indexOf(attr)).split("</a>")[0];
    expect(card(page(nested(), "sw"), 'data-group="pot"')).toContain('data-card-needs="2"');
    expect(card(page(nested(), "pot"), 'data-model="projects/planter/pot-90"')).toContain('data-card-needs="1"');
    const ticked = nested();
    ticked.models[0] = model("pot-90", "pot", [need("shelf", { done: true })]);
    expect(card(page(ticked, "pot"), 'data-model="projects/planter/pot-90"')).not.toContain("data-card-needs");
  });
});

describe("ready to print", () => {
  const m = () => model("a", null);
  const gcode = (ext: string) => ({ formats: [{ ext, path: `a.${ext}`, size: 1, modified: null }] });
  it.each<[string, boolean, Shape]>([
    ["a live printable model that nothing holds", true, { models: [m()] }],
    ["no status at all", true, { status: null, models: [m()] }],
    ["only met needs", true, { needs: [need("x", { done: true })], models: [m()] }],
    ["one held model beside one that is not", true, { models: [model("held", null, [need("x")]), m()] }],
    ["a need on the project", false, { needs: [need("x")], models: [m()] }],
    ["a need on a group above", false, { groups: [g("a", "A", "design", null, { needs: [need("x")] }), g("b", "B", "part", "a")], models: [model("m", "b")] }],
    ["done", false, { status: "done", models: [m()] }],
    ["shelved", false, { status: "shelved", models: [m()] }],
    ["archived", false, { archived: true, models: [m()] }],
    ["no models", false, {}],
    ["only a CAD file", false, { models: [model("a", null, [], gcode("step"))] }],
    ["only an archived model", false, { models: [model("a", null, [], { archived: true })] }],
    ["only a model in an archived group", false, { groups: [g("a", "A", "part", null, { archived: true })], models: [model("m", "a")] }],
    ["only a superseded iteration's model", false, { groups: [g("a", "v1", "iteration", null, { state: "superseded" })], models: [model("m", "a")] }],
    ["a library.yaml that cannot be read", false, { error: "bad", models: [m()] }],
  ])("%s: %s", (_, want, shape) => {
    expect(isReady(project(shape))).toBe(want);
  });

  it("filters the front page to exactly those, and counts them", () => {
    const projects = [project({ models: [m()] }, "go"), project({ needs: [need("x")], models: [m()] }, "wait"), project({ archived: true, models: [m()] }, "old")];
    const draw = (ready: boolean) =>
      renderToStaticMarkup(<Shelf projects={projects} loose={[{ path: "misc", models: [m()] }]} order="nearest" onOrder={() => {}} now={0} ready={ready} showArchived />);
    const ids = (html: string) => [...html.matchAll(/data-project="([^"]+)"/g)].map((x) => x[1]).sort();
    expect(ids(draw(false))).toEqual(["go", "old", "wait"]);
    expect(ids(draw(true))).toEqual(["go"]);
    expect(draw(true)).not.toContain("data-loose");
    expect(draw(false)).toContain("Ready to print · 1");
  });

  it("is kept in the URL, through opening a project and back", () => {
    const on = readyHref("http://x/?order=most", true);
    expect(on).toBe("/?order=most&ready=1");
    expect(parseReady("?order=most&ready=1")).toBe(true);
    expect(routeHref(`http://x${on}`, { project: "go", model: null })).toContain("ready=1");
    expect(readyHref(`http://x${on}`, false)).toBe("/?order=most");
  });
});

describe("the queue", () => {
  it("warns once per need, of how many of what was added are held", () => {
    const p = nested();
    const paths = p.models.map((m) => m.path);
    const w = queueWarning([p], [...paths, "misc/cube"])!;
    expect([w.added, w.held, texts(w.needs)]).toEqual([4, 3, ["shelf", "measure", "wick", "colour"]]);
    const html = renderToStaticMarkup(<QueueWarningNote warning={w} onClose={() => {}} />);
    expect(html).toContain("Added 4 models, 3 of them not ready to print");
    expect(html).toContain("set on Pot");
    expect(html).toContain("the project, planter");
    expect(queueWarning([project({ models: [model("a", null)] })], ["projects/planter/a"])).toBeNull();
  });

  it("marks a row whose model is held, and only that", () => {
    const p = project({ models: [model("held", null, [need("measure")]), model("free", null)] });
    const library: Library = { projects: [p], loose: [], notes: [] };
    const rows = p.models.map((m) => ({ model: m.path, qty: 1, state: "queued", missing: false }));
    const html = renderToStaticMarkup(
      <QueuePanel library={library} queue={{ revision: "q", error: null, rows }} trees={(x) => buildTree(x)} folded={new Set()} onFold={() => {}} projectHref={() => "?"} onProject={() => {}} onModel={() => {}} />,
    );
    const [, held, free] = html.split("data-queue-row=");
    expect(held).toContain("Not ready — measure");
    expect(free).not.toContain("Not ready");
  });
});

describe("the list", () => {
  it("shows met needs ticked, inherited ones by where they are set, and an unknown kind unchangeable", () => {
    const p = nested();
    const tree = buildTree(p);
    const writes = { add: async () => {}, addSupply: async () => {}, addTest: async () => {}, fail: async () => {}, change: async () => {}, remove: async () => {} };
    const html = renderToStaticMarkup(
      <NeedsList needs={[need("done one", { done: true }), need("ASA, black", { kind: "later" })]} inherited={holding(tree, p.models[0]).slice(1)} revision="r1" writes={writes} />,
    );
    expect(html).toMatch(/data-need="n-done one"><input[^>]*checked=""/);
    expect(html).toMatch(/data-need="n-ASA, black"><input[^>]*disabled=""/);
    expect(html.match(/aria-label="Remove the need/g)).toHaveLength(1);
    expect(html).toContain("set on Self-watering");
    expect(html).toContain("Needs measurements");
    expect(renderToStaticMarkup(<NeedsList needs={[]} revision="r1" />)).toBe("");
  });
});
