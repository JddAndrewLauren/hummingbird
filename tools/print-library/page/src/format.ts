// Small words for the cards, in the design system's register: counts are
// bare, time is relative and short (`today`, `3d ago`, `4mo ago`).

/** The write-up's sections as they grow, in the order the six ticks show. */
export const GROWTH = ["Goal", "Parts", "Research", "Models", "Log", "Next step"] as const;

export function count(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;
}

/** `changed` (Unix seconds) relative to `now` (milliseconds). */
export function ago(changed: number | null, now: number): string {
  if (changed === null) return "no history";
  const days = (now / 1000 - changed) / 86_400;
  if (days < 1) return "today";
  if (days < 60) return `${Math.floor(days)}d ago`;
  if (days < 730) return `${Math.floor(days / 30)}mo ago`;
  return `${Math.floor(days / 365)}y ago`;
}
