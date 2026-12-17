// Each kind's glyph (#929), after the prototype's: designs are shapes,
// parts a puzzle, variations a split, iterations a history, a plain group a
// folder; the project's own top level is a project folder.
import { Folder, FolderKanban, History, Puzzle, Shapes, Split } from "lucide-react";
import type { Kind } from "./tree";

const GLYPHS = { design: Shapes, part: Puzzle, variation: Split, iteration: History, group: Folder, root: FolderKanban } as const;

export function KindIcon({ kind, size = 16 }: { kind: Kind | "root"; size?: number }) {
  const Glyph = GLYPHS[kind];
  return <Glyph size={size} aria-hidden className="kind-icon" />;
}

/** An iteration's state, or a part's status, as its pill. */
export function StatePill({ state }: { state: string }) {
  return <span className={`pill ns-${state}`}>{state}</span>;
}
