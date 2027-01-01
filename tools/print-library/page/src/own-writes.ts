// The page's own writes to one file, one after another: a project's
// `library.yaml` (#953), named by the project's id, or `supplies.yaml`
// (#954), named by `SUPPLIES`. Leaving a field saves it, and the same click
// can tick a box: two writes begun on one revision, of which the service
// would refuse the second as stale although nothing but this page changed
// the file.
//
// So each write waits for the one before it, and one begun on revision A is
// sent as B when this page's own write took A to B. A revision this page
// did not write is never followed: an outside change still refuses the
// write (the safe-write rule, plan #924). When the page reads a revision
// that is not the last one it wrote, the file moved on without it, and
// every link is forgotten (`saw`).
//
// The board's moves also write a project's write-up (`writeupOf`) and
// `board.yaml` (`BOARD`), each in its own chain, one after the other.
//
// A write to both files runs in both chains, the project's first. Nothing
// holding the supplies' chain ever waits for a project's, so the two
// cannot wait on each other.

/** The chain of `supplies.yaml`: no project's id holds a `/`. */
export const SUPPLIES = "/supplies.yaml";
/** The chain of `board.yaml`. */
export const BOARD = "/board.yaml";
/** The chain of a project's write-up. */
export const writeupOf = (project: string) => `${project}/README.md`;

interface Chain {
  next: Map<string, string>;
  last: string | null;
  tail: Promise<unknown>;
}

export class OwnWrites {
  private chains = new Map<string, Chain>();

  private chain(project: string): Chain {
    let c = this.chains.get(project);
    if (!c) this.chains.set(project, (c = { next: new Map(), last: null, tail: Promise.resolve() }));
    return c;
  }

  /** Runs `write`, begun on revision `base`, after the project's earlier
   * writes; `revisionOf` reads the revision it
   * left: what the write itself wrote, never what the file was read at since. */
  run<T>(project: string, base: string, write: (revision: string) => Promise<T>, revisionOf: (done: T) => string): Promise<T> {
    const c = this.chain(project);
    const mine = c.tail.then(async () => {
      let revision = base;
      for (let r = c.next.get(revision); r !== undefined; r = c.next.get(revision)) revision = r;
      const done = await write(revision);
      const left = revisionOf(done);
      if (left !== revision) c.next.set(revision, left);
      // The file is at `left` now, so no link leads out of it: no loops.
      c.next.delete(left);
      c.last = left;
      return done;
    });
    c.tail = mine.catch(() => {});
    return mine;
  }

  /** The project's file was read at `revision`. */
  saw(project: string, revision: string): void {
    const c = this.chains.get(project);
    if (c && c.last !== null && c.last !== revision) {
      c.next.clear();
      c.last = null;
    }
  }
}
