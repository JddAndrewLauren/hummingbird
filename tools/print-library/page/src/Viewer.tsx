// The viewer sheet (#927): a model drawn in 3D over the page, to orbit and
// zoom, its size in millimetres, "Add to queue" (#933), its files (size
// and age) as download links through the file route, and the project's sources beside it, those in the
// model's own folder first. Escape, the close button or a click on the
// scrim closes it; the page beneath never moved. A model with no STL shows
// the picture its 3MF carries, if any. Since #932 `actions` (the
// model's star and archive, and since #930 its Move) sit beside its name.
// Since #953 a project's model shows its needs (`needs`), and a write
// refused while the sheet is open says so in it (`notice`).
import { Box, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ago, bytes, dims } from "./format";
import { fileUrl, formatList, pictureUrl, previewRev, type Model, type Project } from "./library";
import { Picture } from "./Picture";
import { mountViewer, type Size } from "./preview";
import { QueueButton } from "./QueueButton";

export interface ViewerProps {
  model: Model;
  project: Project | null;
  now: number;
  onClose: () => void;
  /** What can be done to the model, beside its name (#932). */
  actions?: ReactNode;
  /** Its needs, edited in place (#953); absent for a loose model. */
  needs?: ReactNode;
  /** A write's outcome worth saying: the page's own notice is under the scrim. */
  notice?: string | null;
}

export function Viewer({ model, project, now, onClose, actions, needs, notice = null }: ViewerProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<Size | null>(null);
  const [error, setError] = useState<string | null>(null);

  const rev = previewRev(model);
  useEffect(() => {
    setSize(null);
    setError(null);
    if (!model.preview || !stageRef.current) return;
    return mountViewer(stageRef.current, model.preview, rev, setSize, setError);
  }, [model.preview, rev]);

  useEffect(() => {
    // Escape inside the Move picker closes the picker, not this.
    const key = (e: KeyboardEvent) => e.key === "Escape" && !document.querySelector(".move-card") && onClose();
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [onClose]);

  const sources = project
    ? [...project.sources].sort((a, b) => Number(dirOf(b.path) === model.folder) - Number(dirOf(a.path) === model.folder))
    : [];

  const picture = pictureUrl(model);
  const none = (
    <div>
      <Box size={28} aria-hidden />
      <p className="hb-meta">{formatList(model)} only — previews are drawn from STL</p>
    </div>
  );
  return (
    <div className="scrim" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="sheet" role="dialog" aria-modal="true" aria-label={model.name}>
        <div className="viewer" ref={stageRef} data-state={error ? "error" : size ? "drawn" : model.preview ? "loading" : "none"}>
          {model.preview ? (
            <>
              <span className="hb-meta dims" data-dims>
                {size ? dims(size) : error ? "" : "Drawing"}
              </span>
              {error ? (
                <p className="nopreview hb-meta">Could not draw it — {error}</p>
              ) : (
                <span className="hb-meta hint">Drag to orbit · scroll to zoom</span>
              )}
            </>
          ) : (
            <div className="nopreview">{picture ? <Picture src={picture} fallback={none} /> : none}</div>
          )}
        </div>
        <aside className="aside">
          <div className="aside-head">
            <h2>{model.name}</h2>
            {actions}
            <button type="button" className="iconbtn" onClick={onClose} title="Close" aria-label="Close">
              <X size={18} aria-hidden />
            </button>
          </div>
          {notice && (
            <p className="notice" role="status">
              {notice}
            </p>
          )}
          <div className="kv">
            <div className="r">
              <span className="muted">Project</span>
              <span>{project ? project.title : "None — a loose folder"}</span>
            </div>
            <div className="r">
              <span className="muted">Folder</span>
              <span className="path">{model.folder}</span>
            </div>
          </div>
          <QueueButton model={model} />
          {needs}
          <div className="sect">
            <span className="hb-meta">Files</span>
            <div className="kv">
              {model.formats.map((f) => (
                <div className="r" key={f.path}>
                  <a href={fileUrl(f.path)} download>
                    {f.ext.toUpperCase()}
                  </a>
                  <span className="hb-meta">
                    {bytes(f.size)} · {ago(f.modified, now)}
                  </span>
                </div>
              ))}
            </div>
          </div>
          {sources.length > 0 && (
            <div className="sect">
              <span className="hb-meta">Sources in this project</span>
              <div className="kv">
                {sources.map((s) => (
                  <div className="r" key={s.path}>
                    <span className="path">{s.path.slice(project!.path.length + 1)}</span>
                    <span className="hb-meta">{bytes(s.size)}</span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}

function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}
