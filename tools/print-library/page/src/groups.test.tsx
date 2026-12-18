// Groups inside a project (#929), over the fixture's nested project's shape:
// the tree the page builds from the scan, New's default at each level, and
// the outline, breadcrumbs and cards drawn from it. Server-rendered, so no
// DOM: a rename is a new project from the service, drawn again.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Group, Model, Project } from "./library";
import { NewCard } from "./NewCard";
import { ProjectPage } from "./ProjectPage";
import { parseRoute, routeHref } from "./route";
import { buildTree, newDefault, nodeFor, pathTo, superseded } from "./tree";

const dir = "projects/herb-planter/designs";
const model = (name: string, group: string | null): Model => ({
  path: `${dir}/${name}`,
  name,
  folder: dir,
  formats: [{ ext: "stl", path: `${dir}/${name}.stl`, size: 100, modified: null }],
  preview: `${dir}/${name}.stl`,
  group,
});
const g = (id: string, name: string, kind: string, parent: string | null, more: Partial<Group> = {}): Group => ({ id, name, kind, parent, note: null, state: null, status: null, ...more });

const groups: Group[] = [
  g("sw", "Self-watering", "design", null, { note: "The one being printed." }),
  g("pl", "Plain", "design", null),
  g("pot", "Pot", "part", "sw", { status: "designing" }),
  g("v90", "90 mm", "variation", "pot"),
  g("v110", "110 mm", "variation", "pot"),
  g("tray", "Drip tray", "part", "sw"),
  g("i1", "v1 first try", "iteration", "tray", { state: "superseded" }),
  g("i2", "v2 6 mm lower", "iteration", "tray", { state: "current" }),
  g("saucer", "Saucer", "part", "sw"),
];
const project = (gs: Group[] = groups): Project => ({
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
  counts: { models: 6, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [model("pot-90mm", "v90"), model("pot-110mm", "v110"), model("drip-tray-v1", "i1"), model("drip-tray-v2", "i2"), model("pot-plain", "pl"), model("loose-clip", null)],
  sources: [],
  tree: {
    revision: "r1",
    error: null,
    groups: gs,
    wanted: [{ id: "w1", name: "Wick clip", source: "https://example.com/wick-clip", group: "pot" }],
    missing: [{ path: `${dir}/saucer-plain`, name: "Saucer (plain)", group: "pl" }],
  },
});

describe("the tree", () => {
  const tree = buildTree(project());
  it("nests groups by parent, in the file's order, and places each model", () => {
    expect(tree.root.children.map((n) => n.name)).toEqual(["Self-watering", "Plain"]);
    expect(nodeFor(tree, "sw").children.map((n) => n.name)).toEqual(["Pot", "Drip tray", "Saucer"]);
    expect(tree.root.files.map((m) => m.name)).toEqual(["loose-clip"]);
    expect(nodeFor(tree, "i2").files.map((m) => m.name)).toEqual(["drip-tray-v2"]);
  });
  it("counts models and wanted ones below each group", () => {
    expect(nodeFor(tree, "pot").total).toBe(3);
    expect(nodeFor(tree, "sw").total).toBe(5);
    expect(tree.root.total).toBe(7);
  });
  it("walks the path from the top level", () => {
    expect(pathTo(nodeFor(tree, "v90")).map((n) => n.name)).toEqual(["Modular herb planter", "Self-watering", "Pot", "90 mm"]);
    expect(superseded(nodeFor(tree, "i1"))).toBe(true);
    expect(superseded(nodeFor(tree, "i2"))).toBe(false);
  });
  it("puts a group whose parent names nothing at the top level", () => {
    const t = buildTree(project([...groups, g("odd", "Odd", "group", "gone")]));
    expect(t.root.children.map((n) => n.id)).toContain("odd");
  });
});

describe("New's default", () => {
  const tree = buildTree(project());
  it("offers a design beside designs", () => {
    expect(newDefault(tree.root)).toEqual({ what: "group", kind: "design" });
  });
  it("offers whatever the level holds most of", () => {
    expect(newDefault(nodeFor(tree, "sw"))).toEqual({ what: "group", kind: "part" });
    expect(newDefault(nodeFor(tree, "pot"))).toEqual({ what: "group", kind: "variation" });
  });
  it("offers the next level down in an empty group", () => {
    expect(newDefault(nodeFor(tree, "saucer"))).toEqual({ what: "group", kind: "variation" });
    const t = buildTree(project([g("d", "D", "design", null), g("v", "V", "variation", null), g("e", "E", "group", null)]));
    expect(newDefault(nodeFor(t, "d"))).toEqual({ what: "group", kind: "part" });
    expect(newDefault(nodeFor(t, "v"))).toEqual({ what: "group", kind: "iteration" });
    expect(newDefault(nodeFor(t, "e"))).toEqual({ what: "group", kind: "group" });
  });
  it("offers a model where files already are", () => {
    expect(newDefault(nodeFor(tree, "i2")).what).toBe("model");
    expect(newDefault(nodeFor(tree, "v90")).what).toBe("model");
    const flat = buildTree({ ...project([]), models: [model("a", null)] });
    expect(newDefault(flat.root).what).toBe("model");
  });
  it("opens on that default, in the open level", () => {
    const tree = buildTree(project());
    const html = renderToStaticMarkup(<NewCard root={tree.root} at={nodeFor(tree, "saucer")} onAdd={async () => {}} onClose={() => {}} />);
    expect(html).toMatch(/<button type="button" class="chip on" aria-pressed="true">Variation<\/button>/);
    expect(html).toContain('placeholder="Name the variation"');
    expect(html).toMatch(/<option value="saucer" selected="">/);
    expect(html).toContain("pick the one that fits");
  });
});

const page = (p: Project, group: string | null, edit = true) =>
  renderToStaticMarkup(
    <ProjectPage project={p} group={group} homeHref="/" onHome={() => {}} modelHref={(m) => `/?model=${m.name}`} onModel={() => {}} onEdit={edit ? async () => {} : undefined} />,
  );
const crumbs = (html: string) => [...(html.match(/<nav class="crumbs"[^]*?<\/nav>/)?.[0] ?? "").matchAll(/>([^<>]+)<\/(?:a|b)>/g)].map((m) => m[1]);

describe("inside a group", () => {
  it("shows the breadcrumbs down to it, and the outline unfolded to it", () => {
    const html = page(project(), "v90");
    expect(crumbs(html)).toEqual(["Projects", "Modular herb planter", "Self-watering", "Pot", "90 mm"]);
    expect(html).toMatch(/<a href="[^"]*" data-outline="v90" aria-current="page">/);
    expect(html).toContain('data-outline="pot"');
    // Folded: the drip tray's iterations are not drawn until it is unfolded.
    expect(html).not.toContain('data-outline="i1"');
  });
  it("sections child groups by kind, with the kind's meaning", () => {
    const html = page(project(), "pot");
    expect(html).toContain("2 variations — pick the one that fits");
    expect(html).toMatch(/data-group="v90"[^]*data-group="v110"/);
    expect(html).toContain("Wick clip");
    expect(html).toContain('href="https://example.com/wick-clip"');
  });
  it("strikes through a superseded iteration and offers to make it current", () => {
    const tray = page(project(), "tray");
    expect(tray).toContain("2 iterations — the latest replaces the earlier");
    expect(tray).toMatch(/class="card interactive group-card superseded" href="[^"]*" data-group="i1"/);
    expect(page(project(), "i1")).toContain("Make current");
    expect(page(project(), "i2")).not.toContain("Make current");
  });
  it("edits the name, description, kind and a part's status in place", () => {
    const html = page(project(), "pot");
    expect(html).toMatch(/<h2 class="ed[^"]*" role="button" tabindex="0" title="Edit name">Pot<\/h2>/);
    expect(html).toContain('aria-label="Kind"');
    expect(html).toMatch(/<select class="pill sel st-designing" aria-label="Status"/);
    expect(html).toContain("Add a description");
    // Read-only without a writer.
    expect(page(project(), "pot", false)).not.toMatch(/<(input|textarea|select)/);
  });
  it("shows an entry whose file is gone as missing", () => {
    const html = page(project(), "pl");
    expect(html).toContain('data-missing="projects/herb-planter/designs/saucer-plain"');
    expect(html).toContain("1 model · 1 missing");
  });
  it("says an empty group is empty", () => {
    expect(page(project(), "saucer")).toContain("Nothing in here yet.");
  });
  it("draws a rename in the outline, the breadcrumbs and the cards", () => {
    const renamed = project(groups.map((x) => (x.id === "v90" ? { ...x, name: "90 mm wide" } : x)));
    const inside = page(renamed, "v90");
    expect(crumbs(inside).at(-1)).toBe("90 mm wide");
    expect(inside).toMatch(/data-outline="v90"[^]*?<span class="nm">90 mm wide<\/span>/);
    const parent = page(renamed, "pot");
    expect(parent).toMatch(/data-group="v90"[^]*?<h3>90 mm wide<\/h3>/);
    expect(parent).not.toContain(">90 mm<");
  });
  it("keeps the group in the URL", () => {
    expect(parseRoute("?project=herb-planter&group=v90")).toEqual({ project: "herb-planter", group: "v90", model: null, doc: null });
    expect(routeHref("http://h/?project=herb-planter&group=v90", { project: "herb-planter", group: null, model: null })).toBe("/?project=herb-planter");
  });
});
