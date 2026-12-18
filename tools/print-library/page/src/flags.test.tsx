// Star and archive (#932): what is hidden, what is counted, what comes
// first, and how the front page and a project page draw it. Server-rendered,
// so no DOM.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { archivedIn, goneGroups, liveModels, starredThings } from "./flags";
import type { Group, Library, Model, Project } from "./library";
import { ORDERS, sortProjects } from "./order";
import { ProjectPage } from "./ProjectPage";
import { searchLibrary } from "./search";
import { Shelf } from "./Shelf";
import { buildTree } from "./tree";

const dir = "projects/herb-planter/designs";
const model = (name: string, group: string | null, more: Partial<Model> = {}): Model => ({
  path: `${dir}/${name}`,
  name,
  folder: dir,
  formats: [{ ext: "stl", path: `${dir}/${name}.stl`, size: 100, modified: null }],
  preview: `${dir}/${name}.stl`,
  group,
  ...more,
});
const g = (id: string, name: string, kind: string, parent: string | null, more: Partial<Group> = {}): Group => ({ id, name, kind, parent, note: null, state: null, status: null, ...more });

const herb = (more: { groups?: Group[]; models?: Model[]; starred?: boolean; archived?: boolean } = {}): Project => ({
  id: "herb-planter",
  path: "projects/herb-planter",
  revision: "r0",
  title: "Modular herb planter",
  status: "designing",
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: 5, sources: 0, log: 0, links: 0 },
  changed: 100,
  next_step: "",
  models: more.models ?? [model("pot-90mm", "v90"), model("pot-110mm", "v110"), model("tray-v1", "i1"), model("tray-v2", "i2"), model("clip", null)],
  sources: [],
  tree: {
    revision: "r1",
    error: null,
    starred: more.starred,
    archived: more.archived,
    groups: more.groups ?? [
      g("sw", "Self-watering", "design", null),
      g("pot", "Pot", "part", "sw"),
      g("v90", "90 mm", "variation", "pot"),
      g("v110", "110 mm", "variation", "pot"),
      g("tray", "Drip tray", "part", "sw"),
      g("i1", "v1", "iteration", "tray", { state: "superseded" }),
      g("i2", "v2", "iteration", "tray", { state: "current" }),
    ],
    wanted: [],
    missing: [],
  },
});
const flat = (id: string, title: string, status: string, changed: number, flags: { starred?: boolean; archived?: boolean } = {}): Project => ({
  ...herb(),
  id,
  path: `projects/${id}`,
  title,
  status,
  changed,
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  models: [],
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [], ...flags },
});
const withGroups = (fn: (gs: Group[]) => Group[]) => herb({ groups: fn(herb().tree.groups) });
const flagged = (id: string, f: Partial<Group>) => (gs: Group[]) => gs.map((x) => (x.id === id ? { ...x, ...f } : x));

describe("what archiving hides and what is counted", () => {
  const p = withGroups(flagged("pot", { archived: true }));

  it("hides an archived group and everything inside it", () => {
    expect([...goneGroups(p)].sort()).toEqual(["pot", "v110", "v90"]);
    expect(liveModels(p).map((m) => m.name)).toEqual(["tray-v1", "tray-v2", "clip"]);
  });

  it("leaves an archived group's models out of its parent's and the project's counts; the group still counts what it holds", () => {
    const tree = buildTree(p);
    const sw = tree.byId.get("sw")!;
    expect(sw.children.map((c) => c.id)).toEqual(["tray"]);
    expect(sw.models).toBe(2);
    expect(tree.root.models).toBe(3);
    expect(tree.byId.get("pot")!.models).toBe(2);
    expect(tree.byId.get("v90")!.gone).toBe(true);
  });

  it("shows archived things again when asked, still uncounted", () => {
    const tree = buildTree(p, true);
    expect(tree.byId.get("sw")!.children.map((c) => c.id)).toEqual(["pot", "tray"]);
    expect(tree.root.models).toBe(3);
  });

  it("leaves an archived model out of its group and its counts", () => {
    const q = herb({ models: [model("pot-90mm", "v90", { archived: true }), model("pot-110mm", "v110")] });
    const tree = buildTree(q);
    expect(tree.byId.get("v90")!.files).toEqual([]);
    expect(tree.byId.get("pot")!.models).toBe(1);
    expect(archivedIn(q)).toBe(1);
  });

  it("counts what is archived on a project's page, not what is inside it again", () => {
    expect(archivedIn(p)).toBe(1);
  });
});

describe("what starring brings to the front", () => {
  it("puts a starred group first among its siblings, but leaves iterations in their order", () => {
    const tree = buildTree(withGroups((gs) => flagged("tray", { starred: true })(flagged("i1", { starred: true })(gs))));
    expect(tree.byId.get("sw")!.children.map((c) => c.id)).toEqual(["tray", "pot"]);
    expect(tree.byId.get("tray")!.children.map((c) => c.id)).toEqual(["i1", "i2"]);
    const plain = buildTree(withGroups(flagged("i2", { starred: true })));
    expect(plain.byId.get("tray")!.children.map((c) => c.id)).toEqual(["i1", "i2"]);
  });

  it("puts a starred file first among the files beside it", () => {
    const tree = buildTree(herb({ groups: [], models: [model("a", null), model("b", null, { starred: true })] }));
    expect(tree.root.files.map((m) => m.name)).toEqual(["b", "a"]);
  });

  it("puts a starred project first in all three orders", () => {
    const projects = [flat("a", "Alpha", "printing", 300), flat("b", "Bravo", "shelved", 1, { starred: true }), flat("c", "Charlie", "idea", 200)];
    for (const o of ORDERS) expect(sortProjects(projects, o.id)[0].id).toBe("b");
  });

  it("lists starred groups and models from live projects only, and nothing archived", () => {
    const p = herb({
      groups: [g("sw", "Self-watering", "design", null, { starred: true }), g("pot", "Pot", "part", "sw", { archived: true }), g("v90", "90 mm", "variation", "pot", { starred: true })],
      models: [model("pot-90mm", "v90", { starred: true }), model("clip", null, { starred: true })],
    });
    const gone = { ...flat("old", "Old", "done", 1, { archived: true }), tree: { ...p.tree, archived: true } };
    const things = starredThings({ projects: [p, gone], loose: [], notes: [] });
    expect(things.map((t) => [t.kind, t.name, t.group])).toEqual([
      ["group", "Self-watering", "sw"],
      ["model", "clip", null],
    ]);
  });
});

describe("search", () => {
  const p = herb({ groups: [g("sw", "Basil pot", "design", null, { archived: true }), g("b", "Basil tray", "part", null, { starred: true })], models: [model("basil-90", "sw"), model("basil-clip", null)] });
  const library: Library = { projects: [p, flat("basil", "Basil shelf", "idea", 1, { archived: true })], loose: [], notes: [{ path: "kb/basil.md", title: "Basil", group: "kb" }] };

  it("never finds anything archived, and lists starred matches first", () => {
    const hits = searchLibrary(library, "basil");
    expect(hits.map((h) => h.title)).toEqual(["Basil tray", "basil-clip", "Basil"]);
    expect(hits[0].starred).toBe(true);
  });
});

describe("drawn", () => {
  it("the front page has a Starred row linking to a starred group and a starred model, and hides archived projects behind the chip", () => {
    const p = herb({ starred: true, groups: [g("sw", "Self-watering", "design", null, { starred: true })], models: [model("clip", null, { starred: true })] });
    const projects = [p, flat("old", "Old shelf", "done", 1, { archived: true })];
    const library: Library = { projects, loose: [], notes: [] };
    const draw = (show: boolean) =>
      renderToStaticMarkup(
        <Shelf projects={projects} order="recent" onOrder={() => {}} now={0} starred={starredThings(library)} starredHref={(s) => `#${s.target}`} showArchived={show} />,
      );
    const html = draw(false);
    expect(html).toContain('data-starred-thing="sw"');
    expect(html).toContain('data-starred-thing="projects/herb-planter/designs/clip"');
    expect(html).toContain("Archived · 1");
    expect(html).not.toContain('data-project="old"');
    expect(html).toContain("data-starred");
    expect(draw(true)).toContain('class="card interactive project-card arch"');
  });

  it("a project page leaves an archived group out of the outline and cards until the chip shows it, dimmed, with Unarchive", () => {
    const p = withGroups(flagged("pot", { archived: true }));
    const draw = (show: boolean) => renderToStaticMarkup(<ProjectPage project={p} group="sw" homeHref="/" onHome={() => {}} modelHref={() => "#"} onModel={() => {}} onFlag={() => {}} showArchived={show} />);
    const hidden = draw(false);
    expect(hidden).not.toContain('data-outline="pot"');
    expect(hidden).not.toContain('data-group="pot"');
    expect(hidden).toContain("data-archived-chip");
    const shown = draw(true);
    expect(shown).toContain('data-outline="pot"');
    expect(shown).toContain('class="card interactive group-card  arch"');
    expect(shown).toContain('aria-label="Unarchive this group"');
  });
});
