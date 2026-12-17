// Dragging to move (#930): a group's card or a model's card onto a row of
// the outline or onto another group's card, inside the open project. The
// project page holds what is being dragged ([`Drag`]); every card and row
// takes these props. While something is carried, each place it may land
// (`move.ts`'s `canMove`) is marked, and the one under the pointer is
// marked again; dropping there moves it, through the same route as Move.
import type { DragEvent } from "react";
import type { Thing } from "./move";
import type { Node } from "./tree";

export interface Drag {
  /** What is being carried, if anything. */
  carried: Thing | null;
  /** The place under the pointer, by node key (`""` is the top level). */
  over: string | null;
  start: (thing: Thing) => void;
  end: () => void;
  /** Whether the carried thing may land on `node`. */
  can: (node: Node) => boolean;
  hover: (node: Node | null) => void;
  drop: (node: Node) => void;
}

const key = (n: Node) => n.id ?? "";

/** What makes a card carriable. */
export function dragSource(drag: Drag | undefined, thing: Thing) {
  if (!drag) return {};
  return {
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", thing.name);
      drag.start(thing);
    },
    onDragEnd: () => drag.end(),
  };
}

/** What makes a row or a card a place to land, and its class while carrying. */
export function dropTarget(drag: Drag | undefined, node: Node): { className: string; props: object } {
  if (!drag?.carried || !drag.can(node)) return { className: "", props: {} };
  return {
    className: drag.over === key(node) ? "droppable dropon" : "droppable",
    props: {
      onDragOver: (e: DragEvent) => {
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
        if (drag.over !== key(node)) drag.hover(node);
      },
      onDragLeave: (e: DragEvent) => {
        if (!(e.relatedTarget instanceof globalThis.Node && e.currentTarget.contains(e.relatedTarget))) drag.hover(null);
      },
      onDrop: (e: DragEvent) => {
        e.preventDefault();
        drag.drop(node);
      },
    },
  };
}
