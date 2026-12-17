# The print library

A local tool over the operator's private 3D printing notebook (plan #924).
The notebook repo stays the truth: this tool reads and writes files, holds
no database of record, and never calls hummingbird's authority.

Today it is one binary with one command, **gather**. Later slices add the
page, served on loopback only.

```
tools/print-library/
  Cargo.toml     its own cargo workspace (joins neither client/ nor server/)
  service/       the `print-library` binary
```

CI: `.github/workflows/print-library.yml` runs `cargo clippy --workspace
--all-targets -- -D warnings` and `cargo test --workspace` here on every PR
that touches this folder. Tests run on an invented fixture notebook built by
`service/tests/gather.rs`, never on the real one.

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

## Configuration

One TOML file, read from `--config <path>`, else `$PRINT_LIBRARY_CONFIG`,
else `~/.config/print-library/config.toml`. Real paths go only there, never
in this repo. The paths below are made up:

```toml
main_clone = "/Users/someone/notebook"            # the notebook's main clone
checkouts = "/Users/someone/notebook-checkouts"   # the folder holding its other checkouts
models = "/Users/someone/Synced/notebook-models"  # the synced model folder
port = 4925                                       # optional: the page's port, for later slices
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
