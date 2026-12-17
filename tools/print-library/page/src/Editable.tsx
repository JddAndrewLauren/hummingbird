// Text edited where it is shown (#929): it reads as plain text until it is
// clicked (or focused and Enter pressed), then becomes a field. Enter saves
// a line (Cmd/Ctrl+Enter a paragraph), leaving the field saves too, and
// Escape puts the old text back. Nothing is written when the text is
// unchanged. A refused save puts the old text back; whoever saved says why.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";

export interface EditableProps {
  value: string;
  /** Shown, muted, when the value is empty. */
  placeholder: string;
  /** What is edited, for the field's label: `Name`, `Description`. */
  label: string;
  onSave: (value: string) => Promise<void>;
  as?: "h2" | "p";
  multiline?: boolean;
  className?: string;
}

export function Editable({ value, placeholder, label, onSave, as: Tag = "p", multiline = false, className = "" }: EditableProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const field = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const editing = draft !== null;
  useEffect(() => {
    if (editing) field.current?.focus();
  }, [editing]);

  const save = () => {
    if (draft === null) return;
    const next = draft.trim();
    setDraft(null);
    if (next !== value.trim()) onSave(next).catch(() => {});
  };
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      setDraft(null);
    } else if (e.key === "Enter" && (!multiline || e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      save();
    }
  };

  if (draft !== null) {
    const props = { ref: field, className: `ed-field ${className}`, "aria-label": label, value: draft, onBlur: save, onKeyDown: key, placeholder };
    return multiline ? (
      <textarea {...props} rows={3} onChange={(e) => setDraft(e.target.value)} />
    ) : (
      <input {...props} onChange={(e) => setDraft(e.target.value)} />
    );
  }
  return (
    <Tag
      className={`ed ${value ? "" : "ph"} ${className}`}
      role="button"
      tabIndex={0}
      title={`Edit ${label.toLowerCase()}`}
      onClick={() => setDraft(value)}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          setDraft(value);
        }
      }}
    >
      {value || placeholder}
    </Tag>
  );
}
