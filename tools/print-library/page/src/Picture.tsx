// A picture the service reads out of a 3MF, or `fallback` where the file
// carries none (the route answers 404).
import { useEffect, useState, type ReactNode } from "react";

export function Picture({ src, fallback }: { src: string; fallback: ReactNode }) {
  const [state, setState] = useState<"loading" | "ready" | "none">("loading");
  useEffect(() => setState("loading"), [src]);
  if (state === "none") return <>{fallback}</>;
  return <img src={src} alt="" loading="lazy" className={state === "ready" ? "ready" : undefined} onLoad={() => setState("ready")} onError={() => setState("none")} />;
}
