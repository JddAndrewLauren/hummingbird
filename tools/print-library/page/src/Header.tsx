// The hummingbird-style header (#926), after client/web's shell header: the
// wordmark, the page title, a count, and light/dark. Inside a project
// (#927) the title is the project's and the wordmark is a way back to the
// front page. New (#929) adds a group or a wanted model inside a project;
// on the front page it is not offered yet.
import { Feather, Moon, Sun } from "lucide-react";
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
  /** Opens New; absent, the button is not shown. */
  onNew?: () => void;
}

export function Header({ title, badge, homeHref, onHome, theme, onTheme, onNew }: HeaderProps) {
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
