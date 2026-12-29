// A test print on the page (#955): the need as the lists draw it
// (`TestNeed`), the box a new one is added from (`TestPicker`), and the
// question a printed one asks (`Verdict`), which the need and its queue row
// share. Where a test stands is `test-prints.ts`'s.
//
// The verdict can be given at any stage, so its buttons are always there;
// they ask only once a print waits for it. Failed also names the queue as
// it was drawn, since it judges the prints in it, so it is offered only
// while the queue can be read.
import { FlaskConical } from "lucide-react";
import { useContext, useState, type ReactNode } from "react";
import { Editable } from "./Editable";
import type { Model, Need } from "./library";
import type { NeedWrites } from "./NeedsList";
import { QueueContext } from "./queue";
import { QueueButton } from "./QueueButton";
import { pieceName, stageOf, type Stage } from "./test-prints";

const WORDS: Record<Stage, string> = { passed: "passed", verdict: "printed", printing: "printing", queued: "queued", "to print": "to print" };
const LOOKS: Record<Stage, string> = { passed: "sup-met", verdict: "qs-printed", printing: "qs-printing", queued: "qs-queued", "to print": "sup-ordered" };

/** Passed and Failed, off while either is being saved. */
export function Verdict({ name, onPass, onFail }: { name: string; onPass: () => Promise<void>; onFail?: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const give = (verdict: () => Promise<void>) => {
    setBusy(true);
    verdict()
      .catch(() => {})
      .finally(() => setBusy(false));
  };
  return (
    <span className="verdict" role="group" aria-label={`Did ${name} pass?`}>
      <button type="button" className="btn sm" data-verdict="passed" disabled={busy} onClick={() => give(onPass)} title="It passed: this need is met">
        Passed
      </button>
      {onFail && (
        <button type="button" className="btn sm" data-verdict="failed" disabled={busy} onClick={() => give(onFail)} title="It failed: print it again">
          Failed
        </button>
      )}
    </span>
  );
}

export function TestNeed({ need: n, revision, writes, onModel, removal }: { need: Need; revision: string; writes?: NeedWrites; onModel?: (m: Model) => void; removal?: ReactNode }) {
  const queue = useContext(QueueContext);
  const [busy, setBusy] = useState(false);
  const stage = stageOf(n, queue?.rows ?? []);
  const name = pieceName(n) || "no model named";
  const piece = n.piece;
  const unset = () => {
    setBusy(true);
    writes!
      .change(n.id, { done: false }, revision)
      .catch(() => {})
      .finally(() => setBusy(false));
  };
  return (
    <li className={n.done ? "met" : undefined} data-need={n.id} data-stage={stage}>
      <FlaskConical size={16} aria-hidden />
      <div className="test-need">
        <div className="test-line">
          <span className="need-text">
            Test print:{" "}
            {piece && onModel ? (
              <button type="button" className="as-link" onClick={() => onModel(piece)} title={`Open ${name}`}>
                {name}
              </button>
            ) : (
              name
            )}
          </span>
          {(queue || n.done) && <span className={`pill ${LOOKS[stage]}`}>{stage === "to print" && n.failed ? "failed, to print again" : WORDS[stage]}</span>}
          {piece === null && <span className="muted">Its file is gone</span>}
        </div>
        {writes ? (
          <Editable label="What it checks" className="test-checks" value={n.text} placeholder="What does it check?" base={revision} onSave={(text, from) => writes.change(n.id, { text }, from ?? revision)} />
        ) : (
          n.text && <span className="test-checks">{n.text}</span>
        )}
        {writes && (
          <div className="test-line">
            {n.done ? (
              <button type="button" className="btn sm" data-verdict="unset" disabled={busy} onClick={unset} title="Not passed after all">
                Set back to unmet
              </button>
            ) : (
              <>
                {stage === "verdict" && <b className="test-ask">Did it pass?</b>}
                <Verdict name={name} onPass={() => writes.change(n.id, { done: true }, revision)} onFail={queue ? () => writes.fail(n.id, revision, queue.revision) : undefined} />
              </>
            )}
            {/* Last, so that no verdict slides under a second click on it. */}
            {stage === "to print" && piece && <QueueButton model={piece} sm />}
          </div>
        )}
      </div>
      {removal}
    </li>
  );
}

/** A new test print: a model of the project, and what it checks. */
export function TestPicker({ models, onPick, onClose }: { models: readonly { path: string; label: string }[]; onPick: (model: string, text: string) => Promise<void>; onClose: () => void }) {
  const [model, setModel] = useState("");
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <form
      className="supply-picker"
      aria-label="Wait on a test print"
      data-test-picker
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onClose();
      }}
      onSubmit={(e) => {
        e.preventDefault();
        if (!model || busy) return;
        setBusy(true);
        // Adding closes this; only a refusal leaves it open to try again.
        onPick(model, text.trim()).catch(() => setBusy(false));
      }}
    >
      <div className="need-add">
        <label className="field">
          <select autoFocus aria-label="Model to print first" value={model} onChange={(e) => setModel(e.target.value)}>
            <option value="">Choose the model to print first</option>
            {models.map((m) => (
              <option key={m.path} value={m.path}>
                {m.label}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <input aria-label="What does it check?" placeholder="What does it check? (optional)" value={text} onChange={(e) => setText(e.target.value)} />
        </label>
        <button type="submit" className="btn" disabled={busy || !model}>
          Add test print
        </button>
      </div>
    </form>
  );
}
