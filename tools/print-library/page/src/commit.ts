// Committing from the page (#934), through the service's commit route
// (`../../service/src/commit.rs`). The service keeps a ledger of the files
// the page wrote since the last commit; `fetchCommitStatus` reads it with
// the main clone's branch and whether a commit would be refused. A file is
// `mine` when only the page changed it, and shared when something else
// changed it too: shared files are left out unless ticked.
//
// A commit names each file with the revision drawn when the commit card
// opened (`CommitCard`'s snapshot), never the one a later redraw brought,
// so a file that changed while the card was open is refused, not swept in.
// It never pushes, stashes or changes branch.

export interface ChangedFile {
  path: string;
  revision: string;
  /** Only the page changed it: ticked by default. */
  mine: boolean;
  /** What the page did to it. */
  what: string[];
}

export interface CommitStatus {
  branch: string | null;
  /** Why a commit would be refused now. */
  blocked: string | null;
  files: ChangedFile[];
  /** A summary of the page's own changes, to start the message from. */
  message: string;
}

export interface Committed {
  commit: string;
  branch: string;
  status: CommitStatus | null;
}

export class CommitRefused extends Error {
  constructor(
    message: string,
    readonly status: number,
    /** The status as it is now, when the service could read it. */
    readonly now: CommitStatus | null,
  ) {
    super(message);
  }
}

export async function fetchCommitStatus(): Promise<CommitStatus> {
  const res = await fetch("/api/commit", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error((await res.text()) || `the service answered ${res.status}`);
  return (await res.json()) as CommitStatus;
}

export async function commit(message: string, files: Pick<ChangedFile, "path" | "revision">[]): Promise<Committed> {
  const res = await fetch("/api/commit", {
    method: "POST",
    headers: { "content-type": "application/json", accept: "application/json" },
    body: JSON.stringify({ message, files: files.map(({ path, revision }) => ({ path, revision })) }),
  });
  const text = await res.text();
  let body: { error?: string; status?: CommitStatus | null } & Partial<Committed> = {};
  try {
    body = JSON.parse(text) as typeof body;
  } catch {
    // a plain-text refusal
  }
  if (!res.ok) throw new CommitRefused(body.error ?? (text || `the service answered ${res.status}`), res.status, body.status ?? null);
  return body as Committed;
}
