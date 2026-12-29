// The download inbox: models downloaded from the web, waiting to be kept.
// `../../service/src/inbox.rs` says what waits, where Keep files it and how
// Skip sets it aside; this is the page's half of its routes.
import { WriteRefused } from "./api";
import { today } from "./writes";

export interface InboxItem {
  file: string;
  revision: string;
  size: number;
  modified: number | null;
  title: string;
  designer: string | null;
  license: string | null;
  profile: string | null;
  picture: boolean;
  /** Why it cannot be kept. */
  problem: string | null;
  /** Other files waiting with the same bytes. */
  copies: string[];
  /** Where the library already holds the same bytes. */
  kept: string | null;
  /** A search for its page on the site it came from. */
  search: string | null;
}

export interface Inbox {
  items: InboxItem[];
  /** Files there that are not models. */
  others: string[];
}

/** What Keep made. */
export interface Kept {
  model: string;
  readme: string;
  /** Files kept but still in the inbox. */
  left: string[];
}

/** What can be said about a download before keeping it; all optional. */
export interface KeepAs {
  title?: string;
  source?: string;
  project?: string;
}

/** The inbox as text (`live.ts` compares it); `null` with none configured. */
export async function fetchInboxText(): Promise<string> {
  const res = await fetch("/api/inbox", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(await res.text());
  return res.text();
}

async function post<T>(url: string, body: object): Promise<T> {
  const res = await fetch(url, { method: "POST", headers: { "content-type": "application/json", accept: "application/json" }, body: JSON.stringify(body) });
  if (!res.ok) throw new WriteRefused((await res.text()) || `the service answered ${res.status}`, res.status);
  return (await res.json()) as T;
}

export const keepItem = (item: InboxItem, as: KeepAs): Promise<Kept> =>
  post("/api/inbox/keep", { file: item.file, revision: item.revision, date: today(), ...as });

export const skipItem = (item: InboxItem): Promise<unknown> => post("/api/inbox/skip", { file: item.file, revision: item.revision });

/** The revision makes a replaced file's picture a new address. */
export const inboxPicture = (item: InboxItem) => `/api/inbox/picture/${encodeURIComponent(item.file)}?r=${encodeURIComponent(item.revision)}`;
