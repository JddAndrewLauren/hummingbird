import { describe, expect, it } from "vitest";
import { fileUrl } from "./library";
import { parseRoute, routeHref } from "./route";

describe("the route", () => {
  it("reads a project and a model from the URL", () => {
    expect(parseRoute("?order=most&project=herb-planter&model=projects%2Fherb-planter%2Fpot")).toEqual({
      project: "herb-planter",
      model: "projects/herb-planter/pot",
    });
    expect(parseRoute("")).toEqual({ project: null, model: null });
  });
  it("writes one, keeping the order", () => {
    const here = "http://127.0.0.1:4926/?order=recent";
    const opened = routeHref(here, { project: "phone-stand", model: null });
    expect(opened).toBe("/?order=recent&project=phone-stand");
    expect(parseRoute(new URL(routeHref(`http://h${opened}`, { project: "phone-stand", model: "a b/c" }), "http://h").search)).toEqual({
      project: "phone-stand",
      model: "a b/c",
    });
    expect(routeHref(`http://h${opened}`, { project: null, model: null })).toBe("/?order=recent");
  });
});

describe("the file route's URL", () => {
  it("encodes each segment and keeps the slashes", () => {
    expect(fileUrl("projects/a b/c#1.stl")).toBe("/api/file/projects/a%20b/c%231.stl");
  });
});
