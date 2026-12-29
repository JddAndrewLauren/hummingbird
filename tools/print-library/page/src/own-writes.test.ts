// The page's own writes to one file, one after another (#953): a second
// write begun before the first landed is sent on what the first left, and
// an outside change is still named as it was, so the service refuses it.
import { describe, expect, it } from "vitest";
import { OwnWrites } from "./own-writes";

const lands = (sent: string[], left: string) => async (revision: string) => {
  sent.push(revision);
  return left;
};
const same = (r: string) => r;

describe("own writes", () => {
  it("send a write begun on the same revision on what the one before it left, in order", async () => {
    const own = new OwnWrites();
    const sent: string[] = [];
    await Promise.all([own.run("p", "A", lands(sent, "B"), same), own.run("p", "A", lands(sent, "C"), same), own.run("p", "A", lands(sent, "D"), same)]);
    expect(sent).toEqual(["A", "B", "C"]);
  });

  it("never follow a revision the page did not write", async () => {
    const own = new OwnWrites();
    const sent: string[] = [];
    await own.run("p", "A", lands(sent, "B"), same);
    // An outside edit made X; an edit begun before it still names what it saw.
    own.saw("p", "X");
    await own.run("p", "A", lands(sent, "C"), same);
    expect(sent).toEqual(["A", "A"]);
  });

  it("an undo leaves the base where the file is", async () => {
    const own = new OwnWrites();
    const sent: string[] = [];
    await own.run("p", "A", lands(sent, "B"), same);
    await own.run("p", "B", lands(sent, "A"), same);
    await own.run("p", "A", lands(sent, "C"), same);
    expect(sent).toEqual(["A", "B", "A"]);
  });

  it("a refused write holds back neither the next nor another project's", async () => {
    const own = new OwnWrites();
    const sent: string[] = [];
    await expect(own.run("p", "absent", () => Promise.reject(new Error("stale")), same)).rejects.toThrow("stale");
    await own.run("p", "absent", lands(sent, "B"), same);
    await own.run("q", "absent", lands(sent, "B"), same);
    expect(sent).toEqual(["absent", "absent"]);
  });
});
