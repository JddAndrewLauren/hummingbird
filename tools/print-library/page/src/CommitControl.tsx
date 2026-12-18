// The header's commit control (#934): a button counting the files the page
// has changed since the last commit, and the card hung under it that
// commits them (`commit.ts` speaks to the service).
//
// The card lists the page's own files, ticked, and below them the files
// changed both by the page and by something else, unticked: those carry
// someone else's edit and go in only when ticked. A message field starts
// from the service's summary; Commit commits the ticked files to the branch
// named at the top and nothing else. While a merge or rebase is in
// progress (or HEAD is detached) the card says why and Commit is off.
//
// The list is a snapshot taken when the card opens, so each file is sent
// with the revision drawn then, never one a redraw brought while the card
// was open: a file that changed under it is refused by the service, and
// the card then shows the list as it is now. The count on the button
// follows every change notice (`changes`). After a commit the count is
// zero and the commit's short id is shown, on the card and on the button.
import { CircleCheck, GitCommitHorizontal } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { commit as sendCommit, CommitRefused, fetchCommitStatus, type ChangedFile, type CommitStatus, type Committed } from "./commit";
import { count } from "./format";

export interface CommitControlProps {
  /** Bumped on every change notice: the count is read again. */
  changes: number;
  /** Stand-ins for the service, for tests. */
  load?: () => Promise<CommitStatus>;
  send?: (message: string, files: Pick<ChangedFile, "path" | "revision">[]) => Promise<Committed>;
}

export function CommitControl({ changes, load = fetchCommitStatus, send = sendCommit }: CommitControlProps) {
  const [status, setStatus] = useState<CommitStatus | null>(null);
  const [open, setOpen] = useState(false);
  const [last, setLast] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (s) => live && setStatus(s),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [changes, load]);

  const n = status?.files.length ?? 0;
  const done = last !== null && n === 0;
  const label = n > 0 ? `Commit: ${count(n, "changed file")}` : done ? `Committed ${last}` : "Nothing to commit";
  return (
    <>
      <button
        type="button"
        className="iconbtn qtoggle"
        data-commit-toggle
        onClick={() => setOpen(true)}
        disabled={!status}
        aria-haspopup="dialog"
        title={label}
        aria-label={label}
      >
        <GitCommitHorizontal size={18} aria-hidden />
        {n > 0 ? <b data-count>{n}</b> : done ? <span className="commit-id">{last}</span> : null}
      </button>
      {open && status && (
        <CommitCard
          drawn={status}
          send={send}
          onCommitted={(made) => {
            setLast(made.commit);
            if (made.status) setStatus(made.status);
          }}
          onNow={setStatus}
          onClose={() => setOpen(false)}
        />
      )}
    </>
  );
}

interface CommitCardProps {
  /** The status when the card opened: the snapshot it commits against. */
  drawn: CommitStatus;
  send: NonNullable<CommitControlProps["send"]>;
  onCommitted: (made: Committed) => void;
  /** The status as the service read it after a refusal. */
  onNow: (now: CommitStatus) => void;
  onClose: () => void;
}

function CommitCard({ drawn, send, onCommitted, onNow, onClose }: CommitCardProps) {
  const [snap, setSnap] = useState(drawn);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(() => new Set(drawn.files.filter((f) => f.mine).map((f) => f.path)));
  const [message, setMessage] = useState(drawn.message);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [made, setMade] = useState<Committed | null>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => field.current?.focus(), []);
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    addEventListener("keydown", esc);
    return () => removeEventListener("keydown", esc);
  }, [onClose]);

  const chosen = snap.files.filter((f) => ticked.has(f.path));
  const can = !busy && !snap.blocked && chosen.length > 0 && message.trim() !== "";
  const toggle = (path: string) =>
    setTicked((was) => {
      const next = new Set(was);
      if (!next.delete(path)) next.add(path);
      return next;
    });

  const submit = (e?: FormEvent) => {
    e?.preventDefault();
    if (!can) return;
    setBusy(true);
    setError(null);
    send(message.trim(), chosen).then(
      (m) => {
        setBusy(false);
        setMade(m);
        const now = m.status ?? { ...snap, files: snap.files.filter((f) => !ticked.has(f.path)) };
        setSnap(now);
        setTicked(new Set());
        setMessage(now.message);
        onCommitted(m);
      },
      (err: Error) => {
        setBusy(false);
        setError(err.message);
        // Redraw from what the service says now; what is still there stays
        // ticked, at its new revision only once the operator looks again.
        if (err instanceof CommitRefused && err.now) {
          const now = err.now;
          setSnap(now);
          setTicked((was) => new Set(now.files.filter((f) => was.has(f.path) && f.mine).map((f) => f.path)));
          onNow(now);
        }
      },
    );
  };

  const mine = snap.files.filter((f) => f.mine);
  const shared = snap.files.filter((f) => !f.mine);
  const row = (f: ChangedFile) => (
    <li key={f.path}>
      <label className="commit-file">
        <input type="checkbox" checked={ticked.has(f.path)} onChange={() => toggle(f.path)} disabled={busy} />
        <span className="commit-path">{f.path}</span>
        {f.what.length > 0 && <span className="hb-meta">{f.what.join(" · ")}</span>}
      </label>
    </li>
  );

  return (
    <div className="scrim pops" onMouseDown={onClose}>
      <form className="pop card new-card commit-card" role="dialog" aria-label="Commit" onMouseDown={(e) => e.stopPropagation()} onSubmit={submit}>
        <p className="hb-meta">{snap.branch ? `Commits to ${snap.branch} · never pushed` : "No branch checked out"}</p>
        {snap.blocked && (
          <p className="notice error" role="alert">
            Commit is off — {snap.blocked}.
          </p>
        )}
        {made && (
          <p className="notice" role="status">
            <CircleCheck size={16} aria-hidden /> Committed <b className="commit-id">{made.commit}</b> to {made.branch}.
          </p>
        )}
        {mine.length > 0 && (
          <section>
            <h3 className="commit-section">Changed by the page</h3>
            <ul className="commit-files">{mine.map(row)}</ul>
          </section>
        )}
        {shared.length > 0 && (
          <section>
            <h3 className="commit-section">Also changed outside the page</h3>
            <p className="hb-meta">Left out unless ticked: they hold edits the page did not make.</p>
            <ul className="commit-files">{shared.map(row)}</ul>
          </section>
        )}
        {snap.files.length === 0 && <p className="empty">Nothing the page changed is waiting to be committed.</p>}
        {snap.files.length > 0 && (
          <textarea
            ref={field}
            className="ed-field commit-message"
            value={message}
            onChange={(e) => setMessage(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) submit();
            }}
            aria-label="Commit message"
            placeholder="Say what changed"
            rows={3}
          />
        )}
        {error && (
          <p className="notice error" role="alert">
            {error}
          </p>
        )}
        <div className="row end">
          <span className="hb-meta">{chosen.length > 0 ? `${count(chosen.length, "file")} ticked` : ""}</span>
          <button type="submit" className="btn primary" disabled={!can}>
            <GitCommitHorizontal size={16} aria-hidden />
            {busy ? "Committing" : "Commit"}
          </button>
        </div>
      </form>
    </div>
  );
}
