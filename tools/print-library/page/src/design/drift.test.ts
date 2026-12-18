// The drift gate for the copied design system (#926; browser-capture's
// tokens.test.js is the precedent): every token stylesheet and webfont under
// client/web is here byte for byte, and nothing else is. Fix a failure with
// `pnpm copy-design`, never by hand.
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
// @ts-expect-error -- a plain .mjs script with no types of its own.
import { COPIES, listed } from "../../scripts/copy-design.mjs";

type Copy = [URL, URL, (name: string) => boolean];

for (const [from, to, keep] of COPIES as Copy[]) {
  it(`${to.pathname.split("/page/")[1]} matches client/web`, () => {
    const want: string[] = listed(from, keep);
    expect(want.length).toBeGreaterThan(0);
    expect(listed(to, keep), "the same files, no more and no fewer").toEqual(want);
    for (const name of want) {
      const same = readFileSync(new URL(name, from)).equals(readFileSync(new URL(name, to)));
      expect(same, `${name} drifted from client/web: run \`pnpm copy-design\``).toBe(true);
    }
  });
}
