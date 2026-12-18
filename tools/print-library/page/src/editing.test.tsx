// Editing in place (#931), server-rendered: with `onEdit` the project page
// offers each write-up field as an editable control (the status as a
// choice from the vocabulary); without it, the page reads as before. The
// New card, and the reader's notice for a save refused because the file
// changed on disk.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Project } from "./library";
import { NewProjectCard } from "./NewProjectCard";
import { ProjectPage, STATUSES } from "./ProjectPage";
import { RefusedNotice } from "./Reader";
import { Header } from "./Header";

const project: Project = {
  id: "tool-wall",
  path: "projects/tool-wall",
  revision: "r0",
  title: "Pegboard tool wall",
  status: "idea",
  tags: ["workshop", "pegboard"],
  description: "Hooks for the pegboard.",
  sections: ["Goal"],
  words: 20,
  front_matter: "ok",
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [],
  sources: [],
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [] },
};

const page = (onEdit?: () => Promise<string>) =>
  renderToStaticMarkup(<ProjectPage project={project} homeHref="/" onHome={() => {}} modelHref={() => "/"} onModel={() => {}} onEditWriteup={onEdit} />);

describe("editing a write-up in place", () => {
  it("offers every field as editable", () => {
    const html = page(async () => "r1");
    expect(html).toContain('title="Edit title"');
    expect(html).toContain(">Pegboard tool wall</h2>");
    expect(html).toContain('title="Edit description"');
    expect(html).toContain('title="Edit tags"');
    expect(html).toContain('title="Edit next step"');
    expect(html).toContain("What to do next — markdown");
    expect(html).toMatch(/<select class="pill sel st-idea" aria-label="Status"/);
    for (const s of STATUSES) expect(html).toContain(`<option value="${s}"`);
    expect(html).not.toContain("no status");
  });

  it("reads as before without onEdit", () => {
    const html = page();
    expect(html).not.toContain("<select");
    expect(html).not.toContain('role="button"');
    expect(html).toContain('<span class="pill st-idea">idea</span>');
  });

  it("offers a write-up with no status the empty choice, and keeps an unknown one", () => {
    const none = renderToStaticMarkup(<ProjectPage project={{ ...project, status: null }} homeHref="/" onHome={() => {}} modelHref={() => "/"} onModel={() => {}} onEditWriteup={async () => "r1"} />);
    expect(none).toContain('<option value="" selected="">no status</option>');
    const odd = renderToStaticMarkup(<ProjectPage project={{ ...project, status: "paused" }} homeHref="/" onHome={() => {}} modelHref={() => "/"} onModel={() => {}} onEditWriteup={async () => "r1"} />);
    expect(odd).toContain('<option value="paused" selected="">paused</option>');
  });
});

describe("New on the front page", () => {
  it("is in the header only when offered", () => {
    const header = (onNew?: () => void) =>
      renderToStaticMarkup(<Header title="Projects" badge={null} homeHref="/" onHome={() => {}} theme="light" onTheme={() => {}} onSearch={() => {}} onNew={onNew} />);
    expect(header(() => {}).match(/id="new-trigger"/g)).toHaveLength(1);
    expect(header()).not.toContain("new-trigger");
  });

  it("asks for a title and says where the write-up comes from", () => {
    const html = renderToStaticMarkup(<NewProjectCard onCreate={async () => {}} onClose={() => {}} />);
    expect(html).toContain('aria-label="New project"');
    expect(html).toContain('placeholder="Name the project"');
    expect(html).toContain("the notebook’s project template");
    expect(html).toMatch(/<button type="submit" class="btn primary" disabled="">/);
  });
});

describe("a save refused because the file changed on disk", () => {
  it("says nothing was written and keeps the unsaved text", () => {
    const html = renderToStaticMarkup(<RefusedNotice refused={{ message: "changed", mine: "# My edit" }} />);
    expect(html).toContain('role="alert"');
    expect(html).toContain("nothing was written");
    expect(html).toContain("# My edit");
  });
});
