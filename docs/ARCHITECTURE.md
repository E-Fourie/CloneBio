# Architecture

CloneBio is an Electron desktop app written in plain JavaScript. There is no build step: the files in `app/` are the files that run, loaded by `app/index.html` with ordinary script tags. This document says how the code is divided, what a document looks like, where data lives, how it is checked, and the rules that keep the work our own.

## 1. Layers

Each file belongs to one layer, and a layer may use only the layers listed for it. `test/arch/layers.json` is the map and `test/arch/imports.test.js` enforces it; a reviewed list of exceptions in that file records every debt, each with a reason.

| Layer | Where | May use | What goes there |
|---|---|---|---|
| data | `app/js/data/` | nothing | Tables (enzymes, codon usage, help text, feature library). Each source and licence is recorded in `licences/inventory.json`. |
| core | `app/js/core/` | data | Pure code: parsing and writing formats, coordinates and locations, digests, gels, primers and PCR, thermodynamics, cloning and assembly, alignment, editing and the operation log, figures. No page, no files, no clock of its own, no network. |
| store | `app/js/store/`, `app/js/library-store.js` | core, data | Rules for what is kept: the sidecar record formats, drafts, versions, identity, device state. Still pure: they decide, the host does the writing. |
| ui | `app/js/views/`, `app/js/*.js` | core, data, store, the renderer host | Everything that touches the page: views, dialogs, the sidebar, menus. |
| host (renderer) | `app/js/host.js` | nothing | The one place the page talks to the desktop bridge. |
| host (main) | `electron/`, `scripts/` | core, data, store | The Electron main process: windows, native dialogs, files, the hidden folder, updates. Writes are atomic. |

Why: code in `core` can be run by the unit tests, the command line (`bin/clonebio.js`, which needs no Electron) and the window alike, so a result never depends on how it was asked for.

Every core file is a small module that works as a script in the page and as a CommonJS module in Node (the "UMD" header at the top of each). Core files opt in to type checking with `// @ts-check` on their first line; `types/typed-files.json` is the list that only grows, and `npm run typecheck` runs it.

## 2. The data model

A document is plain data:

```
{ name, molecule: 'DNA' | 'protein', seq, circular, features: [feature], primers: [], meta }
feature = { id, type, name, strand: 1 | -1 | 0, locations: [{ from, to, strand }], qualifiers: { key: [values] }, color }
```

- Positions are 0-based and half open on the top strand. `from > to` means a part that runs over the origin of a circular sequence. `core/coords.js` and `core/location.js` are the only places that convert to and from the 1-based text of file formats.
- A feature has no identity beyond a counter inside one document, so versions are compared by what a feature is (`core/docdiff.js`).
- Every change to a document goes through the operation log (`core/oplog.js`): a patch holds the change in both directions, undo and redo are derived from the log, and the history saved in a file is a text record of it.
- A figure is a list of drawing items (`core/scene.js`) written as SVG or PDF; the map, the rows and the gel each have a builder in `core/figures.js`.
- A record of a run (`core/provenance.js`) names its inputs by SHA-256 fingerprint, holds the settings (never a sequence), the tool version and the fingerprints of the outputs, and can be replayed.

## 3. Where things are kept

- **Your files are the library.** A bench maps to folders of your own sequence files. Opening a file changes no byte; the first Save adds one identifier line (`/clonebio_id`) so notes and attachments can follow the sequence when it is moved or renamed.
- **The hidden folder `.clonebio`** beside a person's files holds attachments, notes, named versions and run records, one small file per item, plus objects stored once by hash. It is made only when the person asks for something that needs it. Deleting it loses those items and nothing else.
- **App data** (per computer, not in the person's folders): settings, device state (open tabs, benches), drafts and recovery copies, automatic snapshots before destructive edits, crash reports (local only, never sent).
- Nothing important lives in a hidden database or in browser storage. Portable mode keeps everything beside the program with a marker file.

## 4. The window and the main process

The page asks the main process for anything that touches the disk or a native dialog, through a small bridge (`electron/preload.js`, used only through `app/js/host.js`). The main process checks every path against the files the person has granted. Saves are atomic (write a temporary file, then rename), with rolling backups. The Content Security Policy forbids network connections from the page; the only network uses are the optional update check, installing an update on request, and an optional online sequence search that the person starts.

## 5. How it is checked

| Check | Command | What it guards |
|---|---|---|
| Unit, property, fuzz, golden and worked-example tests | `node --test test/` (not plain `node --test`) | Behaviour, with sources cited for every golden number (`test/worked/`) |
| Layer map and typed files | part of the above (`test/arch/`) | The rules in section 1 |
| Types | `npm run typecheck` | Core files that opted in |
| Name guard | `npm run check:names` | No other program is named anywhere (section 6) |
| Licence audit | `node scripts/licence-audit.js` | Every shipped package and data file is in the inventory with an allowed licence |
| Real-app scenarios | `npm run e2e` (needs the `electron` package installed) | The window, the files it writes, restarts, and the structure and geometry of the map, rows, gel and trace |
| Performance budgets | `npm run test:perf` | Time limits on a fixed workload |

The scenarios in `test/e2e/` start the real app on temporary folders with the native dialogs stubbed. Drawing is checked by structure (counts, positions, text, how much of a canvas is ink), never by comparing pixels, so a font change does not break a test.

## 6. Clean-room rules

CloneBio is written from published standards, papers and its own code. Nothing is taken from another program's source, files, screens or documentation.

- A formula or a table cites its published source next to it (a paper, a standard, a database release). Numbers used as expected values in tests have the derivation written above them.
- File formats are implemented from their specifications. A format that is owned by another program is read only, and never written.
- No code, comment, test, commit message, help text or interface string names another bio-software product. `npm run check:names` fails the build if one does, and `.github/workflows/check.yml` runs it on every change.
- Behaviour is described by what CloneBio does, not by comparison with other programs.
- Third-party code is added only with its licence in `licences/inventory.json`, and only if the audit passes. There is no new heavy dependency without that check (the PDF writer in `core/scene.js` is our own for this reason).

## 7. Adding something

1. Put the logic in `core` (or `store`), with a test beside the others in `test/`.
2. If it reads data, add the source and licence to the inventory.
3. Add the view or the menu item in the existing style; reuse the existing classes.
4. If it touches the disk, add a host call in `electron/` that checks the path, and a scenario in `test/e2e/scenarios/`.
5. Opt the core file in to type checking and add it to `types/typed-files.json`.
6. Write a short plan (in the pull request or an issue) for anything that changes what is stored.
