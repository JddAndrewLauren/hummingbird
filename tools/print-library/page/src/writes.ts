// The page's writes to the notebook's markdown (#931), through the
// service's routes (`../../service/src/server.rs`):
//
// - a write-up's title, status, tags, description or next step, edited in
//   place on its project page (`editField`);
// - a write-up's or a note's whole text, from the reader's Edit
//   (`readSource`, `writeSource`);
// - a new project from the notebook's template (`createProject`).
//
// Each edit names the revision of the file the page last read. When the
// file changed on disk since, the service writes nothing and answers with
// the file as it is now: `WriteRefused` carries it (`current`), so the page
// can show the new content instead of the old.
import type { Project } from "./library";

/** The file as it is on disk, with its revision. */
export interface Source {
  text: string;
  revision: string;
}

export class WriteRefused extends Error {
  constructor(
    message: string,
    readonly status: number,
    /** The file as it is now, when the refusal was that it changed on disk. */
    readonly current: Source | null = null,
  ) {
    super(message);
  }
  /** The file changed on disk since it was read: nothing was written. */
  get stale(): boolean {
    return this.status === 409;
  }
}

async function refusal(res: Response): Promise<WriteRefused> {
  const body = await res.text();
  if (res.headers.get("content-type")?.includes("application/json")) {
    try {
      const j = JSON.parse(body) as { error?: string; text?: string; revision?: string };
      const current = typeof j.text === "string" && typeof j.revision === "string" ? { text: j.text, revision: j.revision } : null;
      return new WriteRefused(j.error ?? `the service answered ${res.status}`, res.status, current);
    } catch {
      // fall through to the text
    }
  }
  return new WriteRefused(body || `the service answered ${res.status}`, res.status);
}

async function send<T>(method: "POST" | "PUT" | "PATCH", url: string, body: object): Promise<T> {
  const res = await fetch(url, { method, headers: { "content-type": "application/json", accept: "application/json" }, body: JSON.stringify(body) });
  if (!res.ok) throw await refusal(res);
  return (await res.json()) as T;
}

const sourceUrl = (path: string) => "/api/source/" + path.split("/").map(encodeURIComponent).join("/");

/** The write-up fields edited in place. */
export type WriteupEdit =
  | { field: "title" | "status" | "description" | "next_step"; value: string }
  | { field: "tags"; value: string[] };

/** Rewrites one field of `project`'s write-up, against `revision`: the
 * write-up's revision when the edit began (`ProjectPage`'s
 * `useWriteupBase`), never the one on screen when it is saved. */
export function editField(project: Pick<Project, "id">, revision: string, edit: WriteupEdit): Promise<Source> {
  return send("PATCH", `/api/writeup/${encodeURIComponent(project.id)}`, { revision, ...edit });
}

/** A document's raw text for the reader's editor; `editable` says whether it may be written. */
export interface Editing extends Source {
  path: string;
  editable: boolean;
}

export async function readSource(path: string): Promise<Editing> {
  const res = await fetch(sourceUrl(path), { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(res.status === 404 ? "it is not in the notebook" : `the notebook answered ${res.status}`);
  return (await res.json()) as Editing;
}

export function writeSource(path: string, revision: string, text: string): Promise<Source> {
  return send("PUT", sourceUrl(path), { revision, text });
}

/** Today in the page's own time zone, `YYYY-MM-DD`: a new project's date. */
export function today(now: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

export function createProject(title: string, date: string = today()): Promise<{ id: string; path: string }> {
  return send("POST", "/api/projects", { title, date });
}

/** Tags as the field shows them, and back: `garden, kitchen`. */
export const tagsText = (tags: readonly string[]) => tags.join(", ");
export const parseTags = (text: string) =>
  text
    .split(",")
    .map((t) => t.trim())
    .filter((t, i, all) => t !== "" && all.indexOf(t) === i);
