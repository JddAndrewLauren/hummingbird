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

/** A print time to the minute: `45m`, `3h`, `14h 48m`; `~3h` when `rough`. */
export function printTime(seconds: number, rough = false): string {
  const minutes = Math.max(1, Math.round(seconds / 60));
  const [h, m] = [Math.floor(minutes / 60), minutes % 60];
  return `${rough ? "~" : ""}${[h && `${h}h`, m && `${m}m`].filter(Boolean).join(" ")}`;
}

/** A file size: `812 B`, `1.4 KB`, `12 MB`. */
export function bytes(n: number): string {
  if (n < 1000) return `${n} B`;
  const units = ["KB", "MB", "GB"];
  let v = n / 1000;
  let i = 0;
  while (v >= 1000 && i < units.length - 1) {
    v /= 1000;
    i += 1;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

/** A model's size from its bounding box, in millimetres: `20.0 × 40.0 × 8.0 mm`. */
export function dims(size: readonly [number, number, number]): string {
  return `${size.map((n) => n.toFixed(1)).join(" × ")} mm`;
}
