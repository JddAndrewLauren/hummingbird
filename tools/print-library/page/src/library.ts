// What the service's scan route (`GET /api/projects`, see
// `../../service/src/scan.rs`) answers: one entry per project in the
// notebook, with its models and sources, the loose model folders that
// belong to no project, and the notebook's notes (#928). "Project" is the print library's word (its README's
// glossary), never a hummingbird Project. Model files are read through the
// file route (`fileUrl`), which serves the synced model folder only. Since
// #929 each project carries its `library.yaml` (`ProjectTree`), which
// `api.ts` writes. Since #932 the project, each group and each model carry
// `starred` and `archived` (`Flags`); the scan returns archived things,
// marked, and `flags.ts` decides what hiding them means. Since #953 all
// three carry their own needs, and `needs.ts` decides what those hold up;
// since #954 the scan carries the supplies some of them name, and since
// #955 a need can name a model to test print first (`test-prints.ts`).

/** Star and archive (#932). Absent reads as `false`. */
export interface Flags {
  starred?: boolean;
  archived?: boolean;
}

/** One thing a project, a group or a model is waiting for (#953). */
export interface Need {
  /** Unique where the need sits, not across the file. */
  id: string;
  /** `other` is free-form, `supply` waits on a supply (#954), `test` on a
   * test print passing (#955); any other kind is shown, never changed. */
  kind: string;
  text: string;
  done: boolean;
  /** Kind `supply`: the id of the supply it names. Its `text` and `done`
   * are the supply's, filled in by `supplies.ts`'s `joinSupplies`. */
  supply?: string;
  /** Kind `supply`, once joined: the supply, `null` when it is not there. */
  item?: Supply | null;
  /** Kind `test`: the stem of the model to print first. */
  model?: string;
  /** Kind `test`, once failed: the prints judged, by a queue row's `print`. */
  failed?: string[];
  /** Kind `test`, once joined (`joinTests`): the model, `null` when its file
   * is gone. */
  piece?: Model | null;
}

/** A material or part being waited for (#954), shared by every project. */
export interface Supply {
  id: string;
  name: string;
  state: "ordered" | "arrived";
  needs_drying: boolean;
  /** Only ever true once arrived, on one that needs drying. */
  dried: boolean;
}

/** The notebook's `supplies.yaml`, as the scan reads it. */
export interface Supplies {
  /** What a write names, so a file changed on disk since is never overwritten. */
  revision: string;
  /** Why the file cannot be read; while set, writes are refused. */
  error: string | null;
  supplies: Supply[];
}

export interface Counts {
  models: number;
  sources: number;
  log: number;
  links: number;
}

/** One file of a model, in the synced model folder. */
export interface ModelFile {
  /** Lower-case, without the dot. */
  ext: string;
  /** Repo-relative, with its extension: what the file route takes. */
  path: string;
  /** Bytes. */
  size: number;
  /** Unix seconds. */
  modified: number | null;
}

/** A model: a file stem, and the files that share it. */
export interface Model extends Flags {
  /** Repo-relative, without an extension. */
  path: string;
  name: string;
  /** The repo-relative folder holding its files. */
  folder: string;
  formats: ModelFile[];
  /** The repo-relative path of its STL; `null` when it has none to draw. */
  preview: string | null;
  /** The group its `library.yaml` entry places it in; `null` is the top level (#929). */
  group: string | null;
  /** Its own status, which makes it a card on the board (`board.ts`); absent
   * or `null`, it has its project's. */
  status?: string | null;
  /** Its own needs, met ones included (#953). Absent reads as none. */
  needs?: Need[];
  /** A live test need names it (#955), once joined (`joinTests`). */
  testPiece?: boolean;
}

/** One group in a project's `library.yaml` (#929). Its `archived` is its
 * own flag: a group inside an archived one is hidden too. */
export interface Group extends Flags {
  /** Generated and stable: a rename never changes it. */
  id: string;
  name: string;
  kind: string;
  /** Another group's id, or `null` for the project's top level. */
  parent: string | null;
  note: string | null;
  /** Iterations only. */
  state: "current" | "superseded" | null;
  /** Optional, from the write-up's status vocabulary: it makes the group a
   * card on the board (`board.ts`). */
  status: string | null;
  /** Its own needs (#953). Absent reads as none. */
  needs?: Need[];
}

/** A model with no file yet. */
export interface Wanted {
  id: string;
  name: string;
  /** A link, or `null` for an own design. */
  source: string | null;
  group: string | null;
}

/** A `library.yaml` entry whose model file is gone. Kept, shown as missing. */
export interface Missing extends Flags {
  path: string;
  name: string;
  group: string | null;
}

/** A project's `library.yaml`, as the scan reads it; its flags are the
 * project's own (#932). */
export interface ProjectTree extends Flags {
  /** What a write names, so a file changed on disk since is never overwritten. */
  revision: string;
  /** Why the file cannot be read; while set, writes are refused. */
  error: string | null;
  /** The project's own needs (#953). Absent reads as none. */
  needs?: Need[];
  /** In display order. */
  groups: Group[];
  wanted: Wanted[];
  missing: Missing[];
}

export interface Source {
  path: string;
  size: number;
}

export interface LooseFolder {
  path: string;
  models: Model[];
}

export interface Project {
  id: string;
  path: string;
  title: string;
  /** `null` when the write-up has no front matter or no status in it. */
  status: string | null;
  tags: string[];
  description: string;
  sections: string[];
  words: number;
  front_matter: "ok" | "missing" | "malformed";
  /** `models` counts live models only (#932): not archived, not inside an archived group. */
  counts: Counts;
  /** Unix seconds: the newest commit, or a newer synced model file. */
  changed: number | null;
  /** The write-up's `## Next step` text; empty when there is none. */
  next_step: string;
  /** The revision of the write-up's bytes: what an edit names (#931). */
  revision: string;
  models: Model[];
  sources: Source[];
  /** Its groups (#929); search indexes them from here. */
  tree: ProjectTree;
}

/** A note in the notebook's knowledge base or resources (#928). */
export interface Note {
  /** Repo-relative, with its extension: what the doc route takes. */
  path: string;
  title: string;
  /** The `kb/` subfolder holding it, else its top folder's name. */
  group: string;
}

export interface Library {
  projects: Project[];
  loose: LooseFolder[];
  notes: Note[];
  /** What the needs of kind `supply` name (#954). Absent reads as none. */
  supplies?: Supplies;
}

export async function fetchLibrary(): Promise<Library> {
  const res = await fetch("/api/projects", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(`the scan answered ${res.status}`);
  return (await res.json()) as Library;
}

/** The file route's URL for a repo-relative model file path. */
export function fileUrl(path: string): string {
  return "/api/file/" + path.split("/").map(encodeURIComponent).join("/");
}

/** The picture inside the model's 3MF, if it has a 3MF (which may carry none). */
export function pictureUrl(model: Model): string | null {
  const file = model.formats.find((f) => f.ext === "3mf");
  // The version in the address: a 3MF saved again keeps its path.
  return file ? `/api/picture/${file.path.split("/").map(encodeURIComponent).join("/")}?r=${file.modified}-${file.size}` : null;
}

/** Where a model sits: its project, or `null` for a loose folder. */
export interface Found {
  model: Model;
  project: Project | null;
}

export function findModel(library: Library, path: string): Found | null {
  for (const project of library.projects) {
    const model = project.models.find((m) => m.path === path);
    if (model) return { model, project };
  }
  for (const folder of library.loose) {
    const model = folder.models.find((m) => m.path === path);
    if (model) return { model, project: null };
  }
  return null;
}

/** The formats a model has, as its card says them: `STL · 3MF`. */
export function formatList(model: Model): string {
  return model.formats.map((f) => f.ext.toUpperCase()).join(" · ");
}

/** Which version of its STL a model's preview shows: a re-export keeps the path and changes this. */
export function previewRev(model: Model): string {
  const file = model.formats.find((f) => f.path === model.preview);
  return file ? `${file.modified}-${file.size}` : "";
}
