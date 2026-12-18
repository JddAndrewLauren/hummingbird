// Inside a project, the strip on the front page, the loose folders and the
// viewer's text, over the fixture's shape (#927). Server-rendered, so no
// WebGL: thumbnails show as pending, and a model with no STL says so.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Model, Project } from "./library";
import { ProjectPage } from "./ProjectPage";
import { Shelf } from "./Shelf";
import { Viewer } from "./Viewer";

const NOW = 1_797_508_800 * 1000;
const dir = "projects/herb-planter/designs/self-watering";
const model = (name: string, exts: string[]): Model => ({
  path: `${dir}/${name}`,
  name,
  folder: dir,
  formats: exts.map((ext) => ({ ext, path: `${dir}/${name}.${ext}`, size: 1483, modified: NOW / 1000 - 3 * 86_400 })),
  preview: exts.includes("stl") ? `${dir}/${name}.stl` : null,
  group: null,
});

const models = [
  model("drip-tray-v1", ["stl"]),
  model("lid", ["step"]),
  model("pot-110mm", ["3mf", "stl"]),
  model("pot-90mm", ["stl"]),
  model("reservoir", ["step", "stl"]),
  model("wick-holder", ["stl"]),
];
const project: Project = {
  id: "herb-planter",
  path: "projects/herb-planter",
  revision: "r0",
  title: "Modular herb planter",
  status: "designing",
  tags: ["garden", "kitchen"],
  description: "A stackable windowsill planter.",
  sections: ["Goal", "Next step"],
  words: 300,
  front_matter: "ok",
  counts: { models: models.length, sources: 2, log: 0, links: 0 },
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [] },
  changed: NOW / 1000,
  next_step: "Print the 110 mm pot in PETG.",
  models,
  sources: [
    { path: "projects/herb-planter/params.py", size: 400 },
    { path: `${dir}/pot.scad`, size: 900 },
  ],
};

const page = () =>
  renderToStaticMarkup(<ProjectPage project={project} homeHref="/" onHome={() => {}} modelHref={(m) => `/?model=${m.name}`} onModel={() => {}} />);
const cards = (html: string) => [...html.matchAll(/data-model="([^"]+)"/g)].map((m) => m[1]);

describe("inside a project", () => {
  it("offers the whole write-up in the reader (#928)", () => {
    const html = renderToStaticMarkup(
      <ProjectPage project={project} homeHref="/" onHome={() => {}} modelHref={() => "/"} onModel={() => {}} readHref="/?doc=w" onRead={() => {}} />,
    );
    expect(html).toContain('href="/?doc=w" data-read="projects/herb-planter"');
    expect(html).toContain("Read the whole project");
  });
  it("shows one card per model, in the scan's order", () => {
    expect(cards(page())).toEqual(models.map((m) => m.path));
  });
  it("shows the write-up's header, read-only", () => {
    const html = page();
    expect(html).toContain("designing");
    expect(html).toContain(">garden<");
    expect(html).toContain("A stackable windowsill planter.");
    expect(html).toContain("Next step");
    expect(html).toContain("Print the 110 mm pot in PETG.");
    expect(html).not.toMatch(/<(input|textarea|select)/);
  });
  it("draws a thumbnail for each STL and says when there is none", () => {
    const html = page();
    expect(html.match(/data-preview="pending"/g)).toHaveLength(5);
    expect(html.match(/data-preview="none"/g)).toHaveLength(1);
    expect(html).toContain("STEP only<br/>no preview");
    expect(html).toContain("6 models · 1 without a preview");
  });
  it("leads back to the front page", () => {
    expect(page()).toMatch(/<nav class="crumbs"[^>]*><a href="\/">Projects<\/a>/);
  });
});

describe("the front page, since #927", () => {
  const draw = (p: Project) => renderToStaticMarkup(<Shelf projects={[p]} order="nearest" onOrder={() => {}} now={NOW} loose={[{ path: "misc/calibration", models: [model("cube-20mm", ["stl"])] }]} />);
  it("tops a card with up to four thumbnails, the fourth counting the rest", () => {
    const html = draw(project);
    const strip = html.match(/<div class="strip"[^]*?<\/div><\/div>(?=<div class="body")/)?.[0] ?? html;
    expect(strip.match(/class="thumb"/g)).toHaveLength(4);
    // 6 models, 4 drawn: the fourth tile stands for itself and the 2 after it.
    expect(strip).toContain(">+3<");
    expect(html).toContain("<b>6</b> models");
  });
  it("draws no strip for a project with nothing to preview", () => {
    expect(draw({ ...project, models: [model("lid", ["step"])] })).not.toContain('class="strip"');
  });
  it("opens the project from its card", () => {
    expect(draw(project)).toMatch(/<a class="card interactive project-card" data-project="herb-planter" href="\?project=herb-planter"/);
  });
  it("lists the loose model folders", () => {
    const html = draw(project);
    expect(html).toContain("Loose model folders");
    expect(html).toContain('data-loose="misc/calibration"');
    expect(html).toContain(`data-model="${dir}/cube-20mm"`);
  });
});

describe("the viewer's text", () => {
  const view = (m: Model, p: Project | null = project) => renderToStaticMarkup(<Viewer model={m} project={p} now={NOW} onClose={() => {}} />);
  it("lists every file as a download through the file route, with size and age", () => {
    const html = view(models[2]);
    expect(html).toContain(`href="/api/file/${dir}/pot-110mm.3mf" download`);
    expect(html).toContain(`href="/api/file/${dir}/pot-110mm.stl" download`);
    expect(html).toContain("1.5 KB · 3d ago");
    expect(html).toContain("Drag to orbit · scroll to zoom");
  });
  it("puts the sources in the model's own folder first", () => {
    const html = view(models[2]);
    expect(html.indexOf("designs/self-watering/pot.scad")).toBeLessThan(html.indexOf("params.py"));
  });
  it("says when there is nothing to draw", () => {
    expect(view(models[1])).toContain("STEP only — previews are drawn from STL");
  });
  it("names no project for a loose model", () => {
    const html = view(model("cube-20mm", ["stl"]), null);
    expect(html).toContain("None — a loose folder");
    expect(html).not.toContain("Sources in this project");
  });
});
