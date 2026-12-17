// The reader (#928) and the search card's rows, server-rendered: a relative
// link to another document stays in the reader, an external one opens a new
// tab, a relative image loads through the doc route.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ReaderBody } from "./Reader";
import { SearchResults } from "./SearchCard";

const writeUp = `---
status: designing
---
# Modular herb planter

PETG holds water (see [the PETG note](../../kb/materials/petg.md)).

![The sill](sill.png)

- [Wicking basics](https://example.com/wicking-basics)
- [the scad](planter.scad)

| Part | Status |
| --- | --- |
| Pot | designing |

<script>alert(1)</script>
`;

const body = () =>
  renderToStaticMarkup(
    <ReaderBody path="projects/herb-planter/README.md" text={writeUp} hrefFor={(p) => `/?doc=${encodeURIComponent(p)}`} onOpen={() => {}} />,
  );

describe("the reader", () => {
  it("renders the markdown without its front matter", () => {
    const html = body();
    expect(html).toContain("<h1>Modular herb planter</h1>");
    expect(html).not.toContain("status: designing");
    expect(html).toContain("<table>");
  });
  it("opens a relative link to another document in the same reader", () => {
    expect(body()).toContain('href="/?doc=kb%2Fmaterials%2Fpetg.md" data-doc="kb/materials/petg.md"');
  });
  it("opens an external link in a new tab", () => {
    expect(body()).toMatch(/href="https:\/\/example.com\/wicking-basics" target="_blank" rel="noreferrer"/);
  });
  it("loads a relative image through the doc route", () => {
    expect(body()).toContain('src="/api/doc/projects/herb-planter/sill.png"');
  });
  it("leaves a link it cannot open as text, and never renders raw HTML", () => {
    const html = body();
    expect(html).not.toContain('href="planter.scad"');
    expect(html).toContain("the scad");
    expect(html).not.toContain("<script>");
  });
});

describe("the search card's rows", () => {
  const rows = (query: string, hits: Parameters<typeof SearchResults>[0]["hits"]) =>
    renderToStaticMarkup(<SearchResults query={query} hits={hits} onPick={() => {}} />);
  it("asks for a name before anything is typed", () => {
    expect(rows("", [])).toContain("Projects, groups, models and notes, by name.");
  });
  it("says when nothing matches", () => {
    expect(rows("zzz", [])).toContain("Nothing matches.");
  });
  it("says where each hit lives, and caps the list", () => {
    const hits = Array.from({ length: 15 }, (_, i) => ({ kind: "model" as const, title: `m${i}`, where: "Desk cable tidy", target: `p/m${i}`, project: "cable-tidy" }));
    const html = rows("m", hits);
    expect(html.match(/data-hit=/g)).toHaveLength(12);
    expect(html).toContain("Desk cable tidy");
    expect(html).toContain("3 more — keep typing");
  });
});
