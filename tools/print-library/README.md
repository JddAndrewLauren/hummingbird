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
- **Note**: a markdown file in the notebook's knowledge base (`kb/`) or its
  resources (`resources/`); its title is its first `# ` heading.
- **Document**: a write-up or a note, as the reader opens it.

## Configuration

One TOML file, read from `--config <path>`, else `$PRINT_LIBRARY_CONFIG`,
else `~/.config/print-library/config.toml`. Real paths go only there, never
in this repo. The paths below are made up:

```toml
main_clone = "/Users/someone/notebook"            # the notebook's main clone
checkouts = "/Users/someone/notebook-checkouts"   # the folder holding its other checkouts
models = "/Users/someone/Synced/notebook-models"  # the synced model folder
port = 4925                                       # optional: the page's port (default 4925)
project_template = "templates/project.md"         # optional: New's template, repo-relative to the main clone
```

Each path must be a readable folder; a missing or unreadable one stops the
run with an error naming the key and the path. The synced model folder may
not sit inside the main clone or the checkouts folder, nor hold either.

`project_template` names the notebook's own project template, the file New
copies (see "Editing and New" below). It is read from the notebook each
time, never copied into this repo; without it New says so and makes nothing.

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

Since #928 the header has a **search** button (and the `/` key, when no
field has focus) that opens a card hung under it, in the shape of
hummingbird's Recall: type to narrow, Enter opens the first result, Escape
closes. It matches names only, never a document's text: projects by title,
description and tags, models by name, notes by title or file name. Each
result says where it lives (a model its project or loose folder, a note its
path); name matches come before a project that only mentions the word.
Picking a project opens it, a model its viewer (over its project), a note
the **reader**. "Read the whole project" on a project page opens its
write-up there too. The reader renders the markdown (tables included; raw
HTML never), opens a relative link to another markdown document in the
same reader, loads a relative image through the doc route, opens external
links in a new tab, and leaves any other link as plain text. Its document
lives in the URL (`&doc=<path>`); closing it returns past every document
opened in it.

Previews are STL only, drawn with three.js: one offscreen renderer draws
every thumbnail, one at a time and only as its card nears the screen
(`page/src/preview.ts`).

### Editing and New (#931)

On a project page the write-up's **title**, **status**, **tags**,
**description** and **next step** are edited where they are shown: click
(or focus and Enter), type, then Enter or click away to save, Escape to
cancel. The status is a choice from the vocabulary; tags are one
comma-separated line; the next step is a markdown text box (Cmd/Ctrl+Enter
or click away saves it). After a save the page reads the library again, so
the header, the breadcrumbs and the front-page card all show it.

Each edit rewrites only its own part of the write-up and leaves every other
byte as it was, comments, key order, blank lines and line endings included
(`service/src/edit.rs`). Where each field lives, which is where the
notebook's project template puts it:

| Field | In the write-up | What an edit does |
| --- | --- | --- |
| title | the first `# ` heading, before any `## ` | replaces that line; adds one at the top of the body if there is none |
| status | `status:` in the front matter | replaces the value, keeping the spacing and any `# comment`; adds the key (or a front matter) if missing |
| tags | `tags:` in the front matter, inline `[a, b]` | as status |
| description | the first paragraph after the title, before the first `## ` | replaces that paragraph with one line; `<!-- -->` lines in it are kept |
| next step | the text under `## Next step`, up to the next `## ` | replaces that text, keeping the blank lines around it; adds the section at the end if missing |

An edit the file's shape cannot take safely is refused, never guessed at: a
new key in a front matter that is never closed, tags written as a block
list, a next step holding a `## ` line, a description in a write-up with no
title. The reader's raw editor covers those.

The **reader** has **Edit** for a write-up (`projects/<id>/README.md`) or a
note (under `kb/` or `resources/`): it swaps the rendered document for its
raw markdown, front matter and all. **Done** (or Cmd/Ctrl+Enter) writes it
and shows it rendered; Cancel or Escape leaves without writing.

**New** on the front page's header starts a project: a title, then Create.
The service makes `projects/<folder>/README.md` from the notebook's own
template (`project_template`), with the title put in its `# ` heading and
today's date (the page's) in its `started`, `created` or `date` front matter
key, where it has one, and in place of every literal `YYYY-MM-DD`. The
folder is named from the title (lower-case letters, digits and dashes, at
most 60 characters) and never collides with an existing folder in the main
clone or the synced model folder, regardless of case: a second "Bench light"
gets `bench-light-2` (`service/src/new_project.rs`). Inside a project New is
not offered yet.

**Safe writes.** Every write names the revision of the file the page last
read, and a file that changed on disk since is never overwritten: the write
is refused, nothing is written, and the page shows the file as it is now (a
field edit reads the library again and says so above the page; the reader
shows the new content, with the unsaved text kept beside it to copy from).
A write goes to a temporary file beside the target and is renamed over it,
so the file is always whole (`service/src/files.rs`). The page never writes a
model file, and never deletes or renames anything.

**Loopback only.** The service binds `127.0.0.1`, refuses a request whose
`Host` is not a loopback name with its own port, and refuses a write whose
`Origin` is not its own page (`service/src/server.rs`). It writes only the
notebook's markdown, as above.

The routes:

- `GET /api/projects`: every project as `service/src/scan.rs` describes it,
  with its models and sources, the loose model folders, and the notes,
  read from disk on every request.
- `GET /api/file/<path>`: one model file from the synced model folder, by
  its repo-relative path. Read-only (any other method is refused), and it
  cannot be walked out of that folder: a path with `..`, a root or a NUL
  (encoded or not), a file that is not a model file, or a link that
  resolves outside the folder is refused with 403. Sources in the main
  clone are named on the page, never served.
- `GET /api/doc/<path>`: one document from the main clone, by its
  repo-relative path: a markdown file's raw text, or a PNG, JPEG, GIF or
  WebP image (SVG is not served: opened on its own it would run script on
  this origin). Read-only, and confined to the main clone by the file
  route's rules, plus one: no hidden component (so nothing under `.git`),
  requested or resolved. Anything else is refused with 403.
- `GET /api/source/<path>`: a markdown document's raw text and revision
  for the reader's editor, confined like the doc route, with `editable`
  saying whether `PUT` takes it; `PUT` writes its whole text (#931).
- `PATCH /api/writeup/<id>`: one field of a project's write-up (#931).
- `POST /api/projects`: a new project from the template (#931).

Each write names the revision it was based on and is answered 409, with
the file as it is now, when the file changed on disk since; the routes'
bodies are in `service/src/server.rs`'s header. The scan's projects carry
their write-up's `revision`.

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
one whose front matter is never closed, two loose model folders, a
few notes under `kb/` and `resources/` (one with an image), linked to and
from the herb planter's write-up, and an invented project template
(`templates/project.md`) that the demo's config names, so New works.
Everything the page writes goes into the temp copy.

Two rigs in `docs/agents/rigs.yaml` run the page: `print-library-demo`
(the fixture, fresh on every start) and `print-library-live` (the
operator's real notebook through their own config, on port 4927 so it runs
beside an installed copy; agents never start it).
