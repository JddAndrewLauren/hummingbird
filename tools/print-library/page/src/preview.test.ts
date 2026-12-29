// A re-exported STL keeps its path, so the parsed copy is kept per version.
import { afterEach, expect, it, vi } from "vitest";
import { previewRev, type Model } from "./library";
import { geometry } from "./preview";

const stl = (x: number) => `solid s
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex ${x} 0 0
vertex 0 5 1
endloop
endfacet
endsolid s
`;

const model = (modified: number): Model => ({
  path: "projects/p/box",
  name: "box",
  folder: "projects/p",
  formats: [{ ext: "stl", path: "projects/p/box.stl", size: 120, modified }],
  preview: "projects/p/box.stl",
  group: null,
});

afterEach(() => vi.unstubAllGlobals());

it("draws a re-exported STL again, and an unchanged one once", async () => {
  let width = 10;
  const fetched = vi.fn(async () => new Response(new TextEncoder().encode(stl(width))));
  vi.stubGlobal("fetch", fetched);
  const size = async (m: Model) => (await geometry(m.preview!, previewRev(m))).size;

  expect(await size(model(1))).toEqual([10, 5, 1]);
  expect(await size(model(1))).toEqual([10, 5, 1]);
  expect(fetched).toHaveBeenCalledTimes(1);

  width = 20;
  expect(await size(model(2))).toEqual([20, 5, 1]);
  expect(fetched).toHaveBeenCalledTimes(2);
});
