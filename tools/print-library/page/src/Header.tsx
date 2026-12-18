// The hummingbird-style header (#926), after client/web's shell header: the
// wordmark, the page title, a count, and light/dark. Inside a project
// (#927) the title is the project's and the wordmark is a way back to the
// front page. Search (#928) sits on the right, where hummingbird puts it,
// and its card hangs from the button. New sits beside it: inside a project
// it adds a group or a wanted model (#929), on the front page it starts a
// project (#931). The print queue's button (#933) opens and closes the
// panel; closed, it shows how many are left to print. The commit control
// (#934, `CommitControl`) sits before search.
import type { ReactNode } from "react";
import { ChevronRight, Feather, Moon, Printer, Search, Sun } from "lucide-react";
import { SEARCH_TRIGGER_ID } from "./SearchCard";
import type { Theme } from "./theme";

export interface HeaderProps {
  /** The page's title: `Projects`, or the open project's. */
  title: string;
  /** What the badge counts, already worded; nothing while reading. */
  badge: string | null;
  homeHref: string;
  onHome: () => void;
  theme: Theme;
  onTheme: () => void;
  /** Opens the search card (#928); the `/` key does the same. */
  onSearch: () => void;
  /** Opens New (#929); absent, the button is not shown. */
  onNew?: () => void;
  /** The print queue's panel (#933): open or not, and what is left to print. */
  queue?: { open: boolean; left: number; onToggle: () => void };
  /** The commit control (#934). */
  commit?: ReactNode;
}

export function Header({ title, badge, homeHref, onHome, theme, onTheme, onSearch, onNew, queue, commit }: HeaderProps) {
  const next = theme === "dark" ? "light" : "dark";
  return (
    <header className="hb-header">
      <a
        className="wordmark"
        href={homeHref}
        title="All projects"
        onClick={(e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
          e.preventDefault();
          onHome();
        }}
      >
        print <span>library</span>
      </a>
      <h1 className="hb-header-title">{title}</h1>
      {badge !== null && <span className="badge">{badge}</span>}
      {commit}
      <button type="button" className="iconbtn" id={SEARCH_TRIGGER_ID} onClick={onSearch} title="Search ( / )" aria-label="Search">
        <Search size={18} aria-hidden />
      </button>
      {queue && (
        <button
          type="button"
          className="iconbtn qtoggle"
          data-queue-toggle
          onClick={queue.onToggle}
          aria-expanded={queue.open}
          title={queue.open ? "Close the print queue" : `Print queue: ${queue.left} to print`}
          aria-label={queue.open ? "Close the print queue" : `Open the print queue, ${queue.left} to print`}
        >
          {queue.open ? <ChevronRight size={18} aria-hidden /> : <Printer size={18} aria-hidden />}
          {!queue.open && queue.left > 0 && <b data-left>{queue.left}</b>}
        </button>
      )}
      {onNew && (
        <button type="button" className="btn primary" id="new-trigger" onClick={onNew} title="New (c)" aria-keyshortcuts="c">
          <Feather size={17} aria-hidden />
          New
        </button>
      )}
      <button type="button" className="iconbtn" onClick={onTheme} title={`Switch to ${next}`} aria-label={`Switch to ${next}`}>
        {theme === "dark" ? <Sun size={18} aria-hidden /> : <Moon size={18} aria-hidden />}
      </button>
    </header>
  );
}
