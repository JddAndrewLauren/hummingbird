// The project's outline (#929): every group, nested, on the left of a
// project page. Each row opens its group and shows a live count (models
// with files, and wanted ones, at any depth below it); a row with groups
// under it folds and unfolds. Superseded iterations are struck through.
// Since #932 a starred group shows the star; an archived one is left out
// of the tree it is given unless archived things are shown, then dimmed.
// Since #930 every row is a place a carried card can land.
import { ChevronDown, ChevronRight } from "lucide-react";
import { StarMark } from "./Acts";
import { dropTarget, type Drag } from "./drag";
import { KindIcon } from "./kinds";
import type { Node } from "./tree";

export interface OutlineProps {
  root: Node;
  current: Node;
  /** Ids of the unfolded rows; `""` is the top level. */
  open: ReadonlySet<string>;
  onToggle: (id: string) => void;
  href: (node: Node) => string;
  onOpen: (node: Node) => void;
  drag?: Drag;
}

const key = (n: Node) => n.id ?? "";

export function Outline({ root, current, open, onToggle, href, onOpen, drag }: OutlineProps) {
  const row = (n: Node, depth: number) => {
    const unfolded = open.has(key(n));
    const here = n === current;
    const land = dropTarget(drag, n);
    return (
      <div key={key(n)} role="none">
        <div className={`o-row ${here ? "on" : ""} ${n.group?.state === "superseded" ? "superseded" : ""}${n.gone && n.id ? " arch" : ""} ${land.className}`} style={{ paddingLeft: 4 + depth * 14 }} {...land.props}>
          {n.children.length > 0 ? (
            <button type="button" className="tw" aria-expanded={unfolded} aria-label={`${unfolded ? "Fold" : "Unfold"} ${n.name}`} onClick={() => onToggle(key(n))}>
              {unfolded ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
            </button>
          ) : (
            <span className="tw" />
          )}
          <a
            href={href(n)}
            data-outline={key(n)}
            aria-current={here ? "page" : undefined}
            onClick={(e) => {
              if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
              e.preventDefault();
              onOpen(n);
            }}
          >
            <KindIcon kind={n.kind} size={14} />
            <span className="nm">{n.name}</span>
            {n.id && <StarMark on={n.starred} />}
            <span className="n">{n.total || ""}</span>
          </a>
        </div>
        {unfolded && n.children.map((c) => row(c, depth + 1))}
      </div>
    );
  };
  return (
    <nav className="outline" aria-label="Groups">
      {row(root, 0)}
    </nav>
  );
}
