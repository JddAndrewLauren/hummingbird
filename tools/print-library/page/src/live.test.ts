// The page's half of #935: change notices become refetches, a burst of
// notices is one more refetch, and an unchanged answer draws nothing.
import { describe, expect, it } from "vitest";
import { createRefresher, watchChanges, type ChangeSource } from "./live";

class FakeSource implements ChangeSource {
  listeners: Record<string, (() => void)[]> = {};
  closed = false;
  url = "";
  addEventListener(type: string, listener: () => void) {
    (this.listeners[type] ??= []).push(listener);
  }
  close() {
    this.closed = true;
  }
  fire(type: string) {
    for (const l of this.listeners[type] ?? []) l();
  }
}

function deferred() {
  let resolve!: (s: string) => void;
  const promise = new Promise<string>((r) => (resolve = r));
  return { promise, resolve };
}

describe("watchChanges", () => {
  it("listens on the change stream and calls back per notice", () => {
    const source = new FakeSource();
    let calls = 0;
    const stop = watchChanges(
      () => calls++,
      (url) => {
        source.url = url;
        return source;
      },
    );
    expect(source.url).toBe("/api/events");
    source.fire("open");
    expect(calls).toBe(0);
    source.fire("change");
    source.fire("change");
    expect(calls).toBe(2);
    stop();
    expect(source.closed).toBe(true);
  });

  it("refetches once when the stream comes back after dropping", () => {
    const source = new FakeSource();
    let calls = 0;
    watchChanges(
      () => calls++,
      () => source,
    );
    source.fire("error");
    source.fire("error");
    source.fire("open");
    expect(calls).toBe(1);
    source.fire("open");
    expect(calls).toBe(1);
  });
});

describe("createRefresher", () => {
  it("applies the first answer and a changed one, and drops an equal one", async () => {
    const answers = ["a", "a", "b"];
    const applied: string[] = [];
    const refresh = createRefresher(
      async () => answers.shift()!,
      (t) => applied.push(t),
      () => {},
    );
    await refresh();
    await refresh();
    expect(applied).toEqual(["a"]);
    await refresh();
    expect(applied).toEqual(["a", "b"]);
  });

  it("folds notices during a refetch into one more", async () => {
    const pending = [deferred(), deferred()];
    let fetches = 0;
    const applied: string[] = [];
    const refresh = createRefresher(
      () => pending[fetches++].promise,
      (t) => applied.push(t),
      () => {},
    );
    const first = refresh();
    for (let i = 0; i < 50; i++) refresh();
    expect(fetches).toBe(1);
    pending[0].resolve("one");
    for (let i = 0; i < 20 && fetches < 2; i++) await new Promise((r) => setTimeout(r, 0));
    expect(fetches).toBe(2);
    pending[1].resolve("two");
    await first;
    expect(fetches).toBe(2);
    expect(applied).toEqual(["one", "two"]);
  });

  it("reports a failure only before anything is shown", async () => {
    const errors: string[] = [];
    let fail = true;
    const refresh = createRefresher(
      async () => {
        if (fail) throw new Error("down");
        return "x";
      },
      () => {},
      (e) => errors.push(e.message),
    );
    await refresh();
    expect(errors).toEqual(["down"]);
    fail = false;
    await refresh();
    fail = true;
    await refresh();
    expect(errors).toEqual(["down"]);
  });
});
