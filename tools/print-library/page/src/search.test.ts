// Search over the scan (#928): names only, each hit saying where it lives.
import { describe, expect, it } from "vitest";
import type { Library, Model, Project } from "./library";
import { isSearchHotkey, searchLibrary } from "./search";

const model = (path: string): Model => {
  const i = path.lastIndexOf("/");
  return { path, name: path.slice(i + 1), folder: path.slice(0, i), formats: [], preview: null, group: null };
};
const project = (id: string, title: string, more: Partial<Project> = {}): Project => ({
  id,
  path: `projects/${id}`,
  revision: "r0",
  title,
  status: null,
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [],
  sources: [],
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [] },
  ...more,
});

const library: Library = {
  projects: [
    project("herb-planter", "Modular herb planter", {
      tags: ["garden", "kitchen"],
      description: "A stackable windowsill planter with a reservoir.",
      models: [model("projects/herb-planter/designs/self-watering/wick-holder"), model("projects/herb-planter/designs/plain/pot-plain")],
    }),
    project("cable-tidy", "Desk cable tidy", { models: [model("projects/cable-tidy/clip-large")] }),
  ],
  loose: [{ path: "misc/calibration", models: [model("misc/calibration/cube-20mm")] }],
  notes: [
    { path: "kb/materials/petg.md", title: "PETG", group: "materials" },
    { path: "resources/suppliers.md", title: "Filament suppliers", group: "resources" },
  ],
};

describe("searchLibrary", () => {
  it("lists nothing for an empty query", () => {
    expect(searchLibrary(library, "  ")).toEqual([]);
  });
  it("finds a model by name, with the project it lives in", () => {
    const hits = searchLibrary(library, "wick");
    expect(hits).toHaveLength(1);
    expect(hits[0]).toMatchObject({ kind: "model", title: "wick-holder", where: "Modular herb planter", project: "herb-planter" });
    expect(hits[0].target).toBe("projects/herb-planter/designs/self-watering/wick-holder");
  });
  it("says a loose model lives in its folder", () => {
    expect(searchLibrary(library, "cube")[0]).toMatchObject({ kind: "model", where: "misc/calibration", project: null });
  });
  it("matches a project by title, description or tag", () => {
    for (const q of ["herb", "windowsill", "KITCHEN"]) {
      expect(searchLibrary(library, q)[0]).toMatchObject({ kind: "project", title: "Modular herb planter", target: "herb-planter" });
    }
  });
  it("matches a note by its title or its file name, and says where it is", () => {
    expect(searchLibrary(library, "petg")[0]).toMatchObject({ kind: "note", title: "PETG", where: "kb/materials/petg.md" });
    expect(searchLibrary(library, "suppliers")[0]).toMatchObject({ kind: "note", target: "resources/suppliers.md" });
  });
  it("needs every word, in any order, and lists projects, then models, then notes", () => {
    expect(searchLibrary(library, "planter kitchen").map((h) => h.kind)).toEqual(["project"]);
    expect(searchLibrary(library, "pla").map((h) => h.kind)).toEqual(["project", "model"]);
  });
  it("puts a name match before a project that only mentions the word, so Enter opens what was named", () => {
    // The herb planter's description mentions a reservoir; no name does.
    const lib = { ...library, notes: [...library.notes, { path: "kb/reservoir.md", title: "Reservoirs", group: "kb" }] };
    expect(searchLibrary(lib, "reservoir").map((h) => h.kind)).toEqual(["note", "project"]);
  });
  it("does not search inside a document's text", () => {
    expect(searchLibrary(library, "nozzle")).toEqual([]);
  });
});

describe("searchLibrary, groups (#929)", () => {
  const g = (id: string, name: string, kind: string, parent: string | null) => ({ id, name, kind, parent, note: null, state: null, status: null });
  const withGroups: Library = {
    ...library,
    projects: library.projects.map((p) =>
      p.id === "herb-planter"
        ? { ...p, tree: { ...p.tree, groups: [g("sw", "Self-watering", "design", null), g("pot", "Pot", "part", "sw"), g("v90", "90 mm basil", "variation", "pot")] } }
        : p,
    ),
  };
  it("finds a group by name, with its project and the groups above it", () => {
    const hits = searchLibrary(withGroups, "basil");
    expect(hits).toEqual([{ kind: "group", title: "90 mm basil", where: "Modular herb planter › Self-watering › Pot", target: "v90", project: "herb-planter", groupKind: "variation" }]);
  });
  it("lists groups after projects and before models", () => {
    const lib = { ...withGroups, projects: withGroups.projects.map((p) => ({ ...p, title: p.id === "herb-planter" ? "Pot planter" : p.title })) };
    expect(searchLibrary(lib, "pot").map((h) => h.kind)).toEqual(["project", "group", "model"]);
  });
  it("does not loop on a group whose parents loop", () => {
    const looped: Library = { ...library, projects: [{ ...library.projects[0], tree: { ...library.projects[0].tree, groups: [g("a", "Alpha", "group", "b"), g("b", "Beta", "group", "a")] } }] };
    expect(searchLibrary(looped, "alpha")[0].where.split(" › ").length).toBeLessThanOrEqual(3);
  });
});

describe("isSearchHotkey", () => {
  const base = { key: "/", ctrlKey: false, metaKey: false, altKey: false, targetIsEditable: false, isComposing: false };
  it("is a plain / with no field focused", () => {
    expect(isSearchHotkey(base)).toBe(true);
  });
  it("does nothing while typing in a field, composing, or with a modifier", () => {
    expect(isSearchHotkey({ ...base, targetIsEditable: true })).toBe(false);
    expect(isSearchHotkey({ ...base, isComposing: true })).toBe(false);
    expect(isSearchHotkey({ ...base, metaKey: true })).toBe(false);
    expect(isSearchHotkey({ ...base, ctrlKey: true })).toBe(false);
    expect(isSearchHotkey({ ...base, altKey: true })).toBe(false);
    expect(isSearchHotkey({ ...base, key: "?" })).toBe(false);
  });
});
