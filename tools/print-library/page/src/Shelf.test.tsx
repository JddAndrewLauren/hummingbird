// The front page over the fixture's shape: one card per project, and the
// project each order puts first.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Project } from "./library";
import { Shelf } from "./Shelf";

const NOW = 1_797_508_800 * 1000;
const DAY = 86_400;
const p = (id: string, over: Partial<Project>): Project => ({
  id,
  path: `projects/${id}`,
  revision: "r0",
  title: id,
  status: null,
  tags: [],
  description: "",
  sections: [],
  words: 50,
  front_matter: "ok",
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [] },
  changed: NOW / 1000 - 30 * DAY,
  next_step: "",
  models: [],
  sources: [],
  ...over,
});

const projects = [
  p("printing-one", { status: "printing", counts: { models: 3, sources: 1, log: 3, links: 0 } }),
  p("big-one", { status: "designing", words: 400, counts: { models: 9, sources: 2, log: 5, links: 3 }, sections: ["Goal", "Parts", "Research", "Models", "Log", "Next step"] }),
  p("fresh-one", { status: "shelved", changed: NOW / 1000 - 7 * DAY }),
  p("bare-one", { status: null, front_matter: "missing", description: "Snap-in labels." }),
];

const order = (html: string) => [...html.matchAll(/data-project="([^"]+)"/g)].map((m) => m[1]);
const draw = (o: "nearest" | "most" | "recent") => renderToStaticMarkup(<Shelf projects={projects} order={o} onOrder={() => {}} now={NOW} />);

describe("the front page", () => {
  it("draws one card per project", () => {
    expect(order(draw("nearest")).sort()).toEqual(projects.map((x) => x.id).sort());
  });
  it.each([
    ["nearest", "printing-one"],
    ["most", "big-one"],
    ["recent", "fresh-one"],
  ] as const)("%s puts %s first", (o, first) => {
    expect(order(draw(o))[0]).toBe(first);
  });
  it("marks the chosen order", () => {
    expect(draw("recent")).toMatch(/aria-pressed="true"[^>]*>Recent</);
  });
  it("gives a write-up with no front matter a card with no status", () => {
    const html = draw("nearest");
    expect(html).toContain("no status");
    expect(html).toContain("Snap-in labels.");
  });
  it("shows the six ticks, words and age", () => {
    const html = draw("most");
    expect(html).toContain('aria-label="6 of 6 sections"');
    expect(html).toContain("400 words");
    expect(html).toContain("changed 30d ago");
  });
});
