// The download inbox on the front page, above the projects: one card per
// download waiting (`inbox.ts`), with the picture, title, designer and
// license its file carries. Keep files it as it is, in one click; the
// chevron opens what can be said first (its title, its public page, a
// project to put it in). Skip sets it aside in the inbox's own folder.
//
// The section is drawn only when something waits, or something was just
// done here. It reads the inbox again on every change notice (`changes`),
// and a card is keyed by its revision, so a redraw (or a copy of the same
// file arriving) keeps what is being typed, while a file replaced on disk
// starts a new card. A refusal is said here, not on the card, since the
// redraw that follows it may take the card away.
import { Box, Check, ChevronDown, ExternalLink } from "lucide-react";
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { count } from "./format";
import { fetchInboxText, inboxPicture, keepItem, skipItem, type Inbox, type InboxItem, type KeepAs, type Kept } from "./inbox";
import type { Project } from "./library";
import { createRefresher } from "./live";
import { Picture } from "./Picture";

export interface InboxSectionProps {
  /** Bumped on every change notice. */
  changes: number;
  /** The projects a download can go in. */
  projects: readonly Project[];
  modelHref: (path: string) => string;
  onModel: (path: string) => void;
  /** Something was kept: the library changed. */
  onKept: () => Promise<void> | void;
  /** Stand-ins for the service, for tests. */
  load?: () => Promise<string>;
  keep?: (item: InboxItem, as: KeepAs) => Promise<Kept>;
  skip?: (item: InboxItem) => Promise<unknown>;
}

type Done = { kept: Kept; title: string } | { skipped: string } | { refused: string; title: string };

export function InboxSection({ changes, projects, modelHref, onModel, onKept, load = fetchInboxText, keep = keepItem, skip = skipItem }: InboxSectionProps) {
  const [inbox, setInbox] = useState<Inbox | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const refresh = useMemo(
    () =>
      createRefresher(
        load,
        (text) => {
          setInbox(JSON.parse(text) as Inbox | null);
          setError(null);
        },
        (e) => setError(e.message),
      ),
    [load],
  );
  useEffect(() => void refresh(), [refresh, changes]);

  if (error)
    return (
      <p className="notice error" role="alert">
        Could not read the inbox — {error}.
      </p>
    );
  if (!inbox || (inbox.items.length === 0 && inbox.others.length === 0 && !done)) return null;
  return (
    <section className="inbox" aria-label="Downloads">
      <div className="head-row">
        <h2>Downloads</h2>
        <span className="badge">{inbox.items.length} waiting</span>
      </div>
      {done && "refused" in done ? (
        <p className="notice error" role="alert">
          {done.title} was not filed — {done.refused}.
        </p>
      ) : done && (
        <p className="notice" role="status">
          {"kept" in done ? (
            <>
              Kept{" "}
              <a
                href={modelHref(done.kept.model)}
                onClick={(e) => {
                  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
                  e.preventDefault();
                  onModel(done.kept.model);
                }}
              >
                {done.title}
              </a>{" "}
              in {done.kept.model.slice(0, done.kept.model.lastIndexOf("/"))}.
              {done.kept.left.length > 0 && ` Could not be taken out of the inbox: ${done.kept.left.join(", ")}.`}
            </>
          ) : (
            <>Skipped {done.skipped}. It is in the inbox’s “skipped” folder.</>
          )}
        </p>
      )}
      {inbox.items.length > 0 && (
        <div className="inbox-cards">
          {inbox.items.map((item) => (
            <InboxCard
              key={item.revision}
              item={item}
              projects={projects}
              onKeep={async (as) => {
                const kept = await keep(item, as);
                await Promise.all([refresh(), onKept()]);
                setDone({ kept, title: as.title ?? item.title });
              }}
              onSkip={async () => {
                await skip(item);
                await refresh();
                setDone({ skipped: item.title });
              }}
              onRefused={(why) => {
                setDone({ refused: why, title: item.title });
                void refresh();
              }}
            />
          ))}
        </div>
      )}
      {inbox.others.length > 0 && (
        <p className="empty">
          {count(inbox.others.length, "file")} here {inbox.others.length === 1 ? "is not a model" : "are not models"}: {inbox.others.join(", ")}. Unpack a zip into the inbox to keep what it holds.
        </p>
      )}
    </section>
  );
}

interface CardProps {
  item: InboxItem;
  projects: readonly Project[];
  onKeep: (as: KeepAs) => Promise<void>;
  onSkip: () => Promise<void>;
  onRefused: (why: string) => void;
}

function InboxCard({ item, projects, onKeep, onSkip, onRefused }: CardProps) {
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState(item.title);
  const [source, setSource] = useState("");
  const [project, setProject] = useState("");
  const [busy, setBusy] = useState<"keep" | "skip" | null>(null);
  // A project archived since it was chosen is no longer offered, or sent.
  const dest = projects.some((p) => p.id === project) ? project : "";

  const run = (what: "keep" | "skip", go: () => Promise<void>) => {
    if (busy) return;
    setBusy(what);
    go()
      .catch((e: Error) => onRefused(e.message))
      .finally(() => setBusy(null));
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (item.problem) return;
    const said = title.trim();
    run("keep", () => onKeep({ ...(said && said !== item.title ? { title: said } : {}), ...(source.trim() ? { source: source.trim() } : {}), ...(dest ? { project: dest } : {}) }));
  };

  const ext = item.file.slice(item.file.lastIndexOf(".") + 1).toUpperCase();
  const none = (
    <div className="none">
      <Box size={24} aria-hidden />
      <span className="hb-meta">{ext} · no picture</span>
    </div>
  );
  return (
    <form className="card inbox-card" data-download={item.file} onSubmit={submit}>
      <div className="thumb">{item.picture ? <Picture src={inboxPicture(item)} fallback={none} /> : none}</div>
      <div className="info">
        <div className="name">{item.title}</div>
        {(item.designer || item.license) && <div className="by">{[item.designer, item.license].filter(Boolean).join(" · ")}</div>}
        {item.profile && <div className="by clamp2">{item.profile}</div>}
        {/* Two files of one design share its title; the name tells them apart. */}
        <div className="by file">{item.file}</div>
        {item.copies.length > 0 && <div className="hb-meta">downloaded {item.copies.length + 1} times</div>}
        {item.kept && <p className="by">Already in the library — {item.kept}</p>}
        {item.problem && <p className="by">Cannot be kept yet — {item.problem}.</p>}
        {open && (
          <div className="inbox-more">
            <label>
              <span className="hb-meta">Title</span>
              <input value={title} onChange={(e) => setTitle(e.target.value)} autoComplete="off" />
            </label>
            <label>
              <span className="hb-meta">Link to its page</span>
              <input value={source} onChange={(e) => setSource(e.target.value)} placeholder="https://" inputMode="url" autoComplete="off" />
            </label>
            {item.search && (
              <a href={item.search} target="_blank" rel="noreferrer noopener">
                Find it on MakerWorld <ExternalLink size={13} aria-hidden />
              </a>
            )}
            <label>
              <span className="hb-meta">Keep in</span>
              <select value={dest} onChange={(e) => setProject(e.target.value)}>
                <option value="">No project</option>
                {projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.title}
                  </option>
                ))}
              </select>
            </label>
          </div>
        )}
        <div className="inbox-acts">
          <button type="submit" className="btn sm" disabled={!!item.problem || !!busy}>
            <Check size={15} aria-hidden />
            {busy === "keep" ? "Keeping" : "Keep"}
          </button>
          <button type="button" className="btn sm quiet" disabled={!!busy} onClick={() => run("skip", onSkip)}>
            {busy === "skip" ? "Skipping" : "Skip"}
          </button>
          <span className="spacer" />
          {!item.problem && (
            <button type="button" className={`iconbtn sm${open ? " open" : ""}`} aria-expanded={open} onClick={() => setOpen((v) => !v)} title="Title, link and project" aria-label={`Title, link and project for ${item.title}`}>
              <ChevronDown size={16} aria-hidden />
            </button>
          )}
        </div>
      </div>
    </form>
  );
}
