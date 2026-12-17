// PROTOTYPE — throwaway. See serve.py for the question this answers.
// One screen: a grid of projects, a tree inside each, a print queue beside
// them. Nothing here writes anywhere but this browser's localStorage.
import * as THREE from 'three';
import { STLLoader } from 'three/addons/loaders/STLLoader.js';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';

const STATUSES = ['idea', 'researching', 'designing', 'printing', 'done', 'shelved'];
const NEAREST_PRINT = ['printing', 'designing', 'researching', 'idea', 'done', 'shelved'];

const app = document.getElementById('app');
const S = {
  eproj: null, esort: 'status',                       // which project is open, and the grid's order
  enode: null, eexp: new Set(),                       // where you are in a project's tree
  qmini: false, qclosed: new Set(),                   // the queue panel and its groups
  recall: false, rq: '', adding: null,                // the two header popovers
  model: null, doc: null, docEdit: false,             // the two sheets: a model's viewer, a note
  editing: null,                                      // a block being edited as raw text ('next')
  showArch: false, moving: null,                      // archived things are hidden until asked for; the Move picker
};
let D;

// --- small helpers ------------------------------------------------------
const esc = s => String(s ?? '').replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const ic = (n, size = 16) => `<i data-lucide="${n}" style="width:${size}px;height:${size}px"></i>`;
const md = s => marked.parse(s || '');
const mdi = s => marked.parseInline(s || '');
const pill = st => `<span class="pill st-${esc(st || 'none')}">${esc(st || 'no status')}</span>`;
const size = b => b > 1e6 ? (b / 1e6).toFixed(1) + ' MB' : Math.max(1, Math.round(b / 1e3)) + ' KB';
const ago = t => { const d = (Date.now() / 1000 - t) / 86400; return d < 1 ? 'today' : d < 2 ? '1d ago' : d < 60 ? Math.floor(d) + 'd ago' : Math.floor(d / 30) + 'mo ago'; };
const count = (n, one, many) => `${n} ${n === 1 ? one : many || one + 's'}`;
const fmts = m => [...new Set(m.formats.map(f => f.ext))].join(' · ');
const thumb = (m, extra = '') => m.preview
  ? `<div class="thumb" ${extra}><img data-thumb="${esc(m.preview)}" alt=""></div>`
  : `<div class="thumb" ${extra}><div class="none">${ic('box', 24)}<span class="meta">${esc(fmts(m))} only<br>no preview</span></div></div>`;

// --- editing in place ----------------------------------------------------
// Titles, descriptions, tags, statuses, kinds, the next step and a note's
// text are all editable where they are shown. PROTOTYPE: nothing is written
// to the repo. Every change (and everything New adds) is one entry in a log
// kept in this browser's localStorage and replayed over the scan on load.
const EKEY = 'PROTOTYPE-edits-wipe-me';
let OPS = [];
const ed = (id, field, value) => `contenteditable="plaintext-only" spellcheck="false" data-edit="${field}" data-id="${esc(id)}" data-was="${esc(JSON.stringify(value))}"`;
const statusSel = (id, st, optional) => `<select class="pill st-${esc(st || 'none')} sel" data-edit="status" data-id="${esc(id)}" title="Status">
  ${optional ? `<option value="" ${st ? '' : 'selected'}>no status</option>` : ''}${STATUSES.map(x => `<option ${x === st ? 'selected' : ''}>${x}</option>`).join('')}</select>`;
function record(op) {
  const last = OPS[OPS.length - 1];
  if (op.op === 'edit' && last?.op === 'edit' && last.id === op.id && last.field === op.field) OPS[OPS.length - 1] = op; else OPS.push(op);
  localStorage.setItem(EKEY, JSON.stringify(OPS));
}
function commit(e) { const op = { op: 'edit', ...e }; applyEdit(op); record(op); }
function applyEdit({ id, field, value }) {
  if (id.startsWith('doc:')) return texts.set(id.slice(4), Promise.resolve(value));
  const n = D.nodes.get(id), m = D.byId.get(id);
  if (!n) { if (m) m[field] = value; return; }
  if (!n.parent) { // a project's own fields live on the project
    const p = n.project;
    if (field === 'name') p.title = n.name = value; else if (field === 'note') p.summary = value; else if (field === 'next') p.next_step = value; else p[field] = value;
    return;
  }
  n[field] = value;
  if (field === 'kind') n.state = value === 'iteration' ? n.state || 'current' : undefined;
  // One iteration is the current one: naming it supersedes its siblings.
  if (field === 'state' && value === 'current') for (const c of n.parent.children) if (c !== n && c.kind === 'iteration') c.state = 'superseded';
}
// --- star, archive, move ---------------------------------------------------
// A project, a group and a model each take all three (a project cannot be
// moved: it is the top). The flags are ordinary edits; a move is its own
// entry in the same log.
const own = x => (x.children && !x.parent ? x.project : x);        // a project's flags live on the project, not its root node
const is = (x, flag) => !!own(x)[flag];
const gone = x => is(x, 'archived') || !!(x.children ? x.parent && gone(x.parent) : x.node && gone(x.node)); // archived, or inside something archived
const alive = xs => xs.filter(x => !is(x, 'archived'));
const shown = xs => (S.showArch ? [...xs] : alive(xs));
const starFirst = (a, b) => is(b, 'starred') - is(a, 'starred');
const starMark = x => (is(x, 'starred') ? `<span class="st on" title="Starred">${ic('star', 13)}</span>` : '');
const lookup = id => D.nodes.get(id) || D.byId.get(id);
function acts(x, { move = true } = {}) {
  const star = is(x, 'starred'), arch = is(x, 'archived'), id = esc(x.id);
  return `<span class="acts ${star ? 'starred' : ''}">
    <button class="iconbtn sm star ${star ? 'on' : ''}" data-act="star" data-v="${id}" title="${star ? 'Unstar' : 'Star'}">${ic('star', 15)}</button>
    ${move ? `<button class="iconbtn sm" data-act="move" data-v="${id}" title="Move to…">${ic('folder-input', 15)}</button>` : ''}
    <button class="iconbtn sm" data-act="archive" data-v="${id}" title="${arch ? 'Unarchive' : 'Archive'}">${ic(arch ? 'archive-restore' : 'archive', 15)}</button></span>`;
}
// How many archived things showing them would reveal: on the front page, projects; inside a project, what is in it.
const archivedCount = p => (p === null ? 0 : [...D.nodes.values()].filter(n => n.parent && n.archived && (!p || n.project === p)).length + D.allModels.filter(m => m.archived && (!p || m.project === p)).length)
  + (p ? 0 : D.projects.filter(x => x.archived).length);
const archChip = p => { const n = archivedCount(p); return n || S.showArch ? `<button class="chip ${S.showArch ? 'on' : ''}" data-act="showarch" title="Show or hide what is archived">${ic('archive', 14)}Archived · ${n}</button>` : ''; };
function canMove(id, destId) {
  const x = lookup(id), dest = D.nodes.get(destId);
  if (!x || !dest || x === dest) return false;
  return x.children ? !!x.parent && x.parent !== dest && !pathOf(dest).includes(x) : x.node !== dest;
}
function applyMove({ id, dest: destId }) {
  if (!canMove(id, destId)) return;
  const x = lookup(id), dest = D.nodes.get(destId);
  if (x.children) {
    x.parent.children.splice(x.parent.children.indexOf(x), 1); dest.children.push(x); x.parent = dest;
    for (const [n] of descend(x)) { n.project = dest.project; for (const m of n.models) m.project = dest.project; }
  } else {
    if (x.node) x.node.models.splice(x.node.models.indexOf(x), 1);
    place(x, dest); x.project = dest.project;
  }
}
function move(id, dest) {
  if (!canMove(id, dest)) return;
  const op = { op: 'move', id, dest };
  applyMove(op); record(op); tally(); S.eexp.add(dest);
  if (S.enode === id) goNode(D.nodes.get(id)); // the page you are on moved; follow it
}
// The Move picker takes Recall's shape and Recall's slot: type to narrow, pick a place.
function moveRows() {
  const x = lookup(S.moving.id), q = S.moving.q.trim().toLowerCase();
  const order = [x.project, ...D.projects.filter(p => p !== x.project)].filter(Boolean);
  const ds = order.flatMap(p => descend(p.tree)).filter(([n]) => canMove(x.id, n.id) && (S.showArch || !gone(n)))
    .filter(([n]) => !q || pathOf(n).map(y => y.name).join(' ').toLowerCase().includes(q));
  if (!ds.length) return `<p class="R-empty muted">Nowhere matches.</p>`;
  return ds.slice(0, 60).map(([n, d]) => `<div class="R-row" data-act="moveto" data-v="${esc(n.id)}" style="padding-left:${10 + (q ? 0 : d * 18)}px">${ic(glyphOf(n), 16)}<span class="t">${esc(n.name)}</span>
    <span class="meta s">${esc(n.parent ? (q ? pathOf(n.parent).map(y => y.name).join(' › ') : '') : 'project')}</span>${n.parent ? `<span class="tag">${esc(n.kind)}</span>` : ''}</div>`).join('')
    + (ds.length > 60 ? `<p class="R-empty meta">${ds.length - 60} more — type to narrow</p>` : '');
}
function moveE() {
  const x = lookup(S.moving.id), from = x.children ? x.parent : x.node;
  return `<div class="scrim pops" data-act="popclose"><div class="pop card" id="move-pop" data-stop>
    <label class="search big">${ic('folder-input', 18)}<input id="mq" placeholder="Move “${esc(x.name)}” to…" value="${esc(S.moving.q)}" autocomplete="off"></label>
    <span class="meta">Now in ${esc(from ? pathOf(from).map(y => y.name).join(' › ') : 'no group')}</span>
    <div id="move-results">${moveRows()}</div></div></div>`;
}

function replay() {
  try { OPS = JSON.parse(localStorage.getItem(EKEY) || '[]'); } catch { OPS = []; }
  for (const op of OPS) { try { op.op === 'add' ? addThing(op) : op.op === 'move' ? applyMove(op) : applyEdit(op); } catch (e) { console.warn('skipped a stored change', op, e); } }
  tally();
}

function prep() {
  D.allModels = [];
  for (const p of D.projects) {
    for (const m of p.models) D.allModels.push({ ...m, project: p, unit: p });
    for (const part of p.parts) for (const m of part.unit?.models || []) D.allModels.push({ ...m, project: p, part, unit: part.unit });
    p.modelCount = p.models.length + p.parts.reduce((n, x) => n + (x.unit?.models.length || 0), 0);
  }
  for (const u of D.models) for (const m of u.models) D.allModels.push({ ...m, project: null, unit: u });
  D.allModels.sort((a, b) => !!b.preview - !!a.preview || a.name.localeCompare(b.name));
  D.docs = new Map();
  for (const p of D.projects) {
    D.docs.set(p.readme, { title: p.title, unit: p, project: p });
    for (const part of p.parts) if (part.unit?.readme) D.docs.set(part.unit.readme, { title: part.name, unit: part.unit, project: p, part });
  }
  for (const u of D.models) if (u.readme) D.docs.set(u.readme, { title: u.title, unit: u });
  for (const n of D.notes) D.docs.set(n.path, { title: n.title, note: n });
  for (const p of D.projects) {
    const mine = D.allModels.filter(m => m.project === p);
    p.counts = { models: mine.length, parts: p.parts.length, log: p.log.length, links: p.links.length,
      sources: [p, ...p.parts.map(x => x.unit).filter(Boolean)].flatMap(u => u.files).filter(f => f.kind === 'source').length };
    p.weight = mine.length + p.parts.length * 2 + p.log.length + p.words / 100;
  }
  const units = new Map();
  for (const m of D.allModels) { units.has(m.unit) || units.set(m.unit, []); units.get(m.unit).push(m); }
  for (const ms of units.values()) { const keys = nameKeys(ms.map(m => m.name)); for (const m of ms) Object.assign(m, keys.get(m.name)); }
  D.byId = new Map(D.allModels.map(m => [m.id, m]));
  buildTrees();
  D.withFiles = D.origins.filter(o => D.allModels.some(m => m.formats.some(f => f.origin === o)));
}

// --- grouping inside a project: guessed from file names, nothing records it
// `jar-box-slim-120ml-with-jar` is family `jar-box-slim`, variant
// `120ml`: the family is what comes before the first token with a digit,
// the variant is the digit run. A name with no digits takes the longest
// prefix it shares with a sibling as its family and a shared last token as
// its variant (`alpha-inlay`: family `alpha`, variant `inlay`).
const hasDigit = t => /\d/.test(t);
function nameKeys(names) {
  const out = new Map();
  for (const n of names) {
    const t = n.split('-'), d = t.findIndex(hasDigit);
    let fam = '', vari = '';
    if (d >= 0) {
      let e = t.length; while (e > d && !hasDigit(t[e - 1])) e--;
      fam = t.slice(0, d).join('-'); vari = t.slice(d, e).join('-');
    } else {
      for (let k = t.length; k >= 1 && !fam; k--) { const pre = t.slice(0, k).join('-'); if (names.some(o => o !== n && (o === pre || o.startsWith(pre + '-')))) fam = pre; }
      const last = t[t.length - 1];
      if (t.length > 1 && names.some(o => o !== n && o.endsWith('-' + last))) vari = last;
    }
    out.set(n, { fam, vari });
  }
  return out;
}
// Groups of one fold into "Other"; if nothing groups at all, the list stays flat.
function subgroups(items, mode, model = x => x) {
  if (mode === 'flat') return [['', items]];
  const by = new Map();
  for (const it of items) { const k = (mode === 'variant' ? model(it).vari : model(it).fam) || ''; by.has(k) || by.set(k, []); by.get(k).push(it); }
  const out = [], other = [];
  for (const [k, its] of by) (k && its.length > 1) ? out.push([k, its]) : other.push(...its);
  out.sort((a, b) => a[0].localeCompare(b[0], undefined, { numeric: true }));
  if (other.length) out.push([out.length ? 'Other' : '', other]);
  return out;
}

// --- 3D: one shared renderer for thumbnails, one live viewer ------------
const loader = new STLLoader();
const MODEL_COLOUR = 0xbbb3b1; // plume-300: a neutral that reads on both themes
const geoms = new Map();
async function geometry(url) {
  if (!geoms.has(url)) {
    geoms.set(url, fetch(url).then(r => r.arrayBuffer()).then(buf => {
      const g = loader.parse(buf);
      g.computeBoundingBox();
      const b = g.boundingBox, dims = [b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z];
      g.rotateX(-Math.PI / 2); // CAD is Z-up, three is Y-up
      g.center(); g.computeVertexNormals(); g.computeBoundingSphere();
      return { g, dims };
    }));
  }
  return geoms.get(url);
}
function stage(g) {
  const scene = new THREE.Scene();
  scene.add(new THREE.Mesh(g, new THREE.MeshStandardMaterial({ color: MODEL_COLOUR, roughness: .75, metalness: .05, flatShading: true })));
  scene.add(new THREE.HemisphereLight(0xffffff, 0x555049, 1.6));
  const key = new THREE.DirectionalLight(0xffffff, 1.8); key.position.set(2, 3, 2.5); scene.add(key);
  const cam = new THREE.PerspectiveCamera(28, 1, .1, 1e5);
  const r = g.boundingSphere.radius;
  cam.position.copy(new THREE.Vector3(1, .75, 1.15).normalize().multiplyScalar(r / Math.sin(THREE.MathUtils.degToRad(14)) * 1.04));
  cam.lookAt(0, 0, 0);
  return { scene, cam };
}
let thumbR, chain = Promise.resolve();
const thumbs = new Map();
function thumbnail(url) {
  if (!thumbs.has(url)) {
    thumbs.set(url, new Promise(resolve => {
      chain = chain.then(async () => {
        try {
          const { g } = await geometry(url);
          thumbR ||= new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
          thumbR.setSize(360, 360, false);
          const { scene, cam } = stage(g);
          thumbR.render(scene, cam);
          resolve(thumbR.domElement.toDataURL('image/png'));
        } catch (e) { console.warn('thumbnail failed', url, e); resolve(null); }
      });
    }));
  }
  return thumbs.get(url);
}
const seen = new IntersectionObserver(entries => {
  for (const e of entries) if (e.isIntersecting) {
    seen.unobserve(e.target);
    thumbnail(e.target.dataset.thumb).then(src => { if (src) { e.target.src = src; e.target.classList.add('ready'); } });
  }
}, { rootMargin: '300px' });

let live;
async function mountViewer(el) {
  live?.(); live = null;
  if (!el?.dataset.url) return;
  const { g, dims } = await geometry(el.dataset.url);
  if (!el.isConnected) return;
  const r = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  r.setPixelRatio(devicePixelRatio);
  el.prepend(r.domElement);
  const { scene, cam } = stage(g);
  const controls = new OrbitControls(cam, r.domElement);
  const draw = () => r.render(scene, cam);
  const fit = () => { r.setSize(el.clientWidth, el.clientHeight, false); cam.aspect = el.clientWidth / el.clientHeight; cam.updateProjectionMatrix(); draw(); };
  controls.addEventListener('change', draw);
  const ro = new ResizeObserver(fit); ro.observe(el);
  fit();
  const d = el.querySelector('.dims');
  if (d) d.textContent = dims.map(n => n.toFixed(1)).join(' × ') + ' mm';
  live = () => { ro.disconnect(); controls.dispose(); r.dispose(); r.domElement.remove(); };
}

// --- the two sheets: a model's 3D viewer, and a note to read -------------
function viewerSheet(m) {
  const sources = m.unit.files.filter(f => f.kind === 'source');
  return `<div class="scrim" data-act="close"><div class="A-sheet" data-stop>
    <div class="viewer" id="viewer" ${m.preview ? `data-url="${esc(m.preview)}"` : ''}>
      ${m.preview ? `<span class="meta dims"></span><span class="meta hint">Drag to orbit · scroll to zoom</span>`
        : `<div class="nopreview"><div>${ic('box', 28)}<p class="meta" style="margin-top:8px">${esc(fmts(m))} only — this prototype previews STL</p></div></div>`}
    </div>
    <div class="A-aside">
      <div style="display:flex;gap:8px;align-items:flex-start"><h2 style="flex:1" class="ed" ${ed(m.id, 'name', m.name)}>${esc(m.name)}</h2>${acts(m)}<button class="iconbtn" data-act="close" title="Close">${ic('x', 18)}</button></div>
      <p class="muted ed" ${ed(m.id, 'note', m.note || '')} data-ph="Add a note">${esc(m.note || '')}</p>
      <div class="kv">
        ${m.project ? `<div class="r"><span class="muted">Project</span><a href="#" data-act="eopen" data-v="${esc(m.project.id)}">${esc(m.project.title)}</a></div>` : ''}
        ${m.node?.parent ? `<div class="r"><span class="muted">In</span><a href="#" data-act="enode" data-v="${esc(m.node.id)}" style="text-align:right">${esc(pathOf(m.node).slice(1).map(x => x.name).join(' › '))}</a></div>`
          : m.part ? `<div class="r"><span class="muted">Part</span><span>${esc(m.part.name)}</span></div>` : ''}
        <div class="r"><span class="muted">Status</span>${pill(m.part ? m.part.status : m.unit.status)}</div>
      </div>
      <div class="sect"><span class="meta">Files on disk</span><div class="kv">
        ${m.formats.map(f => `<div class="r"><a href="/file/${esc(f.origin)}/${esc(f.path)}" download>${esc(f.ext.toUpperCase())}</a><span class="meta">${size(f.size)} · ${ago(f.mtime)} · ${esc(f.origin)}</span></div>`).join('')}
      </div></div>
      ${sources.length ? `<div class="sect"><span class="meta">Source in this folder</span><div class="kv">
        ${sources.map(f => `<div class="r"><span>${esc(f.name)}</span><span class="meta">${size(f.size)}</span></div>`).join('')}</div></div>` : ''}
      <div class="sect"><span class="meta">Stubs — not wired</span><div class="stubs">
        <button class="btn" disabled>${ic('layers')}Open in slicer</button><button class="btn" disabled>${ic('folder-open')}Reveal in Finder</button>
</div></div>
      ${printable(m) ? `<div class="sect"><span class="meta">Print queue</span><div class="stubs">${queueBtn(m)}</div></div>` : ''}
    </div></div></div>`;
}

const texts = new Map();
const text = path => { texts.has(path) || texts.set(path, fetch('/file/main/' + path).then(r => r.text())); return texts.get(path); };
const docSheet = () => `<div class="scrim" data-act="close"><div class="doc-sheet" data-stop>
  <header><span class="meta">${esc(S.doc)}</span><span style="display:flex;gap:8px;align-items:center"><button class="btn sm" data-act="docedit">${ic(S.docEdit ? 'check' : 'pencil', 14)}${S.docEdit ? 'Done' : 'Edit'}</button>
    <button class="iconbtn" data-act="close" title="Close">${ic('x', 18)}</button></span></header>
  ${S.docEdit ? `<textarea class="edarea doc" id="docraw" data-edit="text" data-id="doc:${esc(S.doc)}" spellcheck="false"></textarea>` : `<div class="prose" id="doc"></div>`}</div></div>`;
async function fillDoc() {
  const el = document.getElementById('doc'), area = document.getElementById('docraw');
  if (!el && !area) return;
  const path = S.doc, raw = await text(path);
  if (S.doc !== path) return;
  if (area) { if (area.isConnected) { if (!area.dataset.kept) area.value = raw; area.dataset.was = JSON.stringify(raw.trim()); } return; }
  if (!el.isConnected) return;
  el.innerHTML = md(raw.replace(/^---\n[\s\S]*?\n---\n?/, ''));
  const base = new URL('/' + path, location.origin);
  for (const a of el.querySelectorAll('a[href]')) {
    const href = a.getAttribute('href');
    if (/^(https?:|#|mailto:)/.test(href)) { if (href.startsWith('http')) a.target = '_blank'; continue; }
    const rel = decodeURIComponent(new URL(href, base).pathname.slice(1));
    if (D.docs.has(rel)) { a.dataset.act = 'doc'; a.dataset.v = rel; a.href = '#'; }
    else { a.href = '/file/main/' + rel; a.target = '_blank'; }
  }
  for (const img of el.querySelectorAll('img[src]')) {
    const src = img.getAttribute('src');
    if (!/^https?:/.test(src)) img.src = '/file/main/' + new URL(src, base).pathname.slice(1);
  }
}

// --- trees: arbitrary nesting inside a project ---------------------------
// A node is a group of any depth. Its `kind` says how it relates to its
// siblings: designs and variations are alternatives, parts are printed
// together, iterations are a sequence where the latest replaces the rest, a
// plain group is just a folder. PROTOTYPE: nothing in the repo records this.
// Two projects get a hand-written sample tree sorted from their file names;
// every other project falls back to groups guessed from names. The names in
// this committed copy are made up: the sample written against the real
// notebook was never committed.
const KINDS = {
  design: ['shapes', 'design', 'designs', 'alternative takes on the whole thing'],
  part: ['puzzle', 'part', 'parts', 'printed together'],
  variation: ['split', 'variation', 'variations', 'pick the one that fits'],
  iteration: ['history', 'iteration', 'iterations', 'the latest replaces the earlier'],
  group: ['folder', 'group', 'groups', ''],
};
const KIND_ORDER = ['design', 'part', 'variation', 'iteration', 'group'];
const glyphOf = n => n.kind === 'root' ? 'folder-kanban' : KINDS[n.kind][0];
function mk(parent, spec) {
  const s = typeof spec === 'string' ? { name: spec } : spec;
  let n = parent.children.find(c => c.name === s.name);
  if (!n) { let id = parent.id + ' › ' + s.name; while (D.nodes.has(id)) id += '′'; // a renamed group keeps its id, so a new one may not take it
    n = { kind: 'group', children: [], models: [], all: [], ...s, id, parent, project: parent.project }; parent.children.push(n); D.nodes.set(n.id, n); }
  return n;
}
const at = (root, path) => path.reduce(mk, root);
const place = (m, node) => { node.models.push(m); m.node = node; };
const pathOf = n => { const out = []; for (let x = n; x; x = x.parent) out.unshift(x); return out; };
const superseded = n => pathOf(n).some(x => x.state === 'superseded');
const design = (name, note) => ({ name, kind: 'design', note });
const part = name => ({ name, kind: 'part' });
const vari = name => ({ name, kind: 'variation' });
const iter = (name, state) => ({ name, kind: 'iteration', state });
const sizeName = s => s.replace(/ml/, ' ml').replace(/-/g, ' ');
function samplePath(n) {
  const JB = design('Jar box', 'Stackable boxes, one open-ended box per jar.'), DI = design('Drawer insert'), WR = design('Wall rail');
  const SH = { name: 'Shared', kind: 'group', note: 'Used by more than one design.' }, BOX = part('Box');
  let m;
  if ((m = n.match(/^jar-box-slim-(.+?)(-with-jar)?$/))) return [JB, BOX, vari('Slim'), vari(sizeName(m[1]))];
  if (n === 'jar-box-120ml-flat-with-jar') return [JB, BOX, vari('Standard'), vari('120 ml'), iter('1 · flat lid', 'superseded')];
  if (/^jar-box-120ml(-with-jar)?$/.test(n)) return [JB, BOX, vari('Standard'), vari('120 ml'), iter('2 · snap lid', 'current')];
  if ((m = n.match(/^jar-box-(.+?)(-with-jar)?$/))) return [JB, BOX, vari('Standard'), vari(sizeName(m[1]))];
  if (/^side-by-side-/.test(n)) return [JB];
  if ((m = n.match(/^drawer-insert-(.+)$/))) return [DI, part('Insert'), vari(sizeName(m[1]))];
  if (n === 'drawer-insert') return [DI, part('Insert')];
  if ((m = n.match(/^(rail|joiner)-(\d+)-/))) return [WR, part(m[1] === 'rail' ? 'Rail' : 'Joiner'), vari(m[2] + ' mm')];
  if (/^foot-/.test(n)) return [WR, part('Foot')];
  if (/-trial$/.test(n)) return [WR, { name: 'Trials', kind: 'group' }];
  if (/^(wall-rail|filled)$/.test(n)) return [WR];
  if ((m = n.match(/^jar-(.+)$/))) return [SH, 'Jar solids'];
  if (/^drawer-layout/.test(n)) return [SH, 'Drawer layouts'];
  if (/^\d/.test(n)) return [WR, part('Clip'), vari(sizeName(n))];
  return [SH, 'Other'];
}
function badgePath(n) {
  const who = n.startsWith('alpha') ? 'Alpha' : n.startsWith('bravo') ? 'Bravo' : n.startsWith('desk-badge') ? 'Charlie' : null;
  return who ? [vari(who)] : [{ name: 'Fit trials', kind: 'group' }];
}
function autoPlace(ms, node) { for (const [label, gs] of subgroups(ms, 'family')) for (const m of gs) place(m, label && label !== 'Other' ? mk(node, label) : node); }
function buildTrees() {
  D.nodes = new Map();
  for (const p of D.projects) {
    const root = p.tree = { id: p.id, name: p.title, kind: 'root', children: [], models: [], all: [], parent: null, project: p };
    D.nodes.set(root.id, root);
    const mine = D.allModels.filter(m => m.project === p);
    if (p.id === 'projects/spice-rack') { for (const m of mine) place(m, at(root, samplePath(m.name))); continue; }
    for (const x of p.parts) {
      const pn = mk(root, { name: x.name, kind: 'part', status: x.status, note: Object.values(x.fields).join(' · ') });
      const ms = mine.filter(m => m.part === x);
      if (/badge/i.test(x.name)) for (const m of ms) place(m, at(pn, badgePath(m.name))); else autoPlace(ms, pn);
    }
    autoPlace(mine.filter(m => !m.part), root);
  }
  tally();
}
function tally() {
  // Counts are of what is live: an archived group still knows what it holds, its parent does not count it.
  const walk = n => { const below = n.children.map(c => [c, walk(c)]); return (n.all = [...alive(n.models), ...below.filter(([c]) => !c.archived).flatMap(([, all]) => all)]); };
  for (const p of D.projects) { walk(p.tree); p.modelCount = p.tree.all.length; p.groupCount = [...D.nodes.values()].filter(n => n.project === p && n.parent && !gone(n)).length; }
}
const descend = (n, depth = 0) => [[n, depth], ...n.children.flatMap(c => descend(c, depth + 1))];
function goNode(n) { S.eproj = n.project.id; S.enode = n.parent ? n.id : null; for (const x of pathOf(n)) S.eexp.add(x.id); }

// --- the print queue ---------------------------------------------------- --------------------------
// The only thing kept between loads, and only in this browser.
const QKEY = 'PROTOTYPE-print-queue-wipe-me';
const QSTATES = ['queued', 'printing', 'printed'];
const QORDER = ['printing', 'queued', 'printed']; // what is on the printer leads its group
let Q = [];
const printable = m => m.formats.some(f => f.ext === 'stl' || f.ext === '3mf');
const saveQ = () => localStorage.setItem(QKEY, JSON.stringify(Q));
function loadQ() {
  const raw = localStorage.getItem(QKEY);
  if (raw) { Q = JSON.parse(raw).filter(q => D.byId.has(q.id)); return; }
  seedQ();
}
function seedQ() {
  const want = [['jar-box-120ml', 1, 'printing'], ['jar-box-60ml', 1, 'queued'], ['jar-box-30ml', 1, 'queued'], ['rail-200-00', 2, 'queued'],
    ['desk-badge-plate', 2, 'queued'], ['desk-badge-inlay', 2, 'queued'], ['spacer', 1, 'printed']];
  Q = want.map(([name, qty, state]) => { const m = D.allModels.find(x => x.name === name && printable(x)); return m && { id: m.id, qty, state }; }).filter(Boolean);
  saveQ();
}
const inQ = m => Q.find(q => q.id === m.id);
const toPrint = ms => Q.filter(q => q.state !== 'printed' && ms.includes(D.byId.get(q.id))).reduce((n, q) => n + q.qty, 0);
const queueBtn = m => { const q = inQ(m); return `<button class="btn ${q ? 'queued' : ''}" data-act="qadd" data-v="${esc(m.id)}">${ic(q ? 'check' : 'plus', 15)}${q ? `In the queue · ${q.qty}` : 'Add to queue'}</button>`; };
function queuePanel() {
  const groups = new Map();
  for (const q of Q) { const m = D.byId.get(q.id), owner = m.project || m.unit; groups.has(owner) || groups.set(owner, []); groups.get(owner).push({ q, m }); }
  const left = Q.filter(q => q.state !== 'printed').reduce((n, q) => n + q.qty, 0);
  const where = m => m.node ? pathOf(m.node).slice(1) : [];
  const row = ({ q, m }) => `
      <div class="Q-row ${q.state}">
        ${thumb(m, `data-act="model" data-v="${esc(m.id)}"`)}
        <span class="n">${esc(m.name)}</span>
        <span class="meta sub" title="${esc(where(m).map(x => x.name).join(' › '))}">${esc(where(m).slice(1).map(x => x.name).join(' › ') || fmts(m))}</span>
        <div class="qty"><button data-act="qqty" data-v="${esc(q.id)}" data-d="-1" title="One fewer">${ic('minus', 13)}</button><b>${q.qty}</b><button data-act="qqty" data-v="${esc(q.id)}" data-d="1" title="One more">${ic('plus', 13)}</button></div>
        <button class="pill qs-${q.state}" data-act="qstate" data-v="${esc(q.id)}" title="Queued, printing, printed">${q.state}</button>
        <button class="iconbtn sm" data-act="qdel" data-v="${esc(q.id)}" title="Remove">${ic('x', 14)}</button>
      </div>`;
  const byState = (a, b) => QORDER.indexOf(a.q.state) - QORDER.indexOf(b.q.state);
  return `<aside class="E-queue" data-scroll="queue">
    <header><h2>Print queue</h2><span class="meta">${left} to print · ${count(groups.size, 'project')}</span></header>
    ${[...groups].map(([owner, rows]) => { const closed = S.qclosed.has(owner.id);
      const subs = new Map(); for (const r of rows) { const k = where(r.m)[0]; subs.has(k) || subs.set(k, []); subs.get(k).push(r); }
      return `<section class="Q-group">
      <header><button class="iconbtn sm" data-act="qgroup" data-v="${esc(owner.id)}" title="${closed ? 'Expand' : 'Collapse'}">${ic(closed ? 'chevron-right' : 'chevron-down', 16)}</button>
        <a href="#" data-act="eopen" data-v="${esc(owner.kind === 'project' ? owner.id : '')}">${esc(owner.title)}</a>${pill(owner.status)}
        <span class="meta">${QORDER.filter(s => rows.some(r => r.q.state === s)).map(s => rows.filter(r => r.q.state === s).reduce((n, r) => n + r.q.qty, 0) + ' ' + s).join(' · ')}</span></header>
      ${closed ? '' : [...subs].map(([node, rs]) =>
        (node ? `<a href="#" class="Q-sub meta" data-act="enode" data-v="${esc(node.id)}">${ic(glyphOf(node), 13)}${esc(node.name)} · ${rs.reduce((n, r) => n + r.q.qty, 0)}</a>` : '') + rs.sort(byState).map(row).join('')).join('')}
    </section>`; }).join('') || `<p class="muted" style="font:var(--type-body-sm)">Nothing queued. Open a project and add a model.</p>`}
    <footer><button class="btn" data-act="qclear" ${Q.some(q => q.state === 'printed') ? '' : 'disabled'}>Clear printed</button><button class="btn" data-act="qseed">Reset to the sample</button>
      <p class="meta">Prototype: the queue is kept in this browser only. Nothing in the repo records one yet.</p></footer>
  </aside>`;
}

// --- the screen: hummingbird's header over a grid of projects -----------
// Borrowed from client/web/src/shell: the header with the title on the left
// and Search / panel toggle / New on the right, the two popovers that hang
// under their buttons, and the `c` and `/` hotkeys. No nav rail: this is the
// only screen, so a model opens its viewer over it.
const GROWTH = ['Goal', 'Parts', 'Research', 'Models', 'Log', 'Next step']; // the README's own growth order
const mosaic = ms => { const prev = ms.filter(m => m.preview); return prev.length ? `<div class="E-mosaic">${prev.slice(0, 4).map((m, i) => i === 3 && ms.length > 4
  ? `<div class="thumb more"><img data-thumb="${esc(m.preview)}" alt=""><span>+${ms.length - 3}</span></div>` : thumb(m)).join('')}</div>` : ''; };
function view() {
  const p = D.projects.find(x => x.id === S.eproj), node = p && (D.nodes.get(S.enode) || p.tree);
  const left = Q.filter(q => q.state !== 'printed').reduce((n, q) => n + q.qty, 0);
  return `<div class="E ${S.qmini ? 'qshut' : ''}">
    <div class="E-col">
      <header class="hb-header"><a href="#" class="wordmark" data-act="eopen" data-v="">print <span>library</span></a><h1 class="hb-header-title">${esc(p ? p.title : 'Projects')}</h1>
        <span class="badge">${p ? count(p.groupCount, 'group') + ' · ' + count(p.modelCount, 'model') : count(alive(D.projects).length, 'project') + ' · ' + count(D.allModels.filter(m => !gone(m)).length, 'model')}</span>
        <button class="iconbtn" data-act="theme" title="Light / dark">${ic(document.documentElement.dataset.theme === 'dark' ? 'sun' : 'moon', 18)}</button>
        <button class="iconbtn" id="recall-trigger" data-act="recall" title="Search everything  ( / )">${ic('search', 18)}</button>
        <button class="iconbtn qtoggle" data-act="qpanel" title="Print queue" aria-expanded="${!S.qmini}">${ic(S.qmini ? 'printer' : 'chevron-right', 18)}${S.qmini && left ? `<b>${left}</b>` : ''}</button>
        <button class="btn primary" id="new-trigger" data-act="new" title="New  ( c )">${ic('feather', 17)}New</button></header>
      <main class="E-main" data-scroll="main">${p ? insideE(p, node) : shelfE()}
        ${OPS.length ? `<p class="E-foot meta">Prototype: ${count(OPS.length, 'change')} kept in this browser only, not written to the repo. <a href="#" data-act="ediscard">Discard them</a></p>` : ''}</main></div>
    ${S.qmini ? '' : queuePanel()}${S.recall ? recallE() : ''}${S.adding ? newE(p) : ''}${S.moving ? moveE() : ''}${S.model && D.byId.has(S.model) ? viewerSheet(D.byId.get(S.model)) : ''}${S.doc ? docSheet() : ''}</div>`;
}
function shelfE() {
  const by = (S.esort === 'size' ? (a, b) => b.weight - a.weight : S.esort === 'recent' ? (a, b) => b.changed - a.changed
    : (a, b) => NEAREST_PRINT.indexOf(a.status || 'idea') - NEAREST_PRINT.indexOf(b.status || 'idea') || b.weight - a.weight);
  const ps = shown(D.projects).sort((a, b) => starFirst(a, b) || by(a, b));
  const stars = [...[...D.nodes.values()].filter(n => n.parent && n.starred), ...D.allModels.filter(m => m.starred)].filter(x => S.showArch || !gone(x));
  return `
    <div class="E-bar"><span class="meta">Order</span>
      <button class="chip ${S.esort === 'status' ? 'on' : ''}" data-act="esort" data-v="status">Nearest the printer</button>
      <button class="chip ${S.esort === 'size' ? 'on' : ''}" data-act="esort" data-v="size">Most in it</button>
      <button class="chip ${S.esort === 'recent' ? 'on' : ''}" data-act="esort" data-v="recent">Recent</button><span style="flex:1"></span>${archChip(null)}</div>
    ${stars.length ? `<div class="E-bar"><span class="meta">Starred</span>${stars.map(x => `<button class="chip" data-act="${x.children ? 'enode' : 'model'}" data-v="${esc(x.id)}"
      title="${esc(pathOf(x.children ? x : x.node || { name: '' }).map(y => y.name).join(' › '))}">${ic(x.children ? glyphOf(x) : 'box', 14)}${esc(x.name)}<span class="meta">${esc(x.project?.title || '')}</span></button>`).join('')}</div>` : ''}
    <div class="E-grid">${ps.map(p => { const c = p.counts, mine = p.tree.all;
      const have = GROWTH.filter(g => p.sections.includes(g)).length, queued = toPrint(mine);
      const stats = [['box', mine.length, 'model'], ['folder-tree', p.groupCount, 'group'], ['file-code', c.sources, 'source'], ['scroll-text', c.log, 'log entry', 'log entries'], ['link', c.links, 'link']].filter(s => s[1]);
      return `<article class="card interactive E-card ${p.archived ? 'arch' : ''}" data-act="eopen" data-v="${esc(p.id)}">
        ${acts(p, { move: false })}${mosaic(mine)}
        <div class="body">
          <div class="head"><h3>${starMark(p)}${esc(p.title)}</h3>${p.archived ? '<span class="tag">archived</span>' : ''}${pill(p.status)}</div>
          ${p.summary ? `<p class="clamp2">${esc(p.summary)}</p>` : ''}
          ${stats.length ? `<div class="E-stats">${stats.map(([i, n, one, many]) => `<span title="${esc(count(n, one, many))}">${ic(i, 14)}<b>${n}</b> ${esc(n === 1 ? one : many || one + 's')}</span>`).join('')}</div>` : ''}
          <div class="E-depth" title="${esc(GROWTH.map(g => (p.sections.includes(g) ? '● ' : '○ ') + g).join('   '))}">
            <div class="ticks">${GROWTH.map(g => `<i class="${p.sections.includes(g) ? 'on' : ''}"></i>`).join('')}</div>
            <span class="meta">${p.isNew ? 'Just added — not written to the repo' : (have ? `${have} of ${GROWTH.length} sections` : 'A seed — the README only') + ' · ' + p.words.toLocaleString() + ' words'} · changed ${ago(p.changed)}</span></div>
          ${queued ? `<span class="E-inq">${ic('printer', 14)}${queued} in the queue</span>` : ''}
        </div></article>`; }).join('')}</div>`;
}
function modelCard(m) {
  return `<div class="card E-model ${m.archived ? 'arch' : ''}" draggable="true" data-drag="${esc(m.id)}">
    ${acts(m)}${m.stub ? `<div class="thumb"><div class="none">${ic('file-plus-2', 24)}<span class="meta">no file yet</span></div></div>` : thumb(m, `data-act="model" data-v="${esc(m.id)}" style="cursor:pointer"`)}
    <div class="info"><div class="name">${starMark(m)}${esc(m.name)}${m.archived ? ' <span class="tag">archived</span>' : ''}</div><div class="meta">${m.stub ? (m.url ? esc(m.url.replace(/^https?:\/\//, '')) : 'Own design') : esc(fmts(m))}</div>
      ${printable(m) ? queueBtn(m) : `<span class="meta">${m.stub ? 'Just added' : 'Not printable as it is'}</span>`}</div></div>`;
}
function nodeCard(n) {
  const kids = KIND_ORDER.filter(k => alive(n.children).some(c => c.kind === k)).map(k => { const c = alive(n.children).filter(x => x.kind === k).length; return c + ' ' + KINDS[k][c === 1 ? 1 : 2]; });
  const queued = toPrint(n.all);
  return `<article class="card interactive N-card ${n.state || ''} ${n.archived ? 'arch' : ''}" data-act="enode" data-v="${esc(n.id)}" draggable="true" data-drag="${esc(n.id)}">
    ${acts(n)}${mosaic(n.all)}
    <div class="body"><div class="head">${ic(glyphOf(n), 16)}<h3>${starMark(n)}${esc(n.name)}</h3>${n.archived ? '<span class="tag">archived</span>' : ''}${n.state ? `<span class="pill ns-${n.state}">${n.state}</span>` : n.status ? pill(n.status) : ''}</div>
      ${n.note ? `<p class="clamp2">${mdi(n.note)}</p>` : ''}
      <span class="meta">${esc([...kids, n.all.length ? count(n.all.length, 'model') : 'empty'].join(' · '))}</span>
      ${queued ? `<span class="E-inq">${ic('printer', 14)}${queued} in the queue</span>` : ''}</div></article>`;
}
function outline(n, depth) {
  const open = S.eexp.has(n.id), cur = n.id === (S.enode || S.eproj);
  const kids = shown(n.children);
  return `<div class="O-row ${cur ? 'on' : ''} ${n.state || ''} ${is(n, 'archived') ? 'arch' : ''}" style="padding-left:${4 + depth * 14}px" data-act="enode" data-v="${esc(n.id)}">
    ${kids.length ? `<button class="tw" data-act="etog" data-v="${esc(n.id)}">${ic(open ? 'chevron-down' : 'chevron-right', 14)}</button>` : `<span class="tw"></span>`}
    ${ic(glyphOf(n), 14)}<span class="nm">${esc(n.name)}</span>${starMark(n)}<span class="meta">${n.all.length || ''}</span></div>
    ${open ? kids.map(c => outline(c, depth + 1)).join('') : ''}`;
}
function insideE(p, node) {
  const crumbs = pathOf(node), root = !node.parent, kids = shown(node.children), files = shown(node.models);
  const todo = node.all.filter(m => printable(m) && !inQ(m) && !superseded(m.node));
  return `
    <div class="E-crumbs"><a href="#" data-act="eopen" data-v="">Projects</a>${crumbs.map((n, i) => ic('chevron-right', 14) + (i === crumbs.length - 1
      ? `<b>${esc(n.name)}</b>` : `<a href="#" data-act="enode" data-v="${esc(n.id)}">${esc(n.name)}</a>`)).join('')}
      <span style="flex:1"></span>${archChip(p)}${p.readme ? `<a href="#" data-act="doc" data-v="${esc(p.readme)}">Read the whole project</a>` : ''}</div>
    <div class="E-split">
      <nav class="E-outline" data-scroll="outline">${outline(p.tree, 0)}
        <p class="meta">${p.id === 'projects/spice-rack' || p.tree.children.some(c => /badge/i.test(c.name)) ? 'Sample structure, hand-written in the prototype from the file names.' : 'Groups guessed from file names.'} Nothing in the repo records it.</p></nav>
      <div class="E-node">
        <div class="N-head">${ic(glyphOf(node), 20)}<h2 class="ed" ${ed(node.id, 'name', node.name)}>${esc(node.name)}</h2>
          ${root ? statusSel(node.id, p.status) : `<select class="tag sel" data-edit="kind" data-id="${esc(node.id)}" title="What kind of group this is">${KIND_ORDER.map(k => `<option ${k === node.kind ? 'selected' : ''}>${k}</option>`).join('')}</select>`}
          ${node.kind === 'iteration' ? `<button class="pill ns-${node.state || 'current'}" data-act="estate" data-v="${esc(node.id)}" title="Current or superseded — click to switch">${node.state || 'current'}</button>`
            : node.kind === 'part' ? statusSel(node.id, node.status, true) : ''}
          ${root ? `<span class="tag ed" ${ed(node.id, 'tags', p.tags)} data-ph="Add tags, comma separated">${esc(p.tags.join(', '))}</span>` : ''}
          ${gone(node) ? `<span class="tag">${is(node, 'archived') ? 'archived' : 'inside something archived'}</span>` : ''}${acts(node, { move: !root })}
          ${todo.length ? `<button class="btn sm" data-act="qall" data-v="${esc(todo.map(m => m.id).join('|'))}" title="Printable files below here, skipping superseded iterations">${ic('plus', 14)}Queue all ${todo.length}</button>` : ''}</div>
        <p class="muted ed" ${ed(node.id, 'note', (root ? p.summary : node.note) || '')} data-ph="Add a description" style="max-width:72ch">${esc((root ? p.summary : node.note) || '')}</p>
        ${root ? `<div class="card accent" style="padding:16px;max-width:72ch"><span class="meta">Next step</span>${S.editing === 'next'
          ? `<textarea class="edarea" data-edit="next" data-id="${esc(node.id)}" data-was="${esc(JSON.stringify(p.next_step))}" spellcheck="false">${esc(p.next_step)}</textarea>`
          : `<div class="prose tight clamp3 edclick" data-act="editnext" title="Click to edit" style="margin-top:6px">${p.next_step ? md(p.next_step) : '<p class="muted">Add a next step</p>'}</div>`}</div>` : ''}
        ${KIND_ORDER.filter(k => kids.some(c => c.kind === k)).map(k => { const cs = kids.filter(c => c.kind === k);
          if (k === 'iteration') cs.sort((a, b) => b.name.localeCompare(a.name, undefined, { numeric: true })); // newest first
          else cs.sort(starFirst);
          return `<div class="sect">
          <span class="meta">${cs.length} ${KINDS[k][cs.length === 1 ? 1 : 2]}${KINDS[k][3] ? ' — ' + KINDS[k][3] : ''}</span>
          <div class="N-grid ${k}">${cs.map(nodeCard).join('')}</div></div>`; }).join('')}
        ${files.length ? `<div class="sect"><span class="meta">${count(files.length, 'file')} here</span>
          <div class="E-models">${files.sort((a, b) => starFirst(a, b) || !!b.preview - !!a.preview).map(modelCard).join('')}</div></div>` : ''}
        ${!kids.length && !files.length ? `<p class="muted">Nothing in here yet. New adds a group or a model here.</p>` : ''}
      </div></div>`;
}

// Recall's shape: a scrim and a card hung under the header's search button.
function recallHits(query) {
  const q = query.trim().toLowerCase(), hits = [];
  if (!q) return hits;
  const has = s => s.toLowerCase().includes(q), top = [];
  const put = (x, row) => { if (!S.showArch && gone(x)) return; if (is(x, 'starred')) { row[4] = `<span class="st on">${ic('star', 13)}</span>` + row[4]; top.push(row); } else hits.push(row); };
  for (const p of D.projects) if (has(p.title + ' ' + p.summary + ' ' + p.tags.join(' '))) put(p, ['folder-kanban', p.title, 'Project', `data-act="eopen" data-v="${esc(p.id)}"`, pill(p.status)]);
  for (const n of D.nodes.values()) if (n.parent && has(n.name)) put(n, [glyphOf(n), n.name, pathOf(n.parent).map(x => x.name).join(' › '), `data-act="enode" data-v="${esc(n.id)}"`, `<span class="tag">${esc(n.kind)}</span>`]);
  for (const m of D.allModels) if (has(m.name)) put(m, ['box', m.name, m.node ? pathOf(m.node).map(x => x.name).join(' › ') : (m.project || m.unit).title,
    m.node ? `data-act="enode" data-v="${esc(m.node.id)}"` : `data-act="model" data-v="${esc(m.id)}"`, `<span class="tag">${esc(fmts(m) || 'no file')}</span>`]);
  for (const n of D.notes) if (has(n.title)) hits.push(['scroll-text', n.title, n.path, `data-act="doc" data-v="${esc(n.path)}"`, `<span class="tag">note</span>`]);
  return [...top, ...hits];
}
function recallRows() {
  const hits = recallHits(S.rq);
  if (!S.rq.trim()) return `<p class="R-empty muted">Projects, groups, models and notes, by name.</p>`;
  if (!hits.length) return `<p class="R-empty muted">Nothing matches.</p>`;
  return hits.slice(0, 12).map(([icon, title, sub, act, tail]) => `<div class="R-row" ${act}>${ic(icon, 16)}<span class="t">${esc(title)}</span><span class="meta s">${esc(sub)}</span>${tail}</div>`).join('')
    + (hits.length > 12 ? `<p class="R-empty meta">${hits.length - 12} more — keep typing</p>` : '');
}
const recallE = () => `<div class="scrim pops" data-act="popclose"><div class="pop card" id="recall-pop" data-stop>
  <label class="search big">${ic('search', 18)}<input id="rq" placeholder="Search everything — project, group, model or note" value="${esc(S.rq)}" autocomplete="off"></label>
  <div id="recall-results">${recallRows()}</div></div></div>`;
// The capture popover's shape, hung under New. What it adds lives in memory.
function newE(p) {
  const N = S.adding, chip = (on, act, v, label) => `<button class="chip ${on ? 'on' : ''}" data-act="${act}" data-v="${v}">${label}</button>`;
  const dests = (p ? descend(p.tree) : D.projects.map(x => [x.tree, 0])).filter(([n]) => !gone(n));
  return `<div class="scrim pops" data-act="popclose"><div class="pop card" id="new-pop" data-stop>
    <label class="search big">${ic('feather', 18)}<input id="new-name" placeholder="Name the ${N.kind === 'group' ? N.as : N.kind}" value="${esc(N.name)}" autocomplete="off"></label>
    <div class="row"><span class="meta">Add a</span>${[['project', 'Project'], ['group', 'Group'], ['model', 'Model']].map(([k, l]) => chip(N.kind === k, 'newkind', k, l)).join('')}</div>
    ${N.kind === 'group' ? `<div class="row"><span class="meta">As a</span>${KIND_ORDER.map(k => chip(N.as === k, 'newas', k, k[0].toUpperCase() + k.slice(1))).join('')}
      <span class="meta">${esc(KINDS[N.as][3])}</span></div>` : ''}
    ${N.kind !== 'project' ? `<div class="row"><span class="meta">In</span><select id="new-dest">${dests.map(([n, d]) => `<option value="${esc(n.id)}" ${n.id === N.dest ? 'selected' : ''}>${'\u00a0\u00a0\u00a0'.repeat(d)}${esc(n.name)}</option>`).join('')}</select></div>` : ''}
    ${N.kind === 'model' ? `<label class="search">${ic('link', 16)}<input id="new-url" placeholder="Where it came from — a link, or empty for your own design" value="${esc(N.url)}" autocomplete="off"></label>` : ''}
    <div class="row end"><span class="meta">Prototype: kept in this browser only. Nothing is written to the repo.</span><button class="btn primary" data-act="newadd">${ic('plus', 16)}Add</button></div>
  </div></div>`;
}
// What New offers first depends on the page it was pressed on: a project on
// the front page; inside a project, whatever that level already holds (a
// design beside designs, a variation beside variations); in an empty group,
// the next level down; and a model where the files are.
function newDefault(p) {
  if (!p) return { kind: 'project', as: 'part', dest: D.projects[0]?.id };
  const node = D.nodes.get(S.enode) || p.tree, n = {};
  for (const c of node.children) n[c.kind] = (n[c.kind] || 0) + 1;
  const most = Object.keys(n).sort((a, b) => n[b] - n[a])[0];
  if (most) return { kind: 'group', as: most, dest: node.id };
  if (node.models.length || node.kind === 'iteration') return { kind: 'model', as: 'group', dest: node.id };
  return { kind: 'group', as: { root: 'part', design: 'part', part: 'variation', variation: 'iteration', group: 'group' }[node.kind], dest: node.id };
}
function addThing({ kind, as, name, url, dest: destId }) {
  if (kind === 'project') {
    const p = { id: 'new/' + name, kind: 'project', title: name, summary: '', status: 'idea', started: new Date().toISOString().slice(0, 10), tags: [], sections: [], words: 0,
      parts: [], models: [], files: [], links: [], log: [], next_step: '', goal: '', readme: null, isNew: true, weight: 0, changed: Date.now() / 1000, counts: { models: 0, parts: 0, log: 0, links: 0, sources: 0 } };
    p.tree = { id: p.id, name, kind: 'root', children: [], models: [], all: [], parent: null, project: p };
    D.nodes.set(p.id, p.tree); D.projects.unshift(p);
    return p.tree;
  }
  const dest = D.nodes.get(destId);
  if (kind === 'group') {
    // A new iteration is the current one; the ones it follows are superseded.
    if (as === 'iteration') for (const c of dest.children) if (c.kind === 'iteration') c.state = 'superseded';
    mk(dest, { name, kind: as, isNew: true, state: as === 'iteration' ? 'current' : undefined });
  } else {
    const m = { id: 'stub:' + dest.id + ' › ' + name, name, formats: [], preview: null, mtime: Date.now() / 1000, stub: true, url: (url || '').trim(), project: dest.project, unit: dest.project };
    D.allModels.push(m); D.byId.set(m.id, m); place(m, dest);
  }
  return dest;
}
function addNew() {
  const N = S.adding, name = N.name.trim();
  if (!name) return;
  const op = { op: 'add', kind: N.kind, as: N.as, name, url: N.url, dest: N.dest };
  const where = addThing(op);
  record(op);
  if (N.kind !== 'project') goNode(where);
  tally(); S.adding = null;
}

// --- shell ---------------------------------------------------------------
let redraw = null, mouseDown = false, drawing = false;
function render() {
  clearTimeout(redraw);
  const kept = [...app.querySelectorAll('[data-scroll]')].map(el => [el.dataset.scroll, el.scrollTop]);
  const a = document.activeElement, area = a?.matches?.('textarea');
  const typing = a?.dataset?.edit ? { edit: a.dataset.edit, id: a.dataset.id, text: area ? a.value : a.textContent, caret: area ? a.selectionStart : getSelection().focusOffset } : null;
  drawing = true; app.innerHTML = view(); drawing = false; // a field removed by the redraw is not a field the user left
  if (typing) {
    const el = [...app.querySelectorAll('[data-edit]')].find(x => x.dataset.edit === typing.edit && x.dataset.id === typing.id && !x.matches('select'));
    if (el?.matches('textarea')) { el.value = typing.text; el.dataset.kept = 1; el.focus(); el.setSelectionRange(typing.caret, typing.caret); }
    else if (el) { el.textContent = typing.text; el.focus(); if (el.firstChild) getSelection().collapse(el.firstChild, Math.min(typing.caret, el.firstChild.length)); }
  } else if (S.editing) app.querySelector(`textarea[data-edit="${S.editing}"]`)?.focus();
  for (const [k, y] of kept) { const el = app.querySelector(`[data-scroll="${k}"]`); if (el) el.scrollTop = y; }
  lucide.createIcons();
  for (const img of app.querySelectorAll('img[data-thumb]')) seen.observe(img);
  mountViewer(document.getElementById('viewer'));
  fillDoc();
  for (const [pop, trig, field] of [['recall-pop', 'recall-trigger', 'rq'], ['new-pop', 'new-trigger', 'new-name'], ['move-pop', 'recall-trigger', 'mq']]) {
    const el = document.getElementById(pop), t = document.getElementById(trig);
    if (!el || !t) continue;
    el.style.top = t.getBoundingClientRect().bottom + 8 + 'px';
    el.style.right = innerWidth - t.closest('.hb-header').getBoundingClientRect().right + 24 + 'px';
    const f = document.getElementById(field); f.focus(); f.setSelectionRange(f.value.length, f.value.length);
  }
}

document.addEventListener('click', e => {
  const t = e.target.closest('[data-act]');
  if (!t) return;
  if (t.classList.contains('scrim') && e.target.closest('[data-stop]')) return; // a click inside a sheet is not a click on its scrim
  if (t.tagName === 'A') e.preventDefault();
  const v = t.dataset.v;
  if (['enode', 'eopen', 'doc', 'model', 'recall', 'new', 'popclose'].includes(t.dataset.act)) { S.recall = false; S.adding = null; S.moving = null; }
  if (['enode', 'eopen'].includes(t.dataset.act)) { S.model = null; S.doc = null; }
  switch (t.dataset.act) {
    case 'theme': document.documentElement.dataset.theme = document.documentElement.dataset.theme === 'dark' ? '' : 'dark'; return render();
    case 'model': S.model = v; return render();
    case 'star': commit({ id: v, field: 'starred', value: !is(lookup(v), 'starred') }); return render();
    case 'archive': { const x = lookup(v), to = !is(x, 'archived');
      commit({ id: v, field: 'archived', value: to }); tally();
      if (!archivedCount()) S.showArch = false;
      if (to && !S.showArch) { // archiving the page you are on steps out of it
        if (S.eproj === v) { S.eproj = null; S.enode = null; }
        else if (S.enode && x.children && pathOf(D.nodes.get(S.enode)).includes(x)) goNode(x.parent);
        if (S.model === v) S.model = null;
      }
      return render(); }
    case 'showarch': S.showArch = !S.showArch; return render();
    case 'move': S.recall = false; S.adding = null; S.moving = { id: v, q: '' }; return render();
    case 'moveto': move(S.moving.id, v); S.moving = null; return render();
    case 'editnext': S.editing = 'next'; return render();
    case 'estate': commit({ id: v, field: 'state', value: D.nodes.get(v).state === 'current' ? 'superseded' : 'current' }); return render();
    case 'docedit': S.docEdit = !S.docEdit; return render();
    case 'ediscard': localStorage.removeItem(EKEY); return location.reload();
    case 'doc': S.doc = v; S.docEdit = false; render(); return document.querySelector('.doc-sheet')?.scrollTo(0, 0);
    case 'close': S.model = null; S.doc = null; S.docEdit = false; return render();
    case 'esort': S.esort = v; return render();
    case 'eopen': S.eproj = v || null; S.enode = null; if (v) S.eexp.add(v); render(); return document.querySelector('.E-main')?.scrollTo(0, 0);
    case 'enode': goNode(D.nodes.get(v)); render(); return document.querySelector('.E-main')?.scrollTo(0, 0);
    case 'etog': S.eexp.has(v) ? S.eexp.delete(v) : S.eexp.add(v); return render();
    case 'qpanel': S.qmini = !S.qmini; return render();
    case 'qgroup': S.qclosed.has(v) ? S.qclosed.delete(v) : S.qclosed.add(v); return render();
    case 'qall': for (const id of v.split('|')) Q.push({ id, qty: 1, state: 'queued' }); saveQ(); return render();
    case 'recall': S.adding = null; S.recall = true; S.rq = ''; return render();
    case 'new': { const p = D.projects.find(x => x.id === S.eproj); S.recall = false;
      S.adding = { name: '', url: '', ...newDefault(p) }; return render(); }
    case 'newkind': S.adding.kind = v; return render();
    case 'newas': S.adding.as = v; return render();
    case 'newadd': addNew(); return render();
    case 'popclose': S.recall = false; S.adding = null; return render();
    case 'qadd': { const q = Q.find(x => x.id === v); q ? q.qty++ : Q.push({ id: v, qty: 1, state: 'queued' }); saveQ(); return render(); }
    case 'qqty': { const q = Q.find(x => x.id === v); q.qty = Math.max(1, q.qty + +t.dataset.d); saveQ(); return render(); }
    case 'qstate': { const q = Q.find(x => x.id === v); q.state = QSTATES[(QSTATES.indexOf(q.state) + 1) % 3]; saveQ(); return render(); }
    case 'qdel': Q = Q.filter(x => x.id !== v); saveQ(); return render();
    case 'qclear': Q = Q.filter(x => x.state !== 'printed'); saveQ(); return render();
    case 'qseed': seedQ(); return render();
  }
});
document.addEventListener('input', e => {
  const id = e.target.id, val = e.target.value;
  if (id === 'rq') { S.rq = val; document.getElementById('recall-results').innerHTML = recallRows(); lucide.createIcons(); }
  if (id === 'mq') { S.moving.q = val; document.getElementById('move-results').innerHTML = moveRows(); lucide.createIcons(); }
  if (id === 'new-name') S.adding.name = val;
  if (id === 'new-url') S.adding.url = val;
});
document.addEventListener('change', e => {
  if (e.target.id === 'new-dest') S.adding.dest = e.target.value;
  if (e.target.matches('select[data-edit]')) { commit({ id: e.target.dataset.id, field: e.target.dataset.edit, value: e.target.value }); render(); }
});
// Leaving a field saves it. The redraw waits for the mouse to come back up,
// so the click that took focus away still lands on what it was aimed at.
let cancelled = false;
addEventListener('mousedown', () => { mouseDown = true; }, true);
addEventListener('mouseup', () => { mouseDown = false; }, true);
document.addEventListener('focusout', e => {
  const t = e.target;
  if (drawing || !t.dataset?.edit || t.matches('select')) return;
  if (!cancelled) {
    const field = t.dataset.edit;
    let value = (t.matches('textarea') ? t.value : t.textContent).trim();
    if (field === 'tags') value = value.split(',').map(x => x.trim()).filter(Boolean);
    if (!(field === 'name' && !value) && JSON.stringify(value) !== t.dataset.was) commit({ id: t.dataset.id, field, value });
  }
  cancelled = false;
  if (t.dataset.edit === S.editing) S.editing = null;
  const later = () => { if (mouseDown) { redraw = setTimeout(later, 80); return; } render(); };
  clearTimeout(redraw); redraw = setTimeout(later, 60);
});
document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && (S.recall || S.adding || S.moving)) { S.recall = false; S.adding = null; S.moving = null; return render(); }
  const field = e.target.dataset?.edit;
  if (field && e.key === 'Escape') { cancelled = true; return e.target.blur(); }
  if (field && e.key === 'Enter' && !e.target.matches('textarea')) { e.preventDefault(); return e.target.blur(); }
  if (e.key === 'Enter' && (e.target.id === 'rq' || e.target.id === 'mq')) return document.querySelector('.R-row')?.click();
  if (e.key === 'Enter' && (e.target.id === 'new-name' || e.target.id === 'new-url')) { addNew(); return render(); }
  if (e.target.closest('input, textarea, select, [contenteditable]')) return;
  if (!e.metaKey && !e.ctrlKey && !e.altKey && (e.key === 'c' || e.key === '/')) { e.preventDefault(); return document.querySelector(e.key === 'c' ? '#new-trigger' : '#recall-trigger').click(); }
  if (e.key === 'Escape') { S.model = null; S.doc = null; render(); }
});

// Dragging moves too: a group's card or a file's card, onto a row of the outline or onto another group's card.
let dragId = null;
const dropOn = e => { const t = dragId && e.target.closest?.('.O-row, .N-card'); return t && canMove(dragId, t.dataset.v) ? t : null; };
document.addEventListener('dragstart', e => { const t = e.target.closest?.('[data-drag]'); if (!t) return; dragId = t.dataset.drag; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', dragId); });
document.addEventListener('dragover', e => { const t = dropOn(e); document.querySelector('.dropon')?.classList.remove('dropon'); if (t) { e.preventDefault(); t.classList.add('dropon'); } });
document.addEventListener('drop', e => { const t = dropOn(e); if (!t) return; e.preventDefault(); move(dragId, t.dataset.v); dragId = null; render(); });
document.addEventListener('dragend', () => { dragId = null; document.querySelector('.dropon')?.classList.remove('dropon'); });

D = await (await fetch('/api/library')).json();
prep();
replay();
loadQ();
render();
