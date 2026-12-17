// Outside edits reach the open page without a reload (#935). The service
// watches the notebook's main clone and the synced model folder and sends a
// `change` event on `GET /api/events` (server-sent events) once per run of
// changes; `../../service/src/watch.rs` says what counts. The page answers
// each one by refetching the scan and redrawing in place.
//
// "In place" is the App's job and holds because a refetch replaces only the
// `library` value: the route (project, model, order) lives in the URL and in
// its own state, the page is never swapped for a loading line, and nothing
// is remounted, so scroll, open sheets, focus, typed text and the caret all
// stay. A component that keeps a draft must keep it in its own state and
// not reset it when its props change identity. A changed file under an open
// edit is the save's to report (the safe-write refusal), not the redraw's:
// so an edit saves against the revision it was opened on, never the one a
// redraw brought (`Editable`'s `base`).
//
// Two rules keep redraws to one per change:
// - one refetch at a time; notices that arrive during it ask for exactly
//   one more after it, however many there were;
// - an answer byte-for-byte equal to the last one fetched is dropped, so a
//   change the scan does not show draws nothing.
//
// The page's own writes are not deduplicated here: a write swaps its answer
// in without passing through this refresher, so the notice that follows it
// refetches and draws again. That second draw shows what is already shown
// (same values, same nodes), so nothing visible moves.

/** The part of `EventSource` this file uses, so tests can stand one in. */
export interface ChangeSource {
  addEventListener(type: "change" | "open" | "error", listener: () => void): void;
  close(): void;
}

/**
 * Calls `onChange` for every change notice, and once more whenever the
 * stream comes back after dropping (a change may have been missed while it
 * was down). Returns the unsubscribe.
 */
export function watchChanges(
  onChange: () => void,
  open: (url: string) => ChangeSource = (url) => new EventSource(url),
): () => void {
  const source = open("/api/events");
  let dropped = false;
  source.addEventListener("change", onChange);
  source.addEventListener("error", () => {
    dropped = true;
  });
  source.addEventListener("open", () => {
    if (dropped) onChange();
    dropped = false;
  });
  return () => source.close();
}

/** The scan's answer as text, so a refetch can be compared with the last. */
export async function fetchScanText(): Promise<string> {
  const res = await fetch("/api/projects", { headers: { accept: "application/json" } });
  if (!res.ok) throw new Error(`the scan answered ${res.status}`);
  return res.text();
}

/**
 * Returns `refresh`: fetches with `fetchText` and hands a changed answer to
 * `apply`. A failure goes to `onError` only while nothing has been applied
 * yet; once the page shows the library, a failed refetch keeps it.
 */
export function createRefresher(
  fetchText: () => Promise<string>,
  apply: (text: string) => void,
  onError: (e: Error) => void,
): () => Promise<void> {
  let last: string | null = null;
  let running: Promise<void> | null = null;
  let again = false;

  const once = async () => {
    try {
      const text = await fetchText();
      if (text !== last) {
        last = text;
        apply(text);
      }
    } catch (e) {
      if (last === null) onError(e instanceof Error ? e : new Error(String(e)));
    }
  };

  const refresh = (): Promise<void> => {
    if (running) {
      again = true;
      return running;
    }
    running = (async () => {
      do {
        again = false;
        await once();
      } while (again);
      running = null;
    })();
    return running;
  };
  return refresh;
}
