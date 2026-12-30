// The print queue on the page (#933): what is printable, what "Queue all"
// adds, the panel's print order and where a dragged row lands, the header's
// count, and the buttons on the cards. Server-rendered, so no DOM and no service.
import { readFileSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { GroupCard } from "./GroupCard";
import { Header } from "./Header";
import type { Group, Library, Model, Need, Project } from "./library";
import { ModelCard } from "./ModelCard";
import { ProjectCard } from "./ProjectCard";
import { ProjectPage } from "./ProjectPage";
import { QueuePanel } from "./QueuePanel";
import { isPrintable, landing, leftToPrint, nextState, nudge, panelRows, QueueContext, queueAll, rowFor, type Queue, type QueueApi, type Row } from "./queue";
import { joinTests } from "./test-prints";
import { buildTree, nodeFor } from "./tree";

const dir = "projects/herb-planter/designs";
const model = (name: string, group: string | null, exts: string[] = ["stl"], d = dir): Model => ({
  path: `${d}/${name}`,
  name,
  folder: d,
  formats: exts.map((ext) => ({ ext, path: `${d}/${name}.${ext}`, size: 100, modified: null })),
  preview: exts.includes("stl") ? `${d}/${name}.stl` : null,
  group,
});
const g = (id: string, name: string, kind: string, parent: string | null, more: Partial<Group> = {}): Group => ({ id, name, kind, parent, note: null, state: null, status: null, ...more });

const herb: Project = {
  id: "herb-planter",
  path: "projects/herb-planter",
  revision: "r0",
  title: "Modular herb planter",
  status: "designing",
  tags: [],
  description: "",
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: 7, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [
    model("pot-90mm", "v90"),
    model("pot-110mm", "v110", ["3mf", "stl"]),
    model("lid", "pot", ["step"]),
    model("drip-tray-v1", "i1"),
    model("drip-tray-v2", "i2"),
    model("pot-plain", "pl"),
    model("print", null, ["gcode"]),
  ],
  sources: [],
  tree: {
    revision: "r1",
    error: null,
    groups: [
      g("sw", "Self-watering", "design", null),
      g("pl", "Plain", "design", null),
      g("pot", "Pot", "part", "sw"),
      g("v90", "90 mm", "variation", "pot"),
      g("v110", "110 mm", "variation", "pot"),
      g("tray", "Drip tray", "part", "sw"),
      g("i1", "v1", "iteration", "tray", { state: "superseded" }),
      g("i2", "v2", "iteration", "tray", { state: "current" }),
    ],
    wanted: [],
    missing: [],
  },
};
const cable: Project = { ...herb, id: "cable-tidy", path: "projects/cable-tidy", title: "Cable tidy", status: "printing", models: [model("clip", null, ["stl"], "projects/cable-tidy")], tree: { ...herb.tree, groups: [] } };
const library: Library = { projects: [cable, herb], loose: [{ path: "misc", models: [model("cube", null, ["stl"], "misc")] }], notes: [] };

const row = (m: string, qty = 1, state = "queued", missing = false): Row => ({ model: m, qty, state, missing });
const rows: Row[] = [
  row(`${dir}/pot-110mm`, 1, "queued"),
  row(`${dir}/drip-tray-v2`, 2, "printing"),
  row("projects/cable-tidy/clip", 4),
  row(`${dir}/pot-plain`, 1, "printed"),
  row(`${dir}/saucer`, 1, "queued", true),
  row(`${dir}/pot-90mm`, 3, "printing"),
];
const queue: Queue = { revision: "q1", error: null, rows };
const trees = (p: Project) => buildTree(p);
const api = (rs: Row[] = rows): QueueApi => ({ rows: rs, revision: "q1", add: async () => {} });

describe("the queue's reading", () => {
  it("cycles queued, printing, printed, and an unknown state starts over", () => {
    expect(["queued", "printing", "printed", "lost"].map(nextState)).toEqual(["printing", "printed", "queued", "queued"]);
  });

  it("counts a mesh or a sliced print as printable, a CAD file not", () => {
    const by = (name: string) => herb.models.find((m) => m.name === name)!;
    expect(isPrintable(by("pot-110mm"))).toBe(true);
    expect(isPrintable(by("print"))).toBe(true);
    expect(isPrintable(by("lid"))).toBe(false);
  });

  it("leaves printed rows out of what is left to print", () => {
    expect(leftToPrint(rows)).toBe(1 + 2 + 4 + 1 + 3);
    expect(rowFor(rows, `${dir}/pot-plain`)).toBeUndefined();
  });

  it("queues all the printable, unqueued, non-superseded models below a group and nothing else", () => {
    const tree = buildTree(herb);
    const names = (id: string | null) => queueAll(tree, nodeFor(tree, id), rows).map((m) => m.name);
    // Self-watering: pot-110mm, drip-tray-v2 and pot-90mm are queued; lid is
    // a STEP file; drip-tray-v1 is a superseded iteration.
    expect(names("sw")).toEqual([]);
    expect(names("tray")).toEqual([]);
    // pot-plain's only row is printed, so it is not queued; print is a sliced file.
    expect(names(null)).toEqual(["print", "pot-plain"]);
    expect(queueAll(tree, nodeFor(tree, "sw"), []).map((m) => m.name)).toEqual(["pot-90mm", "pot-110mm", "drip-tray-v2"]);
  });

  it("skips archived models and models inside an archived group, even while archived things are shown", () => {
    const archivedHerb: Project = {
      ...herb,
      models: herb.models.map((m) => (m.name === "pot-110mm" ? { ...m, archived: true } : m)),
      tree: { ...herb.tree, groups: herb.tree.groups.map((x) => (x.id === "tray" ? { ...x, archived: true } : x)) },
    };
    for (const shown of [false, true]) {
      const tree = buildTree(archivedHerb, shown);
      expect(queueAll(tree, nodeFor(tree, "sw"), []).map((m) => m.name)).toEqual(["pot-90mm"]);
      // Queue all on the archived group itself adds nothing.
      expect(queueAll(tree, nodeFor(tree, "tray"), [])).toEqual([]);
    }
  });

  const names = (rs: Row[], lib: Library = library) => panelRows(lib, trees, rs).map((r) => r.name);

  it("lists every project's rows together: printing first, printed last, else the file's order", () => {
    const list = panelRows(library, trees, rows);
    expect(list.map((r) => [r.name, r.home, r.path.map((n) => n.name).join(" › "), r.index])).toEqual([
      ["drip-tray-v2", "Modular herb planter", "Self-watering › Drip tray › v2", 1],
      ["pot-90mm", "Modular herb planter", "Self-watering › Pot › 90 mm", 5],
      ["pot-110mm", "Modular herb planter", "Self-watering › Pot › 110 mm", 0],
      ["clip", "Cable tidy", "", 2],
      // The missing row sits at its project's top level...
      ["saucer", "Modular herb planter", "", 4],
      ["pot-plain", "Modular herb planter", "Plain", 3],
    ]);
    // ...unless its library.yaml entry places it in a group.
    const placed = { ...herb, tree: { ...herb.tree, missing: [{ path: `${dir}/saucer`, name: "Saucer", group: "pl" }] } };
    const [r] = panelRows({ ...library, projects: [placed] }, trees, [row(`${dir}/saucer`, 1, "queued", true)]);
    expect([r.model, r.path.map((n) => n.name)]).toEqual([null, ["Plain"]]);
  });

  it("keeps the rows of one model apart, each the same row wherever a move puts it", () => {
    const [printed, again, other] = [{ ...row("misc/cube", 1, "printed"), print: "p1" }, row("misc/cube"), { ...row("misc/cube", 1, "printed"), print: "p2" }];
    const keys = (rs: Row[]) => new Map(panelRows(library, trees, rs).map((r) => [r.row, r.key]));
    const before = keys([printed, again, other]);
    expect(new Set(before.values()).size).toBe(3);
    // Whatever order a move leaves them in, each keeps its key.
    for (const rs of [[again, printed, other], [other, again, printed]]) expect(new Map([...keys(rs)])).toEqual(before);
  });

  it("lands a dragged row where it was dropped, past rows of other states between them in the file", () => {
    // What the service does with `to`.
    const moved = (from: number, to: number) => {
      const next = [...rows];
      next.splice(to, 0, ...next.splice(from, 1));
      return next;
    };
    const list = panelRows(library, trees, rows);
    const at = (name: string) => list.find((r) => r.name === name)!;
    const drop = (name: string, over: string, after: boolean) => {
      const to = landing(list, at(name), at(over), after);
      return to === null ? null : names(moved(at(name).index, to));
    };
    expect(drop("saucer", "pot-110mm", false)).toEqual(["drip-tray-v2", "pot-90mm", "saucer", "pot-110mm", "clip", "pot-plain"]);
    expect(drop("saucer", "pot-110mm", true)).toEqual(["drip-tray-v2", "pot-90mm", "pot-110mm", "saucer", "clip", "pot-plain"]);
    expect(drop("pot-110mm", "saucer", true)).toEqual(["drip-tray-v2", "pot-90mm", "clip", "saucer", "pot-110mm", "pot-plain"]);
    expect(drop("pot-110mm", "saucer", false)).toEqual(["drip-tray-v2", "pot-90mm", "clip", "pot-110mm", "saucer", "pot-plain"]);
    expect(drop("pot-90mm", "drip-tray-v2", false)).toEqual(["pot-90mm", "drip-tray-v2", "pot-110mm", "clip", "saucer", "pot-plain"]);
    // Where it already is, on itself, or among rows of another state: no move.
    expect(drop("clip", "pot-110mm", true)).toBeNull();
    expect(drop("clip", "saucer", false)).toBeNull();
    expect(drop("clip", "clip", true)).toBeNull();
    expect(drop("clip", "pot-90mm", true)).toBeNull();
    expect(drop("clip", "pot-plain", false)).toBeNull();

    expect(names(moved(2, nudge(list, at("clip"), -1)!))).toEqual(["drip-tray-v2", "pot-90mm", "clip", "pot-110mm", "saucer", "pot-plain"]);
    expect(names(moved(2, nudge(list, at("clip"), 1)!))).toEqual(["drip-tray-v2", "pot-90mm", "pot-110mm", "saucer", "clip", "pot-plain"]);
    expect([nudge(list, at("pot-110mm"), -1), nudge(list, at("saucer"), 1), nudge(list, at("pot-plain"), 1)]).toEqual([null, null, null]);
  });

  it("gives a row to the project whose scan lists its model, before the one its path names", () => {
    const moved = model("clip", null, ["stl"], "projects/cable-tidy");
    const owner = { ...herb, models: [...herb.models, moved] };
    const without = { ...cable, models: [] };
    const [r] = panelRows({ ...library, projects: [without, owner] }, trees, [row("projects/cable-tidy/clip")]);
    expect(r.project?.id).toBe("herb-planter");
  });

  it("names a loose folder's model by its folder", () => {
    const [r] = panelRows(library, trees, [row("misc/cube")]);
    expect([r.home, r.project, r.model?.name]).toEqual(["misc", null, "cube"]);
  });
});

const panel = (q: Queue = queue, lib: Library = library) =>
  renderToStaticMarkup(
    <QueuePanel
      library={lib}
      queue={q}
      trees={trees}
      onChange={async () => {}}
      onRemove={async () => {}}
      onClear={() => {}}
      onVerdict={async () => {}}
      projectHref={(p, group) => `?project=${p.id}${group ? `&group=${group}` : ""}`}
      onProject={() => {}}
      onModel={() => {}}
    />,
  );

describe("the panel", () => {
  it("draws every row with its stepper, state and remove, the printed one struck", () => {
    const html = panel();
    expect(html).toContain("11 to print · 2 projects");
    expect(html.match(/data-queue-row=/g)).toHaveLength(6);
    expect(html).toMatch(/class="q-row printed" data-queue-row="[^"]*pot-plain"/);
    expect(html).toMatch(/class="q-row queued missing" data-queue-row="[^"]*saucer"/);
    expect(html).toContain("file is gone — kept in queue.yaml");
    // A gone model's group is still named.
    const placed = { ...herb, tree: { ...herb.tree, missing: [{ path: `${dir}/saucer`, name: "Saucer", group: "pl" }] } };
    expect(panel(queue, { ...library, projects: [placed] })).toContain(">Plain</a> · file is gone");
    expect(html).toMatch(/<a href="\?project=herb-planter">Modular herb planter<\/a> › <a href="\?project=herb-planter&amp;group=sw">Self-watering<\/a> › Pot › 90 mm</);
  });

  it("says how long each row takes, its quantity included, and how long all that is left takes", () => {
    const timed = (r: Row, time: Row["time"]): Row => ({ ...r, time });
    const html = panel({
      ...queue,
      rows: [
        timed(rows[0], { state: "ready", seconds: 3_600, basis: "settings" }),
        timed(rows[2], { state: "ready", seconds: 1_800, basis: "defaults" }),
        timed(rows[3], { state: "ready", seconds: 36_000, basis: "sliced" }),
        timed(rows[4], null),
        timed(rows[1], { state: "pending" }),
        timed(rows[5], { state: "failed", why: "too big" }),
      ],
    });
    expect(html).toMatch(/data-time="ready" title="sliced with the file[^"]*">1h</);
    expect(html).toMatch(/data-time="ready" title="30m each, a rough guess[^"]*">~2h</);
    expect(html).toMatch(/data-time="pending"[^>]*>timing…</);
    expect(html).toMatch(/data-time="failed" title="too big">no time</);
    // The printed row's 10 hours are done; 1 + 2 + 3 prints have no time.
    expect(html).toMatch(/data-time-left="true">~3h of printing · 6 not timed</);
    expect(panel()).not.toContain("data-time");
  });

  it("draws a row's time, what holds it and its verdict together, each with its place in the grid", () => {
    const pot = herb.models.find((m) => m.name === "pot-plain")!;
    const test: Need = { id: "t1", kind: "test", text: "Fits", done: false, model: pot.path };
    const waiting = { ...herb, tree: { ...herb.tree, needs: [test, { id: "o1", kind: "other", text: "Measure", done: false }] } };
    const printed: Row = { ...row(pot.path, 1, "printed"), print: "p1", time: { state: "ready", seconds: 3_600, basis: "settings" } };
    const html = panel({ ...queue, rows: [printed] }, joinTests({ ...library, projects: [waiting] }));
    expect(html).toMatch(/data-time="ready"[^>]*>1h</);
    expect(html).toContain("Not ready — Measure");
    expect(html).toContain('data-queue-ask="t1"');

    const css = readFileSync("src/app.css", "utf8");
    // The last template wins, so it needs every area a part of a row names.
    const template = [...css.matchAll(/^\.q-row \{[^}]*grid-template-areas:([^;]*);/gm)].at(-1)![1];
    const areas = [...css.matchAll(/^\.q-(?:row [^{]*|thumb )\{ grid-area: (\w+)/gm)].map((m) => m[1]);
    expect(areas).toEqual(expect.arrayContaining(["t", "n", "s", "q", "tm", "st", "x", "h"]));
    expect(areas.filter((area) => !template.match(/\w+/g)!.includes(area))).toEqual([]);
  });

  it("lets no row be moved while the queue cannot be written", () => {
    expect(panel().match(/draggable="true"/g)).toHaveLength(6);
    const html = renderToStaticMarkup(<QueuePanel library={library} queue={queue} trees={trees} projectHref={() => "?"} onProject={() => {}} onModel={() => {}} />);
    expect(html).not.toMatch(/draggable|Reorder/);
  });

  it("offers Clear printed only when a row is printed", () => {
    expect(panel()).not.toMatch(/<button[^>]*disabled=""[^>]*>Clear printed/);
    expect(panel({ ...queue, rows: rows.filter((r) => r.state !== "printed") })).toMatch(/<button[^>]*disabled=""[^>]*>Clear printed/);
  });

  it("says when the queue cannot be read", () => {
    expect(panel({ revision: "x", error: "queue.yaml is version 7", rows: [] })).toContain("cannot be read — queue.yaml is version 7");
  });
});

describe("the header's button", () => {
  const header = (open: boolean, left: number) =>
    renderToStaticMarkup(<Header title="Projects" badge={null} homeHref="/" onHome={() => {}} theme="light" onTheme={() => {}} onSearch={() => {}} queue={{ open, left, onToggle: () => {} }} />);

  it("shows how many are left to print while the panel is closed", () => {
    expect(header(false, 11)).toMatch(/data-queue-toggle[^>]*aria-expanded="false"[^]*<b data-left="true">11<\/b>/);
    expect(header(true, 11)).not.toContain("data-left");
    expect(header(false, 0)).not.toContain("data-left");
  });
});

describe("the queue on the cards", () => {
  const card = (m: Model, rs?: Row[]) => {
    const el = <ModelCard model={m} href="#" onOpen={() => {}} />;
    return renderToStaticMarkup(rs ? <QueueContext.Provider value={api(rs)}>{el}</QueueContext.Provider> : el);
  };
  const by = (name: string) => herb.models.find((m) => m.name === name)!;

  it("offers Add to queue on a printable model, says so once queued, and nothing without a queue", () => {
    expect(card(by("pot-plain"), rows)).toContain("Add to queue");
    expect(card(by("pot-110mm"), rows)).toContain("In the queue · 1");
    expect(card(by("lid"), rows)).toContain("Not printable as it is");
    expect(card(by("pot-110mm"))).not.toContain("queue");
  });

  it("counts what a project and a group have left to print", () => {
    const tree = buildTree(herb);
    const wrap = (el: React.ReactNode) => renderToStaticMarkup(<QueueContext.Provider value={api()}>{el}</QueueContext.Provider>);
    expect(wrap(<ProjectCard project={herb} now={0} href="#" onOpen={() => {}} />)).toContain("6 in the queue");
    expect(wrap(<GroupCard node={nodeFor(tree, "pot")} href="#" onOpen={() => {}} />)).toContain("4 in the queue");
    expect(wrap(<GroupCard node={nodeFor(tree, "pl")} href="#" onOpen={() => {}} />)).not.toContain("in the queue");
  });

  it("offers Queue all on a level with printable unqueued models, and not where there are none", () => {
    const page = (group: string | null, rs: Row[]) =>
      renderToStaticMarkup(
        <QueueContext.Provider value={api(rs)}>
          <ProjectPage project={herb} homeHref="/" onHome={() => {}} modelHref={() => "#"} onModel={() => {}} group={group} />
        </QueueContext.Provider>,
      );
    expect(page("sw", [])).toContain("Queue all 3");
    expect(page("sw", rows)).not.toContain("Queue all");
    expect(page(null, rows)).toContain("Queue all 2");
  });

});
