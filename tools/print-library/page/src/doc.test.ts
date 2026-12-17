// The reader's links and images (#928), resolved against the open document.
import { describe, expect, it } from "vitest";
import { bodyOf, docUrl, resolveImage, resolveLink } from "./doc";

const from = "projects/herb-planter/README.md";

describe("resolveLink", () => {
  it("opens a relative markdown link in the reader", () => {
    expect(resolveLink(from, "../../kb/materials/petg.md")).toEqual({ kind: "doc", path: "kb/materials/petg.md" });
    expect(resolveLink("kb/materials/petg.md", "../adhesion/first-layer.md#steps")).toEqual({ kind: "doc", path: "kb/adhesion/first-layer.md" });
    expect(resolveLink(from, "notes%20one.md")).toEqual({ kind: "doc", path: "projects/herb-planter/notes one.md" });
  });
  it("opens an external link in a new tab", () => {
    expect(resolveLink(from, "https://example.com/x")).toEqual({ kind: "external", href: "https://example.com/x" });
    expect(resolveLink(from, "mailto:a@example.com")).toEqual({ kind: "external", href: "mailto:a@example.com" });
  });
  it("serves a relative image link through the doc route", () => {
    expect(resolveLink(from, "sill.png")).toEqual({ kind: "external", href: "/api/doc/projects/herb-planter/sill.png" });
  });
  it("leaves a link the page cannot open as plain text", () => {
    expect(resolveLink(from, "planter.scad")).toEqual({ kind: "none" });
    expect(resolveLink(from, "#goal")).toEqual({ kind: "none" });
    expect(resolveLink(from, "javascript:alert(1)")).toEqual({ kind: "none" });
    expect(resolveLink(from, "../../../../outside.md")).toEqual({ kind: "none" });
  });
});

describe("resolveImage", () => {
  it("loads a relative image through the doc route and keeps an external one", () => {
    expect(resolveImage("kb/adhesion/first-layer.md", "first-layer.png")).toBe("/api/doc/kb/adhesion/first-layer.png");
    expect(resolveImage(from, "https://example.com/a.png")).toBe("https://example.com/a.png");
    expect(resolveImage(from, "data:image/png;base64,AAAA")).toBe(null);
  });
});

describe("docUrl and bodyOf", () => {
  it("encodes each path component", () => {
    expect(docUrl("kb/a b/c#d.md")).toBe("/api/doc/kb/a%20b/c%23d.md");
  });
  it("drops the front matter and keeps the rest", () => {
    expect(bodyOf("---\nstatus: idea\n---\n# T\n\ntext\n")).toBe("# T\n\ntext\n");
    expect(bodyOf("# T\n")).toBe("# T\n");
    expect(bodyOf("---\nstatus: idea\n# never closed\n")).toBe("---\nstatus: idea\n# never closed\n");
  });
});
