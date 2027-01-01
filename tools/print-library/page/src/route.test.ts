import { describe, expect, it } from "vitest";
import { fileUrl } from "./library";
import { parseRoute, parseView, routeHref, viewHref } from "./route";

describe("the route", () => {
  it("reads a project and a model from the URL", () => {
    expect(parseRoute("?order=most&project=herb-planter&model=projects%2Fherb-planter%2Fpot")).toEqual({
      project: "herb-planter",
      model: "projects/herb-planter/pot",
      doc: null,
    });
    expect(parseRoute("")).toEqual({ project: null, model: null, doc: null });
  });
  it("writes one, keeping the order", () => {
    const here = "http://127.0.0.1:4926/?order=recent";
    const opened = routeHref(here, { project: "phone-stand", model: null });
    expect(opened).toBe("/?order=recent&project=phone-stand");
    expect(parseRoute(new URL(routeHref(`http://h${opened}`, { project: "phone-stand", model: "a b/c" }), "http://h").search)).toEqual({
      project: "phone-stand",
      model: "a b/c",
      doc: null,
    });
    expect(routeHref(`http://h${opened}`, { project: null, model: null })).toBe("/?order=recent");
  });
});

describe("the front page's view", () => {
  it("is the cards unless the URL says the board, and is kept through a project", () => {
    expect([parseView(""), parseView("?view=board"), parseView("?view=else")]).toEqual(["cards", "board", "cards"]);
    const board = viewHref("http://h/?order=most", "board");
    expect(board).toBe("/?order=most&view=board");
    expect(routeHref(`http://h${board}`, { project: "phone-stand", model: null })).toBe("/?order=most&view=board&project=phone-stand");
    expect(viewHref(`http://h${board}`, "cards")).toBe("/?order=most");
  });
});

describe("the reader's route", () => {
  it("opens a document over a project, and anything without one closes it", () => {
    const opened = routeHref("http://h/?project=herb-planter", { project: "herb-planter", model: null, doc: "kb/materials/petg.md" });
    expect(parseRoute(new URL(opened, "http://h").search)).toEqual({ project: "herb-planter", model: null, doc: "kb/materials/petg.md" });
    expect(routeHref(`http://h${opened}`, { project: "herb-planter", model: null })).toBe("/?project=herb-planter");
  });
});

describe("the file route's URL", () => {
  it("encodes each segment and keeps the slashes", () => {
    expect(fileUrl("projects/a b/c#1.stl")).toBe("/api/file/projects/a%20b/c%231.stl");
  });
});
