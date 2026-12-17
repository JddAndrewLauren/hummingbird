// What the service's scan route (`GET /api/projects`, see
// `../../service/src/scan.rs`) answers: one entry per project in the
// notebook. "Project" is the print library's word (its README's glossary),
// never a hummingbird Project.

export interface Counts {
  models: number;
  sources: number;
  log: number;
  links: number;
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
}

export async function fetchProjects(): Promise<Project[]> {
  const res = await fetch("/api/projects", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(`the scan answered ${res.status}`);
  const body = (await res.json()) as { projects: Project[] };
  return body.projects;
}
