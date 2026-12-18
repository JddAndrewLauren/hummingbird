import { describe, expect, it } from "vitest";
import type { Project } from "./library";
import { sortProjects, statusRank, weight } from "./order";

const p = (id: string, over: Partial<Project> = {}): Project => ({
  id,
  path: `projects/${id}`,
  revision: "r0",
  title: id,
  status: null,
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [] },
  changed: null,
  next_step: "",
  models: [],
  sources: [],
  ...over,
});

const ids = (ps: Project[]) => ps.map((x) => x.id);

describe("nearest the printer", () => {
  it("puts printing first and shelved last", () => {
    const ps = [p("s", { status: "shelved" }), p("d", { status: "done" }), p("pr", { status: "printing" }), p("de", { status: "designing" })];
    expect(ids(sortProjects(ps, "nearest"))).toEqual(["pr", "de", "d", "s"]);
  });
  it("ranks a missing or unknown status with idea", () => {
    expect(statusRank(null)).toBe(statusRank("idea"));
    expect(statusRank("someday")).toBe(statusRank("idea"));
  });
  it("breaks ties by how much is in the project", () => {
    const ps = [p("small", { status: "idea" }), p("big", { status: "idea", counts: { models: 4, sources: 0, log: 0, links: 0 } })];
    expect(ids(sortProjects(ps, "nearest"))).toEqual(["big", "small"]);
  });
});

describe("most in it", () => {
  it("weighs models, sources, log, links and words", () => {
    expect(weight(p("x", { words: 250, counts: { models: 2, sources: 1, log: 3, links: 1 } }))).toBe(9.5);
    const ps = [p("a", { words: 100 }), p("b", { counts: { models: 3, sources: 0, log: 0, links: 0 } })];
    expect(ids(sortProjects(ps, "most"))).toEqual(["b", "a"]);
  });
});

describe("recent", () => {
  it("puts the newest change first and no history last", () => {
    const ps = [p("old", { changed: 10 }), p("none"), p("new", { changed: 20 })];
    expect(ids(sortProjects(ps, "recent"))).toEqual(["new", "old", "none"]);
  });
});

it("ends every order on the title, and never mutates its input", () => {
  const ps = [p("b"), p("a")];
  expect(ids(sortProjects(ps, "most"))).toEqual(["a", "b"]);
  expect(ids(ps)).toEqual(["b", "a"]);
});
