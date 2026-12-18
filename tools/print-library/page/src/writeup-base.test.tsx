// @vitest-environment happy-dom
//
// A write-up field saves against the revision it opened on (#931 review,
// the safe-write rule of plan #924): a redraw that carries a newer revision
// while the field is open (a change notice, #935, or a reload) does not
// move the save onto it, so the service refuses to overwrite what changed.
// The page's own writes do move it on, so two saves in a row are not
// refused.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Project } from "./library";
import { ProjectPage, type WriteupSave } from "./ProjectPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const project = (revision: string, description: string): Project => ({
  id: "spool-holder",
  path: "projects/spool-holder",
  revision,
  title: "Wall spool holder",
  status: "done",
  tags: ["workshop"],
  description,
  sections: [],
  words: 0,
  front_matter: "ok",
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [],
  sources: [],
  tree: { revision: "absent", error: null, groups: [], wanted: [], missing: [] },
});

let root: Root | null = null;
let container: HTMLDivElement;
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
});

function draw(p: Project, onEditWriteup: WriteupSave) {
  act(() => root!.render(<ProjectPage project={p} homeHref="?" onHome={() => {}} modelHref={() => "?"} onModel={() => {}} onEditWriteup={onEditWriteup} />));
}

function start() {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
}

function input(field: HTMLInputElement, text: string) {
  const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  act(() => {
    set.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function edit(title: string, text: string) {
  act(() => container.querySelector<HTMLElement>(`[title="${title}"]`)!.click());
  const field = container.querySelector<HTMLInputElement>("input.ed-field")!;
  input(field, text);
  return field;
}

async function leave(field: HTMLElement) {
  await act(async () => {
    field.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
  });
}

describe("a write-up field open across a redraw", () => {
  it("saves against the revision it opened on, not the one on screen", async () => {
    start();
    const onEdit = vi.fn<WriteupSave>(async () => "r9");
    draw(project("r1", "A bracket."), onEdit);
    const field = await edit("Edit description", "Typed while the file changed.");

    // The write-up changed on disk and the page redrew with its new revision.
    draw(project("r2", "Changed elsewhere."), onEdit);
    const still = container.querySelector<HTMLInputElement>("input.ed-field")!;
    expect(still).toBe(field);
    await leave(still);
    expect(onEdit).toHaveBeenCalledTimes(1);
    expect(onEdit).toHaveBeenCalledWith({ field: "description", value: "Typed while the file changed." }, "r1");
  });

  it("the tags field too", async () => {
    start();
    const onEdit = vi.fn<WriteupSave>(async () => "r9");
    draw(project("r1", "A bracket."), onEdit);
    const field = await edit("Edit tags", "workshop, wall");
    draw(project("r2", "A bracket."), onEdit);
    await leave(container.querySelector<HTMLInputElement>("input.ed-field")!);
    expect(onEdit).toHaveBeenCalledWith({ field: "tags", value: ["workshop", "wall"] }, "r1");
    expect(field.isConnected).toBe(false);
  });

  it("a second save before the reload lands names the revision the first one wrote", async () => {
    start();
    const onEdit = vi.fn<WriteupSave>(async (_e, from) => (from === "r1" ? "r2" : "r3"));
    draw(project("r1", "A bracket."), onEdit);
    await leave(await edit("Edit description", "First."));
    // Still drawn at r1: the reload after the first write has not landed.
    await leave(await edit("Edit title", "Second"));
    expect(onEdit.mock.calls.map(([e, r]) => [e.field, r])).toEqual([
      ["description", "r1"],
      ["title", "r2"],
    ]);
  });

  it("an edit undone by the next one (A -> B -> A) leaves the base at A", async () => {
    start();
    // The second write puts the file's bytes, and so its revision, back to
    // A (as an edit and its undo would), all before any reload lands.
    const onEdit = vi.fn<WriteupSave>(async (_e, from) => (from === "rA" ? "rB" : "rA"));
    draw(project("rA", "A bracket."), onEdit);
    await leave(await edit("Edit description", "Changed."));
    await leave(await edit("Edit title", "Back"));
    await leave(await edit("Edit tags", "workshop, wall"));
    expect(onEdit.mock.calls.map(([, r]) => r)).toEqual(["rA", "rB", "rA"]);
  });
});
