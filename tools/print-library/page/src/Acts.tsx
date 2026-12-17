// Star and archive (#932): the two small buttons every project, group and
// model carries (on its card while hovered or focused, in a group's or the
// project's header, and in the model viewer), the filled star shown beside
// a starred thing's name, and the chip that reveals what is archived. A
// revealed archived thing shows its Unarchive button at all times.
import { Archive, ArchiveRestore, Star } from "lucide-react";
import type { ReactNode } from "react";

export interface ActsProps {
  /** What the buttons' labels name: "project", "group", "model". */
  what: string;
  starred: boolean;
  archived: boolean;
  onStar: (starred: boolean) => void;
  onArchive: (archived: boolean) => void;
}

export function Acts({ what, starred, archived, onStar, onArchive }: ActsProps) {
  const star = starred ? `Unstar this ${what}` : `Star this ${what}`;
  const arch = archived ? `Unarchive this ${what}` : `Archive this ${what}`;
  return (
    <span className={`acts${archived ? " shown" : ""}`} data-acts>
      <button type="button" className={`iconbtn sm star${starred ? " on" : ""}`} aria-pressed={starred} title={star} aria-label={star} onClick={() => onStar(!starred)}>
        <Star size={15} aria-hidden />
      </button>
      <button type="button" className="iconbtn sm" title={arch} aria-label={arch} data-archive={archived ? "restore" : "archive"} onClick={() => onArchive(!archived)}>
        {archived ? <ArchiveRestore size={15} aria-hidden /> : <Archive size={15} aria-hidden />}
      </button>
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
