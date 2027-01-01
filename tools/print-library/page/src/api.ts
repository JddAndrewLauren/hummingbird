// The page's writes (#929): a project's groups and wanted models, through
// the service's group routes (`../../service/src/server.rs`). Each write
// names the revision of the project's `library.yaml` the page last read;
// when the file changed on disk since, the service refuses it and writes
// nothing (`WriteRefused.stale`), and the page reloads the library. Every
// write answers the project scanned afresh, which the page swaps in, so
// the outline, the breadcrumbs and the cards redraw without a reload. A
// move (#930) can write two projects' files, and answers both.
import type { Project, Supplies } from "./library";
import type { Thing } from "./move";
import type { Queue } from "./queue";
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
  /** The project as read just after the write, by then perhaps changed by someone else. */
  project: Project;
  /** The revision of `library.yaml` this write left: the only one the page may call its own (#953). */
  revision: string;
  /** The new group's or wanted model's id. */
  id?: string;
  /** Only when the write made a supply (#954): the supplies as read just
   * after it, and the revision it left `supplies.yaml` at. */
  supplies?: Supplies;
  supplies_revision?: string;
  /** Only when a test print was failed (#955): the queue as read just after. */
  queue?: Queue;
}

async function send<T = Written>(method: "POST" | "PATCH" | "DELETE", url: string, body: object): Promise<T> {
  const res = await fetch(url, { method, headers: { "content-type": "application/json", accept: "application/json" }, body: JSON.stringify(body) });
  if (!res.ok) throw new WriteRefused((await res.text()) || `the service answered ${res.status}`, res.status);
  return (await res.json()) as T;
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

/** What a flag or need write names: the project itself, one group, or one model (#932). */
export type FlagTarget = { group: string } | { model: string } | Record<string, never>;

/** Stars or archives; an absent flag is left alone (#932). */
export function setFlags(project: Project, target: FlagTarget, flags: { starred?: boolean; archived?: boolean }): Promise<Written> {
  return send("PATCH", `${base(project)}/flags`, { revision: project.tree.revision, ...target, ...flags });
}

/** Gives a group or a model a status of its own; an empty one clears it. */
export function setStatus(project: Project, target: FlagTarget, status: string, revision: string): Promise<Written> {
  return send("PATCH", `${base(project)}/status`, { revision, ...target, status });
}

// Needs (#953). Each write names the revision its edit began on, as sent
// by `own-writes.ts`, and where the need sits: the project itself (`{}`), a
// group or a model.

export interface NeedPatch {
  text?: string;
  done?: boolean;
}

const needUrl = (project: Project, id: string) => `${base(project)}/needs/${encodeURIComponent(id)}`;

export function addNeed(project: Project, target: FlagTarget, text: string, revision: string): Promise<Written> {
  return send("POST", `${base(project)}/needs`, { revision, ...target, text });
}

/** The supply a new need waits on (#954): one in `supplies.yaml`, or a new one. */
export type SupplyChoice = { id: string } | { name: string; needs_drying: boolean };

/** Adds a need for a supply. A new supply is made with it, both files
 * written or neither, against `suppliesRevision`. */
export function addSupplyNeed(project: Project, target: FlagTarget, choice: SupplyChoice, revision: string, suppliesRevision: string): Promise<Written> {
  const supply = "id" in choice ? choice : { ...choice, revision: suppliesRevision };
  return send("POST", `${base(project)}/needs`, { revision, ...target, supply });
}

/** Adds a test print (#955): `model`, a stem, is printed and judged first. */
export function addTestNeed(project: Project, target: FlagTarget, model: string, text: string, revision: string): Promise<Written> {
  return send("POST", `${base(project)}/needs`, { revision, ...target, test: model, text });
}

/** Says a test print failed: the prints in the queue at `queueRevision` are
 * judged, and never asked about again. */
export function failNeed(project: Project, target: FlagTarget, id: string, revision: string, queueRevision: string): Promise<Written> {
  return send("POST", `${needUrl(project, id)}/fail`, { revision, ...target, queue: queueRevision });
}

/** An absent field is left alone. */
export interface SupplyPatch {
  name?: string;
  state?: "ordered" | "arrived";
  needs_drying?: boolean;
  dried?: boolean;
}

/** A supply changed (#954): the supplies as read just after the write, and
 * the revision the write itself left. */
export interface SuppliesWritten {
  supplies: Supplies;
  revision: string;
}

export function changeSupply(id: string, patch: SupplyPatch, revision: string): Promise<SuppliesWritten> {
  return send<SuppliesWritten>("PATCH", `/api/supplies/${encodeURIComponent(id)}`, { revision, ...patch });
}

export function changeNeed(project: Project, target: FlagTarget, id: string, patch: NeedPatch, revision: string): Promise<Written> {
  return send("PATCH", needUrl(project, id), { revision, ...target, ...patch });
}

export function removeNeed(project: Project, target: FlagTarget, id: string, revision: string): Promise<Written> {
  return send("DELETE", needUrl(project, id), { revision, ...target });
}

export interface NewWanted {
  name: string;
  source: string | null;
  group: string | null;
}

export function createWanted(project: Project, wanted: NewWanted): Promise<Written> {
  return send("POST", `${base(project)}/wanted`, { revision: project.tree.revision, ...wanted });
}

/** A move done (#930): each project written, afresh, and each moved group's
 * id before and after (new only where the destination already used it). */
export interface Moved {
  projects: Project[];
  ids: Record<string, string>;
}

/** Moves `thing` out of its project (none for a loose model) to `group`
 * (`null`: the top level) in `to`. The source's revision is the one `thing`
 * captured when the move began (`move.ts`); the destination's is `to`'s, the
 * place just picked or dropped on. */
export function moveThing(thing: Thing, to: Project, group: string | null): Promise<Moved> {
  return send<Moved>("POST", "/api/move", {
    ...(thing.project !== null && thing.revision !== null ? { from: { project: thing.project, revision: thing.revision } } : {}),
    ...(thing.kind === "group" ? { group: thing.id } : thing.kind === "wanted" ? { wanted: thing.id } : { model: thing.path }),
    to: { project: to.id, revision: to.tree.revision, group },
  });
}
