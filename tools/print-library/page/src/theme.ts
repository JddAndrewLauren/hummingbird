// Light or dark: the design system switches on `[data-theme="dark"]` on the
// root element. The choice is kept in this browser; until one is made, the
// system's preference decides.
export type Theme = "light" | "dark";

const KEY = "print-library-theme";

export function initialTheme(): Theme {
  const kept = localStorage.getItem(KEY);
  if (kept === "light" || kept === "dark") return kept;
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function applyTheme(theme: Theme, keep: boolean): void {
  if (theme === "dark") document.documentElement.dataset.theme = "dark";
  else delete document.documentElement.dataset.theme;
  if (keep) localStorage.setItem(KEY, theme);
}
