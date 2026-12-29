// A model's thumbnail (#927): drawn from its STL by the one shared renderer
// in `preview.ts` once the card comes near the screen. A model with no STL
// says so, with the formats it does have, instead of a picture.
import { Box } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { formatList, previewRev, type Model } from "./library";
import { observeThumb, thumbnail } from "./preview";

export function Thumb({ model, more }: { model: Model; more?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const preview = model.preview;
  const rev = previewRev(model);
  useEffect(() => {
    if (!preview || !ref.current) return;
    let live = true;
    const undo = observeThumb(ref.current, () => {
      thumbnail(preview, rev).then((url) => live && setSrc(url));
    });
    return () => {
      live = false;
      undo();
    };
  }, [preview, rev]);

  if (!preview) {
    return (
      <div className="thumb" data-preview="none">
        <div className="none">
          <Box size={24} aria-hidden />
          <span className="hb-meta">
            {formatList(model)} only
            <br />
            no preview
          </span>
        </div>
      </div>
    );
  }
  return (
    <div className="thumb" ref={ref} data-preview={src ? "drawn" : "pending"}>
      {src && <img src={src} alt="" className="ready" />}
      {more !== undefined && more > 0 && <span className="more">+{more}</span>}
    </div>
  );
}
