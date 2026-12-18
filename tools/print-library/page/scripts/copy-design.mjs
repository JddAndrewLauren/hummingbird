// The one recipe for the page's copy of the design system (#926): the web
// app's design tokens and the webfonts they load, copied byte for byte from
// client/web (the repo's mirror of the Hummingbird Design System; its
// `src/design/github.md` has the sync record). Copied, never imported across
// the tree: the print library is its own tool (plan #924).
//
//   pnpm copy-design        # rewrite src/design/tokens/ and public/fonts/
//
// `src/design/drift.test.ts` compares the copies with their sources, so a
// token or font change in client/web that is not re-copied here fails CI
// rather than drifting.
import { copyFileSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";

const page = new URL("../", import.meta.url);
const web = new URL("../../../client/web/", page);

/** Each copied folder: [source, target, file filter]. */
export const COPIES = [
  [new URL("src/design/tokens/", web), new URL("src/design/tokens/", page), (n) => n.endsWith(".css")],
  [new URL("public/fonts/", web), new URL("public/fonts/", page), (n) => n.endsWith(".woff2")],
];

export function listed(dir, keep) {
  return readdirSync(dir).filter(keep).sort();
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [from, to, keep] of COPIES) {
    rmSync(to, { recursive: true, force: true });
    mkdirSync(to, { recursive: true });
    for (const name of listed(from, keep)) copyFileSync(new URL(name, from), new URL(name, to));
    console.log(`copied ${fileURLToPath(from)} -> ${fileURLToPath(to)}`);
  }
}
