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
  install/       the login item: its plist template, install.sh and its test
```

CI: `.github/workflows/print-library.yml` runs, on every PR that touches
this folder (or the web's design tokens and fonts the page copies):

- in `tools/print-library`: `cargo clippy --workspace --all-targets -- -D
  warnings` and `cargo test --workspace`;
- in `tools/print-library/page`: `pnpm install --frozen-lockfile`, `pnpm
  test`, `pnpm run typecheck` and `pnpm run build`;
- on macOS, in `tools/print-library`: `bash install/test-install.sh` (the
  install and uninstall against a temporary home folder, and `plutil -lint`
  on the login item).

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
- **Inbox**: one synced folder where downloaded models wait until each is
  kept or skipped. Every computer's downloads can go there.
- **Write-up**: a project's `README.md`. Its front matter holds the
  **status** (`idea`, `researching`, `designing`, `printing`, `done`,
  `shelved`) and the tags; its `## ` headings are its **sections**.
- **Model**: a model file's path without its extension. `box.stl` and
  `box.3mf` are one model in two formats.
- **Group**: a named set of models and groups inside one project, nested to
  any depth, recorded in the project's `library.yaml`. Each is one of five
  **kinds**: **design** (alternative takes on the whole thing), **part**
  (printed together), **variation** (pick the one that fits), **iteration**
  (the latest replaces the earlier: one is **current**, the rest
  **superseded**) or a plain **group**.
- **Wanted model**: a model with a name and an optional source link but no
  file yet.
- **Printable**: a model with a mesh or a sliced print among its files
  (STL, 3MF, OBJ, PLY, AMF, G-code); a CAD file alone is not.
- **Need**: something that must be met before the real print, written on a
  project, a group or a model. It is **met** once ticked, else **unmet**.
  This version writes three kinds: free-form text ("Needs measurements" is a
  one-click text, not a kind), a **supply**, and a **test print**.
- **Supply**: a material or part being waited for, listed once for the whole
  notebook in `supplies.yaml` and named by the needs waiting on it, in any
  number of projects. It is **ordered**, then **arrived**; one that needs
  drying can then be ticked **dried**. A need for it is met when it has
  arrived and, if it needs drying, is dried. Not an inventory: only what is
  waited for is listed.
- **Missing supply**: what a need shows when the supply it names is not in
  the file. It counts as unmet.
- **Test print**: a model that must be printed and judged good before the
  real print, named by the need waiting on it. Printed is not passed: the
  need is met only once the operator says it **passed**. **Failed** leaves it
  unmet, to be printed again.
- **Held**: a model with an unmet need of its own, of a group above it or of
  its project. A model that is itself a test print is held by no test need,
  only by the others.
- **Ready to print**: a project that is not archived, done or shelved, and
  has a live printable model, not in a superseded iteration, that nothing
  holds. A test print still to pass does not make its own project ready.
- **Print queue**: the models waiting to be printed, each a **row** with a
  quantity and a state (queued, printing, printed), in the notebook's
  `queue.yaml`. The library's own; never a hummingbird item.
- **Board**: the front page's other view, one **column** per status.
- **Piece**: a group or a model, as the board carries it. One with a status
  of its own has a **card** there, like a project; any other **rides** on the
  card of the nearest thing above it that has one.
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
inbox = "/Users/someone/Synced/notebook-inbox"    # optional: where downloads wait
```

Each path must be a readable folder; a missing or unreadable one stops the
run with an error naming the key and the path. The synced model folder may
not sit inside the main clone or the checkouts folder, nor hold either, and
the inbox may not overlap any of the three.

The page's commit (#934) keeps its ledger, the list of files the page
wrote since the last commit, in `written.json` beside this config file:
outside the notebook, never committed.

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

### By itself, while the app runs

`serve`, and so the installed copy, gathers by itself: once at start, then
about a second after a model file is made or changed in any checkout (at
most five seconds while changes keep coming; a file still being written
waits until it is whole). An open page then redraws. The
rules above hold unchanged, so the command is only needed while the app is
not running, or for its dry-run report. `demo` never gathers.

- **Test pieces come too.** Every model file in a checkout is copied, and
  stays after the checkout deletes it. Archive it on the page.
- **Deleting a file from the synced folder alone does not stick** while a
  checkout still holds it: the next gather copies it back.
- **Write-ups are not gathered.** The page reads those from the main clone,
  so a write-up changed in another checkout shows once it is merged and
  pulled there.
- Each file copied, and each new failure, is a line in the log (see
  "Install"). One file that cannot be copied does not hold back the
  others, and a failed gather is tried again until it works
  (`service/src/autogather.rs`).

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

**Cards | Board** above the projects switches to the **board**
(`?view=board`): a column per status, and a card for every live project, its
pieces listed on it.

- **Drag a project** to another column to change its write-up's status.
- **Drag a piece** (any group or model) off its card into a column and it
  takes that status and becomes a card of its own. Drop it back on the card
  it came from, or press **Put back**, and it gives the status up. A piece
  only changes status here; Move (below) is what changes its place in the
  library, or its project.
- **Order within a column** is kept in the notebook's `board.yaml` (below).
  A card not placed there yet comes first. A project with no status, or an
  unknown one, sits in idea.
- **Not on it**: archived things, and superseded iterations with what is in
  them, each unless it has a status of its own. The printing column says
  nothing of the print queue.
- **Without a mouse**: Shift and an arrow key move the card or piece in
  focus. A finger scrolls. Escape puts back what is being carried.

It behaves like a physical board, mildly: a card takes a small tug to come
off, swings from where it is held, and nudges the cards it passes over
(`page/src/board-physics.ts` has the model). With reduced motion set on the
computer, cards are simply placed. A move is drawn at once and then saved;
a refused one goes back, and the page says why.

A write-up with no front matter, or front matter that is never closed, still
gets a card with what could be read (`service/src/writeup.rs`).

Since #927 a card also carries a strip of up to four model thumbnails, and
opens its project: the write-up's header (status, tags, description and
next step, read-only) over every model as a card (thumbnail, name,
formats; a model with no STL shows its 3MF's picture, or says so when there
is none). A model is a stem (see the
glossary). Clicking a model opens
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
description and tags, groups (#929) and models by name, notes by title or
file name. Each result says where it lives (a group its project and the
groups above it, a model its project or loose folder, a note its path);
name matches come before a project that only mentions the word. Picking a
project opens it, a group its level in the project, a model its viewer
(over its project), a note the **reader**. "Read the whole project" on a project page opens its
write-up there too. The reader renders the markdown (tables included; raw
HTML never), opens a relative link to another markdown document in the
same reader, loads a relative image through the doc route, opens external
links in a new tab, and leaves any other link as plain text. Its document
lives in the URL (`&doc=<path>`); closing it returns past every document
opened in it.

Since #929 a project page is an **outline** of the project's groups on the
left (each row folding, with a live count of the models and wanted models
below it), **breadcrumbs** across the top, and the open level on the right:
the project's top level, or a group with its name, description, kind, a
part's status (any group's, once the board gave it one) and an iteration's
state, each edited where it is shown.
Under it come its child groups as cards, sectioned by kind with the kind's
meaning, then the files directly in it, its wanted models, and entries
whose file is gone (shown as missing). **New** (the header's button, or
`c`) adds a group or a wanted model inside the open project; its default
follows the page: the kind the level already holds most of, the next level
down in an empty group (design, part, variation, iteration), a model where
files already are. The open group is in the URL (`&group=<id>`).

Since #932 every project, group and model can be **starred** or
**archived**: two buttons on its card (shown on hover or focus), in the
project's and a group's header, and in the model viewer. A starred thing
shows a filled star beside its name, and comes first: starred projects on
the front page in every order, starred groups and files among their
siblings (iterations keep their order), and starred matches in search. The
front page's **Starred** row links to every starred group and model. An
archived thing is gone from the grid, the outline, search and every count;
archiving a group hides everything inside it, and archiving the page being
looked at steps out to its parent. A page with archived things shows an
**Archived · N** chip that brings them back, dimmed, each with its
Unarchive button. Archiving never moves or deletes a file.

Since #930 any group, model or wanted model can be **moved** to any
group, in its project or another, or to a project's top level: **Move**
(beside star and archive on a card on hover, in a group's header, in the
viewer) opens a picker in search's slot that says where the thing is now
and lists every place it can go, its own project first; type to narrow,
Enter or a click moves it. A group is never offered itself, anything below
it, or where it already is. A group's, a model's or a wanted model's card
can also be dragged onto a row of the outline or onto another group's
card; the places it may land are marked while it is carried. A model in a
loose folder moves into a project from its viewer. Moving the group or
model that is open to another project takes the page with it. A move
changes placement only, and **no file on disk moves**. A model belongs to
the project whose `library.yaml` lists it, else to the project whose
folder holds it, so a model moved into another project (or a loose one
placed in a project) is shown and counted there. If that project's file
later stops parsing, it lists nothing, and the model shows again where its
folder puts it.

Since #933 the **print queue** docks on the right: one list in print order,
each row showing its project and the groups down to its model (the project
and its top group are links), a quantity
stepper, its state (a click cycles queued, printing, printed) and remove.
Drag a row above or below another to change the order, across projects too,
or focus its grip and press the up and down arrows. Printing sorts first and
printed last, so a row moves only among those of its own state; printed is struck
through, and "Clear printed" removes the printed rows. A printable model's
card and its viewer carry "Add to queue" (once queued it says so, and adds
one more); a group's page, and a project's top level, carry "Queue all N"
for the printable models below it that are not queued, superseded
iterations and anything archived skipped. A row belongs to the project
whose scan lists its model, else the one its path names. Project and group cards say how many of theirs are in
the queue. The header's printer button opens and closes the panel (kept in
the browser); closed, it shows how many prints are left. An outside edit
of `queue.yaml` redraws the panel like any other (#935); each write names
the queue as it was drawn when clicked, so an edit in between is refused.

Each row not yet printed also says **how long it takes to print**, its
quantity included, and the panel's head how long everything left takes. A
model file rarely carries a time, so the service slices each queued model in
the background with Bambu Studio's command line (it must be in
`/Applications`; no window opens), one at a time, usually in seconds. A 3MF
with print settings is sliced with those. Any other 3MF, an STL or an OBJ is
sliced as the file lies with stock ones (X2D, 0.20 mm Standard, PLA Basic, tree supports
where needed), and its time starts with `~`: a rough guess. Hovering a time
says which it was, or why there is none (a part too big for the bed, say, or
a model that is only a PLY, AMF or binary G-code).
A quantity counts as that many separate prints. Times are kept in
`print-times.json` beside the config file, outside the notebook; a model
file saved again is sliced again (`service/src/print_time.rs`).

Since #934 the header has a **commit** button counting the files the page
has changed since the last commit (a write-up field, a whole document, a
new project, a `library.yaml`, the queue, the supplies). It opens a card hung under it:
the branch the main clone has checked out, the page's own files (ticked),
then the files changed both by the page and by something else (an editor,
an agent), unticked, since they hold edits the page did not make; a
message field pre-filled with what the page did; and Commit. Commit
commits exactly the ticked files to that branch (`git commit --only`, so
anything staged by hand stays staged and out of it), as the clone's
configured author, with no attribution added, and shows the new commit's
short id; the count goes back to zero. A file changed only outside the page
is never listed. The card is off, and says why, while a merge, rebase,
cherry-pick or revert is in progress or no branch is checked out. Each file
is sent with the revision drawn when the card opened, so one that changed
while it was open is refused and the card redraws. The page **never
pushes, pulls, stashes or changes branch** (`service/src/commit.rs`).

Since #953 a project's top level, a group's page and a model's viewer each
carry a **Needs** list, edited in place: type a need and Enter (or click
"Needs measurements"), click its text to reword it, tick it when it is met,
or remove it. A met need stays, ticked, until it is removed. A group and a
model also list the unmet needs they inherit, each naming where it is set.
Cards show unmet needs, the first two by text and then how many more: a
project's card everything live inside it (superseded iterations left out),
a group's card its own and everything live below it, a model's card its own
only. Needs on archived things, or inside them, are not counted. The front
page's **Ready to print** chip keeps only the projects that are ready
(`?ready=1` in the URL); a project whose `library.yaml` cannot be read is
never called ready. Queuing something held adds it and shows a warning
naming what is unmet, and its queue row says it is not ready; nothing is
refused. One file decides all of it (`page/src/needs.ts`).

Since #954 "A supply" beside a new need offers the supplies still being
waited for, or takes a new one by name and whether it needs drying. The
front page lists every **supply** still waited for above the projects: its
name, its step, and links to what waits on it (something archived says so).
Its name, its Arrived and Dried ticks and whether it needs drying are
changed there or on any need that names it, and every card, the Ready to
print filter, the queue's rows and an open queue warning follow at once.
Unticking Arrived sets it back to ordered and unticks Dried. A met supply
leaves the list and still shows, met, on the needs naming it, where it can
be set back. `page/src/supplies.ts` decides all of it.

Since #955 "A test print" beside a new need picks a printable model of the
project and, if wanted, says what it checks. The need shows where the test
stands, read from the queue: to print (with "Add to queue"), queued,
printing, or printed. Clicking the model opens its viewer. Once its row is
printed, the need and the row both ask whether it **passed**; printed alone
meets nothing. Passed meets the need. Failed leaves it unmet and stops the
asking about every print of it there is now, and the next one asks again.
Either can be given at any time, with no row at all or with the model's file
gone (the need says so), and a passed test can be set back to unmet. The
model is found by its stem, so it and the need can each move to another
project. `page/src/test-prints.ts` decides where a test stands, `needs.ts`
what it holds.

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

**New** on the front page's header (or `c`) starts a project: a title, then
Create.
The service makes `projects/<folder>/README.md` from the notebook's own
template (`project_template`), with the title put in its `# ` heading and
today's date (the page's) in its `started`, `created` or `date` front matter
key, where it has one, and in place of every literal `YYYY-MM-DD`. The
folder is named from the title (lower-case letters, digits and dashes, at
most 60 characters) and never collides with an existing folder in the main
clone or the synced model folder, regardless of case: a second "Bench light"
gets `bench-light-2` (`service/src/new_project.rs`). Inside a project New
(and `c`) adds a group or a wanted model instead (#929, below).

**Safe writes.** Every write names the revision of the file as it was when
its edit began: when a field or the reader's editor opened, or the status
was chosen. A redraw while it is open, from a change notice or a reload,
does not move that revision. Only the page's own writes move it on, so two
saves in a row are not refused. A file that changed on disk since the edit
began is never overwritten: the write
is refused, nothing is written, and the page shows the file as it is now (a
field edit reads the library again and says so above the page; the reader
shows the new content, with the unsaved text kept beside it to copy from).
A write goes to a temporary file beside the target and is renamed over it,
so the file is always whole (`service/src/files.rs`). Outside the inbox (see
"The download inbox") the page never writes a model file, and never deletes
or renames anything.

**Loopback only.** The service binds `127.0.0.1`, refuses a request whose
`Host` is not a loopback name with its own port, and refuses a write whose
`Origin` is not its own page (`service/src/server.rs`). Besides commits
(#934), it writes these files in the notebook: each project's
`library.yaml`, the notebook's `queue.yaml`, `supplies.yaml` and `board.yaml`
(all below),
and markdown (write-ups and notes, as above, and a kept download's README).
Two things write model files, in the synced folder only: the automatic
gather (above), and Keep, which puts a download in a new folder. Neither
deletes or moves one there.

The routes:

- `GET /api/projects`: every project as `service/src/scan.rs` describes it,
  with its models and sources, the loose model folders, the notes and the
  supplies, read from disk on every request.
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
- `POST /api/projects/<id>/groups`, `PATCH /api/projects/<id>/groups/<group>`
  and `POST /api/projects/<id>/wanted` (#929): create a group, change one,
  add a wanted model. Each JSON body names the `revision` of the project's
  `library.yaml` the page read; each answers the project scanned afresh,
  and the `revision` the write itself left (someone may have saved the file
  between the two).
  409 when the file changed on disk since (nothing is written; the page
  reloads), 422 for a request that is wrong.
- `PATCH /api/projects/<id>/flags` (#932): `{revision, group? | model?,
  starred?, archived?}` stars or archives the project itself, or the group
  or model (a stem with a file in the project) named, with the same
  answers; 404 for a group or model that is not there.
- `PATCH /api/projects/<id>/status`: `{revision, group | model, status}`
  gives the group or model named a status of its own, an empty one clearing
  it, with the flags' answers. A project's own status is its write-up's.
- `POST /api/projects/<id>/needs` (#953): `{revision, group? | model?,
  text}` adds a need to the project itself, or to the group or model (a stem
  with a file in the project) named, and answers its `id`; `PATCH
  /api/projects/<id>/needs/<need>` `{revision, group? | model?, text?,
  done?}` changes one, and `DELETE` of that path `{revision, group? |
  model?}` removes it. The answers are the group writes'; 404 for a need
  that is not there, 422 for an empty text or a need of a kind this version
  does not know (`service/src/needs.rs`). With `supply` in place of `text`
  (#954) the need waits on a supply: `{id}` names one, and `{name,
  needs_drying?, revision}` makes one against `supplies.yaml`'s revision,
  writing both files or neither (as a move does); the answer then also has
  `supplies` and the `supplies_revision` the write left. Such a need can
  only be removed; a change is refused with 422. With `test`, the stem of a
  printable model of the project, the need is a test print (#955) and `text`
  is optional; `done: true` says it passed.
- `POST /api/projects/<id>/needs/<need>/fail` (#955): `{revision, queue,
  group? | model?}` says a test print failed, `queue` being the revision of
  `queue.yaml` the page drew, so a print the page has not shown is never
  judged. A printed row with no `print` id is given one, and then both files
  are written or neither. The answer also has `queue`, read afresh; 409 when
  either file changed since, 422 for a need of another kind.
- `PATCH /api/supplies/<id>` (#954): `{revision, name?, state?,
  needs_drying?, dried?}` changes one supply, `revision` being
  `supplies.yaml`'s, and answers `{supplies, revision}`; the statuses are
  the group writes', 404 for a supply that is not there.
- `POST /api/move` (#930): `{from: {project, revision}, group | model |
  wanted, to: {project, revision, group}}` moves a group (with everything
  below it), a model or a wanted model to a group, or to a project's top
  level (`group` null); a loose model names no `from`. Across projects it
  writes both files, **both or neither**: both are written beside their
  targets first, and if the second rename fails the first file is put back
  as it was (`service/src/moves.rs`); if even that fails, the answer (500)
  says the move is torn, which file holds it, and where the other file's
  new text was kept. An id the destination already uses is replaced; the
  answer gives each moved group's or wanted model's id and the projects
  written, scanned afresh. Refused: a group into itself or below it,
  anything into where it already is, a model path that is not a plain
  relative path inside the synced folder (422), a stale revision on either
  side (409). The scan ignores such a path listed in a hand-edited file,
  and one whose folder or file resolves, through a symlink, outside the
  synced folder: nothing outside it is ever listed.
- `GET /api/source/<path>`: a markdown document's raw text and revision
  for the reader's editor, confined like the doc route, with `editable`
  saying whether `PUT` takes it; `PUT` writes its whole text (#931).
- `PATCH /api/writeup/<id>`: one field of a project's write-up (#931).
- `POST /api/projects`: a new project from the template (#931).
- `GET /api/commit` and `POST /api/commit` `{message, files: [{path,
  revision}]}` (#934): what the page changed since the last commit, and
  the commit of the files named; 409 while a merge or rebase is in
  progress, on a detached `HEAD` or when a file changed since it was
  drawn, staging nothing.
- `GET /api/inbox`, `GET /api/inbox/picture/<file>`, `POST
  /api/inbox/keep` `{file, revision, date, title?, source?, project?}` and
  `POST /api/inbox/skip` `{file, revision}`: the download inbox. 409 when
  the file is gone or changed since it was drawn, 422 when it cannot be
  filed; nothing is done either way.
- `GET /api/picture/<path>`: the picture a 3MF in the synced model folder
  carries, confined like the file route.
- `GET /api/queue` and its writes (#933): `POST /api/queue` `{revision,
  models}` adds, `PATCH /api/queue/<index>` `{revision, qty?, state?, to?}`
  (`to` is the index the row moves to),
  `DELETE /api/queue/<index>` `{revision}` and `POST
  /api/queue/clear-printed` `{revision}`. Each row carries its print
  `time`. Each write answers the queue read afresh; the statuses are the group writes'.
- `GET /api/board` and `PATCH /api/board` `{revision, column, cards}`: the
  board's order, and one column's set afresh. The write answers `{board,
  revision}`; the statuses are the group writes'.

Each write names the revision it was based on and is answered 409, with
the file as it is now, when the file changed on disk since; the routes'
bodies are in `service/src/server.rs`'s header. The scan's projects carry
their write-up's `revision`.

## The download inbox

Models downloaded from the web wait in one synced folder, the config's
`inbox`; the front page's **Downloads** section shows each as a card, with
the picture, title, designer, license and print profile a 3MF carries.

- **Keep** files it, in one click: the model goes to
  `models/downloaded/<name>/` in the synced model folder, and a `README.md`
  saying where it came from to the same path in the main clone, for the
  commit button to commit. The name comes from the title and never collides
  with an existing folder, here or in another checkout. Only once the copy has been read back and the
  README written does the file leave the inbox.
- The chevron opens what can be said first: another title, the link to its
  public page, and a project, which files it under
  `projects/<id>/models/<name>/` instead. No 3MF names its public page, so
  one from MakerWorld offers a search for it, and its README links that
  search when no link was given.
- **Skip** moves it to the inbox's own `skipped` folder. Nothing is deleted;
  empty that folder by hand.
- Files with the same bytes are one card, and one the synced model folder
  already holds says where. A 3MF that does not open or an STL that is cut
  short, usually one still syncing or being unpacked, cannot be kept yet;
  other formats are not checked, so let those finish first. Files that are not models are named below the
  cards: unpack a zip into the inbox by hand. Subfolders are not looked at.

A model with no STL shows the picture its 3MF carries on its card, waiting
or kept, and once kept in the viewer too.

To set it up:

1. Install a copy of the app that has the inbox (see "Install"): an older one
   refuses a config that names it.
2. Make the folder, beside the synced model folder and not inside it, add
   `inbox` to the config and restart the app.
3. On each computer, point the slicer's download folder at it (Bambu Studio:
   Preferences), and save browser downloads of models there. Where the sync
   service can keep files online only, set this folder to stay on the
   computer that runs the app, since it reads every file in it.

`service/src/inbox.rs` has the rules.

## queue.yaml

The print queue lives in `queue.yaml` at the root of the main clone
(`service/src/queue.rs` is the reader and writer). With no file the queue
is empty; the first add writes it. Version 1:

```yaml
version: 1                # required; another version is not read
rows:                     # in print order; a new row goes last, the page moves them
  - model: projects/example/models/box-85mm   # repo-relative stem, as in library.yaml
    qty: 1                # 1 to 999
    state: queued         # queued | printing | printed
    print: p7x2k9d        # printed rows only, generated: which print this is (#955)
```

- **Adding** takes printable models only. A model with a row not yet
  printed gets one more on that row; otherwise a new queued row of one is
  appended. One add may name several models (Queue all); one that cannot
  be added refuses them all.
- **`print`** tells one print from the next, for a test print's verdict. A
  row gets a fresh one each time it becomes printed and loses it when it
  leaves that state. One marked printed by hand has none and still counts;
  failing its test gives it one.
- **Kept, not dropped.** A row whose model file is gone stays, is written
  back untouched and shows as missing. Keys this version does not know are
  kept.
- **Never overwritten blind**, by `library.yaml`'s rules: a write naming a
  revision the file no longer has is refused and writes nothing; a file
  that does not parse or names another version refuses every write until
  fixed by hand; a write is a temporary file renamed over the old one.
  Comments in a hand-edited file do not survive a write from the page.

## supplies.yaml

The supplies live in `supplies.yaml` at the root of the main clone
(`service/src/supplies.rs` is the reader and writer). With no file there are
none; the first new supply writes it. Version 1:

```yaml
version: 1                # required; another version is not read
supplies:                 # in the order they were added
  - id: s9m2c4d           # generated, stable: what a need names
    name: ASA, black
    state: ordered        # ordered | arrived
    needs_drying: true
    dried: false          # only ever true once arrived, on one that needs drying
```

- **Only what is waited for.** Every write to the file drops the supplies no
  need names in any project, archived things included. While any project's
  `library.yaml` cannot be read, nothing is dropped, since that file may
  name one. Removing the last need for a supply writes only `library.yaml`;
  the supply leaves the page at once and the file at its next write.
- **Adding by hand: write the need first.** A supply no need names is
  dropped at the next write to this file.
- **Read tolerantly.** A null reads as absent, a bare number or `true` as
  text, and an unknown state as ordered. Only a supply with no `id` makes
  the file unreadable. What a write did not touch goes back as it was, and
  keys this version does not know are kept.
- **Never overwritten blind**, by `queue.yaml`'s rules above. While the file
  cannot be read, needs naming a supply say so and count as unmet.

## board.yaml

The order of the board's cards lives in `board.yaml` at the root of the main
clone (`service/src/board.rs` is the reader and writer). With no file no
card is placed; the first card put down writes it. Version 1:

```yaml
version: 1                # required; another version is not read
columns:                  # by status; each column's cards, top first
  designing:
    - project:example                         # a project's folder
    - group:example/g4k7q2x                   # a group's id in its library.yaml
    - model:projects/example/models/box-85mm  # a model's stem
```

- **Order only.** A card's column is its status, in its write-up or its
  `library.yaml`, never this file: a card listed under a column it has left
  is passed over. Deleting the file loses the order and nothing else.
- **A group moved to another project** keeps its place, and so do the groups
  in it: the move renames their cards here. If this file cannot be read or
  written the move still happens, and those cards come first.
- **Never overwritten blind**, by `queue.yaml`'s rules above. While it cannot
  be read, cards still change column and the page says their order is not
  kept.

- `GET /api/events`: the change stream (#935), server-sent events. The
  service watches the main clone, the synced model folder and the inbox and sends one
  `change` event per run of changes (a checkout or a gather run is one), so
  an open page refetches the scan and redraws in place: same project, same
  scroll, same open sheet, nothing typed lost. Git's own folder and editor
  temp files never count (`service/src/watch.rs`); a refetch that answers
  what the page already shows draws nothing (`page/src/live.ts`). A run
  that lasts longer than two seconds (a large gather) sends a notice every
  two seconds while it lasts. An edit left open across a redraw still
  saves against the `library.yaml` it was opened on, so an outside change
  to that file is refused when the edit is saved, never overwritten.

The page's design tokens (`page/src/design/tokens/`) and webfonts
(`page/public/fonts/`) are byte-for-byte copies of client/web's, made by
`pnpm copy-design`; `page/src/design/drift.test.ts` fails when they drift.

## library.yaml

A project's groups live in `library.yaml` in its folder in the main clone
(`service/src/groups.rs` is the reader and writer). A project without one
has every model at its top level; the first group created from the page
writes it. Version 1:

```yaml
version: 1                # required; another version is not read
starred: false            # the project's own flags (#932)
archived: false
needs:                    # what it is waiting for (#953); left out when there are none
  - id: n4k7q2x           # unique among the needs beside it
    kind: other           # free-form; a kind not listed here is kept, shown, never changed
    text: Needs measurements
    done: false           # true once met
  - id: n8c3d5f
    kind: supply          # waits on a supply (#954); its state is never kept here
    supply: s9m2c4d       # an id in supplies.yaml
  - id: n2t6w8r
    kind: test            # waits on a test print (#955)
    model: projects/example/models/fit-test   # the stem to print first, wherever it is now
    text: Fits the rail   # what it checks; may be empty
    done: false           # true once it passed
    failed: [p7x2k9d]     # once failed: the prints judged, by queue.yaml's `print`
groups:                   # array order is display order
  - id: g4k7q2x           # generated, stable, never changed: a rename keeps it
    name: Box
    kind: part            # design | part | variation | iteration | group
    parent: null          # another group's id, or null for the top level
    note: null            # its description
    state: null           # iteration only: current | superseded
    status: null          # optional: idea, researching, designing, printing, done, shelved
    starred: false
    archived: false
    needs: []             # as the project's
models:                   # only models placed somewhere; an unlisted model sits at the top level
  - path: projects/example/models/box-85mm   # repo-relative stem, no extension
    group: g4k7q2x
    name: null            # display-name override (shown for a missing entry)
    note: null
    status: designing     # as a group's; left out when it has none
    starred: false
    archived: false
    needs: []             # as the project's
wanted:                   # models with no file yet
  - id: w9m2c4d
    name: Lid
    source: null          # an http(s) link, or null for an own design
    group: g4k7q2x
```

- **Iterations.** Among the iterations under one parent exactly one is
  current. A new iteration is the current one; making one current makes its
  siblings superseded; a group that becomes an iteration is superseded if a
  sibling is already current; if the current one stops being an iteration,
  the last remaining sibling takes over. The current one is never
  superseded directly: another is made current.
- **Read tolerantly.** A `parent` or `group` naming nothing, or parents that
  loop, show at the top level; the file is left as it is. An entry whose
  model file is gone is kept, written back untouched, and shown as missing.
  Keys this version does not know are kept.
- **Never overwritten blind.** A file that does not parse, or names another
  version, shows its models at the top level with the reason, and refuses
  every write until it is fixed by hand. A write against a file that
  changed on disk since the page read it is refused and writes nothing. A
  write goes to a temporary file beside it and is renamed over it, so it
  is whole or absent. Comments in a hand-edited file do not survive a write
  from the page.
- **Star and archive** (#932). The project, each group and each model entry
  carry `starred` and `archived`. Flagging a model with no entry writes one
  at the top level; an entry left carrying nothing is dropped,
  unless it is what places the model in this project (one moved in from
  elsewhere). Counts are of
  live things: an archived model, or one inside an archived group, is not
  counted, though an archived group still counts what it holds. The scan
  returns archived things, marked.
- **Status.** A group or a model with one has its own card on the board. It
  stays when a group changes kind, and an entry carrying only a status is
  kept.
- **Needs** (#953) sit on the project, a group or a model entry, and move
  with the group or model that carries them, to another project too. An
  entry carrying only needs is kept. A wanted model carries none, and the
  needs of an entry whose file is gone are kept but not shown. A null
  reads as absent, and a need a write did not touch goes back as it was.
- **Models are never moved on disk.** A group is a view over the files.

## Install: start it at login

The installed copy is a macOS login item (a LaunchAgent), installed by hand
from a checkout, like hummingbird's glance host. No deploy script touches
it, and it never updates itself: to move it to a newer checkout, install
again.

1. Write the config (see "Configuration" above) with the real paths. The
   installed copy reads it at every start, so later edits to it need only a
   restart (`launchctl kickstart -k gui/$(id -u)/net.twinion.print-library`),
   not a new install.
2. If the synced model folder is still empty, run the gather first (see
   "Gather" above).
3. From `tools/print-library`:

   ```sh
   install/install.sh install      # builds, installs, loads, waits for the page
   ```

   It builds the service (`cargo build --release`) and the page (`pnpm
   install --frozen-lockfile && pnpm build`), copies both to
   `~/Library/Application Support/print-library/` (so a later pull, or a
   pull request's build in the same checkout, never changes the running
   copy), writes `~/Library/LaunchAgents/net.twinion.print-library.plist`
   from `install/net.twinion.print-library.plist`, loads it, and waits up
   to 30 seconds for the page to answer. Then open
   `http://127.0.0.1:4925/`.

Options: `--port <n>` (default 4925; 4926 and 4927 are refused, being the
demo and live rigs' ports, so a pull request's build always runs beside the
installed copy), `--config <path>` (default: `$PRINT_LIBRARY_CONFIG`, else
`~/.config/print-library/config.toml`; its absolute path goes into the
plist), `--no-build` (install what `target/release` and `page/dist` already
hold). The login item passes `--port` itself, so the config's `port` does
not apply to the installed copy.

Running the install again replaces the one login item and the one installed
copy: it unloads the old one first, so there is never a second. The log is
`~/Library/Logs/print-library.log`; if the page does not answer, the install
prints its end and exits non-zero.

```sh
install/install.sh uninstall    # unloads it, removes the plist and the installed copy
```

The uninstall keeps the config and the log, and says so when there was
nothing to remove. It keeps the commit's ledger (`written.json`) and the
print times (`print-times.json`, safe to delete) too: both sit beside the
config, so the installed copy and the live rig share them when they run on
the same config. Neither file in `install/` holds a real path: the
install fills the template's placeholders from your home folder and your
config. `install/test-install.sh` tests both commands against a temporary
home folder, with stand-ins for `launchctl` and `curl`, so it never touches
the machine's own login items.

## Demo: the fixture library

```sh
cd tools/print-library && cargo run --release -- demo     # http://127.0.0.1:4926/
```

`demo` builds a fresh copy of `fixture/` in a new temp folder (a git repo
dated from `fixture/history.toml`, a synced model folder, a config naming
them) and serves it. It never reads the real notebook. The fixture is made
up: one large project with designs, parts, variations and iterations (and
one model with no STL), its `library.yaml` nesting them with an empty part,
a wanted model and an entry whose file is gone, and needs on the project, a
group and a model (one of them met); a few flat ones; one
write-up with no front matter, one whose front matter is never closed; two
loose model folders; a few notes under `kb/` and `resources/` (one with
an image), linked to and from the herb planter's write-up; a `queue.yaml`
with rows from two projects (one printing, one printed, one whose file is
gone); a `supplies.yaml` with two supplies still ordered, one of which
needs drying and holds up two projects (the herb planter and the tool
wall); a shelf bracket whose one unmet need is a test print; an inbox with a 3MF there twice, an STL, a file the library already
holds and a zip; and an invented project template (`templates/project.md`) that the
demo's config names, so New works. The copy's git config names an invented
author, so Commit works. Everything the page writes, and every commit,
goes into the temp copy.

Two rigs in `docs/agents/rigs.yaml` run the page: `print-library-demo`
(the fixture, fresh on every start) and `print-library-live` (the
operator's real notebook through their own config, on port 4927 so it runs
beside an installed copy; agents never start it).
