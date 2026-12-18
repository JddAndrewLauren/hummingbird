// Star and archive (#932): the two small buttons every project, group and
// model carries (on its card while hovered or focused, in a group's or the
// project's header, and in the model viewer), the filled star shown beside
// a starred thing's name, and the chip that reveals what is archived. A
// revealed archived thing shows its Unarchive button at all times. Since
// #930 Move sits between them (`onMove`), and a wanted model, which has no
// flags, carries Move alone (`MoveActs`).
import { Archive, ArchiveRestore, FolderInput, Star } from "lucide-react";
import type { ReactNode } from "react";

export interface ActsProps {
  /** What the buttons' labels name: "project", "group", "model". */
  what: string;
  starred: boolean;
  archived: boolean;
  onStar: (starred: boolean) => void;
  onArchive: (archived: boolean) => void;
  /** Opens the Move picker for it (#930); absent, no Move button. */
  onMove?: () => void;
}

export function Acts({ what, starred, archived, onStar, onArchive, onMove }: ActsProps) {
  const star = starred ? `Unstar this ${what}` : `Star this ${what}`;
  const arch = archived ? `Unarchive this ${what}` : `Archive this ${what}`;
  return (
    <span className={`acts${archived ? " shown" : ""}`} data-acts>
      <button type="button" className={`iconbtn sm star${starred ? " on" : ""}`} aria-pressed={starred} title={star} aria-label={star} onClick={() => onStar(!starred)}>
        <Star size={15} aria-hidden />
      </button>
      {onMove && <MoveButton what={what} onMove={onMove} />}
      <button type="button" className="iconbtn sm" title={arch} aria-label={arch} data-archive={archived ? "restore" : "archive"} onClick={() => onArchive(!archived)}>
        {archived ? <ArchiveRestore size={15} aria-hidden /> : <Archive size={15} aria-hidden />}
      </button>
    </span>
  );
}

/** The Move button (#930): opens the picker. */
export function MoveButton({ what, onMove }: { what: string; onMove: () => void }) {
  const label = `Move this ${what}`;
  return (
    <button type="button" className="iconbtn sm" title={`${label} to…`} aria-label={label} data-move onClick={onMove}>
      <FolderInput size={15} aria-hidden />
    </button>
  );
}

/** Move alone, for what has no star or archive (a wanted model, #930). */
export function MoveActs({ what, onMove }: { what: string; onMove: () => void }) {
  return (
    <span className="acts" data-acts>
      <MoveButton what={what} onMove={onMove} />
    </span>
  );
}

/** The filled star beside a starred thing's name. */
export function StarMark({ on }: { on?: boolean }) {
  return on ? (
    <span className="star-mark" title="Starred" data-starred>
      <Star size={13} aria-hidden />
    </span>
  ) : null;
}

/** A card with its actions hung on its corner: a wrapper, since buttons
 * cannot sit inside the card's link. Without `acts` the card is drawn as is. */
export function WithActs({ acts, archived, children }: { acts?: ReactNode; archived?: boolean; children: ReactNode }) {
  if (!acts) return <>{children}</>;
  return (
    <div className={`with-acts${archived ? " arch" : ""}`}>
      {children}
      {acts}
    </div>
  );
}

/** "Archived · N": shows or hides what is archived on this page. */
export function ArchivedChip({ count, on, onToggle }: { count: number; on: boolean; onToggle: () => void }) {
  if (count === 0 && !on) return null;
  return (
    <button type="button" className={`chip${on ? " on" : ""}`} aria-pressed={on} data-archived-chip onClick={onToggle} title={on ? "Hide what is archived" : "Show what is archived"}>
      <Archive size={14} aria-hidden />
      Archived · {count}
    </button>
  );
}
