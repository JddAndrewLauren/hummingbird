# The print library

A local tool over the operator's private 3D printing notebook (plan #924).
The notebook repo stays the truth: this tool reads and writes files, holds
no database of record, and never calls hummingbird's authority.

It is one binary with two jobs, **gather** and **serve**, and a page:

```
tools/print-library/
  Cargo.toml     its own cargo workspace (joins neither client/ nor server/)
  service/       the `print-library` binary
  page/          the page: React + TypeScript + Vite, built into page/dist
  fixture/       an invented library, for the tests and the demo rig
```

CI: `.github/workflows/print-library.yml` runs, on every PR that touches
this folder (or the web's design tokens and fonts the page copies):

- in `tools/print-library`: `cargo clippy --workspace --all-targets -- -D
  warnings` and `cargo test --workspace`;
- in `tools/print-library/page`: `pnpm install --frozen-lockfile`, `pnpm
  test`, `pnpm run typecheck` and `pnpm run build`.

Tests run on the invented fixture library, never on the real notebook.

## Glossary

These words mean this here, and only here. `CONTEXT.md` is hummingbird's
glossary and is not this tool's.

- **Notebook**: the operator's 3D printing notebook, a git repo of project
  write-ups. Private; nothing from it is committed to this repo.
- **Project**: a folder in the notebook holding one write-up. Never a
  hummingbird Project.
- **Main clone**: the notebook's primary working copy, the one the page will
  read and commit to.
- **Checkout**: any working copy of the notebook, the main clone included.
  The others sit side by side in one **checkouts folder**.
- **Model file** (model binary): a file whose extension is on the list in
  `service/src/models.rs` (STL, 3MF, STEP and the rest). The notebook's git
  ignores these, so each exists only in the checkout that made it.
- **Synced model folder**: one folder (in Dropbox) that mirrors the
  notebook's relative paths and holds the model files the repo does not.
- **Write-up**: a project's `README.md`. Its front matter holds the
  **status** (`idea`, `researching`, `designing`, `printing`, `done`,
  `shelved`) and the tags; its `## ` headings are its **sections**.
- **Model**: a model file's path without its extension. `box.stl` and
  `box.3mf` are one model in two formats.

## Configuration

One TOML file, read from `--config <path>`, else `$PRINT_LIBRARY_CONFIG`,
else `~/.config/print-library/config.toml`. Real paths go only there, never
in this repo. The paths below are made up:

```toml
main_clone = "/Users/someone/notebook"            # the notebook's main clone
checkouts = "/Users/someone/notebook-checkouts"   # the folder holding its other checkouts
models = "/Users/someone/Synced/notebook-models"  # the synced model folder
port = 4925                                       # optional: the page's port (default 4925)
```

Each path must be a readable folder; a missing or unreadable one stops the
run with an error naming the key and the path. The synced model folder may
not sit inside the main clone or the checkouts folder, nor hold either.

A checkout is any immediate subfolder of the checkouts folder with a `.git`
folder or file (so `git worktree`s count). Others are skipped.

## Gather

```sh
cd tools/print-library
cargo run --release -- gather            # dry run: reports, copies nothing
cargo run --release -- gather --copy     # copies
```

Gather walks the main clone and every checkout, finds every model file, and
copies each into the synced model folder at its repo-relative path. It never
deletes or moves a file, never writes inside a checkout, and never writes a
file in place: each copy is written beside its target and renamed over it,
keeping the source's modification time.

Both modes print the same report, then a closing `summary` line:

- **Would copy / Copied**: not in the synced folder yet.
- **Would update / Updated**: the synced folder's file differs and is older
  than the newest checkout copy, so that copy replaces it.
- **Left alone**: the synced folder's file differs and is newer than every
  checkout's copy. It is kept; look at it by hand.
- **Already there**: the synced folder holds the same bytes.
- **Differed between checkouts**: checkouts hold different content at one
  path. The newest copy (by modification time) wins; each such path is listed
  with every checkout holding it, the winner marked `(newest)`.

Running it again straight after copies nothing.

### The first real gather

1. Write the config file above with the real paths.
2. Run the dry run and read it whole: the "Would update", "Left alone" and
   "Differed between checkouts" sections are the ones to question.
3. When it reads right, run `gather --copy`.
4. Record the closing `summary:` line (it starts `summary:`) where it was
   asked for.

A run that finds nothing usually means a path in the config points at the
wrong folder; the report's first line names every checkout it walked.

## Serve: the page

```sh
cd tools/print-library/page && pnpm install && pnpm build   # once, and after each change to the page
cd tools/print-library && cargo run --release -- serve      # http://127.0.0.1:4925/
```

`serve` reads the config above and serves the page on
`http://127.0.0.1:<port>/`, the port being `--port`, else the config's
`port`, else 4925. The page is one screen: every project as a card (title,
status, description, counts, a six-tick bar for which of the write-up's
Goal, Parts, Research, Models, Log and Next step sections exist, the word
count and when it last changed), in one of three orders. The order is kept
in the URL (`?order=nearest|most|recent`); light or dark is kept in the
browser.

- **Nearest the printer**: by status, printing first and shelved last; a
  missing status sits with idea. Ties go to the project with more in it.
- **Most in it**: models, sources, log entries and links, plus a point per
  hundred words.
- **Recent**: the project's newest commit, or a newer model file in the
  synced model folder.

A write-up with no front matter, or front matter that is never closed, still
gets a card with what could be read (`service/src/writeup.rs`).

Since #927 a card also carries a strip of up to four model thumbnails, and
opens its project: the write-up's header (status, tags, description and
next step, read-only) over every model as a card (thumbnail, name,
formats; a model with no STL says so instead). A model is a stem (see the
glossary); groups come later, so the list is flat. Clicking a model opens
the **viewer** over the page: orbit and zoom, its size in millimetres (the
bounding box, in the file's own units), its files with size and age as
download links, and the project's sources. Below the front page's grid,
**loose model folders** list model files in the synced folder that sit
under no project. Where the page is lives in the URL (`?project=<id>`,
`&model=<stem>`), so back, the wordmark and the breadcrumb all return.

Previews are STL only, drawn with three.js: one offscreen renderer draws
every thumbnail, one at a time and only as its card nears the screen
(`page/src/preview.ts`).

**Loopback only.** The service binds `127.0.0.1`, refuses a request whose
`Host` is not a loopback name with its own port, and refuses a write whose
`Origin` is not its own page (`service/src/server.rs`). It reads the
notebook and writes nothing.

The routes:

- `GET /api/projects`: every project as `service/src/scan.rs` describes it,
  with its models and sources, and the loose model folders, read from disk
  on every request.
- `GET /api/file/<path>`: one model file from the synced model folder, by
  its repo-relative path. Read-only (any other method is refused), and it
  cannot be walked out of that folder: a path with `..`, a root or a NUL
  (encoded or not), a file that is not a model file, or a link that
  resolves outside the folder is refused with 403. Sources in the main
  clone are named on the page, never served.

- `GET /api/events`: the change stream (#935), server-sent events. The
  service watches the main clone and the synced model folder and sends one
  `change` event per run of changes (a checkout or a gather run is one), so
  an open page refetches the scan and redraws in place: same project, same
  scroll, same open sheet, nothing typed lost. Git's own folder and editor
  temp files never count (`service/src/watch.rs`); a refetch that answers
  what the page already shows draws nothing (`page/src/live.ts`).

The page's design tokens (`page/src/design/tokens/`) and webfonts
(`page/public/fonts/`) are byte-for-byte copies of client/web's, made by
`pnpm copy-design`; `page/src/design/drift.test.ts` fails when they drift.

## Demo: the fixture library

```sh
cd tools/print-library && cargo run --release -- demo     # http://127.0.0.1:4926/
```

`demo` builds a fresh copy of `fixture/` in a new temp folder (a git repo
dated from `fixture/history.toml`, a synced model folder, a config naming
them) and serves it. It never reads the real notebook. The fixture is made
up: one large project with designs, parts, variations and iterations (and
one model with no STL), a few flat ones, one write-up with no front matter,
one whose front matter is never closed, and two loose model folders.

Two rigs in `docs/agents/rigs.yaml` run the page: `print-library-demo`
(the fixture, fresh on every start) and `print-library-live` (the
operator's real notebook through their own config, on port 4927 so it runs
beside an installed copy; agents never start it).
