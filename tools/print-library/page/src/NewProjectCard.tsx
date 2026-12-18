// New on the front page (#931): a card hung under the header's New button
// that starts a project. The service makes its folder (named from the
// title, never an existing one) and its write-up from the notebook's own
// project template, with the title and today's date filled in. Escape, or
// a click outside, closes it; a refusal is said in the card and nothing is
// made.
import { Feather, Plus } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";

export interface NewProjectCardProps {
  /** Makes the project; rejects with what the service said. */
  onCreate: (title: string) => Promise<void>;
  onClose: () => void;
}

export function NewProjectCard({ onCreate, onClose }: NewProjectCardProps) {
  const [title, setTitle] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    addEventListener("keydown", esc);
    return () => removeEventListener("keydown", esc);
  }, [onClose]);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!title.trim() || busy) return;
    setBusy(true);
    setError(null);
    onCreate(title.trim()).then(
      () => setBusy(false),
      (err: Error) => {
        setBusy(false);
        setError(err.message);
      },
    );
  };

  return (
    <div className="scrim pops" onMouseDown={onClose}>
      <form className="pop card new-card" role="dialog" aria-label="New project" onMouseDown={(e) => e.stopPropagation()} onSubmit={submit}>
        <label className="field big">
          <Feather size={18} aria-hidden />
          <input ref={input} value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Name the project" aria-label="Title" autoComplete="off" />
        </label>
        {error && (
          <p className="notice error" role="alert">
            {error}
          </p>
        )}
        <div className="row end">
          <span className="hb-meta">A new folder, from the notebook’s project template</span>
          <button type="submit" className="btn primary" disabled={!title.trim() || busy}>
            <Plus size={16} aria-hidden />
            {busy ? "Making it" : "Create"}
          </button>
        </div>
      </form>
    </div>
  );
}
