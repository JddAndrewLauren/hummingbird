// The board's physics: where every card is drawn while one is carried, and
// until all of them are still. Numbers only, no DOM (`board-motion.ts` reads
// the layout and paints the answer), so the tests step it by hand.
//
// The model is a real board, mildly:
//
// - **Every card hangs on a spring at its place in the layout.** Whatever
//   moves it, it comes back; a changed layout only changes the place, so
//   cards glide to it (`lay`).
// - **Pulling one off takes a tug** (`TUG`): at first it gives a little and
//   leans, and the card a piece is pulled from leans after it. Then it
//   lets go and comes to the hand.
// - **The carried card hangs from where it was gripped**, on an under-damped
//   spring, and swings: gripped by the top its foot trails, gripped by the
//   foot its top does.
// - **It pushes what it passes over** aside, dragging it along and turning
//   it slightly, and a pushed card pushes the next in its column. Cards
//   then part to leave it a slot.
// - **Put down, it drops into the slot** with a little of the hand's speed,
//   and its neighbours jolt.
//
// Sizes follow the design system's rule for a carried element: at most 8
// degrees, one overshoot, and as good as down about 250ms after release (the
// last pixel takes another 100). With `still` (reduced motion) nothing
// springs, leans or is pushed: everything is placed.

/** Between two cards in a column: `--space-5`, as `app.css` lays them out. */
export const GAP = 12;
/** How far the hand goes before the card comes off. */
export const TUG = 20;
const STEP = 1 / 120;

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/** One damped spring at unit mass, integrated velocity first: stable at
 * `STEP` for every stiffness used here. */
export class Spring {
  v = 0;
  target: number;
  constructor(
    public x: number,
    readonly k: number,
    readonly c: number,
  ) {
    this.target = x;
  }
  step(h: number, push = 0): void {
    this.v += (push - this.k * (this.x - this.target) - this.c * this.v) * h;
    this.x += this.v * h;
  }
  snap(x = this.target): void {
    this.x = this.target = x;
    this.v = 0;
  }
  still(near: number): boolean {
    return Math.abs(this.x - this.target) < near && Math.abs(this.v) < near * 25;
  }
}

/** A card as the layout places it, in the board's own coordinates. */
export interface Laid {
  key: string;
  /** Its column; `""` for a piece landing back on the card it rides on. */
  column: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A column's own place: where its first card goes. */
export interface Lane {
  column: string;
  x: number;
  w: number;
  top: number;
}

interface Body extends Laid {
  /** How far it is drawn from its place, and turned. */
  dx: Spring;
  dy: Spring;
  turn: Spring;
  /** Just let go of, and not down yet. */
  aloft: boolean;
}

/** Where the carried card would go. */
export type Aim = { column: string; index: number } | { home: string };

export interface Grip {
  key: string;
  /** The card it may be put back on, if it is a piece. */
  home: string | null;
  /** The card it is being pulled off, when it rides on one. */
  from: string | null;
  w: number;
  h: number;
  /** Where it is held, from its own top left. */
  gx: number;
  gy: number;
  /** Where the hand took hold. */
  x: number;
  y: number;
}

interface Held extends Grip {
  px: Spring;
  py: Spring;
  turn: Spring;
  /** 0 on the board, 1 off it. */
  lift: Spring;
  stuck: boolean;
  hand: { x: number; y: number };
}

/** Where something is drawn: its top left, its angle in degrees. */
export interface Pose {
  x: number;
  y: number;
  turn: number;
}

interface Thrown extends Pose {
  key: string;
  vx: number;
  vy: number;
}

const body = (l: Laid): Body => ({ ...l, dx: new Spring(0, 420, 30), dy: new Spring(0, 420, 30), turn: new Spring(0, 420, 28), aloft: false });

/** The most the carried card leans, in degrees, reached softly. */
const LEAN = 8;
const lean = (a: number) => LEAN * Math.tanh(a / LEAN);

export class World {
  readonly bodies = new Map<string, Body>();
  lanes: Lane[] = [];
  held: Held | null = null;
  aim: Aim | null = null;
  private thrown: Thrown | null = null;
  private left = 0;

  constructor(public still = false) {}

  /** The layout as it is on screen now, when it changed by itself (a resize,
   * a picture arriving): cards are where it put them. */
  rest(laid: readonly Laid[], lanes: readonly Lane[]): void {
    this.lanes = [...lanes];
    for (const l of laid) {
      const b = this.bodies.get(l.key);
      if (b) Object.assign(b, l);
      else this.bodies.set(l.key, body(l));
    }
  }

  /** A new layout: each card keeps being drawn where it was, and springs to
   * its new place. What was let go of starts from the hand. */
  lay(laid: readonly Laid[], lanes: readonly Lane[]): void {
    this.lanes = [...lanes];
    const was = new Map(this.bodies);
    this.bodies.clear();
    for (const l of laid) {
      const b = was.get(l.key) ?? body(l);
      const from = this.thrown?.key === l.key ? this.thrown : null;
      const at = from ?? { x: b.x + b.dx.x, y: b.y + b.dy.x };
      Object.assign(b, l);
      b.dx.x = at.x - l.x;
      b.dy.x = at.y - l.y;
      if (from) {
        b.turn.x = from.turn;
        // A little of the throw: enough to feel, not enough to drift.
        b.dx.v = clamp(from.vx * 0.3, -500, 500);
        b.dy.v = clamp(from.vy * 0.3, -500, 500);
        b.aloft = true;
      }
      this.bodies.set(l.key, b);
    }
    this.thrown = null;
    if (this.still) this.place();
  }

  hold(grip: Grip): void {
    this.held = {
      ...grip,
      px: new Spring(grip.x, 520, 32),
      py: new Spring(grip.y, 520, 32),
      turn: new Spring(0, 260, 19),
      lift: new Spring(0, 420, 30),
      stuck: !this.still,
      hand: { x: grip.x, y: grip.y },
    };
    this.aim = null;
  }

  /** The hand is at this point; `over` is whether that is on the board. */
  point(x: number, y: number, over: boolean): void {
    const held = this.held;
    if (!held) return;
    held.hand = { x, y };
    if (held.stuck && Math.hypot(x - held.x, y - held.y) > TUG) held.stuck = false;
    this.aim = held.stuck || !over ? null : this.find(held);
  }

  private find(held: Held): Aim | null {
    const { x, y } = held.hand;
    const home = held.home ? this.bodies.get(held.home) : undefined;
    if (home) {
      const top = home.y + home.dy.x;
      if (x >= home.x && x <= home.x + home.w && y >= top && y <= top + home.h) return { home: home.key };
    }
    const away = (l: Lane) => Math.max(l.x - x, 0, x - l.x - l.w);
    const lane = this.lanes.reduce<Lane | null>((best, l) => (best && away(best) <= away(l) ? best : l), null);
    if (!lane) return null;
    // The slot whose top is nearest the card's own; the slot it has now wins
    // a near tie, so a hand held still never flickers between two.
    const now = this.aim && "column" in this.aim && this.aim.column === lane.column ? this.aim.index : -1;
    const top = y - held.gy;
    let index = 0;
    let best = Infinity;
    this.tops(lane).forEach((t, i) => {
      const d = Math.abs(t - top) - (i === now ? 8 : 0);
      if (d < best) [index, best] = [i, d];
    });
    return { column: lane.column, index };
  }

  /** A column's cards without the carried one, in order. */
  private stack(column: string): Body[] {
    return [...this.bodies.values()].filter((b) => b.column === column && b.key !== this.held?.key);
  }

  /** How far `b` slides up to close the place the carried card left. */
  private closed(b: Body): number {
    const own = this.held && this.bodies.get(this.held.key);
    return own && own.column === b.column && own.y < b.y ? own.h + GAP : 0;
  }

  /** The tops of a column's slots: one above each card, and the last below. */
  private tops(lane: Lane): number[] {
    const stack = this.stack(lane.column);
    const last = stack[stack.length - 1];
    return [...stack.map((b) => b.y - this.closed(b)), last ? last.y - this.closed(last) + last.h + GAP : lane.top];
  }

  /** The slot the carried card would drop into. */
  get slot(): { x: number; y: number; w: number; h: number } | null {
    const aim = this.aim;
    if (!this.held || !aim || !("column" in aim)) return null;
    const lane = this.lanes.find((l) => l.column === aim.column);
    return lane ? { x: lane.x, y: this.tops(lane)[aim.index], w: lane.w, h: this.held.h } : null;
  }

  /** Where the carried card is drawn, and how far off the board. It turns
   * about its grip. */
  get pose(): (Pose & { lift: number }) | null {
    const h = this.held;
    return h && { x: h.px.x - h.gx, y: h.py.x - h.gy, turn: lean(h.turn.x), lift: clamp(h.lift.x, 0, 1.2) };
  }

  /** Lets go. Answers the aim; the next `lay` starts the card from here. */
  letGo(): Aim | null {
    const held = this.held;
    const pose = this.pose;
    if (!held || !pose) return null;
    // A card turns about its middle once it is down, so hand over the
    // middle as it is drawn now.
    const a = (pose.turn * Math.PI) / 180;
    const [rx, ry] = [held.w / 2 - held.gx, held.h / 2 - held.gy];
    this.thrown = {
      key: held.key,
      x: held.px.x + rx * Math.cos(a) - ry * Math.sin(a) - held.w / 2,
      y: held.py.x + rx * Math.sin(a) + ry * Math.cos(a) - held.h / 2,
      turn: pose.turn,
      vx: held.px.v,
      vy: held.py.v,
    };
    const aim = this.aim;
    this.held = this.aim = null;
    return aim;
  }

  /** Starts `key` from `at` at the next `lay`, for a move made without the
   * hand. */
  toss(key: string, at: { x: number; y: number }): void {
    this.thrown = { key, ...at, turn: 0, vx: 0, vy: 0 };
  }

  /** Everything where it belongs, at once. */
  private place(): void {
    this.part();
    for (const b of this.bodies.values()) {
      b.dx.snap();
      b.dy.snap();
      b.turn.snap(0);
      b.aloft = false;
    }
    const h = this.held;
    if (!h) return;
    h.px.snap(h.hand.x);
    h.py.snap(h.hand.y);
    h.lift.snap(1);
  }

  /** Aims every card at its place. Carried over the board, the column it
   * left closes up and the one it is over opens a slot; before it comes off,
   * and over nothing, its own place waits for it. */
  private part(): void {
    for (const b of this.bodies.values()) b.dx.target = b.dy.target = 0;
    const { held, aim } = this;
    if (!held || !aim) return;
    for (const lane of this.lanes) {
      const open = "column" in aim && aim.column === lane.column ? aim.index : -1;
      this.stack(lane.column).forEach((b, i) => {
        b.dy.target = (open >= 0 && i >= open ? held.h + GAP : 0) - this.closed(b);
      });
    }
  }

  /** Moves everything on by `ms`. Answers whether anything still moves. */
  step(ms: number): boolean {
    if (this.still) {
      this.place();
      return this.held !== null;
    }
    // A tab in the background hands back one enormous frame: skip it.
    this.left = Math.min(this.left + ms / 1000, 0.05);
    for (; this.left >= STEP; this.left -= STEP) this.tick(STEP);
    if (this.held) return true;
    let moving = false;
    for (const b of this.bodies.values()) {
      if (b.dx.still(0.3) && b.dy.still(0.3) && b.turn.still(0.05)) {
        b.dx.snap();
        b.dy.snap();
        b.turn.snap(0);
        b.aloft = false;
      } else moving = true;
    }
    return moving;
  }

  private tick(h: number): void {
    this.part();
    const held = this.held;
    const all = [...this.bodies.values()];
    const push = new Map(all.map((b) => [b, { x: 0, y: 0, turn: 0 }]));

    if (held) {
      const [tx, ty] = [held.hand.x - held.x, held.hand.y - held.y];
      // Stuck, it gives a third of the pull; the card it is on, less.
      const give = held.stuck ? 0.35 : 1;
      held.px.target = held.x + tx * give;
      held.py.target = held.y + ty * give;
      held.px.step(h);
      held.py.step(h);
      // The card's weight trails the grip: the lever is the grip's distance
      // from just below the middle.
      const [lx, ly] = [0.5 - held.gx / held.w, 0.62 - held.gy / held.h];
      held.turn.step(h, 3.4 * (ly * held.px.v - lx * held.py.v));
      held.lift.target = held.stuck ? 0 : 1;
      held.lift.step(h);
      const host = held.stuck && held.from ? this.bodies.get(held.from) : undefined;
      if (host) {
        host.dx.target = tx * 0.18;
        host.dy.target = ty * 0.18;
      }
      if (!held.stuck) this.shove(push, held.key, { x: held.px.x - held.gx, y: held.py.x - held.gy, w: held.w, h: held.h }, held.px.v, held.py.v, 1);
    }
    for (const b of all) if (b.aloft && b.column) this.shove(push, b.key, { x: b.x + b.dx.x, y: b.y + b.dy.x, w: b.w, h: b.h }, b.dx.v, b.dy.v, 0.6);

    // A pushed card pushes the next one in its column.
    for (const lane of this.lanes) {
      const stack = this.stack(lane.column).filter((b) => !b.aloft);
      for (let i = 1; i < stack.length; i++) {
        const [a, b] = [stack[i - 1], stack[i]];
        const into = a.y + a.dy.x + a.h + 3 - (b.y + b.dy.x);
        // Cards still on their way past each other are not touching.
        if (into <= 0 || into > 40) continue;
        push.get(a)!.y -= into * 130;
        push.get(b)!.y += into * 130;
      }
    }

    for (const b of all) {
      const f = push.get(b)!;
      b.dx.step(h, f.x);
      b.dy.step(h, f.y);
      b.turn.step(h, f.turn);
      b.turn.x = clamp(b.turn.x, -LEAN, LEAN);
      if (b.aloft && Math.hypot(b.dx.x, b.dy.x) < 6) this.land(b);
    }
  }

  /** What a card passing over the others does to them. */
  private shove(push: Map<Body, { x: number; y: number; turn: number }>, key: string, r: { x: number; y: number; w: number; h: number }, vx: number, vy: number, how: number): void {
    for (const [b, f] of push) {
      if (b.key === key || !b.column || b.aloft) continue;
      // The card it would be put back on holds still for it.
      if (this.aim && "home" in this.aim && this.aim.home === b.key) continue;
      const [bx, by] = [b.x + b.dx.x, b.y + b.dy.x];
      const overX = Math.min(r.x + r.w, bx + b.w) - Math.max(r.x, bx);
      const overY = Math.min(r.y + r.h, by + b.h) - Math.max(r.y, by);
      if (overX <= 0 || overY <= 0) continue;
      const [sx, sy] = [Math.sign(bx + b.w / 2 - r.x - r.w / 2) || 1, Math.sign(by + b.h / 2 - r.y - r.h / 2) || 1];
      // Out by the nearer side, as far as a light touch goes.
      if (overX < overY) f.x += how * sx * Math.min(overX, 40) * 230;
      else f.y += how * sy * Math.min(overY, 40) * 170;
      // And along with it, by how much of the card it covers.
      const cover = Math.min(1, (overX * overY) / (b.w * b.h));
      f.x += how * cover * clamp(vx, -1600, 1600) * 4;
      f.y += how * cover * clamp(vy, -1600, 1600) * 2;
      // Off centre, it turns.
      const high = (Math.max(r.y, by) + overY / 2 - by - b.h / 2) / b.h;
      f.turn += how * clamp(vx, -1600, 1600) * -high * 1.1;
    }
  }

  /** It is down: the cards above and below it jolt. */
  private land(b: Body): void {
    b.aloft = false;
    const stack = this.stack(b.column);
    const i = stack.indexOf(b);
    if (!b.column || i < 0) return;
    if (stack[i - 1]) stack[i - 1].dy.v -= 70;
    if (stack[i + 1]) stack[i + 1].dy.v += 70;
  }
}
