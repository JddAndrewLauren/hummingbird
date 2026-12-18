// Moving (#930): what the Move picker offers, over two projects shaped like
// the fixture's nested one and a flat one.
import { describe, expect, it } from "vitest";
import type { Group, Library, Model, Project } from "./library";
import { canMove, destinations, groupThing, looseThing, modelThing, wantedThing, whereNow } from "./move";
import { buildTree } from "./tree";

const g = (id: string, name: string, kind: string, parent: string | null): Group => ({ id, name, kind, parent, note: null, state: null, status: null });
const model = (dir: string, name: string, group: string | null): Model => ({ path: `${dir}/${name}`, name, folder: dir, formats: [], preview: null, group });
const project = (id: string, title: string, groups: Group[], models: Model[], error: string | null = null): Project => ({
  id,
  path: `projects/${id}`,
  title,
  status: null,
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  revision: "w1",
  counts: { models: models.length, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models,
  sources: [],
  tree: { revision: "r", error, groups, wanted: [], missing: [] },
});

const herb = project(
  "herb-planter",
  "Herb planter",
  [g("sw", "Self-watering", "design", null), g("pl", "Plain", "design", null), g("pot", "Pot", "part", "sw"), g("v90", "90 mm", "variation", "pot"), g("v110", "110 mm", "variation", "pot")],
  [model("projects/herb-planter", "pot-90mm", "v90"), model("projects/herb-planter", "loose", null)],
);
const cable = project("cable-tidy", "Cable tidy", [g("clips", "Clips", "part", null)], [model("projects/cable-tidy", "clip-small", null)]);
const broken = project("broken", "Broken", [], [], "library.yaml does not parse");
// The thing's own project is listed first wherever it sits in the scan.
const library: Library = { projects: [cable, broken, herb], loose: [], notes: [] };

const pot = groupThing(herb, buildTree(herb).byId.get("pot")!);
const label = (p: { project: Project; group: string | null }) => `${p.project.id}:${p.group ?? ""}`;

describe("the Move picker", () => {
  it("lists other projects' groups, its own project first, and omits the thing, its descendants and where it is", () => {
    const places = destinations(library, pot).map(label);
    expect(places).toEqual(["herb-planter:", "herb-planter:pl", "cable-tidy:", "cable-tidy:clips"]);
    // Not Pot itself, not its variations, not Self-watering (where it is), never the unreadable project.
    for (const gone of ["herb-planter:pot", "herb-planter:v90", "herb-planter:v110", "herb-planter:sw", "broken:"]) expect(places).not.toContain(gone);
  });

  it("narrows by every word typed, over the place's whole path, and its first hit is what Enter moves to", () => {
    expect(destinations(library, pot, "cable").map(label)).toEqual(["cable-tidy:", "cable-tidy:clips"]);
    expect(destinations(library, pot, "tidy CLI").map(label)).toEqual(["cable-tidy:clips"]);
    expect(destinations(library, pot, "nowhere")).toEqual([]);
  });

  it("says each place's path and kind", () => {
    const clips = destinations(library, pot, "clips")[0];
    expect(clips).toMatchObject({ name: "Clips", kind: "part", path: ["Cable tidy", "Clips"], depth: 1 });
    expect(destinations(library, pot, "cable")[0]).toMatchObject({ kind: "project", depth: 0 });
  });

  it("offers a model every group but the one it is in", () => {
    const pot90 = modelThing(herb, herb.models[0]);
    const places = destinations(library, pot90).map(label);
    expect(places).not.toContain("herb-planter:v90");
    expect(places).toContain("herb-planter:");
    expect(places).toContain("herb-planter:pot");
    // A top-level model is not offered the top level.
    expect(destinations(library, modelThing(herb, herb.models[1])).map(label)).not.toContain("herb-planter:");
  });

  it("offers a wanted model every group but the one it is in", () => {
    const wick = wantedThing(herb, { id: "w1", name: "Wick clip", source: null, group: "pot" });
    const places = destinations(library, wick).map(label);
    expect(places).not.toContain("herb-planter:pot");
    expect(places).toContain("herb-planter:v90");
    expect(places).toContain("cable-tidy:clips");
    expect(whereNow(library, wick)).toBe("Herb planter › Self-watering › Pot");
  });

  it("offers a loose model every project's places, and says it is loose", () => {
    const cube = looseThing(model("misc/calibration", "cube-20mm", null));
    const places = destinations(library, cube).map(label);
    expect(places).toContain("herb-planter:");
    expect(places).toContain("cable-tidy:clips");
    expect(places).not.toContain("broken:");
    expect(whereNow(library, cube)).toBe("a loose folder, misc/calibration");
  });

  it("says where the thing is now", () => {
    expect(whereNow(library, pot)).toBe("Herb planter › Self-watering");
    expect(whereNow(library, modelThing(herb, herb.models[0]))).toBe("Herb planter › Self-watering › Pot › 90 mm");
    expect(whereNow(library, modelThing(cable, cable.models[0]))).toBe("Cable tidy");
  });
});

describe("drag targets", () => {
  const tree = buildTree(herb);
  it("take what canMove allows", () => {
    expect(canMove(pot, herb, tree, tree.byId.get("pl")!)).toBe(true);
    expect(canMove(pot, herb, tree, tree.byId.get("v90")!)).toBe(false);
    expect(canMove(pot, herb, tree, tree.byId.get("pot")!)).toBe(false);
    expect(canMove(pot, herb, tree, tree.byId.get("sw")!)).toBe(false);
    expect(canMove(pot, herb, tree, tree.root)).toBe(true);
  });
});
