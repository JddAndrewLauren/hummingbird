// The page's writes (#929): a project's groups and wanted models, through
// the service's group routes (`../../service/src/server.rs`). Each write
// names the revision of the project's `library.yaml` the page last read;
// when the file changed on disk since, the service refuses it and writes
// nothing (`WriteRefused.stale`), and the page reloads the library. Every
// write answers the project scanned afresh, which the page swaps in, so
// the outline, the breadcrumbs and the cards redraw without a reload.
import type { Project } from "./library";
import type { Kind } from "./tree";

export class WriteRefused extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
  /** The file changed on disk, or cannot be read: reload before writing again. */
  get stale(): boolean {
    return this.status === 409;
  }
}

export interface Written {
  project: Project;
  /** The new group's or wanted model's id. */
  id?: string;
}

async function send(method: "POST" | "PATCH", url: string, body: object): Promise<Written> {
  const res = await fetch(url, { method, headers: { "content-type": "application/json", accept: "application/json" }, body: JSON.stringify(body) });
  if (!res.ok) throw new WriteRefused((await res.text()) || `the service answered ${res.status}`, res.status);
  return (await res.json()) as Written;
}

const base = (project: Project) => `/api/projects/${encodeURIComponent(project.id)}`;

export interface NewGroup {
  name: string;
  kind: Kind;
  parent: string | null;
  note?: string | null;
}

export function createGroup(project: Project, group: NewGroup): Promise<Written> {
  return send("POST", `${base(project)}/groups`, { revision: project.tree.revision, ...group });
}

/** An absent field is left alone; an empty `note` or `status` clears it. */
export interface GroupPatch {
  name?: string;
  note?: string;
  kind?: Kind;
  status?: string;
  /** Only `current`: it supersedes the siblings. */
  state?: "current";
}

/** `revision` is the one the edit started from (#935), so an outside change since is refused, not overwritten. */
export function updateGroup(project: Project, id: string, patch: GroupPatch, revision = project.tree.revision): Promise<Written> {
  return send("PATCH", `${base(project)}/groups/${encodeURIComponent(id)}`, { revision, ...patch });
}

/** What a flag write names: the project itself, one group, or one model (#932). */
export type FlagTarget = { group: string } | { model: string } | Record<string, never>;

/** Stars or archives; an absent flag is left alone (#932). */
export function setFlags(project: Project, target: FlagTarget, flags: { starred?: boolean; archived?: boolean }): Promise<Written> {
  return send("PATCH", `${base(project)}/flags`, { revision: project.tree.revision, ...target, ...flags });
}

export interface NewWanted {
  name: string;
  source: string | null;
  group: string | null;
}

export function createWanted(project: Project, wanted: NewWanted): Promise<Written> {
  return send("POST", `${base(project)}/wanted`, { revision: project.tree.revision, ...wanted });
}
