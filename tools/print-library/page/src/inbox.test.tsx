// @vitest-environment happy-dom
//
// The download inbox on the front page: what a card says, that Keep and
// Skip send the file as it was drawn, and that a refusal is said and keeps
// what was typed.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { InboxSection, type InboxSectionProps } from "./InboxSection";
import type { Inbox, InboxItem } from "./inbox";
import type { Project } from "./library";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const grille: InboxItem = {
  file: "fan+grille.3mf",
  revision: "r1",
  size: 100,
  modified: null,
  title: "Fan grille",
  designer: "Quill & Bracket",
  license: "BY-NC",
  profile: null,
  picture: true,
  problem: null,
  copies: ["fan+grille (1).3mf"],
  kept: null,
  search: "https://makerworld.com/en/search/models?keyword=Fan%20grille",
};
const projects = [{ id: "cable-tidy", title: "Cable tidy" }] as unknown as Project[];
const kept = { model: "models/downloaded/fan-grille/fan-grille", readme: "models/downloaded/fan-grille/README.md", left: [] };

let root: Root | null = null;
let at: HTMLElement;
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
});

/** Draws the section over `inbox.now`, which a test may change. */
async function draw(now: Inbox | null, over: Partial<InboxSectionProps> = {}) {
  const inbox = { now };
  at = document.createElement("div");
  document.body.append(at);
  root = createRoot(at);
  const load = async () => JSON.stringify(inbox.now);
  const props: InboxSectionProps = { changes: 0, projects, modelHref: (p) => `?model=${p}`, onModel: () => {}, onKept: () => {}, load, ...over };
  const redraw = (changes: number, now: Partial<InboxSectionProps> = {}) => act(async () => root!.render(<InboxSection {...props} {...now} changes={changes} />));
  await redraw(0);
  return { inbox, redraw };
}
const button = (name: string) => [...at.querySelectorAll("button")].find((b) => b.textContent === name || b.title === name)!;
const click = (name: string) => act(async () => button(name).click());
const type = (el: HTMLInputElement | HTMLSelectElement, value: string) =>
  act(async () => {
    const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
    el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  });

describe("the download inbox", () => {
  it("draws nothing with no inbox, and nothing with an empty one", async () => {
    await draw(null);
    expect(at.innerHTML).toBe("");
    await draw({ items: [], others: [] });
    expect(at.innerHTML).toBe("");
  });

  it("says what a download is and names files it cannot keep", async () => {
    await draw({ items: [grille], others: ["set.zip"] });
    expect(at.textContent).toContain("1 waiting");
    expect(at.textContent).toContain("Quill & Bracket · BY-NC");
    expect(at.textContent).toContain("downloaded 2 times");
    expect(at.textContent).toContain("1 file here is not a model: set.zip.");
    expect(at.querySelector("img")!.getAttribute("src")).toBe("/api/inbox/picture/fan%2Bgrille.3mf?r=r1");
  });

  it("keeps in one click, then says where it went", async () => {
    const keep = vi.fn(async () => {
      box.inbox.now = { items: [], others: [] };
      return kept;
    });
    const onKept = vi.fn();
    const box = await draw({ items: [grille], others: [] }, { keep, onKept });
    await click("Keep");
    expect(keep.mock.calls).toEqual([[grille, {}]]);
    expect(onKept).toHaveBeenCalledOnce();
    expect(at.querySelector("form")).toBeNull();
    expect(at.textContent).toContain("Kept Fan grille in models/downloaded/fan-grille.");
  });

  it("sends only what was said, and keeps it typed across a redraw", async () => {
    const keep = vi.fn(async () => kept);
    const box = await draw({ items: [grille], others: [] }, { keep });
    await click("Title, link and project");
    const [, link] = at.querySelectorAll("input");
    await type(link, "https://example.invalid/7");
    await type(at.querySelector("select")!, "cable-tidy");
    box.inbox.now = { items: [{ ...grille, copies: [] }], others: [] };
    await box.redraw(1);
    await click("Keep");
    expect(keep.mock.calls).toEqual([[{ ...grille, copies: [] }, { source: "https://example.invalid/7", project: "cable-tidy" }]]);
  });

  it.each([
    ["was replaced", [{ ...grille, revision: "r2" }]],
    ["is gone", []],
  ])("still says why a file was refused once the redraw shows it %s", async (_, items) => {
    const keep = () => {
      box.inbox.now = { items, others: [] };
      return Promise.reject(new Error("that file changed since it was drawn"));
    };
    const box = await draw({ items: [grille], others: [] }, { keep });
    await click("Title, link and project");
    await click("Keep");
    expect(at.querySelector('[role="alert"]')!.textContent).toBe("Fan grille was not filed — that file changed since it was drawn.");
    // What was typed for the old file is not put on the new one.
    expect(at.querySelector(".inbox-more")).toBeNull();
    expect(at.querySelectorAll("form")).toHaveLength(items.length);
  });

  it("keeps what is typed when a copy under a shorter name arrives", async () => {
    const box = await draw({ items: [grille], others: [] });
    await click("Title, link and project");
    await type(at.querySelectorAll("input")[1], "https://example.invalid/7");
    box.inbox.now = { items: [{ ...grille, file: "fan.3mf", copies: [grille.file] }], others: [] };
    await box.redraw(1);
    expect(at.querySelectorAll("input")[1].value).toBe("https://example.invalid/7");
  });

  it("sends the project it shows, not one archived since it was chosen", async () => {
    const keep = vi.fn(async () => kept);
    const box = await draw({ items: [grille], others: [] }, { keep });
    await click("Title, link and project");
    await type(at.querySelector("select")!, "cable-tidy");
    await box.redraw(1, { projects: [] });
    expect(at.querySelector("select")!.value).toBe("");
    await click("Keep");
    expect(keep.mock.calls).toEqual([[grille, {}]]);
  });

  it("does not offer Keep for a file that does not open; Skip still works", async () => {
    const skip = vi.fn(async () => ({}));
    await draw({ items: [{ ...grille, problem: "the 3MF does not open" }], others: [] }, { skip });
    expect(button("Keep").disabled).toBe(true);
    await click("Skip");
    expect(skip).toHaveBeenCalledOnce();
    expect(at.textContent).toContain("Skipped Fan grille.");
  });
});
