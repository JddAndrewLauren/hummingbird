// What the service's scan route (`GET /api/projects`, see
// `../../service/src/scan.rs`) answers: one entry per project in the
// notebook, with its models and sources, the loose model folders that
// belong to no project, and the notebook's notes (#928). "Project" is the print library's word (its README's
// glossary), never a hummingbird Project. Model files are read through the
// file route (`fileUrl`), which serves the synced model folder only.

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
export interface Model {
  /** Repo-relative, without an extension. */
  path: string;
  name: string;
  /** The repo-relative folder holding its files. */
  folder: string;
  formats: ModelFile[];
  /** The repo-relative path of its STL; `null` when it has none to draw. */
  preview: string | null;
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
  counts: Counts;
  /** Unix seconds: the newest commit, or a newer synced model file. */
  changed: number | null;
  /** The write-up's `## Next step` text; empty when there is none. */
  next_step: string;
  /** The revision of the write-up's bytes: what an edit names (#931). */
  revision: string;
  models: Model[];
  sources: Source[];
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
