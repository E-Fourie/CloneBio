# Spec 01: The user's own files as the library: stable IDs, a sidecar folder, safe saving (Wave 0, F1 + F2)

Status: second version, redesigned after an owner decision; draft for owner review. Target: the desktop app only (Mac .dmg, Windows installer and portable .exe). Scope: no code is changed by this document.

## 0 What changed from the first version of this spec and why

The first version moved the user's sequences out of the browser's localStorage into a CloneBio-owned "library" of JSON records in the application-data folder, one record per sequence, bench and attachment. The owner has rejected that design. The new rule is:

> The library is the user's own files. Sequences live as ordinary .gb/.gbk (and other supported) files in folders the user chose. The app keeps no hidden database of sequences. Files are the single source of truth. Save writes back to the user's file.

What this changes:

| Topic | First version | This version |
|---|---|---|
| Where sequences live | JSON records in `<userData>/Library/` | The user's files, wherever the user keeps them |
| Sequence ID | Field in a JSON record | Embedded in the file (`/clonebio_id` on the `source` feature), assigned on first save only |
| Feature IDs | `/clonebio_uid` on every feature | Not written in Wave 0 (the file stays plain); reserved name, written only when something refers to a feature |
| Space (bench) | Record with member lists by ID | Device-local object that maps to one or more folders; no member list anywhere |
| Attachments, notes, run records | Records and objects in the central library | A small hidden `.clonebio/` sidecar folder beside the user's files |
| Canonical JSON, `rev`, `lastWriter`, soft delete, manifest, schema per sequence | Required for every record | Kept only for the few sidecar records (section 4.5); nothing for sequences |
| Web build | Own section, "no work" | Removed; replaced by "Desktop behaviour per OS" (section 8). The web build is a development convenience with no design effort. |
| Save | Not in scope | The centre of the spec: atomic write, change detection, backups, drafts, crash recovery (5.5 to 5.9) |
| Migration | Import sequences into a library | Rescue every unsaved or path-less document from the old localStorage session into a visible `Recovered` folder as .gb files before anything else (section 7) |
| Portable exe | `CloneBioData` folder next to the exe | An empty marker file `CloneBio.portable` beside the exe opts in; paths are stored relative where the volume allows (5.10) |

What stays from the first version: time-ordered UUIDv7 IDs (4.2), the Windows atomic-write and antivirus-retry procedure (5.5), device-local state kept out of anything shared (4.6), the honest findings about today's code (section 2), the removal of the `CLEAN_BUILD` wipe, and the principle that a user's data is never deleted by an automatic process.

## 1 Goal and non-goals

**Goal.**
1. (F1) Every sequence the user keeps can carry a stable, unique, time-ordered ID, written into the user's own file the first time the user saves it, so the app can recognise a file that was moved, renamed or copied, and so attachments and notes can be tied to a sequence rather than to a path.
2. (F2) The app stops keeping sequences anywhere except in the user's files. Everything else is split into three homes with clear rules: what lives in the file, what lives in a hidden sidecar folder beside the files, and what stays on this device only.
3. Saving can never lose data: atomic replacement, detection of outside changes, a rolling backup, visible drafts, and recovery after a crash.
4. A one-time rescue of everything the old version kept only in localStorage.

**Non-goals.**
- Web-build storage, migration or fallback. Nobody uses the browser build.
- Conflict merging of two edited copies of one sequence (the design must not block it; section 4.7).
- A server, accounts, sharing over a network, or any network access by this layer.
- Bundle export and import (a space is a folder, so a bundle is a zip of it; note only, section 5.11).
- Changing the sequence formats. The embedded identifiers use documented extension points of the formats (section 4.4); the exact preservation of everything else belongs to `02-format-fidelity-and-coordinates.md`.
- Making FASTA or plain text carry identity. They stay plain; they get weaker, best-effort identity (4.4).

## 2 Current state

### 2.1 How persistence works today

- `app/js/library-store.js:1-26` is misnamed: it is a settings store, not a library. It writes `clonebio.setting.<key>` and `clonebio.pcrConditions` to localStorage with an in-memory fallback.
- A **space** (called a bench in the interface) is `{id, name, color}` (`app/js/app.js:60-78`): a named group of open tabs, not a folder. The only space that maps to a folder is the transient one created by "Open a folder" (`app.js:678-689`: `spaces.push({..., folder: f})`). `saveSpaces()` (`app.js:76`) deliberately drops any space with a `folder`, so **folder spaces vanish at restart** and the user must reopen the folder. Today a folder is allowed only for the session because main keeps the allowed roots in a `Set` (`electron/main.js:368`) that starts empty.
- Space IDs are `'s' + Date.now()` (`app.js:597`, `app.js:685`) with the first fixed as `'s1'` (`app.js:71`): no randomness, no type. Tab IDs are a session counter `nextId++` (`app.js:55,108`).
- The only copy of an open sequence is the **session**: `saveSession()` (`app.js:300-314`) writes every open document, 900 ms after any change (`app.js:315`), into one localStorage string `clonebio.session`. If it reaches 4,000,000 characters the code **silently deletes the whole session** instead (`app.js:312`); a `setItem` failure is swallowed (`app.js:313`). This includes documents that are safely saved on disk, so a large genome tab can destroy the unsaved work in every other tab.
- On restart, `restoreSession()` (`app.js:318-327`) rebuilds a tab from the **stored copy**, not from the file at `path`. If another program changed the file in the meantime, the tab shows the old content and a later Save overwrites the newer file with it. There is no check for that anywhere.
- Non-sequence tabs (gel, gel image, alignment, cloning, cell counter) are stored only as stubs `{k, name, space}` (`app.js:307-308`); their content is lost at restart.
- Pins are strings: `pinKey(t)` = file path, or `'name:' + name` when there is no path (`app.js:77`). Names are not unique, so a `name:` pin can attach to the wrong tab.
- `CLEAN_BUILD = 2` (`app.js:66-69`): if the stored `clonebio.clean` differs, the app deletes `clonebio.spaces` and `clonebio.session` at startup. Bumping that constant in any future release would erase the only copy of every unsaved document.
- Feature IDs: `makeDoc` (`app/js/core/formats.js:42-49`) sets `f.id = i + 1` on every parse; these are array positions, not identities. Primers (`{name, seq, binding}`) have no ID.
- Provenance already travels in the file: `/clonebio_history="time|what"` on the `source` feature (`formats.js:22-38`, capped at 1000 entries), read into `meta.history` and removed from the qualifiers. I confirmed by experiment that the current reader keeps an unknown qualifier such as `/clonebio_id` on `meta.source` and the current writer emits it again unchanged, so files carrying new qualifiers open and re-save correctly in today's build.
- Document shape (`formats.js:5`): `{name, molecule, seq, circular, features[], primers[], meta}`; other documents are built as object literals in `assembly.js:247`, `cloning-tab.js:80,506`, `pcr.js:199`, `app.js:95`, so an ID must be attached at one choke point.

### 2.2 How files are opened, listed and saved today (desktop host)

- The window loads `app/index.html` with `sandbox: true`, `contextIsolation: true`, no Node (`main.js:93-99`). The page reaches the disk only through `window.cloneBioHost` (`electron/preload.js:1-29`), wrapped by `app/js/host.js`.
- **Open:** `readPath` (`main.js:49-62`) stats, rejects files over 200 MiB (`MAX_FILE_BYTES`, `main.js:9`), reads all bytes, remembers the path in `openedPaths`, and returns `{name, path, bytes}`. Nothing about the file's state (size, modification time, hash) is returned, so the app cannot later tell whether the file changed.
- **Decode:** `parse()` (`formats.js:687-692`) uses `new TextDecoder('utf-8').decode(bytes)`. I tested it: a UTF-8 byte-order mark is silently dropped, and bytes that are not valid UTF-8 (a Latin-1 or Windows-1252 file with "é" or "µ" in a comment) become U+FFFD and are **written back as U+FFFD**. Every reader first converts CRLF and lone CR to LF (`formats.js:158,285,365,422`), and every writer emits LF only, so a Windows file saved by CloneBio changes every line ending.
- **Save:** `file:save` (`main.js:427-454`) calls `fs.writeFile(target, text, 'utf8')` directly onto the user's file. `writeFile` truncates the file first, so an application crash, a kill, a power cut, a full disk or a sync client grabbing the file mid-write can leave **a truncated or empty file where the user's only copy was**. It does not check that the file is unchanged since it was opened, does not keep a backup, and does not look at the read-only attribute. `image:write` (`main.js:476-482`) has the same problem. The writer stamps the LOCUS date with "today" (`formats.js:236-238`), so even an unchanged document produces different bytes on each save (spec 02 sets the date policy).
- I tested two other behaviours of the obvious "write a temp file, rename it over the target" fix on macOS: (a) the rename **silently replaces a read-only file** and gives the new file default permissions, so the user's read-only protection disappears; (b) the rename **replaces a symlink with a regular file** (the link target is untouched), and (c) it drops extended attributes such as Finder tags, whereas `/bin/cp -p` keeps them. All three are handled in 5.5.
- **Multi-record files:** a file with several records opens as several tabs, each with `path: null` (`app.js:61-62` in `addFile`), so Save asks for a new file. That is safe; it stays that way (4.4).
- **Folder listing:** `listFolder` (`main.js:371-386`) walks four directory levels deep, skips names starting with `.` and the directories `node_modules` and `.git`, lists only the extensions in `EXT.ALL`, sorts with `localeCompare`, and **stops at 5000 files** (`MAX_LISTED`), reporting only `truncated: true`; the files beyond that are invisible, not paged. It reads no file contents, so the folder pane shows file names only. `folder:refresh` is a manual button (`folder-pane.js:34`); nothing watches the disk. `folder:read` (`main.js:394-405`) already confines reads to folders chosen this session with a realpath check.
- **Save permission model:** the page may only write to a path that was approved in a Save dialog or opened in this session (`approvedSavePaths`, `openedPaths`, `main.js:425-426`); both sets are empty after a restart, so after a restart the first Save of a restored tab falls into a Save dialog.
- App-private files: `recent.json` (`main.js:35-39`) and `theme.json` (`main.js:499-505`), written with plain `writeFileSync` (not atomic). No call exists for other app-private storage.
- Packaging (`package.json`): the Mac target is a .dmg with `"sign": false`; Windows builds an NSIS per-user installer (`perMachine: false`, no `deleteAppDataOnUninstall`, so user data is kept) and a portable exe (`main.js:274` detects it through `PORTABLE_EXECUTABLE_FILE`). A single-instance lock exists (`main.js:518`). Electron is 44.x.

### 2.3 Every stored key and shape

| Key / file | Where | Shape | Writer / reader | Risk | New home |
|---|---|---|---|---|---|
| `clonebio.spaces` | localStorage | `[{id:'s1', name, color}]`; old entries have `hue` and no `color` (`app.js:72`) | `saveSpaces` / `app.js:70` | small | device state (`spaces`) |
| `clonebio.session` | localStorage | `{items:[{k:'doc', name, path\|null, space, dirty, doc}\|{k:'gel'\|'gelimage'\|'alignment'\|'cloning'\|'cellcount', name, space}], active, activeSpace}`; `space` missing in old data (`app.js:323`) | `saveSession` / `restoreSession` | **the only copy of unsaved and path-less sequences; 4e6-char silent wipe** | rescued to files (section 7); tabs to device state |
| `clonebio.pinned` | localStorage | array of strings (path or `name:<name>`) | `app.js:65,109` | small | device state (`pins`, by path then ID) |
| `clonebio.clean` | localStorage | number, currently 2 | `app.js:66-69` | destructive trigger | removed |
| `clonebio.sidebar` | localStorage | JSON boolean | `app.js:651,1088` | tiny | device state (`window`) |
| `clonebio.theme` | localStorage and `userData/theme.json` | string; file `{mode}` | `app.js:12-30`; `main.js:499-505` | duplicated truth | `theme.json` only (main) |
| `clonebio.setting.<key>` | localStorage | JSON per key: `checkUpdates`, `lastUpdateCheck`, `hiddenLists`, `enzymeLists` (user-made lists), `gelCustomLadder`, `blastEmail` (a personal address), `overlapBases`, `overlapMin`, `dam`, `dcm`, `skipBlocked`, every key of `defaults.js` `DEFAULTS` (`defaults.js:10-22`) | `library-store.js`; `settings-dialog.js` | small; `blastEmail` is personal | `settings.json` (device) |
| `clonebio.pcrConditions` | localStorage | object overriding `primers.DEFAULT_CONDITIONS` | `library-store.js:21-22` | small | `settings.json` |
| `clonebio.cellcount` | localStorage | `{v:2, st, conc}` | `cellcount-tab.js:143-150` | small | `settings.json` |
| `clonebio.mapAbove`, `.spaced` | localStorage | **raw strings** `'1'/'0'` | `workbench.js:50-51` | tiny | `settings.json` |
| `clonebio.layout`, `.split`, `.dockH` | localStorage | raw strings / numbers | `workbench.js:1016-1084` | tiny | device state (`window`) |
| `recent.json` | `userData` | array of up to 10 absolute paths | `main.js:35-39` | tiny; plain overwrite | same file, atomic write |
| `theme.json` | `userData` | `{mode}` | `main.js:499-505` | tiny; plain overwrite | same file, atomic write |

Mixed encodings are a trap: `save()` JSON-encodes, but the workbench `LS` helper stores raw strings. The importer treats each key by its own codec. The user-made content in the settings (`enzymeLists`, `gelCustomLadder`, `pcrConditions`) is something the user cares about; it stays device-local here and is protected by rolling copies and an export action (4.6, open question 13.7).

### 2.4 Every place an ID is minted today

1. Space: `'s1'` literal (`app.js:71`); `'s' + Date.now()` (`app.js:597`, `app.js:685`).
2. Tab: `nextId++` (`app.js:55,108`); session-only.
3. Feature: `i + 1` in `makeDoc` (`formats.js:47`); renumbered on every parse, so deleting feature 2 renumbers the rest.
4. Sequence, primer, construct, attachment, note, run: no ID exists.

## 3 Requirements

Files as the library
- R-1 MUST: the app stores no sequence anywhere except in the user's own sequence files. No hidden database, no browser storage, no app-data library. Application-data copies are limited to recovery drafts and backups (5.6, 5.8), each of which is a temporary safety copy of a file the user has or is editing, never the primary copy.
- R-2 MUST: a space maps to zero or more folders on the user's computer and its content is the files in those folders. A space with no folder is only a named grouping of open tabs.
- R-3 MUST: Save writes back to the user's own file, in the file's own format when that format can hold the document (5.7).
- R-4 MUST: opening a file, a folder or a space never modifies anything on disk: no write to the file, no `.clonebio` folder created, no ID assigned. A file without an ID works fully.

Identity
- R-5 MUST: IDs are UUIDv7 (RFC 9562, section 5.7), canonical lowercase text, generated by one module (`ids.js`); nothing else mints IDs.
- R-6 MUST: within one generator, IDs are strictly increasing in string order, even when the clock repeats a millisecond or moves backwards.
- R-7 MUST: a sequence ID is written into the file only by a Save the user asked for (a Save, Save As, or a first write of a file the app itself creates, such as a draft or a recovered file), never by opening or by automatic processes that write to the user's files.
- R-8 MUST: in GenBank, DDBJ and EMBL the ID is the qualifier `/clonebio_id` on the first `source` feature, next to the existing `/clonebio_history`; other programs ignore it (4.4).
- R-9 MUST: when only the ID or history is new, Save patches the original text in place and leaves every other byte unchanged (4.4, "patch save").
- R-10 MUST: feature identity is not written to the user's file in Wave 0. The integer `feature.id` stays a transient per-load handle.
- R-11 MUST: a label (the name the user sees) is separate from the ID; references and joins use the ID, never the label.
- R-12 MUST: a copied file (same ID in two files) is detected, never both silently treated as one, and resolved by the rules in 4.7.

Sidecar
- R-13 MUST: what cannot live in a sequence file (attachments, notes, run records) is stored in a hidden `.clonebio/` folder in the root of the space folder, created only when the user first adds such an item.
- R-14 MUST: everything in the sidecar is either user data (attachments, notes, run records, anchors) or rebuildable (the index cache); the README inside says which is which (5.2).
- R-15 MUST: the sidecar is excluded from every folder listing, from the file watcher's "file changed" events and from the open dialog's sequence list.
- R-16 MUST: sidecar records are one file per item, canonical JSON, immutable content-addressed attachments, so a sync client or git merges them without conflicts in the normal case.

Device-local state
- R-17 MUST: open tabs, window layout, pins, spaces and their folder paths, recent files, settings and absolute paths live in the application-data folder, written atomically, with an integer `schema` and forward migrations.
- R-18 MUST: device-local state never holds the only copy of anything the user cares about. Where it holds user-made preference content (custom enzyme lists), rolling copies and an export exist (4.6).
- R-19 MUST: restored tabs are read from their files, not from a stored copy of the document.

Save safety
- R-20 MUST: every write to a user file is atomic: a temp file in the same folder, flush to disk, rename over the target. A kill at any instant leaves the old complete file or the new complete file.
- R-21 MUST: before overwriting, the file is compared with the version the app opened (size and modification time as a quick check, SHA-256 as the authority). If it differs, nothing is written and the user chooses keep mine, take theirs, or save a copy.
- R-22 MUST: before the first overwrite of a file in a session, the previous version is copied to a rolling local backup (5.6).
- R-23 MUST: Save refuses to replace a read-only file or write through a symlink to somewhere surprising (5.5), and says why.
- R-24 MUST: on Windows, renames and reads that fail with `EPERM`, `EBUSY` or `EACCES` are retried with backoff; if they still fail, the document stays open and unsaved and the user sees a clear message. The app never falls back to writing the target directly.
- R-25 MUST: before saving into a format that drops information, the user sees exactly what will be dropped (spec 02's lossless/lossy declarations) and can choose a different format.
- R-26 MUST: a crash or kill at any point of a save leaves a recoverable state, and the next start finds and offers it (5.9).
- R-27 MUST: file encoding, byte-order mark and line-ending style are preserved on save (5.7); a file that is not valid UTF-8 is never rewritten with replacement characters.

Drafts
- R-28 MUST: an untitled document is never only in memory or browser storage: once it has content, it is an ordinary file in a visible `Drafts` folder (5.4).
- R-29 MUST: unsaved edits to an existing file are kept as a recovery draft in application data after every change burst, and returned unsaved at the next start.
- R-30 MUST: quitting with unsaved work never discards it silently (5.4).

Disk changes and scale
- R-31 MUST: files added, removed, renamed or changed by another program are noticed (watcher plus rescan), debounced, and shown without a manual refresh (5.9).
- R-32 MUST: a folder of tens of thousands of files lists without freezing the window, in pages, with no silent cap (5.12).
- R-33 SHOULD: the listing shows sequence name, length and ID from a header-only read, from an optional, rebuildable index cache.

Migration
- R-34 MUST: before any other migration step, every unsaved, path-less or modified-since-saved document in the old localStorage session is written to a `Recovered` folder as .gb files, verified, and the raw old keys are kept for two releases (section 7).
- R-35 MUST: the migration is idempotent and crash-safe and never deletes anything.
- R-36 MUST: the `CLEAN_BUILD` wipe is removed in the first release that ships any of this (it is safe to remove at once).

Platform and safety
- R-37 MUST: path handling is correct on both desktop OSes: case-insensitive volumes, Unicode normalisation, long paths, reserved Windows names (section 8).
- R-38 MUST: the page cannot name arbitrary paths: reads and writes are confined to roots and files the user chose in a native dialog, with realpath checks (section 9).
- R-39 MUST: nothing the app stores leaves the machine; the layer imports nothing network-capable.
- R-40 MUST: the logic is testable in `node --test` with an in-memory host (section 6); the Node file access exists only in the host layer.

## 4 Data model

### 4.1 Three homes

| Home | Holds | Travels with the files? | Safe to delete? |
|---|---|---|---|
| **The file** (GenBank, EMBL, DDBJ ...) | sequence, features, header, `clonebio_id`, `clonebio_parent`, `clonebio_history` | yes, it is the file | it is the user's data |
| **The sidecar** `<space folder>/.clonebio/` | attachments, notes, run records, anchors; rebuildable index cache | yes, if the folder is copied, synced or committed | records and objects: no, they are user data. `cache/`, `tmp/`: yes |
| **Device state** `<userData>/` | spaces and their folder paths, open tabs, pins, window layout, settings, recent files, backups, recovery drafts, migration journal | no, by design | yes, except `backups/` and `recovery/` are safety copies; the app asks before removing them |

Rule of thumb: if a user would be upset to lose it when moving to another computer, it must be in the file or the sidecar, not in device state. Absolute paths, tab arrangement and window size are device state.

### 4.2 ID format and generation (unchanged)

UUIDv7 as in RFC 9562 section 5.7, 128 bits, MSB first:

| Bits | Width | Content |
|---|---|---|
| 0-47 | 48 | `unix_ts_ms`, big-endian milliseconds since 1970-01-01T00:00:00Z |
| 48-51 | 4 | version = `0111` (7) |
| 52-63 | 12 | `rand_a`, used as a monotonic counter (RFC 9562 section 6.2, method 1) |
| 64-65 | 2 | variant = `10` |
| 66-127 | 62 | `rand_b`, from a CSPRNG |

Text form: lowercase `xxxxxxxx-xxxx-7xxx-[89ab]xxx-xxxxxxxxxxxx`; validation regex `^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`. A reader accepts any RFC 9562 version and any case on input (a hand-edited file) and normalises to lowercase for comparison; the generator only writes version 7.

Algorithm per generator instance (state `lastMs`, `counter`): (1) `ms = max(now(), lastMs)`, so a clock that moves backwards is clamped; (2) if `ms > lastMs`, `counter` = random 12 bits with the top bit cleared and `lastMs = ms`; (3) else `counter += 1`, and past 4095 `lastMs += 1` and reseed; (4) `rand_b` = 62 fresh random bits each call. Randomness is `crypto.getRandomValues` (renderer) or `crypto.randomBytes` (main, tests); `Math.random` is forbidden. `now()` and `random(n)` are injectable. The ID contains its creation time to the millisecond; that is stated in section 9.

Where IDs are used: sequence (in the file), sidecar records (their own file names), spaces (device state), device (a UUIDv7 in `device-state.json`, used to name this machine's cache file; contains no personal data). Tab IDs stay session counters and are never persisted.

### 4.3 What a sequence file contains

A sequence file is a standard file in a standard format. CloneBio adds at most three small things, all inside the format's own extension points, and only on a user-requested save:

1. `/clonebio_id="<uuid>"` – the sequence's ID.
2. `/clonebio_parent="<uuid>"` – present only on a file made by "Duplicate" (or by resolving a duplicate-ID copy, 4.7): the ID of the sequence it was copied from.
3. `/clonebio_history="<ISO time>|<what was done>"`, one per step – existing behaviour, capped at 1000 entries (`HISTORY_MAX`, `formats.js:23`), newest kept.

Reserved but not written in Wave 0: `/clonebio_uid` on a feature, to be written only when something (a note anchored to a feature, a construct part) refers to that feature. A plain file therefore does not gain a line per feature.

Names are kept at or under 20 characters (`clonebio_parent` is 15), which keeps them within the qualifier-name length that the INSDC feature table document gives; the review should confirm that figure. These qualifiers are not in the INSDC controlled vocabulary, so a sequence file prepared for submission to a public database must have them removed; the app offers that as a later export option, and until then the user guide says so. Common viewers and editors keep or ignore unknown qualifiers (the history qualifier already depends on that).

### 4.4 Exact mapping to each format

**GenBank and DDBJ (one layout).** On the first `source` feature, after the qualifiers already there (in the order spec 02's `qOrder` records), in this order: `/clonebio_id`, `/clonebio_parent` (if any), then the `/clonebio_history` lines.

```
     source          1..2686
                     /organism="synthetic construct"
                     /mol_type="other DNA"
                     /clonebio_id="0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73"
                     /clonebio_history="2026-11-10T09:20:41.002Z|Edited feature bla"
```

If the record has no `source` feature (not valid INSDC, but common in hand-made files), one is created spanning `1..N`, as `sourceWithHistory` (`formats.js:31`) already does when history exists; it must be extended to do so when an ID exists. Protein (GenPept) records use the same qualifier on their `source` feature.

**EMBL.** Identical qualifiers on the `FT   source` feature (`writeEmbl` already calls `sourceWithHistory`, `formats.js:336`).

**GFF3.** Declared lossy by spec 02 (6.4). The ID is written as a plain comment line right after `##gff-version 3`: `# clonebio_id=<uuid>`. A single-`#` comment is ignored by every GFF3 reader; an unknown `##` directive is not guaranteed to be. History is not carried. A GFF3 file is therefore identified but not annotated with history.

**FASTA and plain text (.fa, .fasta, .fna, .faa, .txt, .seq).** Nothing is embedded: a header token would change the first line that downstream scripts parse, and the owner's rule is that the files stay plain. These files get **weak identity**: sidecar records point at `{path, sha256}` instead of an ID (4.5). Weak identity follows a file that was moved but not edited (same size and same content hash) and loses it when the file is edited and moved in the same step. To attach things reliably, the user converts to GenBank (Save As).

**Read-only formats (.dna, .ab1) and images.** Never written, never given an ID; weak identity only.

**Multi-record files.** Each record carries its own `/clonebio_id` if written, but Save never writes in place into a multi-record file (today's behaviour, `app.js:61`): saving one record asks for a new file. A later "split" or in-place record update is out of scope.

**Rules that apply to every format.**
- *Opening never modifies.* A file without an ID opens with a session-only handle; the tab shows "No identifier yet" in the file information, nothing more.
- *IDs are assigned on first user save.* The Save command (menu, toolbar, shortcut) mints the ID if the file has none. "Save" on an unchanged document is allowed and then performs only the patch save below; the app never saves on its own initiative into a user's file. Files the app creates itself (Drafts, Recovered, Duplicate, Save As) get an ID at creation.
- *Patch save.* Whole-file re-serialisation can never be byte-identical for a foreign file (header layout, indentation, wrapping), even after spec 02 makes it semantically lossless. So when the parsed document is unchanged except for the ID, `clonebio_parent` and history, Save calls `idpatch.patchRecordText(bytes, {id, parent, history}) -> bytes`: it finds the record block, finds the first `source` feature and its last qualifier line, and inserts the new qualifier lines there using the file's own line ending and the file's indentation; if there is no `source`, it inserts a `source 1..N` feature directly after the `FEATURES` line. Every other byte is untouched, including BOM, encoding, line endings and unknown blocks. If the document was edited, Save writes the full serialisation (spec 02's writers), preceded by the format-drop check in 5.7.
- *Round-trip contract.* Opening and saving an unchanged file changes only the inserted qualifier lines (test 10.12).
- *Writing an ID that is already there.* If the file already has a valid `clonebio_id`, it is kept; the app never replaces an ID it read.
- *Foreign or malformed values.* An unparseable `clonebio_id` value is treated as no ID and replaced on the next save (with a history line `"Replaced an unreadable identifier"`); the old text is kept in the backup.

**Labels.** The label is the name the user sees (`doc.name`, which the GenBank LOCUS name carries). NFC-normalised on input, trimmed, 1-200 UTF-16 units, no control characters, no uniqueness requirement. File names are chosen by the user and never derived from the ID.

### 4.5 What lives in the sidecar

Kinds (schema 1), each one file named `<uuid>.json`, canonical JSON: keys sorted by UTF-16 code unit, 2-space indent, LF, no BOM, one trailing newline, `kind` and integer `schema` on every record.

```json
{ "kind": "attachment", "schema": 1, "id": "0192f4b1-2d0a-7c3e-9a11-3b6f0d4e8a52",
  "owner": { "id": "0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73" },
  "label": "Colony PCR gel", "fileName": "gel-2026-11-09.tif", "mime": "image/tiff",
  "size": 4210988, "sha256": "9f2c…(64 hex)", "created": "2026-11-10T09:31:12.404Z" }
```
```json
{ "kind": "note", "schema": 1, "id": "…", "owner": { "id": "<sequence id>" },
  "label": "Sequencing result", "text": "Clone 3 is correct.", "created": "…", "modified": "…" }
```
```json
{ "kind": "run", "schema": 1, "id": "…", "tool": "gel|alignment|cloning|pcr|digest",
  "inputs": [ { "id": "<sequence id>", "sha256": "<hash of the sequence bytes at the time>" } ],
  "params": {}, "result": {}, "attachments": [ "<attachment id>" ], "created": "…" }
```
```json
{ "kind": "anchor", "schema": 1, "id": "<sequence id>", "lastRelPath": "plasmids/pUC19.gb",
  "lastSha256": "…", "label": "pUC19", "firstSeen": "…" }
```

- `owner` is `{id}` for a file with an embedded ID, or `{path, sha256}` (weak identity; `path` relative to the sidecar's root, `/`-separated) for FASTA and text. Both forms may not be present at once.
- An **anchor** exists only for a sequence that has at least one other sidecar record. It remembers where the file was last seen and its hash, which is the evidence used to decide which of two same-ID files is the original (4.7). It is rewritten only when the file is saved or a move is confirmed, never merely because a rescan noticed something.
- A **run** record holds what `clonebio_history` cannot: parameters, inputs by ID plus content hash (so a later edit to the input is detectable), and result summaries. Large results are attachments.
- **Attachments** are stored as bytes in `objects/<aa>/<sha256>` (`aa` = first two hex digits), no extension, no label; the record carries the file name and type. The same bytes attached twice are stored once. A read verifies the hash; a mismatch is reported as a problem and the bytes are never used.
- A sequence's notes and attachments are found by listing `records/*/` and filtering on `owner`; at the sizes involved (thousands) this is a cached in-memory index built at first use.

Why per-item files: two people adding notes to one sequence through a sync client create two new files, not one conflicted file; git sees one added file per item.

### 4.6 Device-local state

`<userData>/device-state.json` (atomic, `schema` integer, migrations in `store/devicestate.js`):

```json
{
  "kind": "device-state", "schema": 1, "deviceId": "0192f4a8-0000-7000-8000-0123456789ab",
  "spaces": [
    { "id": "0192f4a8-…", "name": "Cloning 2026", "color": "hsl(172 55% 52%)",
      "folders": [ { "rootId": "r-0192f4a8-…", "path": "/Users/ana/Sequences/cloning-2026" } ] },
    { "id": "0192f4a9-…", "name": "Scratch", "color": "hsl(0 0% 66%)", "folders": [] }
  ],
  "activeSpace": "0192f4a8-…",
  "tabs": [
    { "kind": "doc", "path": "/Users/ana/Sequences/cloning-2026/pUC19.gb", "seqId": "0192f4a8-3c1e-…", "space": "0192f4a8-…",
      "recovery": "3f9a…" },
    { "kind": "gel", "space": "0192f4a8-…" }
  ],
  "activeTab": 0,
  "pins": [ { "path": "/Users/ana/Sequences/cloning-2026/pUC19.gb", "seqId": "0192f4a8-3c1e-…" } ],
  "window": { "sidebar": true, "layout": "…", "split": 0.5, "dockH": 220, "mapAbove": true, "spaced": false }
}
```
- A pin or a tab resolves by `seqId` through the index first (so it survives a move), then by `path`. Pins on files without an ID use `path` only, and a rename is followed by the `fp` fingerprint (5.12). A `name:` pin is never created again.
- `<userData>/settings.json`: every `clonebio.setting.*` value, `pcrConditions`, `cellcount`, as parsed values under their own names; written atomically; the previous five versions are kept as `settings.<n>.json` and an "Export settings…" action writes a visible JSON file. This covers the user-made enzyme lists and custom ladders without putting them in the user's sequence folders.
- `<userData>/roots.json`: written **only by the main process**, never by the page: the folders and single files the user chose in a native dialog. It is the persistent version of `folderRoots`, `openedPaths` and `approvedSavePaths` (5.9, section 9).
- `recent.json`, `theme.json`: unchanged names and shapes, written atomically.
- Absolute paths appear only in device state, `roots.json`, the backup and recovery indexes, and the migration journal. Nothing in a sequence file or a sidecar contains an absolute path.

### 4.7 Moves, renames and duplicate IDs

The index (5.12) holds `byId: Map<id, Entry[]>` and `byFp: Map<fp, Entry[]>` where `fp` = SHA-256 of the first 64 KiB plus the file size (cheap, computed during the header read). Rules, applied to each rescan diff of removed and added entries:

| Situation | Rule |
|---|---|
| Path removed, new path added, same unique `id` | **Moved or renamed.** Open tabs, pins and the space follow to the new path; the anchor's `lastRelPath` is updated at the next sidecar write; nothing in the file is touched. |
| Path removed, new path added, no `id`, one removed and one added entry share `fp` | Moved or renamed (best effort); same follow rule. If more than one candidate shares `fp`, treat as removed plus added. |
| Two or more files with the same `id` | **Duplicate ID** (a copy). Neither file is modified. The original is the one whose path equals the anchor's `lastRelPath`; else the one that was at that path in the previous index; else "unresolved". The copies get a "same identifier as ..." marker in the folder pane. |
| Saving a file known to be a duplicate | On this first save the copy gets a new ID, `clonebio_parent` = the old ID and a history line `Copied from <name>`; attachments and notes stay with the original; the dialog offers "also copy the attachments". If the status is "unresolved", the app first asks which file is the original. |
| Same `id`, different content, in different spaces | Same as duplicate. There is no automatic merge; a later feature may compare them (`clonebio_parent` and history give the lineage). |
| Same file reachable by two folders (a nested space folder, a symlink) | De-duplicated by realpath; shown once. |
| A copy made by "Duplicate" in the app | Gets a new ID and `clonebio_parent` immediately, because the app is creating a file. |
| Case-only rename (`a.gb` to `A.gb`) on a case-insensitive volume | Treated as a rename by `fp`/`id`; compared by normalised key (8). |

Never auto-delete, never auto-rename, never write into a file just to resolve a duplicate.

## 5 On-disk layout

### 5.1 The user's folders

The user's files stay exactly where the user put them. A space is a name, a colour, and zero or more root folders. Roots the user adds are persisted in `roots.json` and re-validated at start (folder missing: the space shows "Folder not found" with Locate and Remove). Several roots in one space are listed one after another in the folder pane; each root has its own sidecar.

Default first run: one space named "Bench" with no folder (as today). The first time an untitled document gets content, `Documents/CloneBio/Drafts/` is created (5.4) and added to that space as a folder, so the user sees their draft appear in the folder pane.

### 5.2 The sidecar

```
<space folder>/                      the root the user chose (or its nearest ancestor that already has a sidecar)
  plasmids/pUC19.gb                  user files, untouched by the sidecar
  .clonebio/
    README.txt                       what this folder is and what is safe to delete (plain English, written once)
    sidecar.json                     {"kind":"sidecar","schema":1,"sidecarId":"<uuid>","created":"…","minReaderSchema":1,"space":{"name":"Cloning 2026","color":"hsl(172 55% 52%)"}}
    .gitignore                       "cache/\ntmp/\n"
    records/
      attachment/<uuid>.json
      note/<uuid>.json
      run/<uuid>.json
      anchor/<uuid>.json             named by the sequence ID
    objects/<aa>/<sha256>            attachment bytes
    cache/index-<device8>.jsonl      rebuildable (5.12)
    tmp/                             in-flight writes
```

- **Name and visibility.** `.clonebio` is hidden by the dot on macOS. On Windows a leading dot is not hidden, so the app sets the Hidden attribute when it creates the folder (`attrib +h`, failure ignored). `listFolder` already skips names starting with `.` (`main.js:378`); the new listing keeps that rule and also refuses the exact name `.clonebio` and the temp prefix `.~clonebio-` explicitly, so a future change to the dot rule cannot expose them.
- **Where it is created.** Only when the user first attaches a file, writes a note, or records a run for a sequence (R-13). Before that, no folder is added. Attaching to a file without an ID asks: "To attach this, CloneBio needs to add an identifier to the file. Save now?" (the ID follows R-7). A FASTA file attaches through weak identity with a one-line warning.
- **Which folder.** The root folder of the space the file is in; for a file in a sub-folder, the sidecar is still at the root. Opening a sub-folder of a folder that already has `.clonebio` (searching upward to the user's home folder or drive root, nearest wins) uses that sidecar. A file outside every space folder cannot have attachments; the app offers to add its folder to a space.
- **Hashing.** SHA-256 of the exact bytes, lowercase hex, in `objects/<aa>/<hash>`. Names are lowercase hex and dashes only, so reserved Windows names, case collisions and normalisation differences cannot occur inside the sidecar; the path budget is root + `/.clonebio/objects/aa/` + 64 characters.
- **What is safe to delete.** `cache/` and `tmp/`: always, they rebuild or are empty. `records/` and `objects/`: they are the user's attachments, notes and run history; deleting them loses those items and nothing else (sequence files are unaffected). The README says so. Orphaned records (owner file gone) are kept and listed in a "Sidecar report"; removal is an explicit action that lists what it will delete and moves to the trash first.
- **What is rebuildable.** Only the cache. An anchor is re-created from the index when its sequence ID is found at a new path; losing all anchors costs only the tie-breaking evidence for duplicates.
- **Copying the folder.** The whole tree travels; `sidecarId` tells two copies apart; records stay valid because they refer to sequences by ID, not by path. Two roots with different sidecars in one space are independent. If both copies sit in one space, duplicate-ID resolution (4.7) applies to the sequence files.
- **Sync clients.** Per-item files and immutable objects mean two machines rarely write the same file. A stray name that is not `<uuid>.json` (for example `x (conflicted copy).json`) is listed in the report, never read as a record and never deleted. The cache has a per-device file name, so devices never fight over it. Users are told in the guide to exclude `.clonebio/cache` and `.clonebio/tmp` if their client allows.
- **git.** `.clonebio/.gitignore` excludes `cache/` and `tmp/`; records and objects are committed (attachments can be large; the user may use their own large-file tooling). No `.gitattributes` is written by the app; GenBank files keep the line endings the user has, and the app preserves them (5.7).
- **Excluded from listing and watching.** Section 5.9: the file watcher ignores events under `.clonebio/` for the file list and watches `.clonebio/records` with a separate narrow watcher, so notes added by another machine appear.
- **Read-only or unwritable folder.** The sidecar cannot be created: attaching is refused with the reason and an offer to save the file elsewhere. Nothing else depends on it.
- **Version safety.** A sidecar or record with a `schema` newer than the app understands is opened read-only with a message and never rewritten; unknown fields in a known record are preserved when it is rewritten.

### 5.3 Device state folder (`<userData>`)

```
<userData>/
  device-state.json  settings.json  settings.1.json … settings.5.json
  roots.json                     main-process only
  recent.json  theme.json
  migrations.json                one-time migration journal (section 7)
  legacy/localstorage-<UTC>.json raw copy of the old keys
  backups/<fileKey>/…            rolling pre-overwrite copies (5.6)
  recovery/<fileKey>.gb, .json   unsaved-edit drafts (5.8)
  cache/index-<rootKey>.jsonl    index cache for roots with no sidecar (5.12)
  tmp/
```
`userData` is `~/Library/Application Support/CloneBio/` on macOS and `%APPDATA%\CloneBio\` on Windows (`C:\Users\<user>\AppData\Roaming\CloneBio\`); a portable build with the marker uses its own folder (5.10). `fileKey` = the first 32 hex digits of SHA-256 of the file's normalised absolute path (Unicode NFC; lower-cased on Windows and on macOS, because both volumes are case-insensitive by default), so a backup is found again after a restart without the path appearing in a file name; an `index.json` beside each key records the display path.

### 5.4 Untitled documents and the Drafts folder

- A new document (New sequence, a cloning product, a PCR product, an assembly) exists in memory until it has content. When it first has any sequence or annotation, the app writes `Documents/CloneBio/Drafts/Untitled-<yyyymmdd>-<hhmm>-<4 hex>.gb` (the folder is the user's Documents folder from `app.getPath('documents')`, created then, not at install) with an ID and a history line `Created`. From then on the draft is an ordinary user file in a visible folder: the user can rename, move, copy or delete it in Finder or Explorer, and the app follows by ID (4.7).
- The draft is rewritten atomically after each edit burst (2 s after the last change, at most every 10 s; for documents over 20 MB every 60 s). This is an autosave of a file the app itself created, so it does not violate "never write into a user's file on our own": drafts are the single exception, because the user never chose to put anything there.
- Save, for a draft, opens the normal Save dialog. After the new file is written and verified (read back, same hash), the draft file is removed (moved to the system trash where available, else deleted), because its content now lives in the saved file. If the user kept the draft's name by saving inside `Drafts`, nothing is removed.
- A draft whose content is empty or unchanged from "Untitled" is not written, and when the user closes an empty untitled tab nothing remains.
- **At quit** (`will-prevent-unload`, `main.js:123-129`, replaced by a three-way choice): for each unsaved existing file the app offers "Save all", "Quit and keep my unsaved changes for next time" (default; a recovery draft exists already, 5.8) and "Cancel". Untitled documents are already files and need no question. No choice discards work.
- On Windows, if `Documents` is redirected to a cloud folder, drafts sync with it; this is stated in the guide and is the owner's chosen visibility trade-off. If the Documents folder cannot be written, drafts fall back to `<userData>/Drafts` and the folder pane says where they are.

### 5.5 Atomic write of a user file

`host.saveFile` (main process, `electron/savefile.js`, tested against a temporary directory) performs, in order:

1. **Authorise.** The path must be in `roots.json` (a root folder or a granted file) or just chosen in a Save dialog (R-38). Resolve `realpath` of the target; if the target is a symlink, write the real file (a plain rename would replace the link with a regular file, which I confirmed on macOS). If the real path leaves the granted roots, refuse.
2. **Inspect.** `lstat`. If the file exists and is read-only (POSIX: owner write bit clear; Windows: `fs.access(W_OK)` fails because of the read-only attribute): stop and return `{ readonly: true }`. A rename would otherwise succeed on POSIX and silently remove the protection. The dialog offers "Save a copy…", and "Make writable and save" only after an explicit click. If the directory is not writable (no temp file possible): return `{ noDirWrite: true }` and offer Save a copy; an unsafe in-place write is never done silently.
3. **Check for changes.** Compare with the stamp from the open: `{size, mtimeMs, sha256}`. If size and `mtimeMs` equal: proceed. Else (and always on FAT/exFAT volumes, whose mtime granularity is 2 seconds, and always for files under 32 MiB) read the file and compare SHA-256; equal hash means only the time changed, proceed; different means return `{ conflict: { theirs: {size, mtimeMs, sha256} } }` and write nothing. The hash is the authority; the stat is the shortcut.
4. **Back up.** If this is the first overwrite of this file in this session, or the user chose "keep mine" over a changed file, copy the on-disk bytes to `backups/` first (5.6). If the backup fails, the save does not proceed; the user is asked whether to save without a backup.
5. **Write the temp file.** In the same folder, named `.~clonebio-<8 random hex>.tmp` (dot-prefixed, so it is never listed). On macOS the temp file is created with `/bin/cp -p <target> <temp>` (this keeps mode, ACLs and extended attributes such as Finder tags, which a plain new file loses) and then opened with truncate; on Windows with `fs.copyFile` (keeps alternate data streams; verify on a real machine). For a new file: exclusive create. Write all bytes, `fsync`, close. Then `chmod` to the original mode (a no-op after `cp -p`).
6. **Second check.** `stat` the target again; if it differs from the check in step 3, delete the temp file and return a conflict. This narrows (cannot close) the window in which another program changes the file between the check and the rename.
7. **Rename** over the target with the Windows retry in 5.5.1.
8. **Flush the directory** on macOS (`fsync` of the folder); skipped on Windows, where a folder cannot be opened for it.
9. **Verify.** Read the file back and compare its SHA-256 with the bytes written; return the new stamp `{size, mtimeMs, sha256}` as the new baseline.
10. **Clean up.** Delete the recovery draft for this file (5.8) only after step 9 succeeded.

Honest limits: Node's `fsync` on macOS does not request `F_FULLFSYNC`, so a power cut (not an app crash or a kill) can in theory lose the newest write on a drive with a volatile cache; the previous version stays intact because of the rename and is also in `backups/`. Hard links to the file are broken by the rename (the other link keeps the old content); this is documented, not handled. The file's creation date is new after a replace (macOS and Windows keep it for in-place writes only).

**5.5.1 Windows interference.** Real-time antivirus scanners, search indexers and sync clients open files that were just written, so a rename or read can fail for a few hundred milliseconds with `EPERM`, `EBUSY` or `EACCES`. Retry the rename (and reads that hit these codes) up to 8 times with delays 10, 20, 40, 80, 160, 320, 500, 500 ms plus up to 25% random jitter (about 1.6 s worst case). If the file is held open by another program without delete-sharing (a viewer, another editor, a spreadsheet), the rename keeps failing: after the last attempt the app keeps the temp file out of the way (deleted), keeps the document open and marked unsaved, and shows "Could not save to <name>: another program is using it. Close it and try again, or Save a copy." with Try again and Save a copy. It retries in the background only when the user presses Try again or the window regains focus. It never falls back to writing the target directly.

### 5.6 Rolling backup

- **Where:** `<userData>/backups/<fileKey>/` (device state, not the sidecar). Reasons: backups hold full copies of possibly large files, must never be synced or committed, must work when the folder is read-only or on a USB stick that is later removed, and are a safety net rather than data. In portable mode they go to the portable data folder (5.10).
- **What:** the bytes exactly as they were on disk before the overwrite, as `<UTC yyyymmddThhmmssZ>-<sha8>.<original extension>`, plus an `index.json` listing them with sizes.
- **When:** before the first overwrite of a file in each session; again before any "keep mine" overwrite of a changed file (so "their" version is never lost); again if the content to be replaced differs from the newest backup (so each distinct previous version is kept once).
- **How many, how pruned:** at most 10 versions per file, at most 90 days old, at most 1 GiB in total; oldest first; the newest 3 of every file are never pruned by age or size (only by the 10-version limit); pruned at start-up and after each backup. Files over 64 MiB are not backed up (a warning appears the first time); their protection is the atomic write.
- **Restore:** "File > Restore a previous version…" lists the backups with time and size, opens one as a new tab (never overwrites). The folder is a plain folder; "Show backups in Finder/Explorer" is offered.
- **Never lose data on save:** the order is backup, write temp, verify temp-first? No: the order is fixed as in 5.5: no step deletes or overwrites the original until step 7, and by then the previous version is in `backups/`.

### 5.7 Saving into a format that drops information

- Save writes into the file's own format. The decision uses spec 02's declarations: `formats.declare(format) -> {lossless, dropped[]}` and the warnings the writer reports (for example `HDR_DROPPED`, `QUAL_CAP`, section 6.1 of that spec). Before the write, the app computes what this document would lose in that format. If the list is empty, it saves silently.
- If it is not empty (a FASTA, plain text or GFF3 file whose document has annotations or primers; an EMBL file with GenBank-only header blocks, a protein into EMBL), the dialog states exactly what is dropped and how many ("12 annotations and 3 primers are not kept in FASTA") and offers: **Save as GenBank instead** (default; Save As with the GenBank name), **Save here anyway**, **Cancel**. Today's code already treats a flat save of an annotated sequence into a different file as a copy that leaves the tab unsaved (`app.js:893-897`); that rule stays for the case where the target is not the file's own.
- **Encoding, BOM and line endings (R-27).** On open the file's style is recorded in `doc.fileStyle = {encoding, bom, eol, finalNewline}`: `encoding` is `utf-8` if the bytes decode with `TextDecoder('utf-8', {fatal: true})`, else `windows-1252` (a lenient guess that never invents characters; the decoded text is kept); `bom` is whether EF BB BF was present; `eol` is `crlf` or `lf` by majority; `finalNewline`. Full-serialisation saves re-apply them. If the document now holds a character that the recorded encoding cannot express, the save uses UTF-8 and says so in one line. The patch save needs none of this, because it never decodes the whole file. Spec 02 owns the reader changes; this spec requires only that the reader exposes the style and the writer accepts it.
- The LOCUS date follows spec 02's policy (keep the file's date unless the document was edited).

### 5.8 Recovery drafts for edits to an existing file

- Where: `<userData>/recovery/<fileKey>.gb` (GenBank text of the edited document, or the file's own format when it can hold it) and `<fileKey>.json` `{ "schema": 1, "path": "…", "base": {"size": …, "mtimeMs": …, "sha256": "…"}, "savedAt": "…", "dirtySince": "…" }`.
- Written atomically 2 s after the last change (at most every 10 s) while the tab is dirty; not written for a clean tab; removed only after a verified Save (5.5 step 10) or an explicit "Discard changes" by the user.
- This is the only place the app keeps unsaved edits of an existing file. It is not "the library": the user's file is still the file; the draft is a crash-recovery copy, and the app tells the user it exists at every start where one is found. It is the one deliberate exception to "device state never holds the only copy of anything the user cares about", limited to work not yet saved.
- At start, every `recovery/*.json` is examined (5.9 crash recovery).

### 5.9 Crash recovery, external changes and file watching

**Crash during save.** Possible states and what the next start finds: (1) killed before the rename: the target is the old file, a `.~clonebio-*.tmp` file may remain, a recovery draft exists; (2) killed after the rename and before cleanup: the target is the new file, the draft remains. At start, for each recovery draft: compare the disk file's SHA-256 with `base.sha256` and with the draft's content hash. Equal to the draft: the save completed; delete the draft. Equal to `base`: offer "Restore your unsaved changes" (opens the tab dirty). Neither (another program changed it): open the conflict dialog with all three versions available. Leftover `.~clonebio-*.tmp` files older than 10 minutes, in folders of known roots, are deleted at start (the pattern includes our marker; a temp is never read as a user file).

**External changes: what the user sees.**
- Clean tab, file changed on disk: wait until size and mtime are stable for 500 ms (a sync client may still be writing), re-read, re-parse; if it parses, the tab updates and a quiet line says "Updated: changed by another program". If it does not parse, the tab keeps its content and shows a banner.
- Dirty tab, file changed: a banner "This file changed on disk" with Keep mine, Take theirs (my edits stay in a recovery draft for 30 days), Compare later. Nothing is written.
- File removed or moved: the tab stays; if a move is detected (4.7) the tab rebinds silently to the new path; otherwise the banner offers Save As and Locate.
- The same checks run again at Save (5.5 step 3), so a missed event is still caught.

**Watching.** One watcher per root folder in the main process, `fs.watch(root, { recursive: true })` (FSEvents on macOS, `ReadDirectoryChangesW` on Windows; the Linux development build has no recursive mode and uses the polling fallback). Events are never trusted for content, only as hints:
1. Collect the set of affected directories; **debounce** with a 300 ms trailing delay and a 2 s maximum wait, so a sync client writing 500 files produces one pass.
2. For each affected directory, list names with size and mtime and diff against the index: added, removed, changed.
3. Match removed with added by `id` (header read) then by `fp` to produce renames (4.7).
4. Send `folder:changed { rootId, added[], removed[], changed[], renamed[{from, to}] }` to the page, which updates the folder pane in place without losing the scroll position or the filter.
5. **Fallbacks:** if the watcher reports an error, drops events (Windows reports overflow when too many arrive at once), or more than 2,000 events arrive in one window, mark the root "needs full rescan" and run one. Roots on network paths (`\\server\share`, `/Volumes/<name>` that is a network mount) and roots where `fs.watch` throws are polled every 30 s with the same diff. A full rescan also runs when the window regains focus (if more than 5 s since the last) and after the computer wakes (`powerMonitor` `resume`).
6. **Own writes are ignored:** every save records `{path: expected hash}` for 3 s; an event whose file matches is dropped.
7. Events under `.clonebio/` never reach the file list; `.clonebio/records` has a separate watcher that reloads sidecar records (debounced the same way).
8. Cloud placeholders: a file with a recorded size but zero allocated blocks (`blocks === 0` and `size > 0`: an iCloud-evicted file on macOS, a OneDrive on-demand file on Windows) is listed by name only; its header is not read and the index does not hydrate it. It is read when the user opens it. Whether Windows placeholders show the same signal must be verified on a real machine (section 8).

### 5.10 The portable Windows exe

The portable build unpacks itself to a temporary folder on each launch; `app.getPath('exe')` points into that temporary folder, not at the file the user started. The folder holding the real exe is `process.env.PORTABLE_EXECUTABLE_DIR` (and the exe itself `PORTABLE_EXECUTABLE_FILE`, already used at `main.js:274`).

Decision: **opt in with a marker file.** If a file named `CloneBio.portable` exists in `PORTABLE_EXECUTABLE_DIR` when the app starts, the app calls `app.setPath('userData', dir)` and `app.setPath('sessionData', dir + '/Chromium')` **before** the `ready` event, where `dir` is the folder named on the first line of the marker file (relative to the exe; default `CloneBioData`), created if missing. Everything in 5.3 then lives there, on the stick. Without the marker the portable exe behaves like the installed one and uses `%APPDATA%\CloneBio`.

- The exe never writes next to itself unless the marker exists, and never into its temp extraction folder (the exe may be on read-only media).
- If the data folder is not writable, the app starts, tells the user, and uses `%APPDATA%\CloneBio` for that session only.
- A removable drive's letter changes between computers. In portable mode, a root folder or file on the same volume as the exe is stored as `rel:<path relative to the exe folder>` in `roots.json` and `device-state.json`, and resolved at start; on another volume the absolute path is stored and shown as "not found" when the drive is absent, with Locate. Roots on the stick therefore survive a change of drive letter.
- The user's sequence folders on the stick are ordinary folders with their own `.clonebio`. They remain usable by the installed copy on another machine.
- Pulling the stick while the app is running makes writes fail; the save path reports the error (5.5.1), the document stays open and unsaved, the draft is retried when the drive returns (the next save or draft tick).
- **This must be verified with a real portable build before release:** that the marker is found, that `setPath` before ready really redirects the browser profile and the single-instance lock, what is left behind in `%TEMP%` and `%APPDATA%`, behaviour when launched from a read-only folder and from a long path, and that a USB drive letter change works. The release checklist gets a "portable on a stick" test. If the marker approach is unreliable, the fallback is to document that the portable exe uses `%APPDATA%` like the installed app (open question 13.6).

### 5.11 Bundles (note only)

Because a space is a folder and the sidecar is inside it, a bundle is a zip of the folder (with or without `cache/` and `tmp/`). Nothing in the layout assumes absolute paths. Not designed here.

### 5.12 Index cache and large folders

- **Listing.** Replace the single walk that caps at 5000 (`main.js:370`) with a lazy, paged listing: `folder:list` returns one directory level at a time in pages of 1,000 entries `{name, rel, kind, size, mtimeMs, cloudOnly}`, with `next` as a cursor. The folder pane renders sub-folders collapsed and expands on demand (today it shows all levels flat with a depth limit of 4; the depth limit is removed because nothing reads past the folder being viewed). A soft warning appears above 100,000 files in one root; there is no silent cap. `node_modules` and `.git` stay skipped. Ordering uses `Intl.Collator` with `numeric: true`, created once rather than `localeCompare` per comparison.
- **Search ("Find a file")** runs in the main process against the index, not by walking the tree again.
- **Header-only read.** For each listed sequence file, read at most the first 256 KiB (a second read up to 2 MiB only if `FEATURES` has not been reached) and extract with `core/fileheader.js`: `scanHead(bytes, name) -> {format, name, length, topology, molecule, definition, id, parent, truncated}`. For GenBank and DDBJ that is the LOCUS and DEFINITION lines and the first `source` feature's `/clonebio_id` and `/clonebio_parent`; for EMBL the `ID` and `DE` lines and the same qualifiers; for FASTA the first header line and the byte length; nothing else is parsed. A file whose head cannot be understood is listed by file name with no details. Opening a file does the full parse as today.
- **Index entry** (one JSON line): `{ "rel": "plasmids/pUC19.gb", "size": 4210, "mtimeMs": 1731230000123.5, "fp": "…", "format": "genbank", "name": "pUC19", "len": 2686, "mol": "DNA", "circ": true, "id": "0192f4a8-…", "def": "…" }`. First line: `{"kind":"index","schema":1,"device":"<deviceId8>","built":"…"}`.
- **Cache location.** `<root>/.clonebio/cache/index-<deviceId8>.jsonl` when the root already has a sidecar that is writable; otherwise `<userData>/cache/index-<rootKey>.jsonl`, so merely viewing a folder never creates a folder inside it (R-4). Per-device names stop two machines sharing a synced folder from rewriting each other's file. An entry is valid only if `size` and `mtimeMs` match the file; all others are re-read. A missing, corrupt or newer-schema cache is simply rebuilt. Written at most every 30 s and only when something changed, atomically.
- **Cost, measured** (a synthetic folder of 10,000 GenBank files in 20 sub-folders on this Mac's SSD, warm cache, Node 20): listing names 19 ms, `stat` of all files 53 ms, reading the first 64 KiB of every file with 16 reads in flight 260 ms, SHA-256 of a 100 MB buffer 96 ms. A cold disk, a spinning disk, a network share or a cloud-backed folder will be much slower, which is why the pane shows names at once and fills the details in the background (concurrency 8, yielding between batches, cancelled when the folder closes) and why placeholders are not read. These numbers are a baseline for spec 03's packaged-app budgets, not a promise for other hardware.
- **Memory:** about 300 bytes per entry; 100,000 files is about 30 MB in main, never sent to the page in full.

## 6 Storage API

### 6.1 Layers and module boundary

Following `03-tests-architecture-and-guardrails.md` section 4.1 (ui, store, core, data, host-renderer, host-main) and the note in `README.md` that the store is a pure layer with the Node file access in the host layer:

- **core** (`app/js/core/`, pure, UMD, no globals except an injected clock, random and hash): `ids.js`, `canonical.js` (sidecar JSON), `idpatch.js` (patch save), `fileheader.js` (header scan), `pathrules.js` (name and path rules in section 8).
- **store** (new `app/js/store/`, pure logic written against an injected `host`; no `document`, `window`, `fs`, `Date.now`, `Math.random`): `workspace.js` (spaces, index, rescan diff, move and duplicate rules), `savepolicy.js` (decides outcomes from stamps: proceed, conflict, readonly, drop-warning), `sidecar.js` (records, objects, anchors), `drafts.js`, `devicestate.js` (schema and migrations), `legacy-plan.js` (pure planning of the one-time migration). Replaces `library-store.js`, which is renamed to `settings-store.js` because it was never a library.
- **host-renderer** (`app/js/host.js`): the adapter; the only reader of `window.cloneBioHost`. It supplies the `host` object. In a plain browser (development only) it supplies an in-memory host so the app starts; nothing is persisted and no design effort is spent there.
- **host-main** (`electron/`): `fs-host.js` (atomic write, backups, retries, listing, watching, hashing, realpath confinement), `savefile.js`, `roots.js`, `legacy-import.js`, and the IPC in `main.js` and `preload.js`. This is the only code that touches `fs`.

### 6.2 The host contract (what the store needs; async, never blocking the UI)

```js
// Root and file handles are tokens issued by main; the page never composes absolute paths.
host.roots.add()                       -> Promise<Root|null>             // native directory dialog; persists in roots.json
host.roots.list()                      -> Promise<Root[]>                // {rootId, name, path, exists}
host.roots.remove(rootId)              -> Promise<void>
host.files.list(rootId, relDir, {cursor, limit}) -> Promise<{entries: Entry[], next: string|null}>
host.files.readHead(rootId, rel, maxBytes)       -> Promise<{bytes, size, mtimeMs}>
host.files.read(rootId|null, pathOrRel)          -> Promise<{name, path, bytes, stamp}>   // stamp = {size, mtimeMs, sha256}
host.files.save({ path, bytes, stamp, mode })    -> Promise<SaveResult>  // mode: 'replace' | 'create' | 'keep-mine'
// SaveResult = {ok:true, stamp} | {conflict:{theirs}} | {readonly:true} | {locked:true} | {noDirWrite:true} | {error:string}
host.files.watch(rootId, onChange)     -> unsubscribe
host.sidecar.read(rootId, rel)  / write(rootId, rel, bytes) / list(rootId, relDir) / remove(rootId, rel)   // confined to .clonebio
host.state.read(name) / write(name, bytes)   // device-state.json, settings.json only
host.backups.list(path) / restore(path, id)  / host.recovery.list() / write() / clear()
host.legacy.import(snapshot)           -> Promise<ImportReport>          // section 7
```
The sidecar and state calls accept only the fixed names and relative paths of this spec; the page cannot ask for `device-state` plus a path.

### 6.3 Store functions

```js
const ws = await CloneBio.store.openWorkspace(host, { ids, now, onProblem });
ws.spaces.list() / create(name) / rename(id, name) / addFolder(id) / removeFolder(id, rootId) / setColor(id, c) / remove(id)
ws.index.list(rootId, relDir, page)       -> Promise<Summary[]>    // {rel, name, len, format, id, dup, cloudOnly}
ws.index.find(query)                      -> Promise<Summary[]>
ws.index.resolve({seqId, path})           -> Promise<Summary|null> // id first, then path, then fp
ws.onChange(cb)                           // folder:changed already reconciled into added/removed/renamed
ws.openFile(summaryOrPath)                -> Promise<{doc, stamp, style, status}>   // never writes
ws.saveDoc(tab, {ask, force})             -> Promise<SaveOutcome>  // runs savepolicy, calls host.files.save, handles patch vs full
ws.sidecar.attach(seqKey, bytes, meta) / addNote / addRun / list(seqKey)
ws.drafts.touch(tab) / flush() / pending()
ws.problems()                              -> Problem[]            // strays, hash failures, newer-schema records
```
`savepolicy.js` exposes pure functions that are the heart of the safety tests:
```js
decideSave({ stamp, disk, readonly, format, dropped, haveBackup }) -> { action: 'write'|'conflict'|'readonly'|'warn-drop'|'backup-then-write', detail }
planPatchOrFull(parsedOriginal, current) -> 'patch' | 'full'
resolveDuplicates(entries, anchors, previousIndex) -> { original, copies[], status: 'resolved'|'unresolved' }
```

## 7 Migration

### 7.1 What exists, and the order

The old version keeps unsaved and path-less sequences only inside `clonebio.session`. Therefore **rescuing those documents is the first step and happens before any change to spaces, pins, settings or any new feature runs.** The renderer reads localStorage (the only place it is reachable) before `app.js` executes its first line, and hands one snapshot to the main process (`legacy:import`), which writes all files.

### 7.2 Steps (journalled, idempotent, crash-safe, never deletes)

1. **Gate.** If `migrations.json` has `legacySession.state: "done"`, stop. If no `clonebio.*` key has a value, mark done with zero counts and stop.
2. **Raw snapshot.** Read every `clonebio.*` key as the raw string (not parsed, so every encoding is preserved) into `<userData>/legacy/localstorage-<UTC ISO with ':' as '-'>.json` `{appVersion, exportedAt, keys}`, atomically; read it back and compare. If this fails, abort: the app starts with the old keys untouched and tries again next start. Nothing has changed anywhere.
3. **Plan** (pure, `store/legacy-plan.js`). Parse each key by its own codec (2.3). A corrupt key is skipped and listed in the report. Then decide for each `items[k:'doc']`:
   - `path` is null: **recover**.
   - `dirty` is true: **recover** (the edits exist nowhere else; the file on disk, if any, is the older version).
   - `path` is set, not dirty, and the file is missing or unreadable: **recover**.
   - `path` is set, not dirty, the file exists: parse it and compare sequence SHA-256, feature count and primer count with the stored copy; equal means the file is the truth and nothing is recovered; different means the session knew something the file does not (the file was edited elsewhere since), so **recover** as well.
   Non-document items (gel, gel image, alignment, cloning, cell counter) held no content; they become tab stubs in the new device state and are listed in the report as "empty tool tabs".
4. **Journal.** Write `migrations.json`: `{"legacySession": {"state": "in-progress", "backup": "<file>", "planned": [{"index": 3, "space": "s1708…", "target": "Recovered/Bench/Untitled-2.gb", "sha256": "…", "reason": "path-less|unsaved-edits|file-missing|differs"}], "unmatchedPins": []}}`. Target names are derived from the plan (space name, document name, collision suffix ` (2)`), so a re-run computes the same names.
5. **Write the Recovered files first.** Under `Documents/CloneBio/Recovered/<space name>/` (names sanitised with the rules in section 8; per-space sub-folder so the user's grouping is visible). Each file is a GenBank written by the ordinary writer, atomically, with a fresh ID and history entries `Recovered from the previous version of CloneBio on <date>` and, for the "unsaved edits" and "differs" cases, the original path in the history text so the user knows which file it belongs to. **The original file on disk is never touched**; the unsaved edits become a separate, clearly named file next to nothing the user owns. A new space "Recovered" with that folder is added so the files are visible in the folder pane at once.
6. **Verify.** Re-read every written file, parse it, compare sequence SHA-256, feature count, primer count with the stored copy. Any mismatch aborts to step 9 with the files left in place (they are the user's rescue copies even if wrong in a detail; the raw snapshot remains).
7. **Device state.** Write `device-state.json` and `settings.json`: old spaces become new spaces (new UUIDv7 IDs, old name and colour, the `hue` to `color` rule from `app.js:72`, `folders: []` except "Recovered"); tabs: a recovered document becomes a tab bound to its Recovered file; a document with a path that was not recovered becomes a tab bound to that path (read from disk, R-19); an unsaved-edits document becomes a tab bound to its **original** path with its recovered edits as a recovery draft, so the user sees the familiar dirty tab and can save into the real file after a conflict-safe check (the base stamp is the file's current stamp, so Save checks against the disk as it is now); `active` and `activeSpace` map across. Pins: a path pin stays a path pin; a `name:` pin matches a recovered or restored tab only if exactly one tab has that name, otherwise it is listed in `unmatchedPins` and not created. Settings: each `clonebio.setting.*`, `pcrConditions`, `cellcount`, `mapAbove`, `spaced`, `layout`, `split`, `dockH`, `sidebar` is converted by its own codec; `theme` stays in `theme.json`; `clean` is dropped (R-36).
8. **Commit.** Write `migrations.json` `state: "done"` with counts, `backup` path and the list of recovered files. Only now does the app start with the new state.
9. **Failure.** On abort or crash the next start sees `in-progress`: it re-plans from a fresh snapshot (the old keys are still there), and for each planned target applies "exists with the expected hash: skip; exists with different content (the user edited it, or a different plan): use the next free name; absent: write". **No file is ever deleted by the migration.** A re-run therefore neither duplicates nor loses; worst case it leaves a surplus `(2)` file, which is visible and harmless.

The old keys stay in localStorage and the raw snapshot stays in `legacy/` for two releases (R-34): release N+2 deletes both only after the user confirms in Settings that the recovered files look right. The new code never reads the old session again after the commit, so stale keys cannot reappear. A session that exceeded the 4,000,000-character limit was already deleted by the old build; the report says "nothing to recover" and the guide says so (there is no way to retrieve it).

### 7.3 The `CLEAN_BUILD` hazard during the transition

The old startup code deletes the session when `clonebio.clean` differs. The new build removes that code in its first release. If a user skips a release and the old keys carry an old clean value, the migration still reads them (it does not look at `clean`): rescuing more is harmless.

### 7.4 Downgrade

Going back to a build that has the old localStorage code: it finds exactly what existed at upgrade time (the keys were kept). It does not see edits made after upgrading; those are in files. Files the new build wrote contain extra `/clonebio_id` and `/clonebio_parent` qualifiers; the old reader keeps and rewrites them unchanged (verified in 2.1), so nothing breaks. The release notes say this plainly. The old build's stale session could show a tab for a document that has since been saved to a file; saving it would overwrite the newer file, which is the old build's behaviour and exactly why the migration first copies everything to `Recovered`. Re-upgrading finds `done` and does nothing.

### 7.5 Device-state and file migrations afterwards

`device-state.json` and `settings.json` carry `schema`; `store/devicestate.js` holds pure forward functions `migrations[from] = (state, ctx) => state` (no I/O, no clock; new IDs come from `ctx.mintId()`), unknown fields preserved, a newer `schema` opens read-only with a message and is never rewritten, and every released migration has a fixture pair forever. The sidecar uses the same contract (4.5). Sequence files have no schema: the format version is the INSDC format itself.

## 8 Desktop behaviour per OS

| Topic | macOS (.dmg) | Windows (installer and portable) |
|---|---|---|
| App-data folder | `~/Library/Application Support/CloneBio/` | `%APPDATA%\CloneBio\` (Roaming; may be copied at logon on managed domains, so the app keeps big things out: backups are capped at 1 GiB, and the portable marker moves everything off it) |
| Documents folder (Drafts, Recovered) | `~/Documents/CloneBio/` | `%USERPROFILE%\Documents\CloneBio\` (may be redirected to a cloud folder) |
| Hidden sidecar | dot prefix | dot prefix plus Hidden attribute set with `attrib +h` |
| Case | volumes are case-insensitive by default, case-preserving; case-sensitive volumes exist | case-insensitive, case-preserving |
| Unicode in names | APFS keeps names as typed but compares normalisation-insensitively; HFS+ decomposes (NFD) | NTFS keeps UTF-16 as typed |
| Path comparison key | NFC, lower-cased | NFC, lower-cased, `\` and `/` unified, trailing dots and spaces trimmed |
| Name rules for names the app creates | forbid `/` and `:` (Finder shows `:` as `/`), NUL; length 255 UTF-8 bytes | forbid `< > : " / \ | ? *`, control characters, names ending in dot or space, reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`, with or without an extension); length 255 UTF-16 units |
| Long paths | rarely an issue (1024 bytes) | classic limit 260 characters; the app creates names of at most 120 characters, avoids deep sub-folders in `Drafts`, and shows a clear message when a path is too long to write; the `\\?\` prefix is used for the app's own writes (sidecar, backups) if the manifest allows long paths |
| Antivirus, indexer, sync clients | Spotlight and cloud clients can open a fresh file briefly | Real-time scanners and indexers can hold a newly written file for 100s of ms: 5.5.1 retries; the temp is created in the user's folder, so a sync client may upload `.~clonebio-*.tmp` before it is renamed (harmless, deleted) |
| Permissions | Files in `~/Documents`, `~/Desktop`, `~/Downloads`, iCloud and removable volumes are protected by the system's privacy prompts; the first read or write shows a system dialog. The .dmg build is unsigned (`"sign": false`), so the app's code identity can change between releases and the prompt may return after an update (to be verified); not an App Store build, so security-scoped bookmarks are not needed | Controlled-folder-access and per-user ACLs can refuse writes with `EPERM` or `EACCES`; reported with a clear message and Save a copy |
| Read-only files | owner write bit clear, or the "Locked" flag; handled in 5.5 step 2 | the Read-only attribute, or a read-only share; handled the same way |
| Files open in another program | a rename succeeds, the other program holds the old inode; the user may not notice | a rename fails while another program holds the file without delete-sharing: 5.5.1 |
| Extended metadata lost by replacement | Finder tags and ACLs kept by `cp -p` (tested); creation date changes | alternate data streams kept by `CopyFile` (to verify); creation date changes |
| Single instance | existing lock (`main.js:518`) | existing lock; with the portable marker the lock follows the redirected data folder |
| Cloud placeholders | iCloud "Optimise storage" files are dataless (zero blocks): listed, not read until opened | OneDrive on-demand files: same rule, signal to be verified |
| Reveal in file manager | `shell.showItemInFolder` | same |

Platform notes that apply to both: `app.getPath('documents')` for Drafts and Recovered; the app never writes outside the roots in `roots.json`, `Documents/CloneBio`, `userData` and, for Save As, the path the user typed in a native dialog.

## 9 Security and privacy

- **Confinement.** The page never composes an absolute path. Main issues `rootId` tokens for folders chosen in a native dialog and keeps them in `roots.json`, which only main writes. Every read, list, save and sidecar call resolves `realpath` and requires the target to be inside a granted root (or be a single file the user chose), exactly as `folder:read` does today (`main.js:394-402`), and extends it to saves: today any path in `openedPaths` or `approvedSavePaths` can be written; the new rule adds the realpath check so a link inside a folder that points elsewhere cannot be used to overwrite a file outside it.
- **Symlinks.** A symlink to a file inside the root is treated as that file (shown once, de-duplicated by realpath; saving writes the real file). A symlink that points outside every root is listed with a "link outside this folder" mark and is neither read nor written. Directory symlinks are not followed during listing and watching (no loops, no escape); the user can add the target as its own root. Windows junctions and reparse points are treated the same way.
- **Path traversal.** Relative paths received from the page (a sidecar name, a rel path) are validated: `/`-separated, no `..`, no empty segment, no `:` or `\`, no NUL, no leading `/`, and, for the sidecar, only the fixed layout of 5.2.
- **Hostile files.** Sequence files and sidecar JSON from a shared folder are untrusted: size limits are enforced before parsing (sequence file 200 MiB as today; sidecar record 1 MiB, note text 1 MiB, attachment 256 MiB), JSON is parsed with a parser that rejects duplicate keys and `__proto__`, `constructor` and `prototype` keys, every field is type-checked, labels pass through the existing `esc` helpers before reaching `innerHTML` (used widely in this code base), and a path read from a record is never followed. A `.clonebio` folder that arrives inside a folder from someone else is treated the same way.
- **No network.** None of the new code imports anything network-capable and none of the new IPC calls reach out. Sync clients and git are the user's choice, outside the app.
- **Privacy.** An ID contains its creation time to the millisecond and is written into the user's file; if the file is shared, so is that time. The history qualifier already carries times. Nothing else personal is added: no user name, no machine name, no absolute path. `blastEmail` stays in `settings.json`, device-local. Backups and drafts are readable by the local user only (default file permissions). Recovered and Drafts folders are in the user's Documents by design.
- **Logs.** Problem reports show relative names, never contents of a sequence.

## 10 Test plan

All with `node --test`, no Electron, unless marked. The store runs against an in-memory host with fault injection; the host-main code runs against a real temporary directory.

1. **ID properties** (seeded loop): 1,000,000 IDs from one generator are valid by regex, unique and strictly increasing; version nibble 7, variant `10`; an injected clock that repeats, jumps back an hour or forward keeps order; 5,000 calls in one millisecond roll the timestamp and keep order; string order equals time order across milliseconds; two generators never collide in 10^6 draws.
2. **Patch save and round-trip determinism** (the owner's rule): for each golden GenBank and EMBL fixture (and CRLF, BOM, Latin-1, mixed-case, no-`source`, multi-line-`source`, unknown-header-block and history-bearing variants): open, save unchanged: the output equals the input plus exactly the inserted qualifier lines (a byte diff shows only those lines); a second save without changes is byte-identical to the first; saving a file that already has an ID changes nothing at all (and the host performs no write).
3. **Edited save:** a full serialisation of an edited document round-trips through spec 02's reader with the document equal; encoding, BOM and line endings are preserved; a character outside the recorded encoding switches to UTF-8 with a message.
4. **Atomic write, kill during write** (real files; a child `node` process using `electron/savefile.js` with `CLONEBIO_CRASH_AT=after-cp|after-write|after-fsync|before-rename|after-rename`, killed with `SIGKILL` there): the target is exactly the old or the new bytes in every case; leftover temp is removed at the next start; the recovery draft restores the edits in the first case.
5. **Changed on disk:** after open, change the file (same size, different content, mtime restored with `utimes` to defeat the stat shortcut): the hash check reports a conflict and nothing is written; "keep mine" backs up their version first; "take theirs" leaves the file untouched and the edits in a recovery draft; "save a copy" writes the copy only; a touch-only change (same hash) proceeds.
6. **Backups:** first overwrite of a session backs up once; a second save in the same session does not; 11th version prunes the oldest; the newest 3 survive a size prune; a file over 64 MiB gets the warning and no backup; a failing backup blocks the save until the user chooses.
7. **Read-only and links:** read-only file is refused with a message and untouched; "make writable and save" works after the explicit step; a symlink target is written, the link survives; a symlink out of the root is refused; a non-writable folder reports `noDirWrite`.
8. **Windows locked file** (a `windows-latest` CI job): a second handle opened without delete-sharing makes the rename fail; the app retries on schedule, ends in the "locked" state with the document still dirty, and succeeds once the handle closes; with the in-memory host `renameFails(n)` for n = 1..7 succeeds and n = 9 shows the error state; paths of 120 characters, with spaces and non-ASCII characters; reserved names are refused by `pathrules.js`.
9. **Rename and move:** moving or renaming a file with an ID is reported as one `renamed` entry, the tab, pin and space follow, and the file bytes are unchanged; an ID-less file is followed by `fp`; two identical ID-less files are not; a case-only rename on a case-insensitive volume; a move across two roots in one space.
10. **Duplicate IDs:** a copied file produces the "same identifier" marker, neither file is modified by opening, the original is chosen by anchor, then previous index, then "unresolved"; saving the copy mints a new ID with `clonebio_parent`; attachments stay with the original; resolving never deletes or renames.
11. **Huge folders:** 100,000 generated files in 1,000 sub-folders list in pages without a cap and without blocking the main process for more than a set slice (calibration unit from spec 03); header scan results match a full parse for every golden file; cloud-placeholder simulation (a stub reporting zero blocks) is listed and not read; cache hit rate 100% on the second run; deleting or corrupting the cache just rebuilds; a cache from another device name is ignored.
12. **Watching:** a burst of 500 creations produces one `folder:changed` after the debounce; an overflow marker triggers a full rescan; own writes are not echoed; events under `.clonebio` do not reach the list; a polling fallback detects changes on a root where `fs.watch` throws.
13. **Sidecar:** attach, note and run records are canonical JSON (same bytes after rewrite, so no file is touched); attachment bytes verify their hash and a flipped byte is reported; a stray `x (conflicted copy).json` is listed and kept; a record with a newer `schema` is read-only and byte-identical after a session; hostile JSON (duplicate keys, `__proto__`) is rejected; `.clonebio` does not appear in any listing, even if the dot rule were removed; creating the sidecar in a read-only folder fails cleanly; opening and viewing a folder never creates `.clonebio`.
14. **Drafts and quit:** an untitled document with content becomes a file in `Drafts` with an ID; closing an empty untitled leaves nothing; Save As removes the draft only after the read-back hash matches; renaming the draft in the file manager is followed by ID; quit with unsaved edits keeps the recovery draft and the next start restores the tab dirty.
15. **Migration from each real old shape** (`test/fixtures/legacy/`): (a) spaces with `hue`, no `color`; (b) spaces with `color`; (c) session items without `space`; (d) a dirty doc, a gel stub and a cell-counter stub; (e) a path-less doc; (f) a doc with a path whose file is gone; (g) a doc with a path whose file differs; (h) a clean doc whose file matches (nothing recovered); (i) pins by path and by `name:` including a duplicate name; (j) the raw-string workbench keys; (k) `clonebio.cellcount` as `{v:2,...}` (and the earlier shape if `git log -S` finds one); (l) `clonebio.clean` = 1 with data present; (m) a corrupt `clonebio.session`; (n) a 3.9 MB session. For each: the right files exist in `Recovered`, their sequence SHA-256, feature count and primer count equal the stored copy, the raw snapshot exists, the original keys are untouched, no original file on disk changed (hash compare), and device state matches the plan.
16. **Migration faults:** with the in-memory host, kill the migration after each write index 0..N: restart and assert no loss, no duplicate beyond a visible `(2)` file, no deletion; run it twice: the second is a no-op; a failing snapshot aborts with zero changes.
17. **Device state:** atomic write survives kill; a newer `schema` is read-only; unknown fields are preserved; `settings.<n>.json` rotation keeps five; every migration step is pure (same output twice, frozen input not mutated).
18. **Path rules:** a table of hostile and awkward names: `../x`, `a/../../x`, `C:\x`, `\\server\share`, `a\b`, NUL, `.clonebio/../x`, reserved Windows names, trailing dot, 300-character names, NFC versus NFD pairs, case pairs: all accepted or rejected as 8 states.
19. **Real machines (manual, recorded):** Mac and Windows hard-kill during Save; a sync-client folder edited on two machines in turn; the same in a git repository; portable exe on a USB stick including a drive-letter change; OneDrive and iCloud placeholder folders; an update installed over a Mac build and the privacy prompt behaviour.

## 11 Rollout

Each step is shippable and leaves the app working.

1. **Stop the bleeding (no format change).** Replace the silent 4,000,000-character session wipe with a visible warning and skip documents that have a path; remove `CLEAN_BUILD`; make `recent.json` and `theme.json` atomic. Verify: a unit test of the session cap, a manual check on both OSes. Small, immediate.
2. **Safe save.** `electron/savefile.js` (atomic write, stamp check, read-only and symlink rules, Windows retry, backup), the open call returns a stamp, the conflict dialog, drop-warning dialog (using spec 02's declarations when they exist, else the current rule), encoding/BOM/EOL preservation in the reader and writer seam. Verify: tests 3 to 8; manual hard-kill on both OSes. This is the largest user-visible safety gain and needs no IDs.
3. **Device state.** `device-state.json`, `settings.json`, `roots.json`; folder spaces persist across restarts; restored tabs read from their files; localStorage still read for fallback. Verify: tests 17 and path tests; restart behaviour on both OSes.
4. **Folders at scale.** Paged listing, header scan, index cache, watcher and rescan, cloud-placeholder rule. Verify: tests 11 and 12; a real 10,000-file folder on a synced drive.
5. **Drafts and recovery.** Drafts folder, recovery drafts, quit dialog, crash recovery. Verify: tests 4 (recovery part) and 14.
6. **Migration and cut-over.** `legacy:import`, Recovered folder, stop writing localStorage. Ships together with step 5 or later, never before it. Verify: tests 15 and 16 against a copy of a real profile; a manual upgrade from the previous release on both OSes.
7. **IDs and embedding.** `ids.js`, `fileheader.js` ID scan, `idpatch.js`, `/clonebio_id` and `/clonebio_parent` in GenBank, EMBL, DDBJ and GFF3, duplicate and move rules. **Waits for spec 02's reader and writer changes** (steps 3 and 4 of that spec). Verify: tests 1, 2, 9, 10.
8. **Sidecar.** Attachments, notes, run records, report. Verify: test 13.
9. **Portable mode and Windows hardening.** Marker file, relative roots, real-build verification, `attrib +h`, long paths. Verify: test 19 and the Windows CI job.
10. **Cleanup release (N+2).** Delete the old localStorage keys and `legacy/` after the user confirms. Verify: Settings shows the recovered files list first.

## 12 Risks and mitigations

| Risk | Mitigation |
|---|---|
| Migration loses or garbles an unsaved document | Raw snapshot first, verify by read-back and hash, original files never touched, never delete, old keys kept for two releases |
| Atomic replace changes file metadata (tags, creation date, hard links) | `cp -p` on macOS, `CopyFile` on Windows (verify), documented limits |
| A sync client uploads a temp file or conflicts on a file mid-save | Hidden temp prefix, cleaned at start; hash check at save time; per-device cache; strays reported not merged |
| Antivirus or another program locks the target on Windows | Retry with backoff, visible locked state, document stays dirty, Save a copy, never a direct write |
| Opening folders of tens of thousands of files freezes or hydrates cloud files | Paged lazy listing, header-only reads, placeholder rule, background concurrency, cancel on close |
| Duplicate IDs from copied files confuse tabs, pins or attachments | Rules in 4.7, never auto-modify, ask when unresolved |
| Users do not understand `.clonebio` | README inside, "Sidecar report", created only when needed, guide section; attachments need a visible ID-adding step |
| ID-less FASTA and text files have weaker identity | Stated; GenBank recommended for anything with attachments |
| Platform behaviours not yet verified on real hardware | Test 19 and section 5.10 mark each as "verify"; release is blocked on them |
| `Documents` redirected to a cloud folder syncs drafts | Stated; owner chose visibility; fallback to `userData/Drafts` |
| Mac privacy prompts return after an unsigned update | Verify; document; plan with the code-signing decision in spec 05 |
| User-made enzyme lists and ladders live only in settings | Rolling copies, export button, open question 13.7 |
| `innerHTML` rendering of untrusted names | Mandatory escaping; a test that renders a hostile name from a file and from a record |
| Backups use disk space | Caps 10 versions, 90 days, 1 GiB, oldest first |

## 13 Open questions for the owner (with a recommended answer)

1. **Where the index cache lives.** The owner asked for the sidecar. Recommended (as designed): in `.clonebio/cache/` when that folder already exists and is writable, otherwise in app data, so that merely viewing a folder never creates a folder in it (R-4). Decided 2026-11-21: recommended answer.
2. **Do drafts of existing-file edits go in app data (recommended) or in the sidecar?** App data keeps them out of sync folders and git, and they are only crash-recovery copies; the visible `Drafts` folder is used only for untitled documents. Decided 2026-11-21: recommended answer.
3. **Where is `Drafts`?** Recommended: `Documents/CloneBio/Drafts`, visible; alternative: inside the first space's folder. Decided 2026-11-21: recommended answer.
4. **FASTA and text identity.** Recommended: weak identity only, nothing written into the file. Alternative: an opt-in header token `clonebio_id=<uuid>`.
5. **Feature identity.** Recommended: not in Wave 0; written lazily (`/clonebio_uid`) only when something refers to a feature.
6. **Portable exe.** Recommended: opt in with `CloneBio.portable`; fall back to documenting `%APPDATA%` if the real-build verification fails. Decided 2026-11-21: recommended answer. Built; still to be verified on a real portable build.
7. **User-made lists and ladders.** Recommended: keep in `settings.json` with five rolling copies and an export. Alternative: store them as visible JSON in `Documents/CloneBio/Settings`.
8. **Backup defaults.** Recommended: 10 versions, 90 days, 1 GiB, files up to 64 MiB. Adjustable later.
9. **"Take theirs" for a dirty tab.** Recommended: keep the edits as a recovery draft for 30 days. Decided 2026-11-21: recommended answer.
10. **Auto-reload of a clean tab changed by another program.** Recommended: yes, after the file is stable for 500 ms, with a quiet message; dirty tabs always ask. Decided 2026-11-21: recommended answer.
11. **ID in the GFF3 comment.** Recommended: yes (`# clonebio_id=<uuid>`); revisit when spec 02 decides GFF3's future.
12. **Qualifier names.** `clonebio_id`, `clonebio_parent`, `clonebio_history`: confirm against the current INSDC feature table document, including the 20-character limit, before step 7.
13. **Two roots with sidecars in one space.** Recommended: independent sidecars; a future "merge sidecars" tool.

## 14 Definition of done

- Every requirement R-1 to R-40 has a passing automated test or a recorded manual check (R-24, R-31, R-37 on real machines).
- On Mac and Windows (installer and portable), a profile from the previous release upgrades with no loss, verified against the fixtures and one real profile each; every unsaved or path-less document appears as a file in `Recovered`.
- Killing the app at any moment during Save never leaves a truncated user file; verified by the kill tests and a manual hard-kill on both OSes.
- Opening a file, a folder or a space changes no file and creates no folder on disk; verified by a test that compares directory hashes before and after.
- Opening and saving an unchanged file changes only the documented ID and history lines (patch save); a second save changes nothing.
- A file changed by another program is never overwritten without the user's choice; a read-only file is never replaced silently.
- `app.js` no longer reads or writes localStorage; `CLEAN_BUILD` is gone; the session blob is gone.
- A folder of 100,000 files lists in pages with no silent cap; a sync folder and a git repository edited on two machines in turn show only expected single-file changes.
- The user guide documents the three homes, the sidecar, Drafts and Recovered, backups, the portable marker, and downgrade.

## 15 Effort estimate

| Step | Size |
|---|---|
| 1 Stop the bleeding | S |
| 2 Safe save (atomic, stamp, backups, conflict and drop dialogs, encoding) | L |
| 3 Device state, roots, restored tabs read from files | M |
| 4 Folders at scale (paging, header scan, index, watcher) | L |
| 5 Drafts and recovery | M |
| 6 Migration and cut-over | L |
| 7 IDs and embedding, patch save, duplicate and move rules | L |
| 8 Sidecar (attachments, notes, runs, report) | M |
| 9 Portable mode and Windows hardening (needs real-build checks) | M |
| 10 Cleanup release | S |
