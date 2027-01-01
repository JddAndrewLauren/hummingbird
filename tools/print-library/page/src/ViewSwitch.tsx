// The front page's two views, as one choice: the cards in a grid (`Shelf`)
// or the board (`BoardView`). Which one is in the URL (`route.ts`).
import { LayoutGrid, SquareKanban } from "lucide-react";
import type { View } from "./route";

const VIEWS = [
  { id: "cards", label: "Cards", Icon: LayoutGrid },
  { id: "board", label: "Board", Icon: SquareKanban },
] as const;

export function ViewSwitch({ view, onView }: { view: View; onView: (view: View) => void }) {
  return (
    <span className="views" role="group" aria-label="View">
      {VIEWS.map(({ id, label, Icon }) => (
        <button key={id} type="button" className={`chip${id === view ? " on" : ""}`} aria-pressed={id === view} data-view={id} onClick={() => onView(id)}>
          <Icon size={14} aria-hidden />
          {label}
        </button>
      ))}
    </span>
  );
}
