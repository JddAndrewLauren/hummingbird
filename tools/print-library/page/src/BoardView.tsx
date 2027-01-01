// The board: the front page's other view (`?view=board`). A column per
// status, a card per project, and the project's pieces on its card: pull one
// off and put it in a column to give it that status, put it back to take it
// away again. `board.ts` says what is where, `board-physics.ts` how it moves,
// `board-motion.ts` ties that to the pointer.
//
// Every move is drawn at once and then saved (`onMove`). A refused one is
// taken back, and the card springs to where it was; the page says why in
// `notice`.
//
// Without a pointer: Shift and an arrow key move the focused card, or pull
// the focused piece off into the column beside it, and a piece's card has a
// button that puts it back.
import { Box, ChevronRight, Undo2 } from "lucide-react";
import { Component, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { StarMark } from "./Acts";
import { COLUMNS, faceOf, find, layOut, putBack, putDown, type Board, type Card, type Column, type Columns, type Item, type Move } from "./board";
import { Motion, type Parts } from "./board-motion";
import { liveModels } from "./flags";
import { count } from "./format";
import { KindIcon } from "./kinds";
import type { Project } from "./library";
import { CardNeeds } from "./NeedsList";
import { needsBelow, ownNeeds, projectNeeds } from "./needs";
import { InQueue } from "./QueueButton";
import { Thumb } from "./Thumb";
import { buildTree, modelsBelow, pathTo } from "./tree";

export interface BoardViewProps {
  projects: readonly Project[];
  order: Board;
  hrefOf: (item: Item) => string;
  onOpen: (item: Item) => void;
  /** Saves a move; settles once the library and the order hold it, or it was refused. */
  onMove: (item: Item, move: Move) => Promise<void>;
  /** A write's outcome worth saying. */
  notice?: string | null;
  /** The front page's view switch. */
  views?: ReactNode;
}

/** Pieces a card shows before "N more". */
const SHOWN = 5;
/** Where the board was scrolled to, for coming back to it from a project. */
let scrolled = { left: 0, top: 0 };

/** Tells the motion before and after every change of the board's layout. */
class Watched extends Component<{ motion: Motion; children: ReactNode }> {
  override getSnapshotBeforeUpdate(): null {
    this.props.motion.before();
    return null;
  }
  override componentDidUpdate(): void {
    this.props.motion.after();
  }
  override render(): ReactNode {
    return this.props.children;
  }
}

interface Look {
  columns: Columns;
  carried: string | null;
  open: ReadonlySet<string>;
  toggle: (key: string) => void;
  hrefOf: (item: Item) => string;
  onOpen: (item: Item) => void;
  onBack: (key: string) => void;
}

/** A piece whose `library.yaml` cannot be read stays where it is. */
const fixed = (item: Item) => item.kind !== "project" && !!item.project.tree.error;

function Open({ item, look, className, children }: { item: Item; look: Look; className: string; children: ReactNode }) {
  return (
    <a
      className={className}
      href={look.hrefOf(item)}
      draggable={false}
      aria-keyshortcuts="Shift+ArrowLeft Shift+ArrowRight Shift+ArrowUp Shift+ArrowDown"
      onClick={(e) => {
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        look.onOpen(item);
      }}
    >
      {children}
    </a>
  );
}

/** A piece's picture, or its kind's glyph when there is nothing to draw. */
function Face({ item }: { item: Item }) {
  const model = faceOf(item);
  if (model) return <Thumb model={model} />;
  return <div className="thumb">{item.kind === "group" && item.node.kind !== "root" ? <KindIcon kind={item.node.kind} /> : <Box size={16} aria-hidden />}</div>;
}

/** The pieces riding on a card, a group's own folded under it. */
function Riders({ of, look }: { of: Item; look: Look }) {
  if (of.riders.length === 0) return null;
  const all = look.open.has(`all:${of.key}`) || of.riders.length <= SHOWN + 1;
  const shown = all ? of.riders : of.riders.slice(0, SHOWN);
  return (
    <ul className="riders">
      {shown.map((r) => {
        const open = look.open.has(r.key);
        return (
          <li key={r.key}>
            <div className="rider" data-rider={r.key} data-away={look.carried === r.key ? "" : undefined} data-fixed={fixed(r) ? "" : undefined}>
              <Open item={r} look={look} className="rider-open">
                <Face item={r} />
                <span className="nm">{r.name}</span>
                {r.node.kind !== "root" && r.kind === "group" && <KindIcon kind={r.node.kind} size={14} />}
              </Open>
              {r.riders.length > 0 && (
                <button type="button" className="tw" aria-expanded={open} aria-label={`${open ? "Fold" : "Unfold"} ${r.name}`} onClick={() => look.toggle(r.key)}>
                  <ChevronRight size={14} aria-hidden />
                </button>
              )}
            </div>
            {open && <Riders of={r} look={look} />}
          </li>
        );
      })}
      {!all && (
        <li>
          <button type="button" className="riders-more hb-meta" onClick={() => look.toggle(`all:${of.key}`)}>
            {of.riders.length - SHOWN} more
          </button>
        </li>
      )}
    </ul>
  );
}

/** What a card says of itself; the same on the board and in the hand. */
function Inside({ item, card, look }: { item: Item; card: Card | null; look: Look }) {
  const { project: p, node, model } = item;
  const starred = model ? model.starred : node.starred;
  const head = (
    <>
      <StarMark on={starred} />
      {item.name}
    </>
  );
  if (item.kind === "project") {
    return (
      <>
        <Open item={item} look={look} className="board-open">
          <h3>{head}</h3>
          {!p.status && <span className="pill st-none">no status</span>}
        </Open>
        <CardNeeds held={projectNeeds(p)} />
        <InQueue models={liveModels(p)} />
        <Riders of={item} look={look} />
        {card && card.away > 0 && <span className="hb-meta">{count(card.away, "piece")} off this card</span>}
      </>
    );
  }
  const tree = buildTree(p);
  const home = card?.home ? find(look.columns, card.home)?.item : undefined;
  const back = card?.unseen ? `Take ${item.name} off the board` : `Put ${item.name} back on ${home?.name}`;
  // Where it belongs: the project, and the groups down to it.
  const where = pathTo(node).slice(0, model ? undefined : -1).map((n) => n.name);
  return (
    <>
      <Open item={item} look={look} className="board-open piece">
        <Face item={item} />
        <span className="piece-name">
          <h3>{head}</h3>
          <span className="where">{where.join(" › ")}</span>
        </span>
      </Open>
      {home && !fixed(item) && (
        <span className="put-back">
          <button type="button" className="iconbtn sm" title={back} aria-label={back} onClick={() => look.onBack(item.key)}>
            <Undo2 size={15} aria-hidden />
          </button>
        </span>
      )}
      <CardNeeds held={model ? ownNeeds(tree, model) : needsBelow(tree.byId.get(node.id!) ?? node, tree)} />
      <InQueue models={model ? [model] : modelsBelow(node).filter((m) => !m.archived)} />
      <Riders of={item} look={look} />
    </>
  );
}

export function BoardView({ projects, order, hrefOf, onOpen, onMove, notice = null, views }: BoardViewProps) {
  const [moves, setMoves] = useState<readonly Move[]>([]);
  const [carried, setCarried] = useState<string | null>(null);
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [said, setSaid] = useState("");
  const columns = useMemo(() => layOut(projects, order.columns, moves), [projects, order, moves]);
  const now = useRef(columns);
  now.current = columns;
  const scroller = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const copy = useRef<HTMLDivElement>(null);
  const slot = useRef<HTMLDivElement>(null);
  /** What to focus once a move by key or button has redrawn it somewhere
   * else: the first of these that is drawn. */
  const focus = useRef<string[]>([]);

  /** Draws a move, and lets it go once it is saved or refused. */
  const make = (move: Move | null) => {
    const at = move && find(now.current, move.key);
    if (!move || !at) return;
    setMoves((ms) => [...ms, move]);
    setSaid(`${at.item.name} is ${move.to ? `in ${move.to}` : at.card.unseen ? "off the board" : "back on its card"}`);
    const done = () => setMoves((ms) => ms.filter((m) => m !== move));
    onMove(at.item, move).then(done, done);
  };
  const act = useRef(make);
  act.current = make;

  const [motion] = useState(
    () =>
      new Motion({
        parts: (): Parts | null => (scroller.current && content.current && slot.current ? { scroller: scroller.current, content: content.current, carried: copy.current, slot: slot.current } : null),
        homeOf: (key) => {
          const at = find(now.current, key);
          if (!at || at.item.kind === "project") return { home: null, from: null };
          return at.card.key === key ? { home: at.card.home, from: null } : { home: at.card.key, from: at.card.key };
        },
        lift: (key) => flushSync(() => setCarried(key)),
        drop: (key, aim) =>
          flushSync(() => {
            setCarried(null);
            if (aim) act.current("home" in aim ? putBack(now.current, key) : putDown(now.current, key, aim.column as Column, aim.index));
          }),
      }),
  );

  useLayoutEffect(() => {
    motion.before();
    scroller.current?.scrollTo(scrolled);
    const at = content.current;
    const resized = typeof ResizeObserver === "function" ? new ResizeObserver(motion.before) : null;
    if (at) resized?.observe(at);
    return () => {
      resized?.disconnect();
      motion.destroy();
    };
  }, [motion]);
  // An outside edit can take away what is in the hand.
  const inHand = carried ? find(columns, carried) : null;
  useEffect(() => {
    if (carried && !inHand) motion.drop();
  }, [carried, inHand, motion]);
  useEffect(() => {
    for (const key of focus.current) {
      const k = CSS.escape(key);
      const link = content.current?.querySelector<HTMLElement>(`[data-card="${k}"] a, [data-rider="${k}"] a`);
      if (!link) continue;
      link.focus();
      break;
    }
    focus.current = [];
  }, [columns]);

  const toggle = useCallback((key: string) => setOpen((was) => new Set(was.has(key) ? [...was].filter((k) => k !== key) : [...was, key])), []);
  const tossed = (key: string, move: Move | null) => {
    if (!move) return;
    motion.toss(key);
    // A piece put back may be folded away on its card: then the card.
    focus.current = [key, find(columns, key)?.card.home ?? key];
    make(move);
  };
  const look: Look = { columns, carried, open, toggle, hrefOf, onOpen, onBack: (key) => tossed(key, putBack(columns, key)) };

  const onKey = (e: KeyboardEvent) => {
    const el = e.target instanceof Element ? e.target.closest<HTMLElement>("[data-rider], [data-card]") : null;
    const key = el?.dataset.rider ?? el?.dataset.card;
    const at = e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey && key ? find(columns, key) : null;
    const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!at || !key || !way || fixed(at.item)) return;
    e.preventDefault();
    const row = columns[at.card.column].indexOf(at.card);
    const to = COLUMNS[COLUMNS.indexOf(at.card.column) + way[0]];
    const rides = at.card.key !== key;
    if (way[0]) {
      if (to) tossed(key, putDown(columns, key, to, 0));
    } else if (rides) tossed(key, putDown(columns, key, at.card.column, row + (way[1] > 0 ? 1 : 0)));
    else if (row + way[1] >= 0) tossed(key, putDown(columns, key, at.card.column, row + way[1]));
  };

  return (
    <>
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      {order.error && (
        <p className="notice" role="status">
          board.yaml cannot be read — {order.error}. Cards still change column; their place in it is not kept until the file is fixed by hand.
        </p>
      )}
      <div className="order-bar">
        {views}
        <span className="spacer" />
        <span className="muted board-hint">Drag a project, or a piece off its card. Shift and the arrow keys move the one in focus.</span>
      </div>
      <div className="board" ref={scroller} onScroll={(e) => (scrolled = { left: e.currentTarget.scrollLeft, top: e.currentTarget.scrollTop })}>
        <Watched motion={motion}>
          <div className={`board-columns${carried ? " carrying" : ""}`} ref={content} onPointerDown={(e) => motion.down(e.nativeEvent)} onDragStart={(e) => e.preventDefault()} onKeyDown={onKey}>
            {/* First, so a card still sliding out of the way is drawn over it. */}
            <div className="board-slot" ref={slot} hidden />
            {COLUMNS.map((c) => (
              <section key={c} className="board-column" aria-label={c}>
                <header>
                  <h2 className={`pill st-${c}`}>{c}</h2>
                  <span className="hb-meta">{columns[c].length}</span>
                </header>
                <div className="board-lane" data-lane={c}>
                  {columns[c].map((card) => (
                    <article
                      key={card.key}
                      className={`card board-card ${card.kind}`}
                      data-card={card.key}
                      data-away={carried === card.key ? "" : undefined}
                      data-fixed={fixed(card) ? "" : undefined}
                    >
                      <Inside item={card} card={card} look={look} />
                    </article>
                  ))}
                </div>
              </section>
            ))}
          </div>
        </Watched>
      </div>
      {inHand &&
        createPortal(
          <div className={`card board-card board-carried ${inHand.item.kind}`} ref={copy} aria-hidden>
            <Inside item={inHand.item} card={inHand.card.key === carried ? inHand.card : null} look={{ ...look, carried: null }} />
          </div>,
          document.body,
        )}
      <p className="sr-only" role="status">
        {said}
      </p>
    </>
  );
}
