// New (#929): a card hung under the header's New button (or opened with
// `c`) that adds a group, or a wanted model (a name and an optional source
// link, with no file yet), to the open project. What it offers first
// follows the page (`tree.ts`'s `newDefault`): the kind the level already
// holds most of, the next level down in an empty group, a model where files
// already are. The destination defaults to the open level. Escape, or a
// click outside, closes it.
import { Feather, Link, Plus } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { descend, KIND_WORDS, KINDS, newDefault, type Kind, type Node } from "./tree";

export type NewRequest = { what: "group"; name: string; kind: Kind; parent: string | null } | { what: "model"; name: string; source: string | null; group: string | null };

export interface NewCardProps {
  root: Node;
  /** The open level: the default destination, and what the default follows. */
  at: Node;
  onAdd: (request: NewRequest) => Promise<void>;
  onClose: () => void;
}

const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

export function NewCard({ root, at, onAdd, onClose }: NewCardProps) {
  const first = newDefault(at);
  const [what, setWhat] = useState(first.what);
  const [kind, setKind] = useState<Kind>(first.kind);
  const [dest, setDest] = useState(at.id ?? "");
  const [name, setName] = useState("");
  const [source, setSource] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), [what]);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    addEventListener("keydown", esc);
    return () => removeEventListener("keydown", esc);
  }, [onClose]);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    const to = dest || null;
    setBusy(true);
    setError(null);
    onAdd(what === "group" ? { what, name: name.trim(), kind, parent: to } : { what, name: name.trim(), source: source.trim() || null, group: to }).then(
      () => setBusy(false),
      (err: Error) => {
        setBusy(false);
        setError(err.message);
      },
    );
  };
  const chip = (on: boolean, label: string, pick: () => void) => (
    <button key={label} type="button" className={`chip ${on ? "on" : ""}`} aria-pressed={on} onClick={pick}>
      {label}
    </button>
  );

  return (
    <div className="scrim pops" onMouseDown={onClose}>
      <form className="pop card new-card" role="dialog" aria-label="New" onMouseDown={(e) => e.stopPropagation()} onSubmit={submit}>
        <label className="field big">
          <Feather size={18} aria-hidden />
          <input ref={input} value={name} onChange={(e) => setName(e.target.value)} placeholder={`Name the ${what === "group" ? KIND_WORDS[kind].one : "model"}`} aria-label="Name" autoComplete="off" />
        </label>
        <div className="row">
          <span className="hb-meta">Add a</span>
          {chip(what === "group", "Group", () => setWhat("group"))}
          {chip(what === "model", "Model", () => setWhat("model"))}
        </div>
        {what === "group" && (
          <div className="row" data-kinds>
            <span className="hb-meta">As a</span>
            {KINDS.map((k) => chip(kind === k, cap(k), () => setKind(k)))}
            {KIND_WORDS[kind].meaning && <span className="hb-meta meaning">{KIND_WORDS[kind].meaning}</span>}
          </div>
        )}
        <div className="row">
          <span className="hb-meta">In</span>
          <select value={dest} onChange={(e) => setDest(e.target.value)} aria-label="Destination">
            {descend(root).map(([n, depth]) => (
              <option key={n.id ?? ""} value={n.id ?? ""}>
                {"\u00a0\u00a0\u00a0".repeat(depth) + n.name}
              </option>
            ))}
          </select>
        </div>
        {what === "model" && (
          <label className="field">
            <Link size={16} aria-hidden />
            <input value={source} onChange={(e) => setSource(e.target.value)} placeholder="Where it came from — a link, or empty for your own design" aria-label="Source link" autoComplete="off" />
          </label>
        )}
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        <div className="row end">
          <span className="hb-meta">{what === "model" ? "A model with no file yet, kept in library.yaml." : "Written to this project’s library.yaml."}</span>
          <button type="submit" className="btn primary" disabled={!name.trim() || busy}>
            <Plus size={16} aria-hidden />
            Add
          </button>
        </div>
      </form>
    </div>
  );
}
