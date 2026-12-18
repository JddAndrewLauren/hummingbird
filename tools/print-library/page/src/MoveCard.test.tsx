// Move's affordances (#930), server-rendered: the picker's rows, and where
// the project page offers Move (only when it can write).
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Group, Library, Model, Project } from "./library";
import { destinations, groupThing } from "./move";
import { MoveResults } from "./MoveCard";
import { MoveActs } from "./Acts";
import { ProjectPage } from "./ProjectPage";
import { Shelf } from "./Shelf";
import { buildTree } from "./tree";

const g = (id: string, name: string, kind: string, parent: string | null): Group => ({ id, name, kind, parent, note: null, state: null, status: null });
const m = (name: string, group: string | null): Model => ({ path: `projects/p/${name}`, name, folder: "projects/p", formats: [], preview: null, group });
const project = (id: string, title: string, groups: Group[], models: Model[], error: string | null = null): Project => ({
  id,
  path: `projects/${id}`,
  title,
  status: null,
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  revision: "w1",
  counts: { models: models.length, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models,
  sources: [],
  tree: { revision: "r", error, groups, wanted: [], missing: [] },
});
const herb = { ...project("herb", "Herb planter", [g("sw", "Self-watering", "design", null), g("pot", "Pot", "part", "sw")], [m("pot-90mm", "pot")]) };
herb.tree = { ...herb.tree, wanted: [{ id: "w1", name: "Wick clip", source: null, group: "pot" }] };
const cable = project("cable", "Cable tidy", [g("clips", "Clips", "part", null)], []);
const library: Library = { projects: [herb, cable], loose: [], notes: [] };
const nothing = () => {};

describe("the Move picker's rows", () => {
  const pot = groupThing(herb, buildTree(herb).byId.get("pot")!);
  it("indent by depth until something is typed, then say each place's path", () => {
    const all = renderToStaticMarkup(<MoveResults places={destinations(library, pot)} narrowed={false} onPick={nothing} />);
    expect(all).toContain('data-place="cable:clips" style="padding-left:30px"');
    const typed = renderToStaticMarkup(<MoveResults places={destinations(library, pot, "clips")} narrowed onPick={nothing} />);
    expect(typed).toMatch(/data-place="cable:clips"><svg[^]*Clips<\/span><span class="s">Cable tidy<\/span>/);
    expect(renderToStaticMarkup(<MoveResults places={[]} narrowed onPick={nothing} />)).toContain("Nowhere matches.");
  });
});

describe("the project page", () => {
  const page = (p: Project, group: string | null, move: boolean) =>
    renderToStaticMarkup(
      <ProjectPage project={p} homeHref="/" onHome={nothing} modelHref={() => "#"} onModel={nothing} group={group} onEdit={async () => {}} {...(move ? { onMove: nothing, onPickMove: nothing } : {})} />,
    );
  it("offers Move on every group card, model card and the open group's header, and makes them carriable", () => {
    const html = page(herb, "sw", true);
    // Pot's card, and Self-watering's own header.
    expect(html.match(/aria-label="Move this group"/g)).toHaveLength(2);
    expect(html).toMatch(/data-group="pot" draggable="true"/);
    const pot = page(herb, "pot", true);
    expect(pot).toMatch(/data-model="projects\/p\/pot-90mm" draggable="true"/);
    expect(pot).toContain('aria-label="Move this model"');
    // The wanted model in Pot: Move, and carriable.
    expect(pot).toContain('aria-label="Move this wanted model"');
    expect(pot).toMatch(/data-wanted="w1" draggable="true"/);
  });
  it("offers none read-only, or when its file cannot be read", () => {
    expect(page(herb, "sw", false)).not.toContain("Move");
    const broken = { ...herb, tree: { ...herb.tree, error: "does not parse" } };
    expect(page(broken, null, true)).not.toMatch(/aria-label="Move|draggable/);
  });
});

describe("the front page", () => {
  it("offers Move on a loose model's card", () => {
    const loose = [{ path: "misc/calibration", models: [m("cube-20mm", null)] }];
    const html = renderToStaticMarkup(<Shelf projects={[herb]} order="nearest" onOrder={nothing} now={0} loose={loose} looseActsFor={() => <MoveActs what="model" onMove={nothing} />} />);
    expect(html).toMatch(/data-model="projects\/p\/cube-20mm"[^]*aria-label="Move this model"/);
  });
});
