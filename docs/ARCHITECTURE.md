# Architecture

CloneBio is a native desktop program written in Rust: an egui window (`clonebio-app`), the science in a pure library (`clonebio-core`) and a command line and agent server (`clonebio-cli`). There is no web view and no JavaScript. This document says how the code is divided, what a document looks like, where things are kept and how it is checked. Version 1 was an Electron app; its source is in the git history of the `main` branch, and the comments "port of ..." in the Rust code refer to it as `main:<path>`.

## 1. Crates

Each crate may use only the crates listed for it.

| Crate | May use | What goes there |
|---|---|---|
| `clonebio-core` | nothing of ours | Pure code: parsing and writing file formats, coordinates and locations, digests, gels, primers and PCR, thermodynamics, cloning and assembly, alignment, the design tools, editing and the operation log, figures, the scripting object. Also the data tables (`data/`). No window, no files of its own, no clock, no network. |
| `clonebio-store` | core | Rules for what is kept: the sidecar record formats, drafts, versions, identity, device state, the library store. Still pure: they decide, the host does the writing. |
| `clonebio-host` | core, store | The computer: files and folders, atomic writes, backups, the hidden folder, roots, crash reports, the portable mode. Everything takes a platform value (data folders, clock, ids) so it runs on temporary folders in tests. |
| `clonebio-net` | core | The network and the binary readers that need it: the one transport door, the update check and the Mac replace step, the online sequence search, protein and structure fetch, BAM reading. |
| `clonebio-app` | all of the above | The window: views, dialogs, the sidebar, menus, theme, the glue between them and the host. |
| `clonebio-cli` | core, store, host | The `clonebio` command line and the agent server (`clonebio mcp`). |

Why: code in `clonebio-core` runs the same from the window, the command line, the agent server and the tests, so a result never depends on how it was asked for.

## 2. The data model

A document is plain data:

```
{ name, molecule: "DNA" | "protein", seq, circular, features: [feature], primers: [], meta }   // formats::Doc
feature = { id, type, name, strand: 1 | -1 | 0, locations: [{ from, to, strand }], qualifiers: { key: [values] }, color }
```

- Positions are 0-based and half open on the top strand. `from > to` means a part that runs over the origin of a circular sequence. `coords.rs` and `location.rs` of `clonebio-core` are the only places that convert to and from the 1-based text of file formats.
- A feature has no identity beyond a counter inside one document, so versions are compared by what a feature is (`docdiff.rs`).
- Every change to a document goes through the operation log (`oplog.rs`): a patch holds the change in both directions, undo and redo are derived from the log, and the history saved in a file is a text record of it.
- A figure is a list of drawing items (`scene.rs`) written as SVG or PDF; the map, the rows and the gel each have a builder in `figures.rs`.
- A record of a run (`provenance.rs`) names its inputs by SHA-256 fingerprint, holds the settings (never a sequence), the tool version and the fingerprints of the outputs, and can be replayed.

## 3. Where things are kept

- **Your files are the library.** A bench maps to folders of your own sequence files. Opening a file changes no byte; the first Save adds one identifier line (`/clonebio_id`) so notes and attachments can follow the sequence when it is moved or renamed.
- **The hidden folder `.clonebio`** beside a person's files holds attachments, notes, named versions and run records, one small file per item, plus objects stored once by hash. It is made only when the person asks for something that needs it. Deleting it loses those items and nothing else.
- **App data** (per computer, not in the person's folders): settings, device state (open tabs, benches), drafts and recovery copies, automatic snapshots before destructive edits, crash reports (local only, never sent).
- Nothing important lives in a hidden database or in browser storage. Portable mode keeps everything beside the program with a marker file.

## 4. The window and the host

The window (`clonebio-app`) is one process. It asks the host crate for anything that touches the disk and the net crate for anything that touches the network, through plain function calls; there is no bridge and no second process. The host checks every path against the files the person has granted. Saves are atomic (write a temporary file, then replace), a backup is made before a replace, and a file changed by someone else since it was opened is a conflict, never silently overwritten. Native open and save windows are the `Dialogs` trait, implemented by the app.

## 5. How it is checked

| Check | Command | What it guards |
|---|---|---|
| Tests | `cargo test --workspace` | Behaviour: unit, golden corpus (`crates/clonebio-core/tests/corpus`), pinned outputs of the Electron version (frozen fixtures), fuzz and property tests, independent-tool checks (`scripts/verify/`, `docs/rust-rewrite/VERIFICATION.md`), the window's scenarios without a window |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | No warnings, with the few deliberate exceptions in `Cargo.toml` |
| Name guard | `python3 scripts/scan_names.py` | No other program is named anywhere (section 6) |
| Notices | `python3 scripts/gen-rust-notices.py --check` | `THIRD-PARTY-NOTICES-RUST.txt` matches `Cargo.lock` |

All four run on every push and pull request (`.github/workflows/check.yml`). Drawing is checked by structure (counts, positions, text), not by comparing pixels, so a font change does not break a test. `docs/rust-rewrite/TESTING.md` says what each test file covers.

## 6. Clean-room rules

CloneBio is written from published standards, papers and its own code. Nothing is taken from another program's source, files, screens or documentation.

- A formula or a table cites its published source next to it (a paper, a standard, a database release). Numbers used as expected values in tests have the derivation written above them.
- File formats are implemented from their specifications. A format that is owned by another program is read only, and never written.
- No code, comment, test, commit message, help text or interface string names another bio-software product. `python3 scripts/scan_names.py` fails the build if one does, and `.github/workflows/check.yml` runs it on every change.
- Behaviour is described by what CloneBio does, not by comparison with other programs.
- A new crate is added only with a licence compatible with Apache-2.0, and it appears in `THIRD-PARTY-NOTICES-RUST.txt` (`python3 scripts/gen-rust-notices.py --check` fails otherwise). There is no new heavy dependency without a reason (the PDF writer in `scene.rs` is our own for this reason).

## 7. Adding something

1. Put the logic in `clonebio-core` (or `clonebio-store`), with a test beside the others in `crates/*/tests/`.
2. If it reads data, add the table under `crates/clonebio-core/data/` and its source and licence to `NOTICE.md`.
3. Add the view or the menu item in the existing style; reuse the existing widgets.
4. If it touches the disk, add a host call in `clonebio-host` that checks the path, with a test on a temporary folder.
5. Write a short plan (in the pull request or an issue) for anything that changes what is stored.
