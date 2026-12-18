// The Move picker (#930), in search's slot and search's shape
// (`SearchCard.tsx`): a card hung under the header's search button. It says
// where the thing is now, then lists every place it can go (`move.ts`):
// its own project first, then every other, each project's top level over
// its groups, indented by depth until something is typed. Type to narrow,
// Enter or a click moves it to the first or the clicked place; Escape, a
// click on the scrim or the close button closes it.
import { FolderInput, FolderKanban, X } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { KindIcon } from "./kinds";
import type { Library } from "./library";
import { destinations, whereNow, type Place, type Thing } from "./move";
import { useHungCard } from "./SearchCard";
import { isKind } from "./tree";

const QUERY_ID = "move-query";
const SHOWN = 60;

export interface MoveResultsProps {
  places: Place[];
  /** Whether something is typed: rows are indented only when nothing is. */
  narrowed: boolean;
  onPick: (place: Place) => void;
}

/** The rows under the field. Pure, so the tests render it without a DOM. */
export function MoveResults({ places, narrowed, onPick }: MoveResultsProps) {
  if (places.length === 0) return <p className="hits-empty">Nowhere matches.</p>;
  return (
    <>
      <ul className="hits" role="listbox" aria-label="Places">
        {places.slice(0, SHOWN).map((p, i) => (
          <li key={`${p.project.id}:${p.group ?? ""}`} role="option" aria-selected={i === 0}>
            <button type="button" className="hit" data-place={`${p.project.id}:${p.group ?? ""}`} style={narrowed ? undefined : { paddingLeft: 12 + p.depth * 18 }} onClick={() => onPick(p)}>
              {p.group === null ? <FolderKanban size={16} aria-hidden /> : <KindIcon kind={isKind(p.kind) ? p.kind : "group"} />}
              <span className="t">{p.name}</span>
              <span className="s">{p.group === null ? "project" : narrowed ? p.path.slice(0, -1).join(" › ") : ""}</span>
              {p.group !== null && <span className="pill st-none">{p.kind}</span>}
            </button>
          </li>
        ))}
      </ul>
      {places.length > SHOWN && <p className="hits-empty hb-meta">{places.length - SHOWN} more — type to narrow</p>}
    </>
  );
}

export interface MoveCardProps {
  library: Library;
  thing: Thing;
  onPick: (place: Place) => void;
  onClose: () => void;
}

export function MoveCard({ library, thing, onPick, onClose }: MoveCardProps) {
  const [query, setQuery] = useState("");
  const card = useRef<HTMLDivElement>(null);
  const places = useMemo(() => destinations(library, thing, query), [library, thing, query]);
  useHungCard(card, QUERY_ID);

  return (
    <div className="scrim pops" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="pop card move-card" ref={card} role="dialog" aria-modal="true" aria-label={`Move ${thing.name}`}>
        <div className="pop-field">
          <label className="field">
            <FolderInput size={18} aria-hidden />
            <input
              id={QUERY_ID}
              value={query}
              placeholder={`Move “${thing.name}” to…`}
              autoComplete="off"
              spellCheck={false}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  onClose();
                } else if (e.key === "Enter" && places[0]) {
                  e.preventDefault();
                  onPick(places[0]);
                }
              }}
            />
          </label>
          <button type="button" className="iconbtn" onClick={onClose} title="Close" aria-label="Close">
            <X size={18} aria-hidden />
          </button>
        </div>
        <p className="hb-meta now-in">Now in {whereNow(library, thing)}</p>
        <MoveResults places={places} narrowed={query.trim() !== ""} onPick={onPick} />
      </div>
    </div>
  );
}
