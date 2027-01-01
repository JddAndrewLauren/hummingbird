// The board's physics, stepped by hand: it gives and then comes off, cards
// make way and come back, and everything ends exactly at its place, soon.
import { describe, expect, it } from "vitest";
import { GAP, TUG, World, type Grip, type Laid } from "./board-physics";

const W = 200;
const H = 80;
const lanes = ["a", "b"].map((column, i) => ({ column, x: i * 220, w: W, top: 0 }));
const at = (column: string, i: number, key: string): Laid => ({ key, column, x: column === "a" ? 0 : 220, y: i * (H + GAP), w: W, h: H });
/** Two columns: a1, a2, a3 and b1, b2. */
const laid = () => [at("a", 0, "a1"), at("a", 1, "a2"), at("a", 2, "a3"), at("b", 0, "b1"), at("b", 1, "b2")];
const grip = (key: string, more: Partial<Grip> = {}): Grip => {
  const l = laid().find((x) => x.key === key)!;
  return { key, home: null, from: null, w: W, h: H, gx: 100, gy: 10, x: l.x + 100, y: l.y + 10, ...more };
};
const world = (still = false) => {
  const w = new World(still);
  w.rest(laid(), lanes);
  return w;
};
const run = (w: World, ms: number, each: () => void = () => {}) => {
  for (let t = 0; t < ms; t += 16) {
    w.step(16);
    each();
  }
};
const off = (w: World, key: string) => w.bodies.get(key)!.dy.x;
/** Carries the hand from where it is to a point over `ms`. */
const sweep = (w: World, x: number, y: number, ms: number, each: () => void = () => {}) => {
  const from = { ...w.held!.hand };
  for (let t = 16; t <= ms; t += 16) {
    const k = Math.min(1, t / ms);
    w.point(from.x + (x - from.x) * k, from.y + (y - from.y) * k, true);
    w.step(16);
    each();
  }
};

describe("pulling a card off", () => {
  it("gives a little, then comes off with a tug", () => {
    const w = world();
    w.hold(grip("a1"));
    w.point(100 + TUG - 2, 10, true);
    run(w, 300);
    expect(w.held!.stuck).toBe(true);
    expect(w.aim).toBeNull();
    expect(w.pose!.x).toBeGreaterThan(3);
    expect(w.pose!.x).toBeLessThan(TUG / 2);
    w.point(100 + TUG + 2, 10, true);
    run(w, 400);
    expect(w.held!.stuck).toBe(false);
    expect(w.pose!.x).toBeCloseTo(TUG + 2, 0);
  });

  it("pulls at the card a piece is on until it comes off", () => {
    const w = world();
    w.hold(grip("a1", { key: "piece", home: "a1", from: "a1" }));
    w.point(100 + TUG - 2, 10, true);
    run(w, 200);
    expect(w.bodies.get("a1")!.dx.x).toBeGreaterThan(1);
    w.point(700, 10, true);
    run(w, 600);
    expect(w.bodies.get("a1")!.dx.x).toBeCloseTo(0, 1);
  });
});

describe("carrying it", () => {
  it("closes the place it left and opens one where it would go", () => {
    const w = world();
    w.hold(grip("a1"));
    // Well to the right of b, so that nothing is pushed.
    w.point(620, 10 + H + GAP, true);
    run(w, 800);
    expect(w.aim).toEqual({ column: "b", index: 1 });
    expect(w.slot).toEqual({ x: 220, y: H + GAP, w: W, h: H });
    expect(["a2", "a3", "b1", "b2"].map((k) => Math.round(off(w, k)))).toEqual([-(H + GAP), -(H + GAP), 0, H + GAP]);
  });

  it("leaves every card exactly where it is over its own slot", () => {
    const w = world();
    w.hold(grip("a2"));
    w.point(100, 10 + H + GAP, true);
    w.held!.stuck = false;
    run(w, 400, () => {
      w.point(100, 10 + H + GAP, true);
      for (const k of ["a1", "a3", "b1", "b2"]) expect(off(w, k)).toBe(0);
    });
  });

  it("pushes and turns what it passes over, never past the design's lean", () => {
    const w = world();
    w.hold(grip("b1"));
    let [pushed, turned, leaned] = [0, 0, 0];
    sweep(w, 60, 130, 250, () => {
      for (const b of w.bodies.values()) {
        pushed = Math.max(pushed, Math.abs(b.dx.x));
        turned = Math.max(turned, Math.abs(b.turn.x));
      }
      leaned = Math.max(leaned, Math.abs(w.pose!.turn));
    });
    expect(pushed).toBeGreaterThan(4);
    expect(turned).toBeGreaterThan(0.2);
    expect(turned).toBeLessThanOrEqual(8);
    expect(leaned).toBeGreaterThan(1);
    expect(leaned).toBeLessThanOrEqual(8);
  });

  it("aims a piece at its own card, which holds still for it", () => {
    const w = world();
    w.hold(grip("b1", { key: "piece", home: "a1", from: null }));
    w.point(100, 40, true);
    run(w, 600);
    expect(w.aim).toEqual({ home: "a1" });
    expect(w.slot).toBeNull();
    expect(off(w, "a1")).toBeCloseTo(0, 1);
  });

  it("aims at nothing off the board", () => {
    const w = world();
    w.hold(grip("a1"));
    w.point(900, 900, false);
    run(w, 100);
    expect(w.aim).toBeNull();
    expect(w.letGo()).toBeNull();
  });
});

describe("putting it down", () => {
  const dropped = (still = false) => {
    const w = world(still);
    w.hold(grip("a1"));
    sweep(w, 330, 100, 320);
    const from = w.pose!;
    expect(w.letGo()).toEqual({ column: "b", index: 1 });
    w.lay([at("a", 0, "a2"), at("a", 1, "a3"), at("b", 0, "b1"), at("b", 1, "a1"), at("b", 2, "b2")], lanes);
    return { w, from };
  };

  it("drops it from the hand into its slot, and is still soon after", () => {
    const { w, from } = dropped();
    const b = w.bodies.get("a1")!;
    expect(Math.abs(b.x + b.dx.x - from.x)).toBeLessThan(12);
    let ms = 0;
    while (w.step(16) && ms < 2000) ms += 16;
    expect(ms).toBeGreaterThan(60);
    expect(ms).toBeLessThan(500);
    for (const x of w.bodies.values()) expect([x.dx.x, x.dy.x, x.turn.x, x.aloft]).toEqual([0, 0, 0, false]);
  });

  it("with motion reduced, places everything at once and turns nothing", () => {
    const { w } = dropped(true);
    expect(w.step(16)).toBe(false);
    for (const x of w.bodies.values()) expect([x.dx.x, x.dy.x, x.turn.x]).toEqual([0, 0, 0]);
  });

  it("glides to a layout that changed by itself, from where it was drawn", () => {
    const w = world();
    w.lay([at("b", 0, "a1"), ...laid().slice(1, 3)], lanes);
    expect(w.bodies.get("a1")!.dx.x).toBe(-220);
    expect(w.bodies.has("b1")).toBe(false);
    run(w, 1000);
    expect(w.bodies.get("a1")!.dx.x).toBe(0);
  });
});
