// The page's writes (#931): what each request sends, and how a refusal is
// read, a stale one carrying the file as it is now.
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Project } from "./library";
import { createProject, editField, parseTags, readSource, tagsText, today, WriteRefused, writeSource } from "./writes";

const project = { id: "herb planter", revision: "abc-12" } as Project;

function answer(status: number, body: unknown, json = true) {
  const fetch = vi.fn(async () => new Response(json ? JSON.stringify(body) : String(body), { status, headers: { "content-type": json ? "application/json" : "text/plain" } }));
  vi.stubGlobal("fetch", fetch);
  return fetch;
}

afterEach(() => vi.unstubAllGlobals());

describe("the page's writes", () => {
  it("names the revision it is given when it edits a field", async () => {
    const fetch = answer(200, { text: "t", revision: "r2" });
    await expect(editField(project, "abc-12", { field: "status", value: "done" })).resolves.toEqual({ text: "t", revision: "r2" });
    const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("/api/writeup/herb%20planter");
    expect(init.method).toBe("PATCH");
    expect(JSON.parse(init.body as string)).toEqual({ revision: "abc-12", field: "status", value: "done" });
  });

  it("reads a stale refusal with the file as it is now", async () => {
    answer(409, { error: "the file changed on disk since it was read; nothing was written", text: "# New\n", revision: "r9" });
    const e = await writeSource("kb/materials/petg.md", "r1", "x").catch((e: unknown) => e);
    expect(e).toBeInstanceOf(WriteRefused);
    const refused = e as WriteRefused;
    expect(refused.stale).toBe(true);
    expect(refused.current).toEqual({ text: "# New\n", revision: "r9" });
    expect(refused.message).toContain("changed on disk");
  });

  it("reads any other refusal as its text", async () => {
    answer(422, "a title cannot be empty; nothing was written", false);
    const e = (await editField(project, "r1", { field: "title", value: "" }).catch((e: unknown) => e)) as WriteRefused;
    expect([e.stale, e.current, e.message]).toEqual([false, null, "a title cannot be empty; nothing was written"]);
  });

  it("reads and writes a document through the source route, path segments encoded", async () => {
    const fetch = answer(200, { path: "kb/a b.md", text: "x", revision: "r", editable: true });
    await expect(readSource("kb/a b.md")).resolves.toMatchObject({ editable: true, revision: "r" });
    expect((fetch.mock.calls[0] as unknown as [string])[0]).toBe("/api/source/kb/a%20b.md");
  });

  it("sends a new project's title with the page's own today", async () => {
    const fetch = answer(201, { id: "bench-light", path: "projects/bench-light" });
    await expect(createProject("Bench light", "2026-12-17")).resolves.toEqual({ id: "bench-light", path: "projects/bench-light" });
    expect(JSON.parse((fetch.mock.calls[0] as unknown as [string, RequestInit])[1].body as string)).toEqual({ title: "Bench light", date: "2026-12-17" });
  });

  it("dates by the local day and reads tags as a comma list", () => {
    expect(today(new Date(2026, 0, 5, 23, 59))).toBe("2026-01-05");
    expect(parseTags(" garden,, kitchen ,garden ")).toEqual(["garden", "kitchen"]);
    expect(tagsText(["a", "b"])).toBe("a, b");
  });
});
