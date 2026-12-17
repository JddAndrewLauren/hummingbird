// The hummingbird-style header (#926), after client/web's shell header: the
// wordmark, the page title, a count of projects and models, and light/dark.
// Search and New join it in later slices.
import { Moon, Sun } from "lucide-react";
import { count } from "./format";
import type { Theme } from "./theme";

export interface HeaderProps {
  projects: number | null;
  models: number | null;
  theme: Theme;
  onTheme: () => void;
}

export function Header({ projects, models, theme, onTheme }: HeaderProps) {
  const next = theme === "dark" ? "light" : "dark";
  return (
    <header className="hb-header">
      <span className="wordmark">
        print <span>library</span>
      </span>
      <h1 className="hb-header-title">Projects</h1>
      {projects !== null && models !== null && (
        <span className="badge">
          {count(projects, "project")} · {count(models, "model")}
        </span>
      )}
      <button type="button" className="iconbtn" onClick={onTheme} title={`Switch to ${next}`} aria-label={`Switch to ${next}`}>
        {theme === "dark" ? <Sun size={18} aria-hidden /> : <Moon size={18} aria-hidden />}
      </button>
    </header>
  );
}
