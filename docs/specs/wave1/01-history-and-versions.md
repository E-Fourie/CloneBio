# Spec 01 (Wave 1): An operation log with undo and redo, named versions, automatic snapshots, and a feature-aware comparison (F3 + F5)

Status: built on 12 November 2026, except where "Not built" says otherwise. The look of the interface is unchanged; the only addition is a Versions block under the existing History tab.

## 1. Current state (before this work)

- **Undo** was a list of whole documents. `createHistory` in `app/js/core/edit.js` kept one full document per step plus the selection, a label and a time; undo and redo moved a pointer. It was used by the workbench in `app/js/views/workbench.js` (four commit sites: typing and pasting in `applyPlan`, `toggleTopology`, `commitFeatures`, and `setName`; the History tab lists the states and `goto` jumps to one). The menu and shortcuts already existed (`undo` and `redo` in `app/js/app.js`, Cmd/Ctrl Z and Shift Z, and the workbench context menu).
- **History in the file.** The list of labels is written into GenBank and EMBL files as `meta.history` (`core/formats.js`, `core/idpatch.js`) and read back. That is a text record only; nothing could rebuild a document from it.
- **Saving safely** (Wave 0 spec 01) keeps rolling backups and recovery drafts in app data (`electron/drafts-host.js`, `electron/savefile.js`). They protect against a crash or a bad save, not against an edit the person later regrets.
- **The sidecar** `.clonebio` (spec 01 section 5.2; `app/js/store/sidecar.js`, `electron/sidecar-host.js`) exists, is made only on an explicit action (attach, note), and holds `attachment`, `note`, `run` and `anchor` records.
- There was no comparison of two versions of a sequence anywhere.

## 2. Requirements

Operation log (F3)

- R-1 MUST: a change to a document is described by a patch that holds the change in both directions (the sequence as one splice, every other field as a whole old and new value). Applying a patch to a document it was not made for fails with an error and never produces a document.
- R-2 MUST: every edit made through the workbench appends one operation record `{ id, kind, label, at, selBefore, selAfter, patch }`. `kind` is `sequence`, `annotations`, `topology`, `rename` or `other`.
- R-3 MUST: undo, redo and "go to step N" are derived from the log. With every document held for speed forgotten, they still give the documents the edits produced. Where a document is still held, the very same object is returned, so a tab is not left marked as changed after undoing back to the saved state.
- R-4 MUST: the whole log is a list of events (`op`, `undo`, `redo`, `goto`, `compact`); folding it over the document the log started from (`replay`) gives the same position and document the history shows.
- R-5 MUST: an edit after an undo removes the undone records from the line that can be redone, but they stay in the log.
- R-6 MUST: past the step limit (300) the oldest records are folded into the starting point and their names are kept (`archive`), so the history saved in the file stays whole.
- R-7 MUST: the log is plain data that can be written out and replayed.
- R-8 MUST: nothing the log hands out can change a record it holds.
- R-9 MUST: random sequences of edits, undos, redos and jumps always agree with a replay of the log.
- R-10 MUST: the History tab, the saved history record and the context menu behave as before (same rows, same labels, same archive rule).
- R-11 MUST: no new menu item, shortcut or look; the existing undo and redo commands drive the log.

Comparison (F5)

- R-20 MUST: two identical documents compare as the same.
- R-21 MUST: the sequence difference is a list of edits in the coordinates of the older sequence; features are paired by what they are (type, name, place carried through those edits), so an edit before a feature does not make it look moved.
- R-22 MUST: each feature is reported as added, removed, moved, changed (with what changed: type, name, strand, notes, size or parts) or unchanged. A stale translation note is not a change.
- R-23 MUST: a feature of the same size and strand that sits somewhere else relative to the bases is moved, with the distance.
- R-25 MUST: a deletion that takes a feature with it shows as the sequence edit plus the removed feature.
- R-26 MUST: several separate substitutions, deletions and insertions are found one by one; sequences too different to line up are reported as one block, marked as such.
- R-27 MUST: very long inserted or removed text is cut in the report, with its real length kept.
- R-28 MUST: name, topology and primers (by name) are compared too.
- R-29 SHOULD: after any single edit made with the edit code, nothing is reported as added.

Versions and snapshots (F5)

- R-30 MUST: an edit that removes 50 or more bases, a tenth of the sequence (at least 10 bases), or any feature or primer is destructive. Additions and small edits are not.
- R-31 MUST: before a destructive edit, and before restoring a version, the sequence as it is is kept as an automatic snapshot, in the app-data folder, never in the person's folders and never creating anything beside a file. The same text is kept once. A snapshot that cannot be written never stops an edit.
- R-32 MUST: snapshots are thinned: the newest 5 are always kept, the rest are dropped when older than 30 days or beyond 40.
- R-33 MUST: a snapshot is stored as GenBank text with a small record; its name sorts by time and carries the first 12 hex digits of the text's SHA-256; a snapshot whose text no longer matches is refused; a name or key that is not of the fixed shape is refused (no path can be composed by the page).
- R-34 MUST: a sequence with no file yet has its snapshots under a per-tab key; keys left untouched for 60 days are removed at start.
- R-36 MUST: a named version is made only when the person asks (the Save version button). It is a `version` record in the sidecar (`records/version/<uuid>.json`) plus the GenBank text stored once by hash in `objects/`. The sidecar is created only by this action, with the same prompts as for a note (add the folder; add an identifier by saving). It belongs to the sequence by identifier. Named versions are for files that carry an identifier.
- R-37 MUST: the stored text is read back only if it matches its hash; a missing object is reported by the sidecar report.
- R-38 MUST: a `version` record from a shared folder is checked like any other record (type, hash, owner named one way, schema number, unknown newer schema read-only).
- R-39 MUST: the History tab lists named versions and automatic snapshots together; one tick compares a version with the sequence now, two compare them; Restore puts a version in as one undoable step of the history, keeping the sequence's own identifier.
- R-40 MUST: the page loads `oplog.js`, `docdiff.js` and `store/versions.js` before the code that uses them.

## 3. Design

**Operation log** (`app/js/core/oplog.js`, pure, no clock of its own). `makePatch(a, b)` finds the common start and end of the sequences and records one splice `{ at, del, ins }`; every other field that differs (features, primers, name, circular, meta, and so on) is a pair `[old, new]`. Because it works on whole documents it covers every kind of edit the workbench makes (typing, paste with annotations, annotation edits, topology, rename) without a second description of each one, and new kinds of edit are logged for free. `applyPatch(doc, patch, backwards)` checks the precondition (the text or value it replaces must be what is there) and clones what it writes in.

`createHistory(doc, selection, limit, clock)` keeps an event list and a state `{ base, line, at, archive }` produced only by `reduce(state, event)`. `replay(base, events)` runs the same reducer over a copy of the list, so the reference path and the live path cannot drift. A cache of documents by record id makes undo instant and returns identical objects, and `dropCache()` empties it; every miss is rebuilt by applying patches from the nearest held document. `verify()` rebuilds each step from the log and compares it with what is held. `edit.createHistory` now delegates to it with `Date.now` as the clock (the one reviewed clock use that was already on the allow-list), so existing callers and tests are unchanged.

The workbench goes through one function (`commitOp`) for every edit. It asks `store/versions.js` whether the edit is destructive and, if so, asks the desktop for a snapshot of the document before it changes.

**Comparison** (`app/js/core/docdiff.js`, pure). Sequence edits come from a greedy walk that, at a mismatch, looks for the smallest substitution run, deletion or insertion after which 8 bases agree again (up to 64 bases ahead); beyond 500 edits or when it cannot line up it reports one block between the common start and end. Features are paired in three passes: same type, name and place after carrying the old position through the edits (unchanged); same place with another name or type (changed); same type and name elsewhere, nearest first (moved when size, strand and part count match, otherwise changed). What is left is removed or added. Positions are carried with the same rule the edit code uses (bases typed exactly at a feature's start or end do not join it). Features over the origin are compared by their numbers as written.

**Versions** (`app/js/store/versions.js` pure; `electron/versions-host.js` and the sidecar host on the main side).

- Where things live, following spec 01 section 5.2: automatic snapshots are device state, `<userData>/versions/<key>/<id>.gb` and `.json`, with `<key>` the hash of the file's real path (as for recovery copies) or `tab-<session id>` for a sequence with no file. Named versions are user data in the sidecar. Nothing is created in the person's folder by looking at it, by editing, or by an automatic snapshot.
- Named versions add the record kind `version` to the sidecar schema 1 (an older CloneBio does not read the new folder at all and leaves it alone; the sidecar report counts the records).
- IPC (`electron/preload.js`, `app/js/host.js`): `versions:snapshot`, `versions:auto-list`, `versions:auto-read`, `versions:named-list`, `versions:named-save`, `versions:named-read`. The page never sends a path inside app data or the sidecar; named calls need a granted file, as the notes calls do.
- UI: under the History tab's existing note box, a bar with a name box and two buttons (Save version, Compare), the list as a table in the same style, and the comparison as short text lines and two small tables (annotations, sequence edits). No new top-level control.

## 4. Test plan

`test/oplog.test.js` (R-1 to R-10, including 40 random sessions checked against a replay), `test/docdiff.test.js` (R-20 to R-29), `test/versions.test.js` (R-30 to R-40: policy, names, thinning, the snapshot host on a temporary folder including "nothing beside the file", tampering, the sidecar host's named versions and report, hostile records, script order). Existing history tests (`edit.test.js`, the P12 property) pass unchanged against the log. `test/sidecar.test.js` was updated for the added record kind. Not covered by a test: the History tab's new block in a real window (the end-to-end suite needs the dev dependencies installed; run `npm run e2e` after `npm ci`).

## 5. Rollout

Shipped in one step: log and comparison (core), versions rules (store), hosts and IPC, then the History tab block. No data migration: sidecars made earlier simply gain a `records/version` folder when the first named version is saved.

## 6. Risks

- Memory: held documents are kept for every step, as before (the log adds the patches, which are small except for a large deletion, whose removed text is kept so it can be undone). A 5 Mb sequence with 300 steps is unchanged from the old behaviour. `dropCache()` is there for a later cap.
- `makePatch` is O(length) per edit (a scan of the common start and end). Not measured on a genome-size sequence; a typing hint (the splice the caller already knows) can be added if it is needed.
- Features over the origin are compared by the numbers as written, so a circular rotation reads as many moves.
- Snapshot of a very large sequence is written as GenBank text (up to 200 MiB, the app's file limit).

## 7. Open questions for the owner (recommended answer first)

1. Should the log itself be saved with the file (a compact record in the sidecar), so undo survives closing the tab? Recommended: no for now; the GenBank history lines stay the record, and named versions cover "come back to this". Persisting is a small step on top of the plain-data log if wanted.
2. Destructive thresholds (50 bases, 10 percent, any feature or primer). Recommended: keep; they are in one place (`store/versions.js`).
3. Snapshot retention (newest 5 always, 30 days, 40 per file). Recommended: keep.
4. Should named versions also be offered for FASTA and plain text (weak identity, tied to content that changes when edited)? Recommended: no; save as GenBank first.

## 8. Not built

- (Built later) Saving the operation log to disk: the History tab's Steps bar saves it as one `history` record in the sidecar and loads it again (`test/history-saved.test.js`). Still not built: a new window or pane for a side-by-side visual diff (the comparison is text and tables in the History tab).
- Versions for protein documents were written with the GenPept writer but not exercised by a test.
- Any Windows check (nothing in this work is platform specific, but nothing was run on Windows) and a run of the real window.
