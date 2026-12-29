// Drawing STL models (#927): thumbnails and the viewer. STL is the only
// format drawn (plan #924, out of scope: other previews).
//
// - **One renderer for every thumbnail.** WebGL contexts are scarce (a
//   browser keeps a dozen or so), so thumbnails never get one each: a single
//   offscreen renderer draws them one at a time, in a queue, and each is
//   kept as a PNG data URL. A thumbnail is only asked for when its card
//   comes near the screen (`observeThumb`), so a long page draws lazily.
// - **One live viewer**, made when the sheet opens and disposed of when it
//   closes (`mountViewer`), with orbit and zoom.
// - Each version of a file (`rev`, from `previewRev`) is fetched and parsed
//   once per page load (`geometry`); a re-export at the same path replaces
//   the old version. The size readout is its bounding box in the file's own units, which for a
//   print are millimetres.
//
// Only `geometry` is unit-tested: the rest needs WebGL. The rig's Agent UI Checks
// cover it.
import {
  DirectionalLight,
  HemisphereLight,
  MathUtils,
  Mesh,
  MeshStandardMaterial,
  PerspectiveCamera,
  Scene,
  Vector3,
  WebGLRenderer,
  type BufferGeometry,
} from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { STLLoader } from "three/examples/jsm/loaders/STLLoader.js";
import { fileUrl } from "./library";

/** The design system's plume-300: a neutral that reads on both themes. */
function modelColour(): string {
  return getComputedStyle(document.documentElement).getPropertyValue("--plume-300").trim() || "#bbb3b1";
}

export type Size = [number, number, number];

interface Parsed {
  geometry: BufferGeometry;
  size: Size;
}

/** What was made from one version of a file. */
interface Versioned<T> {
  rev: string;
  value: Promise<T>;
}

const parsed = new Map<string, Versioned<Parsed>>();

/** The STL at repo-relative `path`, parsed once per `rev`, centred, Y-up. */
export function geometry(path: string, rev: string): Promise<Parsed> {
  let p = parsed.get(path);
  if (p?.rev !== rev) {
    const value = fetch(fileUrl(path))
      .then((r) => {
        if (!r.ok) throw new Error(`the file route answered ${r.status}`);
        return r.arrayBuffer();
      })
      .then((buf) => {
        const g = new STLLoader().parse(buf);
        g.computeBoundingBox();
        const b = g.boundingBox!;
        const size: Size = [b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z];
        g.rotateX(-Math.PI / 2); // CAD is Z-up, three is Y-up
        g.center();
        g.computeVertexNormals();
        g.computeBoundingSphere();
        return { geometry: g, size };
      });
    p = { rev, value };
    parsed.set(path, p);
  }
  return p.value;
}

function stage(g: BufferGeometry): { scene: Scene; camera: PerspectiveCamera } {
  const scene = new Scene();
  scene.add(new Mesh(g, new MeshStandardMaterial({ color: modelColour(), roughness: 0.75, metalness: 0.05, flatShading: true })));
  scene.add(new HemisphereLight(0xffffff, 0x555049, 1.6));
  const key = new DirectionalLight(0xffffff, 1.8);
  key.position.set(2, 3, 2.5);
  scene.add(key);
  const camera = new PerspectiveCamera(28, 1, 0.1, 1e5);
  const r = Math.max(g.boundingSphere?.radius ?? 1, 1e-3);
  const distance = (r / Math.sin(MathUtils.degToRad(14))) * 1.04;
  camera.position.copy(new Vector3(1, 0.75, 1.15).normalize().multiplyScalar(distance));
  camera.lookAt(0, 0, 0);
  return { scene, camera };
}

// --- thumbnails: one renderer, one at a time -----------------------------
const THUMB_PX = 360;
let thumbRenderer: WebGLRenderer | null = null;
let queue: Promise<unknown> = Promise.resolve();
const thumbs = new Map<string, Versioned<string | null>>();

/** A PNG data URL of the STL at `path`; `null` when it could not be drawn. */
export function thumbnail(path: string, rev: string): Promise<string | null> {
  let t = thumbs.get(path);
  if (t?.rev !== rev) {
    const value = new Promise<string | null>((resolve) => {
      queue = queue.then(async () => {
        try {
          const { geometry: g } = await geometry(path, rev);
          thumbRenderer ??= new WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
          thumbRenderer.setSize(THUMB_PX, THUMB_PX, false);
          const { scene, camera } = stage(g);
          thumbRenderer.render(scene, camera);
          resolve(thumbRenderer.domElement.toDataURL("image/png"));
        } catch (e) {
          console.warn("print-library: thumbnail failed", path, e);
          resolve(null);
        }
      });
    });
    t = { rev, value };
    thumbs.set(path, t);
  }
  return t.value;
}

let observer: IntersectionObserver | null = null;
const waiting = new Map<Element, () => void>();

/** Calls `draw` once `el` comes within 300px of the screen. Returns an undo. */
export function observeThumb(el: Element, draw: () => void): () => void {
  observer ??= new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        observer!.unobserve(e.target);
        const go = waiting.get(e.target);
        waiting.delete(e.target);
        go?.();
      }
    },
    { rootMargin: "300px" },
  );
  waiting.set(el, draw);
  observer.observe(el);
  return () => {
    waiting.delete(el);
    observer?.unobserve(el);
  };
}

// --- the viewer -----------------------------------------------------------

/**
 * Draws the STL at `path` into `el` with orbit and zoom, and reports its
 * size. Returns the disposer; call it when the sheet closes.
 */
export function mountViewer(el: HTMLElement, path: string, rev: string, onSize: (size: Size) => void, onError: (message: string) => void): () => void {
  let dispose = () => {};
  let gone = false;
  geometry(path, rev).then(
    ({ geometry: g, size }) => {
      if (gone) return;
      const renderer = new WebGLRenderer({ antialias: true, alpha: true });
      renderer.setPixelRatio(devicePixelRatio);
      el.prepend(renderer.domElement);
      const { scene, camera } = stage(g);
      const controls = new OrbitControls(camera, renderer.domElement);
      const draw = () => renderer.render(scene, camera);
      const fit = () => {
        const w = Math.max(el.clientWidth, 1);
        const h = Math.max(el.clientHeight, 1);
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        draw();
      };
      controls.addEventListener("change", draw);
      const resize = new ResizeObserver(fit);
      resize.observe(el);
      fit();
      onSize(size);
      dispose = () => {
        resize.disconnect();
        controls.dispose();
        renderer.dispose();
        renderer.domElement.remove();
      };
    },
    (e: Error) => {
      if (!gone) onError(e.message);
    },
  );
  return () => {
    gone = true;
    dispose();
  };
}
