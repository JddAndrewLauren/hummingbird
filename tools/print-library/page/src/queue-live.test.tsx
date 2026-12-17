// @vitest-environment happy-dom
//
// A queue write names the revision drawn when it was clicked (#933 over
// #935's live refetch). A change notice can redraw the queue with a new
// revision between a click and its write landing; the write must still name
// the revision its click saw, so a hand edit of `queue.yaml` in between is
// refused by the service, not overwritten. A row is locked while its write
// is in flight, and a click after the redraw names the new revision.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Library, Model } from "./library";
import { QueueButton } from "./QueueButton";
import { QueuePanel } from "./QueuePanel";
import { QueueContext, type Queue, type QueueApi } from "./queue";
import { buildTree } from "./tree";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const cube: Model = {
  path: "misc/cube",
  name: "cube",
  folder: "misc",
  formats: [{ ext: "stl", path: "misc/cube.stl", size: 100, modified: null }],
  preview: null,
  group: null,
};
const library: Library = { projects: [], loose: [{ path: "misc", models: [cube] }], notes: [] };
const queue = (revision: string, qty: number): Queue => ({ revision, error: null, rows: [{ model: cube.path, qty, state: "queued", missing: false }] });

let root: Root | null = null;
let container: HTMLElement;
const mount = () => {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
};
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
});

/** A write held open until the test lets it land. */
function held() {
  const calls: unknown[][] = [];
  let land = () => {};
  const fn = vi.fn((...args: unknown[]) => {
    calls.push(args);
    return new Promise<void>((resolve) => {
      land = resolve;
    });
  });
  return { fn, calls, land: () => act(async () => land()) };
}

describe("the panel's writes across a redraw", () => {
  it("name the revision drawn at the click; the row stays locked until the write lands", async () => {
    mount();
    const onChange = held();
    const draw = (q: Queue) =>
      act(() =>
        root!.render(
          <QueuePanel
            library={library}
            queue={q}
            trees={(p) => buildTree(p)}
            folded={new Set()}
            onFold={() => {}}
            onChange={onChange.fn}
            onRemove={async () => {}}
            onClear={() => {}}
            projectHref={() => "?"}
            onProject={() => {}}
            onModel={() => {}}
          />,
        ),
      );
    const more = () => container.querySelector<HTMLButtonElement>('button[aria-label="One more"]')!;

    draw(queue("q1", 2));
    act(() => more().click());
    // A change notice redraws the queue while the write is in flight.
    draw(queue("q2", 5));
    expect(more().disabled).toBe(true);
    act(() => more().click());
    expect(onChange.calls).toEqual([[0, { qty: 3 }, "q1"]]);

    await onChange.land();
    expect(more().disabled).toBe(false);
    act(() => more().click());
    expect(onChange.calls[1]).toEqual([0, { qty: 6 }, "q2"]);
  });
});

describe("Add to queue across a redraw", () => {
  it("names the revision drawn when it is clicked", async () => {
    mount();
    const add = held();
    const draw = (revision: string) => {
      const api: QueueApi = { rows: [], revision, add: add.fn as QueueApi["add"] };
      act(() =>
        root!.render(
          <QueueContext.Provider value={api}>
            <QueueButton model={cube} />
          </QueueContext.Provider>,
        ),
      );
    };
    draw("q1");
    act(() => container.querySelector<HTMLButtonElement>("[data-queue-add]")!.click());
    draw("q2");
    await add.land();
    act(() => container.querySelector<HTMLButtonElement>("[data-queue-add]")!.click());
    expect(add.calls).toEqual([
      [[cube.path], "q1"],
      [[cube.path], "q2"],
    ]);
  });
});
