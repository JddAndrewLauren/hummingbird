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

describe("moving a row", () => {
  const three = (revision: string, names = ["a", "b", "c"]): Queue => ({ revision, error: null, rows: names.map((n) => ({ model: `misc/${n}`, qty: 1, state: "queued", missing: true })) });
  const setup = () => {
    mount();
    const onChange = held();
    const draw = (q: Queue) => act(() => root!.render(<QueuePanel library={library} queue={q} trees={(p) => buildTree(p)} onChange={onChange.fn} projectHref={() => "?"} onProject={() => {}} onModel={() => {}} />));
    const at = (n: string) => container.querySelector<HTMLElement>(`[data-queue-row="misc/${n}"]`)!;
    const fire = (n: string, type: string, clientY = 0) => {
      const e = new Event(type, { bubbles: true, cancelable: true });
      Object.assign(e, { clientY, dataTransfer: { setData: () => {} } });
      act(() => void at(n).dispatchEvent(e));
      return e;
    };
    return { onChange, draw, at, fire };
  };

  it("drops it where the line shows, naming the queue it was picked up from", async () => {
    const { onChange, draw, at, fire } = setup();
    draw(three("q1"));
    // Nothing is carried: no place to land.
    expect(fire("c", "dragover").defaultPrevented).toBe(false);
    fire("a", "dragstart");
    expect(at("a").className).toContain("carried");
    // happy-dom lays nothing out: every row is at 0, 0 high.
    expect(fire("c", "dragover", 5).defaultPrevented).toBe(true);
    expect(at("c").className).toContain("drop-after");
    fire("c", "dragover", -5);
    expect(at("c").className).toContain("drop-before");
    // A hand edit redraws the queue mid-drag; the write is still refused.
    draw(three("q2"));
    fire("c", "drop", 5);
    expect(onChange.calls).toEqual([[0, { to: 2 }, "q1"]]);
    expect(container.querySelector(".carried, .drop-before, .drop-after")).toBeNull();
    await onChange.land();
    // On a row's upper half it lands above that row.
    fire("a", "dragstart");
    fire("c", "drop", -5);
    expect(onChange.calls[1]).toEqual([0, { to: 1 }, "q2"]);
    await onChange.land();
  });

  it("moves with the grip's arrow keys, one write at a time, the grip keeping its focus", async () => {
    const { onChange, draw, at } = setup();
    draw(three("q1"));
    const grip = () => at("a").querySelector<HTMLElement>(".grip")!;
    const press = (key: string) => act(() => void grip().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
    grip().focus();
    press("ArrowUp");
    expect(onChange.calls).toEqual([]);
    press("ArrowDown");
    press("ArrowDown");
    expect(onChange.calls).toEqual([[0, { to: 1 }, "q1"]]);
    draw(three("q2", ["b", "a", "c"]));
    await onChange.land();
    expect(document.activeElement).toBe(grip());
    press("ArrowDown");
    expect(onChange.calls[1]).toEqual([1, { to: 2 }, "q2"]);
    await onChange.land();
  });
});

describe("moving a row beside what else can happen to it", () => {
  const rowsOf = (revision: string, rows: Queue["rows"]): Queue => ({ revision, error: null, rows });
  const r = (n: string, state = "queued") => ({ model: `misc/${n}`, qty: 1, state, missing: true });
  const setup = () => {
    mount();
    const onChange = held();
    const draw = (q: Queue) => act(() => root!.render(<QueuePanel library={library} queue={q} trees={(p) => buildTree(p)} onChange={onChange.fn} projectHref={() => "?"} onProject={() => {}} onModel={() => {}} />));
    const at = (n: string, state = "queued") => container.querySelector<HTMLElement>(`[data-queue-row="misc/${n}"][data-state="${state}"]`)!;
    const press = (n: string, key: string) => act(() => void at(n).querySelector(".grip")!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })));
    const fire = (el: HTMLElement, type: string) => {
      const e = new Event(type, { bubbles: true, cancelable: true });
      Object.assign(e, { clientY: 5, dataTransfer: { setData: () => {} } });
      act(() => void el.dispatchEvent(e));
      return e;
    };
    return { onChange, draw, at, press, fire };
  };

  it("keeps the focus on a reprint moved past its own printed row", async () => {
    const { onChange, draw, at, press } = setup();
    draw(rowsOf("q1", [r("b"), r("c"), r("a", "printed"), r("a")]));
    at("a").querySelector<HTMLElement>(".grip")!.focus();
    press("a", "ArrowUp");
    expect(onChange.calls).toEqual([[3, { to: 1 }, "q1"]]);
    draw(rowsOf("q2", [r("b"), r("a"), r("c"), r("a", "printed")]));
    await onChange.land();
    expect(document.activeElement).toBe(at("a").querySelector(".grip"));
  });

  it("forgets a drag whose row was taken away", () => {
    const { draw, at, fire } = setup();
    draw(rowsOf("q1", [r("a"), r("b"), r("c")]));
    fire(at("a"), "dragstart");
    expect(fire(at("c"), "dragover").defaultPrevented).toBe(true);
    draw(rowsOf("q2", [r("b"), r("c")]));
    expect(fire(at("c"), "dragover").defaultPrevented).toBe(false);
    draw(rowsOf("q3", [r("a"), r("b"), r("c")]));
    expect(container.querySelector(".carried")).toBeNull();
  });

  it("lets a row's move and its other writes wait for each other", async () => {
    const { onChange, draw, at, press } = setup();
    draw(rowsOf("q1", [r("a"), r("b")]));
    const more = (n: string) => at(n).querySelector<HTMLButtonElement>('[aria-label="One more"]')!;
    press("a", "ArrowDown");
    expect([more("a").disabled, more("b").disabled]).toEqual([true, false]);
    await onChange.land();
    act(() => more("a").click());
    press("a", "ArrowDown");
    expect(at("a").getAttribute("draggable")).toBe("false");
    expect(onChange.calls).toEqual([[0, { to: 1 }, "q1"], [0, { qty: 2 }, "q1"]]);
    await onChange.land();
    expect(at("a").getAttribute("draggable")).toBe("true");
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
