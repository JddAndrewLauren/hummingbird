// The search card (#928), in the shape of hummingbird's Recall
// (client/web's `shell/RecallOverlay.tsx`): a scrim, and a card hung under
// the header's search button (`SEARCH_TRIGGER_ID`), its right edge on the
// button's. Type to narrow (`search.ts` decides what matches), Enter opens
// the first hit, Escape, a click on the scrim or the close button closes it.
// Focus goes to the field on open and back where it was on close.
import { Box, FolderKanban, ScrollText, Search as SearchIcon, X } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { StarMark } from "./Acts";
import { KindIcon } from "./kinds";
import type { Library } from "./library";
import { searchLibrary, type Hit, type HitKind } from "./search";
import { isKind, type Kind } from "./tree";

/** The header's search button carries this id, so the card can hang from it. */
export const SEARCH_TRIGGER_ID = "search-trigger";
const QUERY_ID = "search-query";
const SHOWN = 12;
const GAP = 8;
const BOTTOM_ROOM = 24;

const ICON: Record<Exclude<HitKind, "group">, typeof Box> = { project: FolderKanban, model: Box, note: ScrollText };

export interface SearchResultsProps {
  query: string;
  hits: Hit[];
  onPick: (hit: Hit) => void;
}

/** The rows under the field. Pure, so the tests render it without a DOM. */
export function SearchResults({ query, hits, onPick }: SearchResultsProps) {
  if (!query.trim()) return <p className="hits-empty">Projects, groups, models and notes, by name.</p>;
  if (hits.length === 0) return <p className="hits-empty">Nothing matches.</p>;
  return (
    <>
      <ul className="hits" role="listbox" aria-label="Results">
        {hits.slice(0, SHOWN).map((h, i) => {
          const Icon = h.kind === "group" ? null : ICON[h.kind];
          return (
            <li key={`${h.kind}:${h.target}`} role="option" aria-selected={i === 0}>
              <button type="button" className="hit" data-hit={h.kind} onClick={() => onPick(h)}>
                {Icon ? <Icon size={16} aria-hidden /> : <KindIcon kind={isKind(h.groupKind ?? "") ? (h.groupKind as Kind) : "group"} />}
                <span className="t">{h.title}</span>
                <StarMark on={h.starred} />
                <span className="s">{h.where}</span>
                <span className="pill st-none">{h.groupKind ?? h.kind}</span>
              </button>
            </li>
          );
        })}
      </ul>
      {hits.length > SHOWN && <p className="hits-empty hb-meta">{hits.length - SHOWN} more — keep typing</p>}
    </>
  );
}

/**
 * Hangs `card` under the header's search button (Move's picker, #930, sits
 * in the same slot), focuses the field `fieldId` on open and puts focus
 * back where it was on close.
 */
export function useHungCard(card: React.RefObject<HTMLDivElement | null>, fieldId: string) {
  useLayoutEffect(() => {
    const measure = () => {
      const trigger = document.getElementById(SEARCH_TRIGGER_ID);
      if (!card.current || !trigger) return;
      const r = trigger.getBoundingClientRect();
      const top = r.bottom + GAP;
      card.current.style.top = `${top}px`;
      // Under the button, but never past the window's left edge: New (#929)
      // sits to the button's right, so on a narrow window the card shifts.
      const fit = innerWidth - card.current.offsetWidth - GAP;
      card.current.style.right = `${Math.max(0, Math.min(innerWidth - r.right, fit))}px`;
      card.current.style.maxHeight = `${innerHeight - top - BOTTOM_ROOM}px`;
    };
    measure();
    addEventListener("resize", measure);
    return () => removeEventListener("resize", measure);
  }, []);

  useLayoutEffect(() => {
    const before = document.activeElement;
    document.getElementById(fieldId)?.focus();
    return () => {
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);
}

export interface SearchCardProps {
  library: Library | null;
  onPick: (hit: Hit) => void;
  onClose: () => void;
}

export function SearchCard({ library, onPick, onClose }: SearchCardProps) {
  const [query, setQuery] = useState("");
  const card = useRef<HTMLDivElement>(null);
  const hits = useMemo(() => (library ? searchLibrary(library, query) : []), [library, query]);

  useHungCard(card, QUERY_ID);

  return (
    <div className="scrim pops" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="pop card" ref={card} role="dialog" aria-modal="true" aria-label="Search">
        <div className="pop-field">
          <label className="field">
            <SearchIcon size={18} aria-hidden />
            <input
              id={QUERY_ID}
              value={query}
              placeholder="Search — project, model or note"
              autoComplete="off"
              spellCheck={false}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  onClose();
                } else if (e.key === "Enter" && hits[0]) {
                  e.preventDefault();
                  onPick(hits[0]);
                }
              }}
            />
          </label>
          <button type="button" className="iconbtn" onClick={onClose} title="Close" aria-label="Close">
            <X size={18} aria-hidden />
          </button>
        </div>
        {library === null ? <p className="hits-empty hb-meta">Reading the notebook</p> : <SearchResults query={query} hits={hits} onPick={onPick} />}
      </div>
    </div>
  );
}
