// @vitest-environment happy-dom
//
// The commit control (#934): the button counts the files the page changed
// and follows change notices; the card ticks the page's own files and
// leaves shared ones out unless ticked; it is off while a merge or rebase
// is in progress; after a commit the count is zero and the short id shows.
// Safe writes: the commit names each file at the revision drawn when the
// card opened, even after a redraw brings a newer one.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ChangedFile, CommitStatus, Committed } from "./commit";
import { CommitControl } from "./CommitControl";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const file = (path: string, revision: string, mine = true): ChangedFile => ({ path, revision, mine, what: [`Edited ${path}`] });
const status = (files: ChangedFile[], extra: Partial<CommitStatus> = {}): CommitStatus => ({
  branch: "main",
  blocked: null,
  files,
  message: files.filter((f) => f.mine).map((f) => `Edited ${f.path}`).join("; "),
  ...extra,
});

let root: Root | null = null;
let container: HTMLElement;
afterEach(() => {
  act(() => root?.unmount());
  root = null;
  document.body.innerHTML = "";
});

type Send = (message: string, files: { path: string; revision: string }[]) => Promise<Committed>;

async function draw(changes: number, load: () => Promise<CommitStatus>, send: Send) {
  if (!root) {
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
  }
  await act(async () => root!.render(<CommitControl changes={changes} load={load} send={send} />));
}

const button = () => document.querySelector<HTMLButtonElement>("[data-commit-toggle]")!;
const open = () => act(async () => button().click());
const commitButton = () => [...document.querySelectorAll<HTMLButtonElement>(".commit-card button[type=submit]")][0];
const boxes = () => [...document.querySelectorAll<HTMLInputElement>(".commit-card input[type=checkbox]")];
const submit = () => act(async () => commitButton().click());

describe("the commit control", () => {
  it("counts the page's files and follows each change notice", async () => {
    let now = status([file("projects/a/README.md", "r1")]);
    const load = vi.fn(async () => now);
    await draw(0, load, vi.fn());
    expect(button().querySelector("[data-count]")?.textContent).toBe("1");
    now = status([file("projects/a/README.md", "r1"), file("projects/b/library.yaml", "r2")]);
    await draw(1, load, vi.fn());
    expect(button().querySelector("[data-count]")?.textContent).toBe("2");
  });

  it("ticks the page's own files, leaves a shared one out, and includes it when ticked", async () => {
    const load = async () => status([file("projects/a/README.md", "r1"), file("projects/b/README.md", "r2", false)]);
    const send = vi.fn<Send>(async () => ({ commit: "abc1234", branch: "main", status: status([]) }));
    await draw(0, load, send);
    await open();
    expect(document.querySelector(".commit-card")?.textContent).toContain("Commits to main");
    const [mine, shared] = boxes();
    expect(mine.checked).toBe(true);
    expect(shared.checked).toBe(false);
    expect(document.querySelector<HTMLTextAreaElement>(".commit-message")!.value).toBe("Edited projects/a/README.md");
    await act(async () => shared.click());
    await submit();
    expect(send).toHaveBeenCalledWith("Edited projects/a/README.md", [
      expect.objectContaining({ path: "projects/a/README.md", revision: "r1" }),
      expect.objectContaining({ path: "projects/b/README.md", revision: "r2" }),
    ]);
  });

  it("sends only the page's own files by default", async () => {
    const load = async () => status([file("projects/a/README.md", "r1"), file("projects/b/README.md", "r2", false)]);
    const send = vi.fn<Send>(async () => ({ commit: "abc1234", branch: "main", status: status([file("projects/b/README.md", "r2", false)]) }));
    await draw(0, load, send);
    await open();
    await submit();
    expect(send.mock.calls[0][1].map((f) => f.path)).toEqual(["projects/a/README.md"]);
  });

  it("is off while a merge or rebase is in progress, and says why", async () => {
    const load = async () => status([file("projects/a/README.md", "r1")], { blocked: "a rebase is in progress in the notebook" });
    const send = vi.fn<Send>();
    await draw(0, load, send);
    await open();
    expect(document.querySelector(".commit-card [role=alert]")?.textContent).toContain("a rebase is in progress");
    expect(commitButton().disabled).toBe(true);
    await submit();
    expect(send).not.toHaveBeenCalled();
  });

  it("shows the new commit's id and a count of zero after Commit", async () => {
    let now = status([file("projects/a/README.md", "r1"), file("projects/b/library.yaml", "r2")]);
    const load = async () => now;
    const send = vi.fn<Send>(async () => {
      now = status([]);
      return { commit: "9f3e2d1", branch: "main", status: now };
    });
    await draw(0, load, send);
    await open();
    await submit();
    expect(document.querySelector(".commit-card [role=status]")?.textContent).toContain("Committed 9f3e2d1 to main");
    expect(button().querySelector("[data-count]")).toBeNull();
    expect(button().textContent).toContain("9f3e2d1");
    expect(button().getAttribute("aria-label")).toBe("Committed 9f3e2d1");
  });

  it("commits each file at the revision drawn when the card opened, not one a redraw brought", async () => {
    let now = status([file("projects/a/README.md", "opened-at")]);
    const load = async () => now;
    const send = vi.fn<Send>(async () => ({ commit: "abc1234", branch: "main", status: null }));
    await draw(0, load, send);
    await open();
    // A change notice while the card is open: the service now draws a newer revision.
    now = status([file("projects/a/README.md", "redrawn")]);
    await draw(1, load, send);
    expect(button().querySelector("[data-count]")?.textContent).toBe("1");
    await submit();
    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0][1]).toEqual([expect.objectContaining({ path: "projects/a/README.md", revision: "opened-at" })]);
  });
});
