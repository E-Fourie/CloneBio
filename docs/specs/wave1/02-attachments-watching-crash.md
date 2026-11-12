# Spec W1-02: Attachments, large folders, sync-safe folders and local crash reports (Wave 1, F6 + F16 + L2 + F13)

Status: built and tested on a Mac in the same change as this document; everything Windows-specific is unverified on a real Windows machine (listed in section 9). Target: the desktop app only (Mac dmg, Windows installer and portable exe). The look of the interface is unchanged: every new control reuses an existing control, a native message box already used elsewhere in the app, or the existing small marker next to a file name.

Builds on [Wave 0 spec 01](../wave0/01-storage-and-ids.md) (the sidecar, folders at scale, safe saving). Read its sections 4.5, 5.2, 5.5, 5.9 and 5.12 first. Nothing here changes a file format or the sidecar schema.

## 1 Goal and non-goals

Goals.
1. **F6 attachments.** A gel photo, a sequencing trace file or a PDF can be kept with a sequence. The bytes live in the hidden `.clonebio` folder beside the user's files, named by their SHA-256, and are never copied into the `.gb` file. The sidecar is made only when the user asks.
2. **F16 large folders.** A folder of thousands of files lists in pages, only the start of each file is read, and an optional index makes the next start fast. The index is a cache: it can be deleted at any time. It is verified against a synthetic 5,000-file folder in the test suite.
3. **L2 sync safety.** Folders kept under a sync tool or on a shared drive stay safe: a file changed by another program is noticed (also after a missed event), the extra copies such tools leave behind are recognised by name, and the user can compare a file with its copy and choose, in a plain window in the style already used by the app.
4. **F13 crash report.** When the program hits an unexpected error it writes one readable text file in the app's own data folder. It holds no sequence data. The user may attach it to a message; the program never sends it.

Non-goals. No merge of two sequence files (the user chooses one, or opens both). No automatic deletion of anything. No upload of reports, ever. No new storage outside the sidecar and app data. No change to what a `.gb` file contains. No handling of binary formats beyond hashing and storing them.

## 2 Current state (before this change), with file references

| Topic | State | Where |
|---|---|---|
| Attachment store | Built in Wave 0 step 8: records `records/attachment/<uuid>.json`, bytes in `objects/<aa>/<sha256>`, same bytes stored once, hash checked on every read, 256 MB limit, folder made only by an explicit attach or note | `electron/sidecar-host.js` (`ensure`, `addAttachment`, `readAttachment`), `app/js/store/sidecar.js` |
| Attach, list, save a copy | Menu File, Attach File to Sequence; a side panel lists items with "Save a copy…" | `electron/main.js` (`sidecar:*`), `app/js/views/workbench.js`, `app/js/app.js` (`sidecarAct`) |
| No way to view or remove an attachment | Only "Save a copy…" existed; an attachment could not be taken away except by the orphan report | (gap) |
| Paged listing, header-only reads | Built: pages of 1,000, first 256 KiB of each file (2 MiB if the features have not started), cloud placeholders not read | `electron/folders.js` (`listDir`, `scanFileNow`, constants at line 35), `app/js/core/fileheader.js` |
| Index cache | Built: `<root>/.clonebio/cache/index-<device8>.jsonl` only if the sidecar exists, else `<userData>/cache/index-<rootKey>.jsonl`; used only while size and modified time match; damaged or other-device index ignored | `electron/folders.js` (`cachePaths`, `loadIndex`, `saveIndex`), `app/js/store/indexcache.js` |
| Scale test | 2,500 files for paging, 40 files for the index; nothing at 5,000, nothing proving that reads stay at the start of a file | `test/folders.test.js` |
| Watching | Built: one debounced watcher per root, rename matching, polling for network roots, rescan on focus and wake | `electron/folders.js`, `electron/main.js` (`win.on('focus')`) |
| Changed on disk, open tab | Folder watcher events reach tabs inside open folders only; a file opened by the Open dialog or a missed event is caught only at Save (conflict dialog) | `app/js/app.js` (`onFolderChanged`, `askAboutChange`, `reloadClean`), `electron/savefile.js` step 3 (line 122) |
| Sync conflict copies | Not recognised. The sidecar report lists a stray `x (conflicted copy).json` inside `.clonebio` and never reads it; sequence files named like that were ordinary files | `app/js/store/sidecar.js` (`isRecordName`) |
| Crash handling | None. An uncaught error in the main process showed Electron's default box; a script error in the window or a gone window process left nothing on disk | `electron/main.js` |
| Privacy statement | "sends no usage data, crash reports or analytics" | `PRIVACY.md` |

## 3 Requirements

Numbered so each can be tested. "MUST" is a test; "SHOULD" is explained where it is not tested.

### 3.1 Attachments (F6)

- **A1 MUST** Looking at a file, listing a folder, or asking for a file's notes never creates a `.clonebio` folder. It is made only by the user attaching a file, adding a note or recording a run (Wave 0 R-13 restated).
- **A2 MUST** An attachment is stored as the exact bytes of the source file in `objects/<aa>/<sha256>`; the record holds file name, type, size, hash and owner. The same bytes attached twice are stored once.
- **A3 MUST** The sequence file is never changed by attaching: not a byte. (The one earlier exception stays: a file with no identifier is first saved with one after the user agrees, Wave 0 spec 01 R-7. That is a save, asked for, and happens before the attachment.)
- **A4 MUST** No attachment bytes are ever written into a sequence file or into any file outside `.clonebio`.
- **A5 MUST** "Open" hands a file to the system viewer only for pictures (png, jpg, tif, gif, bmp, webp), PDF, plain text and csv. Anything else (programs, scripts, web pages, vector images, office files, trace files) is only ever saved as a copy. The bytes are verified against their hash first and written to a temporary folder in app data, which is cleared of files older than a day at start.
- **A6 MUST** "Remove…" always asks first. The record goes to the system trash, never straight to deletion; the stored bytes go too only when no other record uses the same bytes. The sequence file is not touched. A record that is already gone cannot be removed twice.
- **A7 MUST** A source file that cannot be read, or is over 256 MB, is refused with a plain message and leaves nothing in `tmp/`.
- **A8 MUST** A hash mismatch on read is reported and the bytes are not used (existing behaviour, kept under test).

### 3.2 Large folders (F16)

- **P1 MUST** A folder of 5,000 files lists completely, in pages of 1,000, folders first, in natural order (`seq2` before `seq10`), with no silent cap.
- **P2 MUST** Details for every file come from one open and at most one read of at most 256 KiB per file; a very large file whose start already says what it is is never read in full.
- **P3 MUST** Listing, reading details, searching and indexing change nothing inside the folder: no file written, no folder made.
- **P4 MUST** Search ("Find a file") is answered from the index, not by walking the tree again.
- **P5 MUST** A second start with an intact cache reads no file again; entries are trusted only while size and modified time match.
- **P6 MUST** The index is written to `<root>/.clonebio/cache/index-<device8>.jsonl` only when that folder already exists and can be written; otherwise to `<app data>/cache/`.
- **P7 MUST** A damaged index, or one made by another computer, is ignored and rebuilt. Deleting the cache is always safe.
- **P8 SHOULD** Details are read in the background with limited concurrency and yield to the interface (existing; the measured baseline is in Wave 0 spec 01, section 5.12). Speed is a budget in `test/perf`, not a unit-test assertion.

### 3.3 Folders under sync tools and shared drives (L2)

- **L1 MUST** Names are recognised as extra copies when they have these shapes: `x (conflicted copy).gb`, `x (<name>'s conflicted copy <date>).gb`, `x.sync-conflict-<date>-<time>-<id>.gb` (these two kinds are reported by name alone), and, only when the original `x.gb` is in the same folder: `x-DESKTOP-ABC123.gb` (a computer name added), `x (1).gb`, `x - Copy.gb`, `x copy 2.gb`.
- **L2 MUST** The quieter shapes are not reported without the original beside them; ordinary names such as `pET-28a.gb`, `pUC19.gb`, `Gene (1).gb` alone are never reported.
- **L3 MUST** Matching ignores case and accent composition, and never pairs a file with itself.
- **L4 MUST** A recognised copy is marked in the folder list with the existing small marker (the same style as the duplicate-identifier marker) and a tooltip saying what it is. Nothing else about the list changes. A name is a finding, never a verdict: no file is changed or hidden because of it.
- **L5 MUST** Checking 5,000 names is a budget (`conflict-names-5000` in `test/perf/budgets.json`).
- **L6 MUST** File, Resolve Sync Conflict… finds the pair from the open file (it, or its copies), or else the first pair in the user's folders from the index, and shows, in a native message box: name, size and modified time of both files and a plain description of how they differ (same bytes; same sequence; sequences differ with the first position; circular or linear; annotations present in one only; header text only). Buttons: Cancel (default), Open both, Keep the original and trash the copy, Use the copy and back up the original.
- **L7 MUST** "Keep the original" moves only the copy to the trash. "Use the copy" first keeps the original's current version as a backup (the Wave 0 backup folder), replaces it with the copy's exact bytes through the safe writer, and only then trashes the copy. Nothing is merged.
- **L8 MUST** If the original changed while the user was choosing, nothing is replaced and nothing is trashed.
- **L9 MUST** Only files in folders the user has granted are looked at or changed; the host checks every path.
- **L10 MUST** When the window comes back to the front, every open tab's file is compared with what was read (size and time first; the bytes only if those moved). A file whose bytes changed is handled exactly as a watcher event: a clean tab reloads quietly and says so; a tab with unsaved edits asks (Keep mine or Take theirs). A file that only had its time re-stamped (what sync tools do) causes nothing. A file that is gone is said once. The same file state is never asked about twice. Save still checks again (Wave 0 R-8).
- **L11 MUST** The verdict logic is pure and tested: same, touched, changed, missing, unknown.

### 3.4 Crash report (F13)

- **C1 MUST** On an uncaught error or unhandled rejection in the main process, a script error or rejection in the window, a window process that ends abnormally (not a clean exit or a kill), or a helper process that ends abnormally, one text file `crash-<date>-<time>-<kind>.txt` is written in `<app data>/CrashReports/`. The same error is written once; a run writes at most five; the folder keeps the newest 20.
- **C2 MUST** The text states when, what kind, the program, Electron, Chrome and Node versions, the operating system name, release and architecture, the error message and a stack, and says in its first lines that it was written on this computer and has not been sent anywhere.
- **C3 MUST** The text holds no sequence data: runs of 20 or more DNA or RNA letters, runs of 30 or more protein letters, and numbered GenBank-style sequence lines are replaced by `<sequence omitted>` in the message, detail and stack.
- **C4 MUST** The text holds no file path of the user's: a path outside the program becomes `<path>` plus its extension (a quoted path with spaces as a whole), a path inside the program is shortened to `app/…`, the home folder becomes `~` and the user name becomes `<user>`. Document names, tab names and settings are never passed in.
- **C5 MUST** A message is cut at 500 characters and a stack at 40 lines of 300 characters.
- **C6 MUST** Writing a report never throws and never needs the network. The crash modules contain no network code, and Electron's own uploading crash reporter is never started (tested by reading the source).
- **C7 MUST** After a fatal kind the user is told once, in a plain box: where the report is, that it holds no sequences and has not been sent. At the next start a report not yet mentioned is mentioned once with a button that shows it in its folder.
- **C8 MUST** Help, Crash Reports… says how many reports there are and shows the newest in its folder, or says there are none and where they would be kept. The user attaches a file to a message if they choose; there is no send button.
- **C9 SHOULD** The text is plain enough to read before attaching. Known limit: a folder name that is not inside a quoted path and contains a space may be cut at the space; the header tells the user to read the file first.

## 4 Design

### 4.1 Attachments

No change to the record format. `sidecar-host.js` gains `removeAttachment(dir, id, trash)` and `isViewable(fileName)`. `main.js` gains `sidecar:open` (verify hash, write to `<app data>/open-tmp/<hash8>-<safe name>`, `shell.openPath`) and `sidecar:remove` (confirm, then trash). The side panel shows "Open" (viewable types only), "Save a copy…" and "Remove…" as the same small buttons already used in that table.

### 4.2 Large folders

Nothing new is needed in the listing or the index (Wave 0); the work is proof: `test/folders-scale.test.js` builds 5,000 files plus three 3 MB files, wraps `fs/promises.open` to count opens and bytes read, and checks P1 to P7.

### 4.3 Sync-safe folders

Four small pieces, three of them pure (`app/js/store`, no file access):

1. `conflictnames.js`: `findConflicts(namesOfOneFolder)` returns, for each recognised copy, `{ kind, original, strong }`. Quiet shapes need the original in the same folder; the device-suffix rule tries one to three trailing capital segments and keeps the first that names an existing file.
2. `seqcompare.js`: `compareDocs(a, b)` and `describe(cmp)`: sequence (case ignored), shape, and annotations by type, places, strand and label, with counts of repeats; first differing position.
3. `diskstamp.js`: `verdict(baseline, now)` and `needsHash`.
4. `electron/conflicts-host.js`: `siblings`, `describe`, `keepOriginal`, `useCopy` with the trash, the safe writer and the backup folder injected, so tests run without Electron.

`folders.js` marks entries in `listDir` (`entry.conflict = { kind, original }`, computed once per listing from the whole folder's names) and offers `conflicts(rootId)` from the index. `main.js` adds `files:check` (the L10 check using the stamps already kept per open file) and `conflicts:resolve` (the L6 box). The window's focus event triggers the page's check after 0.4 s.

The choose view is a native message box on purpose: it is the style the app already uses for every save conflict, drag-in question and report (`writeSequenceFile`, the sidecar report), needs no new markup and works the same on both systems.

### 4.4 Crash report

`app/js/store/crashreport.js` (pure): `scrub` and `build`. `electron/crashhost.js` (host): `record`, `list`, `unseen`, `markSeen`, `install(process, app)`; the clock, folder, file system and the "tell the person" callback are injected. `main.js` creates it at the top (before the app is ready, so early errors are caught), shows the boxes, adds Help, Crash Reports… and the one-time start notice. `host.js` forwards `error` and `unhandledrejection` events of the window to the main program (`crash:page-error`): message, stack and `file:line:col`, nothing else.

## 5 Data and privacy

New files, all on this computer only: `<app data>/CrashReports/crash-*.txt` and a `.seen` marker; `<app data>/open-tmp/` (opened attachments, cleared after a day). Nothing new is stored in browser storage. `PRIVACY.md` lists both. Nothing new is sent anywhere.

## 6 Test plan

| Requirement | Test |
|---|---|
| A1 to A4, A8 | `test/attachments.test.js` (A1, A2 to A4); `test/sidecar.test.js` (hash check, once-stored) |
| A5 | `test/attachments.test.js` A5 (viewable list) |
| A6, A7 | `test/attachments.test.js` A6, A7 |
| P1 to P7 | `test/folders-scale.test.js` P1 to P5 and P6 to P9 (5,000 synthetic files) |
| P8 | `test/perf` (existing budgets); manual on a real network share |
| L1 to L3, L5, L11 | `test/conflictnames.test.js` L1 to L5, L7; `test/perf` budget `conflict-names-5000` |
| L4 | `test/folders-scale.test.js` (entries carry the flag; only the two real copies); folder-pane marker checked by reading |
| L6 to L9 | `test/conflicts-host.test.js` L10 to L14; `test/conflictnames.test.js` L6 (the descriptions) |
| L10 | `test/conflictnames.test.js` L7 (verdicts); the page and `files:check` wiring is not covered by a unit test: manual or `npm run e2e` |
| C1 to C6 | `test/crashreport.test.js` C1 to C9 |
| C7, C8 | boxes are main-process UI: manual |

Run everything with `node --test test/` (not plain `node --test`), then `npm run typecheck`, `npm run check:names`, `node scripts/licence-audit.js`.

## 7 Rollout

Shipped together as one small change on top of 0.3.0; no migration; no setting. Safe to roll back: the new files are caches, reports and temporary files.

## 8 Risks

- A real file named like a copy (`pET-28a-HIS6.gb` beside `pET-28a.gb`) is marked. The mark is a quiet hint and every action asks; a user can ignore it. A later setting could silence a name.
- Sync clients that re-stamp a file cause a read of that file on focus (to prove the bytes did not change). Files over 200 MB are not read and so count as unknown, not changed.
- A trash call can fail on some network volumes; the copy then stays and the user is told, nothing is lost.
- Viewing an attachment hands bytes to another program; limited to picture, PDF and text types (A5).

## 9 Unverified on Windows (no Windows machine was available)

The listing, index and conflict rules are path-separator agnostic and run in tests on a Mac only. Not verified on Windows: that `shell.trashItem` puts files into the Recycle Bin on every drive type; that `shell.openPath` opens each viewable type with the default program; the sidecar `attrib +h`; that OneDrive on-demand files show `blocks === 0` (spec 01 section 8 note); that the focus check does not trigger OneDrive downloads (it only stats unless the size or time moved); that the crash handlers see a closed window process reason identical to the Mac; that the long-path form is used on every new write (`open-tmp` and `CrashReports` use plain paths: both live in app data, which is short).

## 10 Open questions for the owner

1. **Silence a name.** Should there be a way to say "this name is not a conflict copy" (stored in the device state)? Recommended: not yet, wait for real reports.
2. **Index in the sidecar for every root.** Today the index lives in the sidecar only if one exists. Recommended: keep it so (viewing never writes into the user's folder).
3. **Crash notice wording.** The start-up notice appears for every unseen report, including rejections. Recommended: keep, since it is one quiet box per run at most.
4. **Opening trace files from the attachment list.** Not offered (not a safe type). Recommended: keep; the user can save a copy.
5. **Merging two sequence files.** Not built. Recommended: do not build; choose one and use the sequence comparison text to decide.

## 11 Definition of done

All requirements marked MUST pass in `node --test test/`; type check, name guard and licence audit pass; the Windows list in section 9 is carried to the release checklist; `PRIVACY.md` matches the code.
