// @vitest-environment happy-dom
//
// The reader's editor saves against the text and revision it opened on
// (#931 review): a change notice (#935) that reads the document again while
// the editor is open neither closes the editor nor moves Done onto the new
// revision, so the service refuses to overwrite what changed on disk.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Reader } from "./Reader";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

const PATH = "kb/adhesion/first-layer.md";

describe("the reader's editor across a change notice", () => {
  it("stays open and saves against the revision it opened on", async () => {
    let disk = { text: "# First layer\n\nOld.\n", revision: "r1" };
    const puts: unknown[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init?: RequestInit) => {
        if (init?.method === "PUT") {
          puts.push(JSON.parse(init.body as string));
          return new Response(JSON.stringify({ error: "changed on disk", ...disk }), { status: 409, headers: { "content-type": "application/json" } });
        }
        return new Response(JSON.stringify({ path: PATH, editable: true, ...disk }), { headers: { "content-type": "application/json" } });
      }),
    );
    const container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    const draw = (changes: number) =>
      act(async () => root!.render(<Reader path={PATH} title="First layer" hrefFor={() => "?"} onOpen={() => {}} onClose={() => {}} changes={changes} />));

    await draw(0);
    await act(async () => container.querySelector<HTMLButtonElement>("[data-edit]")!.click());
    const box = container.querySelector<HTMLTextAreaElement>("textarea.raw-text")!;
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
    act(() => {
      set.call(box, "# First layer\n\nMine.\n");
      box.dispatchEvent(new Event("input", { bubbles: true }));
    });

    // Someone else writes the note; the page is told and reads it again.
    disk = { text: "# First layer\n\nTheirs.\n", revision: "r2" };
    await draw(1);
    const still = container.querySelector<HTMLTextAreaElement>("textarea.raw-text");
    expect(still?.value).toBe("# First layer\n\nMine.\n");

    await act(async () => container.querySelector<HTMLButtonElement>("[data-done]")!.click());
    expect(puts).toEqual([{ revision: "r1", text: "# First layer\n\nMine.\n" }]);
  });
});
