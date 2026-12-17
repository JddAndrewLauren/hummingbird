#!/usr/bin/env python3
"""PROTOTYPE — throwaway. Delete when it has answered its question.

Question: what should a local "print library" over a 3D printing notebook repo
look like?

Where it stands: one screen. A grid of projects that shows how much each
holds, a tree of nested groups inside each project, and a print queue grouped
by project. Four earlier variants (a file gallery, a status board, a notebook
reader and a parts table) lost to this one and were deleted.

Nothing is written to the repo. Two things are kept between loads, both in
browser localStorage: the queue (`PROTOTYPE-print-queue-wipe-me`) and a log of
everything edited or added in the page (`PROTOTYPE-edits-wipe-me`), replayed
over the scan on load.

Run:  python3 tools/print-library-prototype/serve.py   then open
      http://127.0.0.1:4173/

Read-only. It scans the main clone for the text (READMEs, frontmatter) and,
because model binaries are gitignored and sit wherever they were generated,
it also looks for them in the repo's Orca worktrees. Nothing is written
anywhere, and nothing is cached: every page load rescans.
"""
import json
import mimetypes
import os
import re
import subprocess
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlparse

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("PRINT_LIBRARY_ROOT", "~/print-notebook")).expanduser()
WORKTREES = Path(os.environ.get("PRINT_LIBRARY_WORKTREES", "~/print-notebook-worktrees")).expanduser()
PORT = int(os.environ.get("PORT", "4173"))

MESH = {".stl", ".3mf", ".obj"}
CAD = {".step", ".stp", ".f3d", ".fcstd"}
SLICED = {".gcode", ".bgcode"}
BINARY = MESH | CAD | SLICED
SOURCE = {".py", ".scad", ".sc"}
SKIP_DIRS = {".git", "__pycache__", "node_modules", ".venv"}


def origins():
    """Every checkout that may hold files: the main clone, then worktrees."""
    out = {"main": ROOT}
    if WORKTREES.is_dir():
        for d in sorted(WORKTREES.iterdir()):
            if d.is_dir() and (d / ".git").exists():
                out[d.name] = d
    return out


def frontmatter(text):
    meta, body = {}, text
    m = re.match(r"^---\n(.*?)\n---\n?", text, re.S)
    if m:
        body = text[m.end():]
        for line in m.group(1).splitlines():
            if ":" not in line:
                continue
            k, v = line.split(":", 1)
            v = v.split("#", 1)[0].strip()
            if v.startswith("[") and v.endswith("]"):
                v = [t.strip() for t in v[1:-1].split(",") if t.strip()]
            meta[k.strip()] = v
    return meta, body


def sections(body):
    """Title, the lead paragraph, and each `## ` section's markdown."""
    title, lead, secs, cur = "", [], {}, None
    for line in body.splitlines():
        if line.startswith("# ") and not title:
            title = line[2:].strip()
        elif line.startswith("## "):
            cur = line[3:].strip()
            secs[cur] = []
        elif cur is not None:
            secs[cur].append(line)
        elif title:
            lead.append(line)
    summary = " ".join(l.strip() for l in lead if l.strip() and not l.startswith("<!--"))
    return title, summary, {k: "\n".join(v).strip() for k, v in secs.items()}


def table(md):
    rows = [l for l in md.splitlines() if l.strip().startswith("|")]
    if len(rows) < 3:
        return [], []
    cells = lambda l: [c.strip() for c in l.strip().strip("|").split("|")]
    head = cells(rows[0])
    return head, [cells(r) for r in rows[2:] if any(cells(r))]


def parts_of(md, folder):
    head, rows = table(md)
    if not head:
        return []
    low = [h.lower() for h in head]
    si = next((i for i, h in enumerate(low) if "status" in h), None)
    out = []
    for r in rows:
        r = r + [""] * (len(head) - len(r))
        name, path = r[0], None
        m = re.match(r"\[(.+?)\]\((.+?)\)", name)
        if m:
            name = m.group(1)
            path = str((Path(folder) / m.group(2)).parent).replace("\\", "/")
            path = os.path.normpath(path)
        extra = {head[i]: r[i] for i in range(1, len(head)) if i != si and r[i]}
        out.append({"name": name, "status": (r[si] if si is not None else "") or "idea",
                    "path": path, "fields": extra})
    return out


def links_of(md):
    out = []
    for line in md.splitlines():
        m = re.match(r"^- \[(.+?)\]\((.+?)\)(?::\s*(.*))?$", line) or re.match(r"^- (https?://\S+?)(?::\s+(.*))?$", line)
        if not m:
            continue
        g = m.groups()
        if len(g) == 3:
            out.append({"label": g[0], "url": g[1], "why": g[2] or ""})
        else:
            out.append({"label": "", "url": g[0], "why": g[1] or ""})
    return out


def log_of(md):
    out = []
    for line in md.splitlines():
        m = re.match(r"^- (\d{4}-\d{2}-\d{2}):\s*(.*)$", line)
        if m:
            out.append({"date": m.group(1), "text": m.group(2)})
    return out


def files_in(folder, srcs, exclude=()):
    """Tracked text from the main clone, binaries from every checkout.

    A binary found in several checkouts is listed once, from the newest copy.
    """
    found = {}
    for origin, base in srcs.items():
        top = base / folder
        if not top.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(top):
            dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
            rel_dir = Path(dirpath).relative_to(base).as_posix()
            if any(rel_dir == e or rel_dir.startswith(e + "/") for e in exclude):
                continue
            for fn in filenames:
                ext = Path(fn).suffix.lower()
                is_bin = ext in BINARY
                if fn.startswith(".") or (origin != "main" and not is_bin):
                    continue
                p = Path(dirpath) / fn
                st = p.stat()
                rel = p.relative_to(base).as_posix()
                kind = ("mesh" if ext in MESH else "cad" if ext in CAD else "sliced" if ext in SLICED
                        else "source" if ext in SOURCE else "image" if ext in {".svg", ".png", ".jpg"} else "doc")
                rec = {"path": rel, "name": fn, "ext": ext.lstrip("."), "size": st.st_size,
                       "mtime": int(st.st_mtime), "origin": origin, "kind": kind}
                if rel not in found or found[rel]["mtime"] < rec["mtime"]:
                    found[rel] = rec
    return sorted(found.values(), key=lambda f: f["path"])


def models_of(files):
    """Group a folder's binaries by stem: one model, several formats."""
    groups = {}
    for f in files:
        if f["kind"] not in ("mesh", "cad", "sliced"):
            continue
        stem = f["path"].rsplit(".", 1)[0]
        groups.setdefault(stem, []).append(f)
    out = []
    for stem, fs in sorted(groups.items()):
        stl = next((f for f in fs if f["ext"] == "stl"), None)
        out.append({"id": stem, "name": Path(stem).name, "formats": fs,
                    "preview": stl and f"/file/{stl['origin']}/{stl['path']}",
                    "mtime": max(f["mtime"] for f in fs)})
    return out


def read_unit(folder, srcs, exclude=()):
    readme = ROOT / folder / "README.md"
    meta, body = frontmatter(readme.read_text()) if readme.exists() else ({}, "")
    title, summary, secs = sections(body)
    files = files_in(folder, srcs, exclude)
    return {
        "id": folder, "path": folder, "readme": f"{folder}/README.md" if readme.exists() else None,
        "title": title or Path(folder).name, "summary": summary,
        "status": meta.get("status", ""), "started": meta.get("started", ""), "tags": meta.get("tags", []),
        "goal": secs.get("Goal", ""), "next_step": secs.get("Next step", ""),
        "links": links_of(secs.get("Links", "")), "log": log_of(secs.get("Log", "")),
        "sections": list(secs.keys()), "words": len(body.split()), "_parts_md": secs.get("Parts", ""),
        "files": files, "models": models_of(files),
    }


def changed(folder, units):
    """When a project last changed: its newest commit, or a newer model file.

    Tracked files take their time from git, because a checkout's mtime is when
    it was pulled. Model binaries are gitignored, so theirs is the mtime.
    """
    out = subprocess.run(["git", "-C", str(ROOT), "log", "-1", "--format=%ct", "--", folder],
                         capture_output=True, text=True).stdout.strip()
    times = [int(out)] if out.isdigit() else []
    times += [f["mtime"] for u in units for f in u["files"] if f["kind"] in ("mesh", "cad", "sliced")]
    return max(times, default=0)


def scan():
    srcs = origins()
    projects = []
    pdir = ROOT / "projects"
    for d in sorted(p for p in pdir.iterdir() if p.is_dir()) if pdir.is_dir() else []:
        folder = f"projects/{d.name}"
        # Parts first: a part with its own folder owns the files under it.
        raw_parts = parts_of(read_unit(folder, {})["_parts_md"], folder)
        sub = [p["path"] for p in raw_parts if p["path"]]
        unit = read_unit(folder, srcs, exclude=sub)
        unit.pop("_parts_md")
        for p in raw_parts:
            if p["path"] and (ROOT / p["path"]).is_dir():
                pu = read_unit(p["path"], srcs)
                pu.pop("_parts_md")
                p["unit"] = pu
        unit["parts"] = raw_parts
        unit["kind"] = "project"
        unit["changed"] = changed(folder, [unit] + [p["unit"] for p in raw_parts if "unit" in p])
        projects.append(unit)

    models = []
    for kind in ("designs", "downloaded"):
        mdir = ROOT / "models" / kind
        for d in sorted(p for p in mdir.iterdir() if p.is_dir()) if mdir.is_dir() else []:
            u = read_unit(f"models/{kind}/{d.name}", srcs)
            u.pop("_parts_md")
            body = (d / "README.md").read_text() if (d / "README.md").exists() else ""
            keys = ("Source", "Author / license", "Downloaded / version", "Files on disk")
            u["facts"] = {k: v for k, v in re.findall(r"^- \*\*(.+?):\*\*\s*(.*)$", body, re.M) if k in keys}
            u["kind"] = kind
            models.append(u)

    notes = []
    for top in ("kb", "resources"):
        for p in sorted((ROOT / top).rglob("*.md")) if (ROOT / top).is_dir() else []:
            rel = p.relative_to(ROOT).as_posix()
            first = next((l[2:].strip() for l in p.read_text().splitlines() if l.startswith("# ")), p.stem)
            group = p.parent.name if top == "kb" else "resources"
            notes.append({"path": rel, "title": first, "group": group, "size": p.stat().st_size})

    return {"root": str(ROOT).replace(str(Path.home()), "~"),
            "origins": [k for k in srcs], "projects": projects, "models": models, "notes": notes}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, code, body, ctype):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path = unquote(urlparse(self.path).path)
        if path == "/api/library":
            return self.send(200, json.dumps(scan()).encode(), "application/json")
        if path.startswith("/file/"):
            _, _, origin, rel = path.split("/", 3)
            base = origins().get(origin)
            target = (base / rel).resolve() if base else None
            if not target or not target.is_file() or base.resolve() not in target.parents:
                return self.send(404, b"not found", "text/plain")
        else:
            rel = "index.html" if path == "/" else path.lstrip("/")
            target = (HERE / rel).resolve()
            if not target.is_file() or HERE not in target.parents:
                return self.send(404, b"not found", "text/plain")
        ctype = mimetypes.guess_type(target.name)[0] or "application/octet-stream"
        if target.suffix in (".md", ".py", ".sc", ".scad"):
            ctype = "text/plain; charset=utf-8"
        self.send(200, target.read_bytes(), ctype)


if __name__ == "__main__":
    if not ROOT.is_dir():
        sys.exit(f"No notebook clone at {ROOT}. Set PRINT_LIBRARY_ROOT.")
    print(f"print library prototype · {ROOT} · http://127.0.0.1:{PORT}/")
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
