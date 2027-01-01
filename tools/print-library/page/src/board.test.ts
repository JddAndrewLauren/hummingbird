// The board's rules: which column a card is in, what rides on what, and what
// a move comes to.
import { describe, expect, it } from "vitest";
import { cardsOf, COLUMNS, find, layOut, putBack, putDown, type Columns, type Item, type Move } from "./board";
import type { Group, Model, Project } from "./library";

const g = (id: string, kind: string, parent: string | null, more: Partial<Group> = {}): Group => ({ id, name: id, kind, parent, note: null, state: null, status: null, ...more });
const m = (name: string, group: string | null, more: Partial<Model> = {}): Model => ({ path: `projects/x/${name}`, name, folder: "projects/x", formats: [{ ext: "stl", path: `projects/x/${name}.stl`, size: 1, modified: null }], preview: null, group, ...more });
const project = (id: string, status: string | null, groups: Group[] = [], models: Model[] = [], archived = false): Project => ({
  id,
  path: `projects/${id}`,
  revision: "w1",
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
  tree: { revision: "t1", error: null, groups, wanted: [], missing: [], archived },
});

/** A design with two parts, one of them on its own in Printing. */
const planter = () =>
  project(
    "planter",
    "designing",
    [g("sw", "design", null), g("pot", "part", "sw", { status: "printing" }), g("tray", "part", "sw"), g("v1", "iteration", "tray", { state: "superseded" }), g("v2", "iteration", "tray", { state: "current" })],
    [m("pot-a", "pot"), m("tray-1", "v1"), m("tray-2", "v2"), m("clip", null), m("test-clip", null, { status: "done" })],
  );
const keys = (c: Columns) => Object.fromEntries(COLUMNS.filter((k) => c[k].length).map((k) => [k, c[k].map((x) => x.key)]));
const riders = (items: readonly Item[]): unknown[] => items.map((r) => (r.riders.length ? [r.name, riders(r.riders)] : r.name));

describe("what is on the board", () => {
  it("gives a project the column of its status, and idea when it has none it knows", () => {
    const at = layOut([project("a", "done"), project("b", null), project("c", "someday"), project("d", "shelved", [], [], true)], {});
    expect(at.done.map((c) => c.key)).toEqual(["project:a"]);
    expect(at.idea.map((c) => c.key).sort()).toEqual(["project:b", "project:c"]);
    // Archived: off the board.
    expect(at.shelved).toEqual([]);
  });

  it("gives a piece with a status a card, and lets the others ride on the nearest one", () => {
    const [own, ...pieces] = cardsOf(planter());
    // The superseded iteration is not drawn.
    expect(riders(own.riders)).toEqual([["sw", [["tray", [["v2", ["tray-2"]]]]]], "clip"]);
    expect(own.away).toBe(2);
    expect(pieces.map((c) => [c.key, c.column, c.home, riders(c.riders)])).toEqual([
      ["group:planter/pot", "printing", "project:planter", ["pot-a"]],
      ["model:projects/x/test-clip", "done", "project:planter", []],
    ]);
  });

  it("keeps a card for a piece with a status inside a superseded iteration, and none for the rest of it", () => {
    const p = planter();
    p.models = p.models.map((x) => (x.name === "tray-1" ? { ...x, status: "printing" } : x));
    const [own, ...pieces] = cardsOf(p);
    expect(riders(own.riders)).toEqual([["sw", [["tray", [["v2", ["tray-2"]]]]]], "clip"]);
    const card = pieces.find((c) => c.name === "tray-1")!;
    // Put back, it would be drawn nowhere; a piece of the current one would.
    expect([card.column, card.home, card.unseen]).toEqual(["printing", "project:planter", true]);
    expect(pieces.find((c) => c.key === "group:planter/pot")!.unseen).toBe(false);
  });

  it("keeps board.yaml's order, with what it does not place first", () => {
    const all = [project("a", "done"), project("b", "done"), project("c", "done")];
    expect(keys(layOut(all, { done: ["project:b", "project:gone", "project:a"], idea: ["project:c"] }))).toEqual({ done: ["project:c", "project:b", "project:a"] });
  });
});

describe("a move", () => {
  const order = { designing: ["project:planter", "project:b"], printing: ["group:planter/pot"] };
  const projects = () => [planter(), project("b", "designing")];
  const at = (moves: Move[] = []) => layOut(projects(), order, moves);

  it("names its columns and the cards of the new one, top first", () => {
    expect(putDown(at(), "project:b", "printing", 1)).toEqual({ key: "project:b", from: "designing", to: "printing", cards: ["group:planter/pot", "project:b"] });
    expect(putDown(at(), "project:b", "designing", 0)).toEqual({ key: "project:b", from: "designing", to: "designing", cards: ["project:b", "project:planter"] });
    // A piece riding on a card comes from no column.
    expect(putDown(at(), "group:planter/tray", "idea", 0)).toEqual({ key: "group:planter/tray", from: null, to: "idea", cards: ["group:planter/tray"] });
  });

  it("is none when the card is put down where it was", () => {
    expect(putDown(at(), "project:b", "designing", 1)).toBeNull();
    expect(putBack(at(), "project:b")).toBeNull();
    expect(putBack(at(), "group:planter/tray")).toBeNull();
  });

  it("is drawn while it is being saved", () => {
    const pulled = at([putDown(at(), "group:planter/tray", "idea", 0)!]);
    expect(keys(pulled)).toMatchObject({ idea: ["group:planter/tray"] });
    expect(find(pulled, "group:planter/tray")!.card.home).toBe("project:planter");
    const back = at([putBack(at(), "group:planter/pot")!]);
    expect(back.printing).toEqual([]);
    expect(find(back, "group:planter/pot")!.card.key).toBe("project:planter");
  });

  it("is told from where an unsaved one left the card", () => {
    const first = putDown(at(), "project:b", "printing", 0)!;
    expect(putDown(at([first]), "project:b", "designing", 1)).toMatchObject({ from: "printing", to: "designing" });
  });

  it("brings a card's own pieces along, and hands them to the one below when it goes back", () => {
    const tray = putDown(at(), "group:planter/tray", "idea", 0)!;
    const out = at([tray]);
    expect(riders(find(out, "group:planter/tray")!.card.riders)).toEqual([["v2", ["tray-2"]]]);
    const v2 = putDown(out, "group:planter/v2", "done", 0)!;
    expect(find(at([tray, v2]), "group:planter/v2")!.card.home).toBe("group:planter/tray");
    expect(find(at([tray, v2, putBack(at([tray, v2]), "group:planter/tray")!]), "group:planter/v2")!.card.home).toBe("project:planter");
  });
});
