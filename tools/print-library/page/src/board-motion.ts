// The board's hand: turns a pointer into `World`'s numbers and paints them.
//
// - **Painted past React.** A gesture writes `transform` on the cards
//   themselves, frame by frame. React draws twice: when a card is picked up
//   (`lift`, which draws the carried copy and empties its place) and when it
//   is put down (`drop`).
// - **Places come from the layout** (`offsetTop` and its kin), which a
//   transform does not change, so they can be read at any time, mid-gesture
//   too. Around every redraw the board calls `before` and `after`: each card
//   is then sprung from where it was drawn to where it now belongs,
//   whatever moved it (a drop, a refused save, an outside edit).
// - **A press that does not move is a click**, and opens the card. A gesture
//   taken away (Escape, a cancelled pointer) puts the card back.
// - **A finger scrolls.** Only a mouse or a pen carries; the page is served
//   on loopback, to the computer it runs on.
import { World, type Aim, type Laid, type Lane } from "./board-physics";

/** How far a press moves before it is a drag. */
const SLOP = 4;
/** Carried this close to the board's edge, the board scrolls. */
const EDGE = 56;
const EDGE_SPEED = 16;
/** How far off the board still counts as on it. */
const NEAR = 24;

export interface Parts {
  /** What scrolls. */
  scroller: HTMLElement;
  /** What the cards' places are measured from. */
  content: HTMLElement;
  /** The carried copy, while something is carried. */
  carried: HTMLElement | null;
  slot: HTMLElement;
}

export interface Host {
  parts: () => Parts | null;
  /** The card a thing may be put back on, and the one it rides on now. */
  homeOf: (key: string) => { home: string | null; from: string | null };
  /** Draws the carried copy of `key` before it returns. */
  lift: (key: string) => void;
  /** Draws the board with `key` put down at `aim`, or back where it was. */
  drop: (key: string, aim: Aim | null) => void;
}

interface Press {
  key: string;
  el: HTMLElement;
  x: number;
  y: number;
}

const reduced = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

export class Motion {
  readonly world = new World();
  private els = new Map<string, HTMLElement>();
  private press: Press | null = null;
  private lifted = false;
  private pointer = { x: 0, y: 0 };
  private frame = 0;
  private last = 0;
  /** What was put down and is not still yet. A piece on its way back onto its
   * card is measured though it is no card. */
  private landing = new Set<string>();
  private lit: Element | null = null;

  constructor(private host: Host) {}

  /** A press on the board: remembered, until it moves. */
  down(e: PointerEvent): void {
    // Ctrl and a click is the Mac's context menu.
    if (this.press || e.button !== 0 || e.ctrlKey || e.pointerType === "touch" || !(e.target instanceof Element) || e.target.closest("button")) return;
    const el = e.target.closest<HTMLElement>("[data-rider], [data-card]");
    const key = el?.dataset.rider ?? el?.dataset.card;
    if (!el || !key || el.dataset.fixed !== undefined) return;
    this.press = { key, el, x: e.clientX, y: e.clientY };
    addEventListener("pointermove", this.move);
    addEventListener("pointerup", this.up);
    addEventListener("pointercancel", this.cancel);
    addEventListener("blur", this.cancel);
    addEventListener("keydown", this.escape, true);
  }

  private move = (e: PointerEvent): void => {
    // The button came up where the page could not hear it.
    if (!(e.buttons & 1)) return this.cancel();
    this.pointer = { x: e.clientX, y: e.clientY };
    const p = this.press;
    if (!p || this.world.held || Math.hypot(e.clientX - p.x, e.clientY - p.y) < SLOP) return;
    this.pickUp(p);
  };

  private pickUp(p: Press): void {
    this.world.still = reduced();
    const was = p.el.getBoundingClientRect();
    const card = p.el.dataset.card !== undefined;
    this.lifted = true;
    this.host.lift(p.key);
    const parts = this.host.parts();
    const lane = this.world.lanes[0];
    if (!parts?.carried || !lane) return this.end(null);
    parts.carried.style.width = `${lane.w}px`;
    const { offsetWidth: w, offsetHeight: h } = parts.carried;
    const origin = parts.content.getBoundingClientRect();
    this.world.hold({
      key: p.key,
      ...this.host.homeOf(p.key),
      w,
      h,
      // A piece comes off as a card bigger than its row: held at the same
      // place across, and by its top.
      gx: ((p.x - was.left) / was.width) * w,
      gy: card ? p.y - was.top : Math.min(p.y - was.top, h / 2),
      x: p.x - origin.left,
      y: p.y - origin.top,
    });
    this.run();
  }

  private up = (e: PointerEvent): void => {
    // The hand may have moved since the last frame aimed.
    this.pointer = { x: e.clientX, y: e.clientY };
    this.aim();
    this.end(this.world.held && this.world.letGo());
  };
  private cancel = (): void => {
    this.world.letGo();
    this.end(null);
  };
  private escape = (e: KeyboardEvent): void => {
    if (e.key !== "Escape" || !this.world.held) return;
    e.preventDefault();
    e.stopPropagation();
    this.world.letGo();
    this.end(null, true);
  };

  /** The gesture is over; `down` is whether the button still is. */
  private end(aim: Aim | null, down = false): void {
    const p = this.press;
    this.unlisten();
    if (!p || !this.lifted) return;
    this.lifted = false;
    // The click a drag ends with opens nothing.
    const swallow = (e: Event) => {
      e.preventDefault();
      e.stopPropagation();
    };
    addEventListener("click", swallow, true);
    const over = () => setTimeout(() => removeEventListener("click", swallow, true), 0);
    if (down) addEventListener("pointerup", over, { once: true });
    else over();
    this.landing.add(p.key);
    this.host.drop(p.key, aim);
    this.run();
  }

  private unlisten(): void {
    this.press = null;
    removeEventListener("pointermove", this.move);
    removeEventListener("pointerup", this.up);
    removeEventListener("pointercancel", this.cancel);
    removeEventListener("blur", this.cancel);
    removeEventListener("keydown", this.escape, true);
  }

  /** What is carried is gone from the board: nothing to put down. */
  drop(): void {
    if (this.world.held) this.cancel();
  }

  destroy(): void {
    this.unlisten();
    cancelAnimationFrame(this.frame);
    this.frame = 0;
  }

  /** `key` is about to move without the hand (a key, a button): it goes from
   * where it is drawn now. */
  toss(key: string): void {
    const el = this.els.get(key) ?? this.host.parts()?.content.querySelector<HTMLElement>(`[data-rider="${CSS.escape(key)}"]`);
    const content = this.host.parts()?.content;
    if (!el || !content) return;
    const [r, o] = [el.getBoundingClientRect(), content.getBoundingClientRect()];
    this.world.toss(key, { x: r.left - o.left, y: r.top - o.top });
    this.landing.add(key);
  }

  /** The layout is about to change, or has changed by itself. */
  before = (): void => {
    const at = this.measure();
    if (at) this.world.rest(at.laid, at.lanes);
  };

  /** The layout has changed: spring every card to its new place. */
  after = (): void => {
    const at = this.measure();
    if (!at) return;
    this.world.still = reduced();
    this.world.lay(at.laid, at.lanes);
    this.run();
  };

  private measure(): { laid: Laid[]; lanes: Lane[] } | null {
    const content = this.host.parts()?.content;
    if (!content) return null;
    const place = (el: HTMLElement) => {
      let [x, y] = [0, 0];
      // A card mid-spring is its pieces' offset parent, so walk up.
      for (let at: HTMLElement | null = el; at && at !== content; at = at.offsetParent as HTMLElement | null) {
        x += at.offsetLeft;
        y += at.offsetTop;
      }
      return { x, y, w: el.offsetWidth, h: el.offsetHeight };
    };
    this.els.clear();
    const laid: Laid[] = [];
    const lanes: Lane[] = [];
    const take = (key: string, column: string, el: HTMLElement) => {
      this.els.set(key, el);
      laid.push({ key, column, ...place(el) });
    };
    for (const lane of content.querySelectorAll<HTMLElement>("[data-lane]")) {
      const at = place(lane);
      const column = lane.dataset.lane!;
      lanes.push({ column, x: at.x, w: at.w, top: at.y });
      for (const el of lane.querySelectorAll<HTMLElement>("[data-card]")) take(el.dataset.card!, column, el);
    }
    for (const key of this.landing) {
      const row = this.els.has(key) ? null : content.querySelector<HTMLElement>(`[data-rider="${CSS.escape(key)}"]`);
      if (row) take(key, "", row);
    }
    return { laid, lanes };
  }

  private run(): void {
    if (this.frame) return;
    this.last = performance.now();
    const tick = (now: number) => {
      this.frame = 0;
      this.scroll();
      this.aim();
      const moving = this.world.step(now - this.last);
      this.last = now;
      this.paint();
      if (moving) this.frame = requestAnimationFrame(tick);
      else this.landing.clear();
    };
    this.frame = requestAnimationFrame(tick);
  }

  /** Scrolls the board under a hand near its edge. */
  private scroll(): void {
    const parts = this.host.parts();
    if (!this.world.held || this.world.held.stuck || !parts || !this.over(parts)) return;
    const { x, y } = this.pointer;
    const r = parts.scroller.getBoundingClientRect();
    const pull = (at: number, lo: number, hi: number) => (at < lo + EDGE ? -1 : at > hi - EDGE ? 1 : 0) * EDGE_SPEED;
    parts.scroller.scrollBy(pull(x, r.left, r.right), pull(y, r.top, r.bottom));
  }

  /** Tells the world where the hand is over the board now. */
  private aim(): void {
    const parts = this.host.parts();
    if (!this.world.held || !parts) return;
    const o = parts.content.getBoundingClientRect();
    this.world.point(this.pointer.x - o.left, this.pointer.y - o.top, this.over(parts));
  }

  private over({ scroller }: Parts): boolean {
    const { x, y } = this.pointer;
    const r = scroller.getBoundingClientRect();
    return x > r.left - NEAR && x < r.right + NEAR && y > r.top - NEAR && y < r.bottom + NEAR;
  }

  private paint(): void {
    const parts = this.host.parts();
    if (!parts) return;
    for (const [key, b] of this.world.bodies) {
      const el = this.els.get(key);
      if (!el) continue;
      const moved = Math.abs(b.dx.x) > 0.05 || Math.abs(b.dy.x) > 0.05 || Math.abs(b.turn.x) > 0.02;
      el.style.transform = moved ? `translate(${b.dx.x.toFixed(2)}px, ${b.dy.x.toFixed(2)}px) rotate(${b.turn.x.toFixed(3)}deg)` : "";
      el.toggleAttribute("data-aloft", b.aloft);
    }
    const { pose, held, slot, aim } = this.world;
    if (pose && held && parts.carried) {
      const o = parts.content.getBoundingClientRect();
      const s = parts.carried.style;
      s.transformOrigin = `${held.gx}px ${held.gy}px`;
      s.transform = `translate(${(pose.x + o.left).toFixed(2)}px, ${(pose.y + o.top).toFixed(2)}px) rotate(${pose.turn.toFixed(3)}deg) scale(${(1 + 0.025 * pose.lift).toFixed(4)})`;
      parts.carried.toggleAttribute("data-off", !held.stuck);
    }
    parts.slot.hidden = !slot;
    if (slot) Object.assign(parts.slot.style, { transform: `translate(${slot.x}px, ${slot.y}px)`, width: `${slot.w}px`, height: `${slot.h}px` });
    // The column or the card it would land on.
    const lit = !aim ? null : "home" in aim ? (this.els.get(aim.home) ?? null) : parts.content.querySelector(`[data-lane="${aim.column}"]`);
    if (lit === this.lit) return;
    this.lit?.removeAttribute("data-lit");
    lit?.setAttribute("data-lit", "");
    this.lit = lit;
  }
}
