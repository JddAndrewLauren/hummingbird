// The reader's documents (#928): the doc route's URL, and where a link or an
// image inside a document goes. Paths are repo-relative to the notebook's
// main clone; a relative link resolves against the open document's folder
// and may not climb above the clone (the route refuses that anyway).
//
// - a markdown file opens in the same reader;
// - an image (by extension) is served by the doc route, in a new tab;
// - http(s) and mailto links open in a new tab;
// - anything else (a source file, an in-page anchor, another scheme) stays
//   plain text: the page has nowhere to open it.

const IMAGE = /\.(png|jpe?g|gif|webp)$/i;

export type LinkTarget = { kind: "doc"; path: string } | { kind: "external"; href: string } | { kind: "none" };

/** The doc route's URL for a repo-relative path. */
export function docUrl(path: string): string {
  return "/api/doc/" + path.split("/").map(encodeURIComponent).join("/");
}

/** `href` resolved against the folder of `from`; `null` when it climbs out. */
function resolve(from: string, href: string): string | null {
  const parts = from.split("/").slice(0, -1);
  let raw = href.split(/[?#]/)[0];
  try {
    raw = decodeURIComponent(raw);
  } catch {
    return null;
  }
  if (raw === "") return null;
  const stack = raw.startsWith("/") ? [] : parts;
  for (const seg of raw.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") {
      if (stack.length === 0) return null;
      stack.pop();
    } else stack.push(seg);
  }
  return stack.length ? stack.join("/") : null;
}

export function resolveLink(from: string, href: string): LinkTarget {
  if (/^(https?:|mailto:)/i.test(href)) return { kind: "external", href };
  if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith("#")) return { kind: "none" };
  const path = resolve(from, href);
  if (!path) return { kind: "none" };
  if (/\.md$/i.test(path)) return { kind: "doc", path };
  if (IMAGE.test(path)) return { kind: "external", href: docUrl(path) };
  return { kind: "none" };
}

/** Where an image's `src` loads from; `null` for one the page will not load. */
export function resolveImage(from: string, src: string): string | null {
  if (/^https?:/i.test(src)) return src;
  if (/^[a-z][a-z0-9+.-]*:/i.test(src)) return null;
  const path = resolve(from, src);
  return path && IMAGE.test(path) ? docUrl(path) : null;
}

/** A document's text without its front matter; unclosed front matter is kept. */
export function bodyOf(raw: string): string {
  const m = /^---\r?\n[\s\S]*?\r?\n---\r?\n?/.exec(raw);
  return m ? raw.slice(m[0].length) : raw;
}

export async function fetchDoc(path: string): Promise<string> {
  const res = await fetch(docUrl(path));
  if (!res.ok) throw new Error(res.status === 404 ? "it is not in the notebook" : `the notebook answered ${res.status}`);
  return res.text();
}
