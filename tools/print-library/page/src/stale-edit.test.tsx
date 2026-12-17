// @vitest-environment happy-dom
//
// An outside change under an open edit is refused, not overwritten (#935).
// A change notice redraws the page with the library refetched, carrying the
// new `library.yaml` revision; an edit opened before it must still save
// against the revision it was opened on, so the service sees the file has
// changed and refuses the write (the safe-write rule, plan #924).
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { updateGroup, WriteRefused, type GroupPatch } from "./api";
import type { Group, Project } from "./library";
import { ProjectPage } from "./ProjectPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const sw = (note: string): Group => ({ id: "sw", name: "Self-watering", kind: "design", parent: null, note, state: null, status: null });

const project = (revision: string, note: string): Project => ({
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
  counts: { models: 0, sources: 0, log: 0, links: 0 },
  changed: null,
  next_step: "",
  models: [],
  sources: [],
  tree: { revision, error: null, groups: [sw(note)], wanted: [], missing: [] },
});

let root: Root | null = null;
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

type Edit = (id: string, patch: GroupPatch, revision?: string) => Promise<void>;

function draw(p: Project, onEdit: Edit) {
  act(() =>
    root!.render(<ProjectPage project={p} homeHref="?" onHome={() => {}} modelHref={() => "?"} onModel={() => {}} group="sw" onEdit={onEdit} />),
  );
}

function type(field: HTMLTextAreaElement, text: string) {
  const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
  act(() => {
    set.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

describe("an edit open across a redraw", () => {
  it("saves against the revision it was opened on, keeping the typed text", async () => {
    const container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    const onEdit = vi.fn<Edit>(async () => {});

    draw(project("r1", "A wick draws water up."), onEdit);
    const shown = container.querySelector<HTMLElement>('[title="Edit description"]')!;
    act(() => shown.click());
    const field = container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Description"]')!;
    type(field, "Typed while a file changes.");

    // A change notice: the refetched library, after an agent edited the
    // same group's note in library.yaml.
    draw(project("r2", "Edited by an agent session."), onEdit);
    const still = container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Description"]')!;
    expect(still).toBe(field);
    expect(still.value).toBe("Typed while a file changes.");

    act(() => {
      still.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    });
    expect(onEdit).toHaveBeenCalledTimes(1);
    expect(onEdit).toHaveBeenCalledWith("sw", { note: "Typed while a file changes." }, "r1");
  });

  it("an edit opened after the redraw saves against the new revision", async () => {
    const container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    const onEdit = vi.fn<Edit>(async () => {});

    draw(project("r1", "old"), onEdit);
    draw(project("r2", "new"), onEdit);
    act(() => container.querySelector<HTMLElement>('[title="Edit description"]')!.click());
    const field = container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Description"]')!;
    type(field, "newer");
    act(() => {
      field.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    });
    expect(onEdit).toHaveBeenCalledWith("sw", { note: "newer" }, "r2");
  });
});

describe("updateGroup", () => {
  it("sends the revision the edit started from, and the service's 409 is a stale refusal", async () => {
    const sent: unknown[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init: RequestInit) => {
        sent.push(JSON.parse(init.body as string));
        return new Response("library.yaml changed on disk since the page read it", { status: 409 });
      }),
    );
    const refused = await updateGroup(project("r2", "Edited by an agent session."), "sw", { note: "Typed" }, "r1").catch((e) => e);
    expect(sent).toEqual([{ revision: "r1", note: "Typed" }]);
    expect(refused).toBeInstanceOf(WriteRefused);
    expect((refused as WriteRefused).stale).toBe(true);
  });
});
