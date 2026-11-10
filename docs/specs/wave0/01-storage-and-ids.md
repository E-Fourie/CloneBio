# Spec 01: Stable IDs and a file-based, versioned bench format (Wave 0, F1 + F2)

Status: draft for owner review. Target: the desktop app only (Mac .dmg, Windows installer and portable .exe). Scope: no code is changed by this document.

## 1 Goal and non-goals

**Goal.** (F1) Every sequence, primer, construct, bench, attachment (and the note and run records that later waves add) gets a stable, unique, time-ordered ID at creation, separate from an editable human label. (F2) The user's library moves out of browser localStorage into versioned, human-readable JSON files in a folder on disk: one file per entity, deterministic bytes, content-hashed attachments, schema version on every record, forward migrations, a lossless one-time import from today's localStorage with a kept backup, and a layout that is safe inside a cloud-synced folder or a git repository.

**Non-goals.**
- Conflict-copy detection and merging (a later item); the layout only must not block it (sections 4.9, 5.7).
- A server, accounts, sharing over a network, or any network access by the storage layer.
- Bench bundles (export/import of a bench as one archive); section 5.8 only lists what they will need.
- Web-build storage. The owner's decision: users run only the Mac dmg and the Windows exe. The web build is a development and test aid and gets no migration or IndexedDB work (section 8).
- Changing the on-disk sequence formats users already own (GenBank, FASTA, and so on). Those stay the interchange formats; the library is CloneBio's own working store.

## 2 Current state

### 2.1 How persistence works today

- `app/js/library-store.js:1-26` is misnamed: it is a settings store, not a library. It writes `clonebio.setting.<key>` and `clonebio.pcrConditions` to localStorage with an in-memory fallback, and notifies listeners.
- "Benches" are called *spaces* in `app/js/app.js`. A space is `{id, name, color}` (`app.js:60-78`); `saveSpaces()` (`app.js:76`) persists them, but drops any space with a `folder` property, because a folder bench lasts only while the folder is open (`app.js:685-686`).
- Space IDs are minted as `'s' + Date.now()` (`app.js:597`, `app.js:685`) with the first one fixed as `'s1'` (`app.js:71`). Two benches created in the same millisecond collide; the IDs carry no randomness and no type.
- Tab IDs are a per-session counter `nextId++` (`app.js:55,108`), never persisted. Drag and drop passes them as text (`app.js:285,291`).
- The only copy of an open sequence is the **session**: `saveSession()` (`app.js:300-314`) serialises every open document, 900 ms after any change (`app.js:315`), into one localStorage string `clonebio.session`. If the string is 4,000,000 characters or longer it silently deletes the whole session instead (`app.js:312`). The browser engine's localStorage quota is a few megabytes per origin, and `setItem` failures are swallowed (`app.js:313`). So the "library" today is bounded, all-or-nothing, and can vanish silently.
- Non-sequence tabs (gel, gel image, alignment, cloning, cell counter) are persisted only as stubs `{k, name, space}` (`app.js:307-308`); their content is lost on restart.
- Pins are a string array of `pinKey(t)` = file path, or `'name:' + name` when there is no path (`app.js:77`, `app.js:109`). Names are not unique, so pins can attach to the wrong item.
- `CLEAN_BUILD = 2` (`app.js:66-69`): when the stored `clonebio.clean` differs from the constant, the app **deletes `clonebio.spaces` and `clonebio.session`** at startup. Bumping that constant in any future release would destroy the whole library. This must be removed when F2 lands (R-26).
- Feature IDs: `makeDoc` (`app/js/core/formats.js:42-49`) assigns `f.id = i + 1` to every feature on every parse. These are array positions, not identities: deleting feature 2 renumbers the rest. Primers (`doc.primers`, `{name, seq, binding}` from `parseDnaPrimers`, `formats.js:614-637`) have no ID at all.
- Provenance already travels inside GenBank: a `/clonebio_history="time|what"` qualifier on the source feature (`formats.js:22-38`), read back into `meta.history` and removed from the qualifiers so other readers ignore it. The ID design in 4.4 reuses exactly this proven mechanism.
- Document shape (`formats.js:5`): `{ name, molecule: 'DNA'|'protein', seq, circular, features[], primers[], meta }`; features carry `{id, type, name, color, parts/from/to/strand, qualifiers}`; `meta` holds `definition`, `accession`, `comment`, `source`, `history`, `declaredLength`.
- Other documents are built ad hoc as object literals (`assembly.js:247`, `cloning-tab.js:80,506`, `pcr.js:199`, `app.js:95`), so any ID must be added at one choke point, not in each.

### 2.2 Desktop host

- The window loads `app/index.html` with `loadFile` (`electron/main.js:103`); `sandbox: true`, `contextIsolation: true`, no Node in the page (`main.js:93-99`). localStorage therefore lives in the embedded browser profile under `app.getPath('userData')`.
- The preload (`electron/preload.js:1-29`) exposes `window.cloneBioHost` with file, folder, image and update calls only. There is **no** call for app-private storage. `app/js/host.js:80-100` wraps it as `CloneBioHost` and substitutes browser fallbacks when absent.
- Main already keeps two small files in userData: `recent.json` (`main.js:35-39`) and `theme.json` (`main.js:499-505`), written with plain `writeFileSync` (not atomic).
- Existing path safety model: the page may only write to paths approved in a Save dialog this session (`approvedSavePaths`, `main.js:419-451`) or read inside folders chosen this session (`folderRoots`, `main.js:387-405`, realpath-checked). The library IPC must follow the same "main decides, page cannot name arbitrary paths" rule.
- Packaging (`package.json:181-217`): Windows builds both an NSIS per-user installer (`perMachine: false`) and a **portable** exe; `main.js:274` already detects the portable one via `PORTABLE_EXECUTABLE_FILE`. A single-instance lock exists (`main.js:518`).

### 2.3 Every stored key and shape

| Key / file | Where | Shape | Writer / reader | Size risk |
|---|---|---|---|---|
| `clonebio.spaces` | localStorage | JSON array `[{id:'s1', name, color}]`; older entries have `hue` (number) and no `color`, normalised at `app.js:72` | `saveSpaces` / app.js:70 | small |
| `clonebio.session` | localStorage | JSON `{items:[{k:'doc', name, path|null, space, dirty, doc}\|{k:'gel'\|'gelimage'\|'alignment'\|'cloning'\|'cellcount', name, space}], active:int, activeSpace}`; `space` may be missing in old data (fallback `app.js:323`) | `saveSession` / `restoreSession` app.js:300-327 | **large**: whole documents; 4e6-char cutoff deletes everything |
| `clonebio.pinned` | localStorage | JSON array of strings (path or `name:<name>`) | app.js:65, 109 | small |
| `clonebio.clean` | localStorage | number (build counter, currently 2) | app.js:66-69 | tiny; destructive trigger |
| `clonebio.sidebar` | localStorage | JSON boolean | app.js:651, 1088 | tiny |
| `clonebio.theme` | localStorage **and** `userData/theme.json` | string `system\|light\|dark`; file `{mode}` | app.js:12-30; main.js:499-505 | tiny; duplicated truth |
| `clonebio.setting.<key>` | localStorage | JSON per key. Keys in use: `checkUpdates`, `lastUpdateCheck`, `hiddenLists`, `enzymeLists` (user-made enzyme lists), `gelCustomLadder`, `blastEmail` (a personal e-mail address), `overlapBases`, `overlapMin`, `dam`, `dcm`, `skipBlocked`, and every key of `defaults.js` `DEFAULTS` (`defaults.js:10-22`) | library-store.js; defaults.js; settings-dialog.js | small; `blastEmail` is personal data |
| `clonebio.pcrConditions` | localStorage | JSON object overriding `primers.DEFAULT_CONDITIONS` | library-store.js:21-22 | small |
| `clonebio.cellcount` | localStorage | `{v:2, st, conc}` (a `v` field implies an earlier shape) | cellcount-tab.js:143-150 | small |
| `clonebio.mapAbove`, `.spaced` | localStorage | **raw strings** `'1'/'0'` (not JSON) | workbench.js:50-51 | tiny |
| `clonebio.layout`, `.split`, `.dockH` | localStorage | raw strings / numbers (not JSON) | workbench.js:1016-1084 | tiny |
| `recent.json` | `userData` | JSON array of up to 10 absolute paths | main.js:35-39 | tiny; plain overwrite |
| `theme.json` | `userData` | `{mode}` | main.js:499-505 | tiny |

Mixed encodings are a trap: `save()` JSON-encodes, but the workbench `LS` helper stores raw strings. The importer must treat each key by its own codec.

### 2.4 Every place an ID is minted today

1. Space: `'s1'` literal (`app.js:71`); `'s' + Date.now()` (`app.js:597`, `app.js:685`).
2. Tab: `nextId++` (`app.js:55, 108`); session-only.
3. Feature: `i + 1` in `makeDoc` (`formats.js:47`); renumbered on every parse.
4. Primer, construct, attachment, note, run: no ID exists.

## 3 Requirements

Identity (F1)
- R-1 MUST: every entity kind (bench, sequence, primer, construct, attachment, note, run) gets an ID at creation and keeps it for life, across renames, moves between benches, saves, exports and re-imports of its own file.
- R-2 MUST: IDs are UUIDv7 (RFC 9562, section 5.7), canonical lowercase text; generated by one module (`ids.js`); no other code mints IDs.
- R-3 MUST: within one generator instance, IDs are strictly increasing in string order, even when the clock repeats a millisecond or moves backwards.
- R-4 MUST: a human label is a separate, editable string; file names, references and joins use only the ID, never the label.
- R-5 MUST: features inside a sequence get a persistent `uid` (UUIDv7), replacing positional meaning of `id`; the integer `id` remains a transient per-load handle for the UI until Wave 1 removes it.
- R-6 MUST: the sequence ID round-trips through GenBank, EMBL, DDBJ, GFF3 and FASTA output as an ignorable extension, and is recovered when CloneBio reads that file back (4.4).
- R-7 MUST: a file carrying an ID already in the library with different content is imported as a new entity with a new ID and `derivedFrom` set to the old one; identical content relinks (4.4).

Format and storage (F2)
- R-8 MUST: every stored record carries integer `schema` and string `kind`.
- R-9 MUST: records are written as canonical JSON: keys sorted recursively by UTF-16 code unit, 2-space indent, LF line ends, no BOM, one trailing newline, no `undefined`, UTF-8.
- R-10 MUST: re-saving unchanged data produces a byte-identical file and does not touch the file at all (no write, no mtime change).
- R-11 MUST: one entity per file; no file is shared by two entity kinds; moving a sequence between benches changes exactly one file.
- R-12 MUST: every write is atomic (temp file in the same directory, flush, rename); a kill at any instant leaves the old or the new complete file, never a truncated one.
- R-13 MUST: attachments are stored once by SHA-256 of their bytes, verified on read; a record that disagrees with its bytes is reported, never silently used.
- R-14 MUST: unknown fields in a record are preserved on rewrite (a newer writer's data survives an older reader's save) except in files marked read-only by R-17.
- R-15 MUST: a record or manifest with `schema` newer than the app understands opens read-only for that record, with a plain-language message, and is never rewritten.
- R-16 MUST: migrations are pure forward functions, one version step each, run lazily when a record is read, and persisted at the record's next real change (or by an explicit "upgrade library" action that first backs up).
- R-17 MUST: a corrupt record (bad JSON, failed validation, hash mismatch) is quarantined to `.clonebio/quarantine/` as a copy, listed in a "problems" report, and never blocks the rest of the library from loading.
- R-18 MUST: device-local state (window layout, open tabs, pins, last-opened file paths, settings including `blastEmail`, recent list) is NOT stored in the library folder, so a shared folder or git repo carries only shareable data.
- R-19 MUST: the default library lives in the per-user application-data folder (section 5.1) and the user can move it to any folder from Settings.
- R-20 MUST: nothing in the library depends on absolute paths, drive letters, or the user's account name.

Import and migration
- R-21 MUST: a one-time import from localStorage is lossless for spaces, session documents (features, primers, meta, dirty flag preserved as a draft marker), pins, and settings (7.3).
- R-22 MUST: before any import step, a full backup of every `clonebio.*` localStorage key is written outside the library (7.3), and the original localStorage keys are not deleted during the release that introduces the library nor the next one.
- R-23 MUST: the import is idempotent and crash-recoverable; running it twice, or killing it at any step, never duplicates or loses data.
- R-24 SHOULD: an "Undo import" action in Settings restores the pre-import state.
- R-25 MUST: a user who installs an older version after upgrading loses no data that existed at upgrade time (7.6).
- R-26 MUST: the `CLEAN_BUILD` wipe (`app.js:66-69`) is removed in the same release; destructive resets are replaced by explicit, user-confirmed actions.

Platform and safety
- R-27 MUST: Windows writes retry on sharing and permission errors caused by antivirus, indexers and sync clients (5.4), and report a visible, non-fatal error if retries are exhausted, keeping the unsaved data in memory.
- R-28 MUST: path handling is identical on both desktop OSes: relative paths in records use `/` only; all file names in the library are lowercase ASCII (hex, digits, `-`, `.`), so case-insensitivity and Unicode normalisation never matter.
- R-29 MUST: the page can only reach library files through narrow IPC calls confined to the library root; no call accepts an absolute path from the page (section 9).
- R-30 MUST: the storage logic has an in-memory backend and runs in `node --test` with no Electron.
- R-31 MUST: size caps (section 9) are enforced on read and write.
- R-32 SHOULD: files are written LF with a `.gitattributes` (`* -text`) at the library root so a git client on Windows does not rewrite line ends and break hashes.

## 4 Data model

### 4.1 Common envelope (every record)

```json
{
  "kind": "sequence",
  "schema": 1,
  "id": "0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73",
  "label": "pUC19 backbone",
  "created": "2026-11-10T09:14:03.511Z",
  "modified": "2026-11-10T09:20:41.002Z",
  "rev": 7,
  "lastWriter": "0192f4a8-0000-7000-8000-000000000001",
  "deleted": null
}
```
- `created` is informational only (the ID's timestamp is authoritative for ordering). `modified` and `rev` change only when canonical content changes (R-10). `rev` is a per-record counter later used for conflict detection. `lastWriter` is a per-install device ID (a UUIDv7 stored in device settings; it contains no personal data). `deleted` is `null` or an ISO time (soft delete, 5.6).

### 4.2 Bench

```json
{ "kind": "bench", "schema": 1, "id": "…", "label": "Bench 2", "color": "hsl(172 55% 52%)",
  "created": "…", "modified": "…", "rev": 1, "lastWriter": "…", "deleted": null,
  "notes": "" }
```
A bench does **not** list its members (a list would be a merge hotspot). Membership is a `bench` field on each member; order is `sort` on the member (a decimal string such as `"0000100"`, spaced so inserts need no renumbering). A folder bench (today `z.folder`, `app.js:685`) is not a library entity; it stays a transient UI thing.

### 4.3 Sequence

```json
{ "kind": "sequence", "schema": 1, "id": "…", "label": "pUC19", "bench": "<bench id>", "sort": "0000200",
  "molecule": "DNA", "circular": true,
  "seq": ["ATGC…(100 characters per line)…", "…"],
  "seqLength": 2686, "seqSha256": "<hex>",
  "features": [ { "uid": "…", "type": "CDS", "label": "bla", "color": "#c0392b",
                  "strand": -1, "parts": [{"from": 1626, "to": 2486}], "qualifiers": {"product": ["beta-lactamase"]} } ],
  "primers": [ "<primer id>" ],
  "meta": { "definition": "", "accession": "", "comment": "", "source": {}, "history": [{"at": "…", "label": "…"}] },
  "origin": { "fileName": "pUC19.gbk", "format": "gbk", "importedAt": "…", "fileSha256": "<hex>" },
  "derivedFrom": null,
  "draft": null }
```
- `seq` is an array of fixed-width lines (joined on read) so text diffs and merges stay line-granular; `seqLength` and `seqSha256` let the loader detect truncation.
- `label` replaces `doc.name`; the app keeps `doc.name` as an alias of `label` until Wave 1.
- `features[].parts` is the existing multi-part location list (`parseLocation`, `formats.js:60`); feature order is kept as an array, and `uid` is the identity. The transient integer `id` is not stored.
- `draft` holds unsaved edits: when a tab is dirty at session save time, the edited document goes to `draft` (a full copy under key `doc`, plus `savedAt`) and the clean content stays in the record fields. This keeps "unsaved edits come back unsaved" (`app.js:299`) without overwriting the committed version.
- `origin.path` is deliberately absent: absolute paths are device-local and live in `userData/device-state.json` as `{ "<sequence id>": "<abs path>" }` (R-18, R-20).

### 4.4 ID format and generation

UUIDv7 as in RFC 9562 section 5.7, 128 bits, MSB first:

| Bits | Width | Content |
|---|---|---|
| 0-47 | 48 | `unix_ts_ms`, big-endian milliseconds since 1970-01-01T00:00:00Z |
| 48-51 | 4 | version = `0111` (7) |
| 52-63 | 12 | `rand_a`, used as a monotonic counter (RFC 9562 section 6.2, method 1) |
| 64-65 | 2 | variant = `10` |
| 66-127 | 62 | `rand_b`, from a CSPRNG |

Text form: lowercase hex `xxxxxxxx-xxxx-7xxx-[89ab]xxx-xxxxxxxxxxxx`. Validation regex: `^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`.

Algorithm (per generator instance, state `lastMs`, `counter`):
1. `ms = max(now(), lastMs)`. A clock that moves backwards (sleep, NTP step, manual change) is clamped to `lastMs`, never allowed to produce a smaller prefix.
2. If `ms > lastMs`: `counter` = random 12 bits with the top bit cleared (leaves at least 2,048 increments of headroom); `lastMs = ms`.
3. Else (same ms): `counter += 1`. If it exceeds 4095: `lastMs += 1`, reseed `counter` as in step 2.
4. `rand_b` = 62 fresh random bits every call; output the 128 bits.

Properties: ordering by string comparison equals ordering by (clamped) millisecond and then counter within one device; across devices only the millisecond order is meaningful; collisions across devices need a 62-bit coincidence inside one millisecond. Randomness comes from `crypto.getRandomValues` (renderer) or `crypto.randomBytes` (tests/main); `Math.random` is forbidden. The generator takes injectable `now()` and `random(n)` for tests. The creation time is readable from the ID; that is accepted and stated in the privacy section.

**Labels.** NFC-normalised, trimmed, internal whitespace runs kept as typed, 1-200 UTF-16 units, no control characters (U+0000-U+001F, U+007F), no uniqueness requirement (the UI disambiguates duplicates by showing the ID prefix). A label may be edited any number of times; editing changes `label`, `modified`, `rev` only. Exports derive a sanitised LOCUS name or file name from the label with the existing writer rules (`formats.js:299`, `host.js:41`), never the reverse.

**Embedding in interchange files.** Same mechanism as `clonebio_history`:
- GenBank, EMBL, DDBJ: one qualifier on the `source` feature, `/clonebio_id="<uuid>"`; one qualifier per feature, `/clonebio_uid="<uuid>"`. The reader pulls them into `meta.id` and `feature.uid` and deletes them from the qualifiers, so a re-write does not duplicate them. `sourceWithHistory` (`formats.js:31`) currently returns null when there is no source and no history; it must also return a source when an ID exists. Other readers keep or ignore unknown qualifiers, which is the behaviour the history qualifier already relies on.
- GFF3: the feature attribute `clonebio_uid=<uuid>` on feature lines, and a comment line `# clonebio_id <uuid>` for the record (plain comments are ignored by every GFF3 reader; unknown `##` directives are not guaranteed to be).
- FASTA: a trailing `key=value` token on the header, after the name and the optional `circular` word: `>pUC19 circular clonebio_id=0192f4a8-…`. The first whitespace-delimited token remains the name, as every FASTA reader expects (`formats.js:293`). On read, a final token matching `clonebio_id=<uuid>` is removed from the definition.
- Rule for foreign IDs on import (R-7): ID unknown to the library: adopt it. Known ID and identical `seqSha256` and features: relink to the existing entity. Known ID but different content: new ID, `derivedFrom` = old ID. "Save As" to a new file always writes the entity's own ID, because the file is a view of the entity, not a new entity; "Duplicate" in the app mints a new ID with `derivedFrom`.

### 4.5 Feature

As embedded in 4.3: `{ uid, type, label, color, strand, parts[], qualifiers }`. `label` is derived from the qualifier priority list at `formats.js:51-54` on import and then owned by the user.

### 4.6 Primer

```json
{ "kind": "primer", "schema": 1, "id": "…", "label": "M13F(-20)", "seq": "GTAAAACGACGGCCAGT",
  "tags": [], "notes": "", "modified": "…", "rev": 1, "lastWriter": "…", "created": "…", "deleted": null }
```
Primers a sequence binds to are stored as `{ primerId, binding }` inside the sequence's `primers` array in a later schema; in schema 1 the sequence stores them inline as today's `{name, seq, binding}` plus a `uid`, and the importer also registers each distinct oligo sequence once as a library primer. (Reason: bindings are computed against a template and today's documents already carry them; Wave 1 decides the split.)

### 4.7 Construct

```json
{ "kind": "construct", "schema": 1, "id": "…", "label": "pET-GFP", "bench": "…", "sort": "…",
  "method": "golden-gate|overlap|restriction|pcr|manual",
  "parts": [ { "sequence": "<id>", "from": 1, "to": 900, "orientation": 1, "role": "insert" } ],
  "product": "<sequence id>", "params": {}, "created": "…", "modified": "…", "rev": 1, "lastWriter": "…", "deleted": null }
```
Constructs reference sequences by ID and by `seqSha256` at the time of use (`"sequenceHash"` on each part) so later edits are detectable.

### 4.8 Attachment, Note, Run-stub

```json
{ "kind": "attachment", "schema": 1, "id": "…", "label": "gel-2026-11-09", "owner": {"kind": "sequence", "id": "…"},
  "fileName": "gel-2026-11-09.tif", "mime": "image/tiff", "size": 4210988,
  "sha256": "<64 hex>", "created": "…", "modified": "…", "rev": 1, "lastWriter": "…", "deleted": null }
{ "kind": "note", "schema": 1, "id": "…", "label": "Colony PCR result", "owner": {"kind": "bench", "id": "…"},
  "text": "…", "created": "…", "modified": "…", "rev": 1, "lastWriter": "…", "deleted": null }
{ "kind": "run", "schema": 1, "id": "…", "label": "Gel 2026-11-09", "tool": "gel|alignment|cloning|cellcount",
  "bench": "…", "inputs": [ {"kind": "sequence", "id": "…", "seqSha256": "…"} ],
  "params": {}, "result": null, "attachments": [], "created": "…", "modified": "…", "rev": 1, "lastWriter": "…", "deleted": null }
```
The run record is a stub: Wave 0 creates it only when a non-sequence tab is opened, replacing today's `{k, name, space}` session stubs (`app.js:307-308`), so those tools gain an identity now and fill `inputs`/`result` later.

### 4.9 Rules that keep conflict detection possible

Per-record `rev` and `lastWriter`; soft delete instead of file removal; references by ID only; no list that two people edit at once; no timestamps in file names; file name = ID (so a sync client's "copy" shows up as a name that is not an ID, section 5.7).

## 5 On-disk layout

### 5.1 Where it lives (desktop)

`app.getPath('userData')` with product name `CloneBio`:
- **macOS:** `~/Library/Application Support/CloneBio/`
- **Windows (installer and portable):** `%APPDATA%\CloneBio\` (that is `C:\Users\<user>\AppData\Roaming\CloneBio\`).

Default library root: `<userData>/Library/`. Device-local files stay beside it: `<userData>/settings.json`, `device-state.json` (open tabs, pins, paths, layout), `recent.json`, `theme.json` (unchanged), `legacy-backup/`.

Windows note: `Roaming` is the profile that managed-domain machines may copy at logon/logoff, which is a poor home for a library with large attachments. The default is acceptable for a first release because the library is small; the Settings "Move library" action (below) is the answer, and the owner question 13.1 asks whether the default should instead be `Documents\CloneBio`.

**Moving the library.** A pointer file `<userData>/library-location.json` `{ "path": "<abs path>" }`, written atomically, overrides the default. Move = copy all files, verify count and hashes, write the pointer, restart the store, then offer (never force) deleting the old copy. The target must not be inside the old root and must not be a network path on first use (warn: network and sync folders are allowed but flagged).

**Portable Windows exe.** The portable build target unpacks itself to a temporary folder on every launch and sets `PORTABLE_EXECUTABLE_DIR` (the folder holding the .exe) and `PORTABLE_EXECUTABLE_FILE`. The embedded browser's default user-data folder is still `%APPDATA%\CloneBio`, so a portable run and an installed run on the same machine would share one library and one localStorage profile (which is good: it is also the legacy import source). Rules:
1. If a folder named `CloneBioData` exists **next to the portable exe**, the app calls `app.setPath('userData', <that folder>)` **before** the `ready` event (it must come first so the browser profile, localStorage and the library move together), and everything above is read and written there. This is the "carry it on a USB stick" mode, opted into by creating the folder.
2. Otherwise it behaves exactly like the installer: `%APPDATA%\CloneBio`.
3. The portable exe never writes into its own temp extraction folder, and never writes next to the exe unless `CloneBioData` already exists (the exe may live on read-only media).
4. If the `CloneBioData` folder is not writable, the app starts, shows the problem, and falls back to `%APPDATA%\CloneBio` for that session only.
5. The NSIS uninstaller must keep user data (`deleteAppDataOnUninstall` stays false); a test in the release checklist verifies this.

### 5.2 Folder tree

```
Library/
  clonebio-library.json        manifest (5.5)
  .gitattributes               "* -text" (R-32), written once at creation
  benches/<id>.json
  sequences/<id>.json
  primers/<id>.json
  constructs/<id>.json
  notes/<id>.json
  runs/<id>.json
  attachments/<id>.json        attachment records
  objects/<aa>/<sha256>        raw bytes; aa = first two hex digits; no extension, no label
  .clonebio/
    tmp/                       in-flight writes; emptied on open
    lock                       advisory lock (5.6)
    quarantine/                copies of unreadable records
    backup/pre-v<N>-<time>/    only the files an upgrade changes
    trash/                     purged soft-deleted records, 30 days
    imported-legacy.json       import marker (7.3)
```
Names are lowercase hex and dashes only: no label, no extension beyond `.json`, so there are no reserved Windows names, no trailing dots or spaces, no case collisions, no Unicode normalisation differences between Mac (decomposed) and Windows, and a path stays short. Budget: root (cap 120 characters, checked when chosen) + `/objects/aa/<64 hex>` (about 75) stays under the 260-character classic Windows limit.

### 5.3 Atomic write procedure (all platforms)

1. Canonicalise (R-9); read the existing file; if bytes are equal, stop (R-10).
2. Create `.clonebio/tmp/<id>.<random8>.part` (same volume as the target; never the OS temp folder, because rename across volumes is a copy). Open with exclusive-create.
3. Write all bytes; `fsync` the file; close.
4. Rename over the target (`fs.rename`: replace-existing on both OSes).
5. On macOS and Linux, `fsync` the containing directory. On Windows a directory cannot be opened for fsync, so skip it; the rename is journalled by the file system.
6. On any failure, delete the part file; the old target is untouched.

Crash safety: before step 4 the target is the old file; after it, the new file; a leftover `.part` is garbage and is deleted on the next `open`. Honest limit: Node's `fsync` on macOS does not request `F_FULLFSYNC`, so a power cut (not an app crash or kill) can in theory lose the last write on a disk with a volatile cache; the previous version remains intact. Multi-file changes (a bench delete touching many records) are not transactional; the order is "write dependents first, parent last", and soft delete makes every intermediate state valid.

### 5.4 Windows antivirus, indexer and sync-client interference

Real-time scanners, search indexers and sync clients open freshly created files, so `rename` or `unlink` can fail with `EPERM`, `EBUSY` or `EACCES` for a few hundred milliseconds. Procedure:
- Retry step 4 (and reads that hit `EBUSY`) up to 8 times with delays 10, 20, 40, 80, 160, 320, 500, 500 ms plus up to 25% random jitter (about 1.6 s worst case).
- After the final failure: leave the `.part` file in `tmp/`, keep the change in memory marked "not saved", show a visible non-modal message ("Could not save to your library: another program is using the file"), and retry in the background every 30 s and on window focus. Never discard the in-memory copy.
- Never fall back to writing the target directly (that loses atomicity).
- Keep `tmp/` inside the library so a sync client sees at most hidden-prefixed, short-lived files; the documentation tells users to exclude `.clonebio/tmp` if their client supports it. Sync clients that upload a half-written `.part` do no harm, because nothing reads `tmp/`.
- Antivirus quarantining an object file shows up as a missing or short file; the hash check (R-13) reports it as "problem", with the file name, instead of using it.

### 5.5 Manifest

```json
{ "kind": "library", "schema": 1, "libraryId": "<uuid>", "created": "…",
  "minReaderSchema": 1, "writtenBy": "0.3.0", "recordSchemas": { "sequence": 1, "bench": 1 } }
```
`libraryId` lets future tools tell two copies of a library apart. `minReaderSchema` is raised only by a migration that older code cannot read; a reader with a lower understood schema opens everything read-only (R-15). The manifest is rewritten only when one of its values changes (determinism).

### 5.6 Locking and deletion

`.clonebio/lock` holds `{ pid, host, time, device }`; it is advisory and informational (the existing single-instance lock, `main.js:518`, already prevents two local windows). If the lock names another host the app proceeds but warns that another computer may be writing (shared folder). Deleting an entity sets `deleted` (soft delete); a purge job moves records deleted more than 30 days ago to `.clonebio/trash/`, and unreferenced `objects/` are removed only by an explicit "Clean up" action that lists them first.

### 5.7 What this layout leaves for conflict-copy detection

A sync client creates files like `<id> (conflicted copy).json` or `<id> (1).json`. Since every real name matches `^[0-9a-f-]{36}\.json$`, the loader reports any other file in an entity folder as "stray" without reading it as a record, and keeps it. A later item can pair a stray with its original by the `id` inside, compare `rev` and `lastWriter`, and offer a merge.

### 5.8 What a bench bundle will need

A zip of: the bench record, the records whose `bench` equals its ID, the records they reference (primers, attachments), the `objects/` files named by attachment hashes, and a bundle manifest listing every file and its SHA-256. Nothing in the layout assumes a single library, because references are IDs. Import into a library applies R-7.

## 6 Storage API

### 6.1 Module boundary

Pure modules in `app/js/core/` (UMD, no Electron, no `fs`, no globals except an injected `crypto`):
- `ids.js`: `createIdGenerator({now, random}) -> { next(), parse(id) -> {ms, counter}, isValid(id) }`.
- `canonical.js`: `stringify(value) -> string`, `parse(text) -> value` (rejects duplicate keys and `__proto__`).
- `schema.js`: per-kind validators and `CURRENT` versions.
- `migrate.js`: `migrations[kind][fromVersion]`, `upgrade(kind, record) -> {record, from, to}`.
- `store.js`: the store itself, written against a **backend**.
- `memory-backend.js`: in-memory backend for tests (a `Map` of path to bytes, with fault injection).

Not in core: `electron/library-fs.js` (the Node file backend: atomic write, retries, path confinement) and the IPC wiring in `electron/main.js` and `electron/preload.js`.

### 6.2 Backend contract (byte level, async, relative POSIX paths)

```js
// backend: every path is relative to the library root, '/'-separated, validated by the backend
backend.read(path)            -> Promise<Uint8Array | null>
backend.write(path, bytes)    -> Promise<void>      // atomic; creates parent dirs
backend.remove(path)          -> Promise<void>
backend.list(dir)             -> Promise<string[]>  // names only, sorted
backend.stat(path)            -> Promise<{size, mtimeMs} | null>
backend.lockInfo()            -> Promise<object | null>
backend.root()                -> Promise<string>    // display only
```
All calls are **async**: the renderer reaches the backend over IPC, and the file calls must never block the UI or the main process.

### 6.3 Store functions

```js
const store = await CloneBio.store.open(backend, { ids, now, onProblem });  // -> Store
store.manifest()                          -> Manifest
store.list(kind, { bench, includeDeleted }) -> Promise<Summary[]>   // {id, label, rev, modified, bench, sort}; reads headers only via an index cached in memory
store.get(kind, id)                       -> Promise<Record|null>    // upgraded in memory (R-16)
store.put(record, { expectRev })          -> Promise<Record>         // canonicalise, validate, skip-if-equal, bump rev/modified; rejects on rev mismatch
store.create(kind, fields)                -> Promise<Record>         // mints id, label rules, created
store.remove(kind, id)                    -> Promise<void>           // soft delete
store.putObject(bytes, {fileName, mime})  -> Promise<{ sha256, size }>   // idempotent
store.getObject(sha256)                   -> Promise<Uint8Array>     // verifies hash
store.problems()                          -> Problem[]               // quarantined, stray, hash failures
store.importLegacy(snapshot, { dryRun })  -> Promise<ImportReport>   // 7.3
store.flush()                             -> Promise<void>           // resolves when queued writes are on disk
store.onChange(cb)                        -> unsubscribe
```
The store serialises writes per record and coalesces repeated `put` calls for the same record (the session's 900 ms debounce, `app.js:315`, moves into the store as a per-record debounce); `flush()` is called on `beforeunload`/window close and the main process waits for it before quitting.

### 6.4 Backends

- **Electron:** `electron/library-fs.js` implements the contract with Node `fs/promises`, confined to the resolved library root (section 9), and is exposed through narrow IPC: `lib:open`, `lib:read`, `lib:write`, `lib:remove`, `lib:list`, `lib:stat`, `lib:move-root`, `lib:reveal` (show in Finder/Explorer). The preload adds a `library` object to `cloneBioHost`; `host.js` wraps it. The same file runs unmodified in tests against a temp directory.
- **Tests:** `memory-backend.js`, with hooks `failNextWrite()`, `killAfter(step)`, `renameFails(n)` to model section 5.4, and a `snapshot()` for byte comparisons.
- **App wiring:** a thin `persistence.js` in `app/js/` exposes `{ loadLibrary(), saveSession(), settings }`. On desktop it uses the store; `app.js` stops touching `localStorage` for library data. Settings move from `library-store.js` to `userData/settings.json` behind the same `getSetting/setSetting` facade, so `defaults.js` and `settings-dialog.js` need no change (their reads are already synchronous, so the facade loads once at start and writes behind).

## 7 Migration

### 7.1 Versioning rules

- `schema` is a positive integer per record kind, +1 per breaking change. Adding an optional field is not breaking and needs no version bump (readers ignore and preserve unknown fields, R-14).
- Contract: `migrations.sequence[1] = (record, ctx) => record` produces schema 2 from 1. It MUST be pure and deterministic: no I/O, no clock, no randomness; anything needing a new ID takes it from `ctx.mintId()`, which the caller supplies. It MUST NOT drop unknown fields. It returns a new object.
- `upgrade` applies steps in order until `CURRENT`. A missing step is a hard error for that record only (quarantine).
- Every released migration has a fixture pair (input, expected output) checked in forever.

### 7.2 Downgrade and newer-than-known data

A record or manifest from a newer schema is opened read-only (R-15). The UI shows "This item was made by a newer CloneBio" and offers export as a GenBank/FASTA copy. The app never rewrites such a record.

### 7.3 The exact one-time import from localStorage

Where it runs: the renderer reads `localStorage` (the only place it is reachable) before any app code uses the old keys; it must run before `app.js:66-69` executes. Steps:

1. **Detect.** If `<library>/.clonebio/imported-legacy.json` has `state: "done"`, stop. If no `clonebio.*` key has a value, mark done with zero counts and stop.
2. **Snapshot.** Read every `clonebio.*` key into `{ key: rawString }` (raw, not parsed, so encodings are preserved byte for byte). Write `<userData>/legacy-backup/localstorage-<UTC ISO, ':' replaced by '-'>.json` atomically, with `{ "appVersion", "exportedAt", "keys": {…} }`, then read it back and compare. If this fails, abort the import and keep running on the old path (nothing changed).
3. **Plan, in memory.** Parse each key with its own codec (2.3). Corrupt keys are skipped and listed in the report; the raw text stays in the backup.
   - `clonebio.spaces` (with the `hue` to `color` normalisation of `app.js:72`) becomes benches. Old ids (`s1`, `s<ms>`) map to new IDs, mapping kept in memory and in the marker.
   - `clonebio.session` `items[k:'doc']` become sequence records: `doc.name` to `label`, `doc.seq` chunked, features given new `uid`s in array order (their old integer `id` discarded), primers inline with `uid`, `meta` verbatim, `path` moved to `device-state.json`, `dirty: true` becomes `draft`. `space` maps through the bench map, missing/unknown goes to the first bench (same fallback as `app.js:323`). `sort` follows array order. Non-doc items become run stubs. `active` and `activeSpace` go to `device-state.json`.
   - `clonebio.pinned` entries match a sequence by path then by `name:` (first match in the current session); the matches go to `device-state.json` as ids. Unmatched pins are kept in the marker's `unmatchedPins`.
   - `clonebio.setting.*`, `clonebio.pcrConditions`, `clonebio.cellcount`, `clonebio.theme`, `clonebio.sidebar`, `clonebio.mapAbove/spaced/layout/split/dockH` go to `settings.json` (device-local) as parsed values under their own names; raw-string keys are converted by their own codec.
   - `clonebio.clean` is dropped (R-26).
4. **Journal.** Write `.clonebio/imported-legacy.json` with `state: "in-progress"`, the planned entity IDs and the bench map.
5. **Write.** Create the benches, then sequences, run stubs; then the device files. Every write is atomic (5.3).
6. **Verify.** Re-read every written record, validate, and compare `seqSha256`, feature count, primer count against the plan. Any mismatch aborts to step 8.
7. **Commit.** Rewrite the marker with `state: "done"`, counts, and `legacyBackup` path. Only now does the app switch to reading the library.
8. **Failure.** On abort or crash: the next start sees `in-progress`, deletes exactly the journalled entity files (they exist only because of this import), removes the journal, and runs the import again from step 2 with a fresh backup file. Nothing is ever merged into half-imported state.

Localstorage is **not cleared**. Old keys stay for this release and the next (R-22): the cleanup release `N+2` deletes the keys and `legacy-backup/` only after the library validates and the user confirms in Settings. In the transition release, the app writes `clonebio.spaces` and `clonebio.pinned` in the old shape as well (both small); it does not dual-write the session, because the size cap makes that the original failure.

Idempotence: the marker plus the journal make a second run a no-op (state done) or a clean redo (in-progress). Re-running after "Undo import" is allowed.

### 7.4 Rollback

"Undo import" (Settings, advanced): delete the journalled entities, the marker and device files created by the import; the old keys were never touched, so the old path works again. It confirms first and says that edits made since the import will be lost; it offers an export of the library as GenBank files before proceeding.

### 7.5 Migration of the two main-process files

`recent.json` and `theme.json` stay where and what they are (main needs them before the window exists), but switch to the atomic writer. The renderer's `clonebio.theme` is no longer a second source of truth: the theme is read from main at start.

### 7.6 Users who downgrade

Downgrading to a build that predates the library: it reads the old localStorage and finds exactly what existed at upgrade time (the keys were kept), with spaces and pins also current from the dual write. It will not see sequences edited after the upgrade, nor any session changes. It will not corrupt the library, because it never opens it. The release notes say this plainly; the backup file in `legacy-backup/` and the library's GenBank export are the recovery routes. On the following upgrade, the importer sees the marker `done` and does nothing; the library, not the stale localStorage, wins. A downgrade to a build that has the library but an older schema follows 7.2.

## 8 Web build

The web build is kept only for development and tests. It gets no migration work and no IndexedDB design, and keeps using its current localStorage code paths as they are. The `persistence.js` facade chooses the store on desktop and the old paths when `CloneBioHost.isDesktop` is false. The in-memory backend stays as the test backend (R-30); if the web build is run for development it may use it, with nothing persisted. No claim is made that library data survives in a browser.

## 9 Security and privacy

- **Confinement.** Main resolves the library root once (`realpath`), and every IPC path is validated: relative, `/`-separated, no `..`, no empty segments, no `:`, no `\`, no leading `/`, no NUL, no segment starting with a dot except the exact `.clonebio` and `.gitattributes` names, only the folder names and `<id>.json` / `<sha256>` patterns of 5.2. The resolved target's `realpath` must start with the root's (symlinks out are refused, as `folder:read` does, `main.js:394-402`). The page can never pass an absolute path except through the Move-library dialog, which is a native directory dialog result held by main.
- **Untrusted bench files.** A library from a shared folder or git is untrusted data: parse with the duplicate-key and prototype-safe parser (`__proto__`, `constructor` keys rejected), validate every field's type and range, escape labels where they are rendered (`innerHTML` is used widely in this code base, so every label shown must pass through the existing `esc` helpers), never evaluate anything, never follow a path found inside a record.
- **Caps (enforced on read and write).** Record file 64 MiB; sequence length 500 Mbases per record; features per sequence 100,000; attachment 256 MiB; labels 200 units; notes 1 MiB; library entity count warning at 50,000 files per folder. Over-cap files are reported as problems, not parsed.
- **No network.** The storage layer imports nothing network-capable and adds no IPC that does. Sync folders are the user's choice, outside the app.
- **Privacy.** IDs contain their creation time (stated in the user guide). `blastEmail` and absolute paths stay in device-local files, not the library (R-18). The library contains the person's sequences; nothing is uploaded anywhere.

## 10 Test plan

All with `node --test`, no Electron.

1. **ID properties** (seeded PRNG loop, no dependency): 1,000,000 IDs from one generator are all valid by regex, unique, and strictly increasing; version nibble 7 and variant bits `10`; with an injected clock that repeats, jumps back by one hour and jumps forward, order stays strictly increasing; forcing 5,000 calls in one millisecond rolls the timestamp by one and keeps order; string order equals time order for IDs from different milliseconds; two generators with different random sources never collide in 10^6 draws.
2. **Canonical JSON:** random nested objects serialise to the same bytes regardless of insertion order; parse then stringify is the identity on canonical text; duplicate keys, `__proto__`, lone surrogates and non-finite numbers are rejected.
3. **Round-trip determinism:** for each fixture library: load, `put` every record unchanged, assert zero backend writes (R-10); load, change one label, assert exactly one file changed and its bytes equal the expected fixture.
4. **Legacy fixtures built from the real shapes** (`test/fixtures/legacy/`): (a) spaces with `hue` and no `color`; (b) spaces with `color`; (c) a session with items lacking `space`; (d) a session with a dirty doc, a gel stub and a cell-counter stub; (e) pins by path and by `name:` including a duplicate name; (f) the raw-string workbench keys; (g) `clonebio.cellcount` as `{v:2,…}` and, if `git log -S` finds it, the earlier shape; (h) `clonebio.clean` = 1; (i) a corrupt `clonebio.session`; (j) a 3.9 MB session. For each: expected benches, sequence count, feature and primer counts, `seqSha256` equal to the hash of the original `doc.seq`, backup written, original keys untouched.
5. **Import fault tests:** with the memory backend, kill the import after every write index 0..N: restart, assert the journal path removes partial entities and a second run yields the same counts and no duplicate; run import twice, assert the second is a no-op.
6. **Kill-during-write (real files):** a child `node` process using `library-fs.js` writes in a loop with `CLONEBIO_CRASH_AT=after-open|after-write|after-fsync|before-rename|after-rename` and is `SIGKILL`ed there; the parent checks that the target is exactly the old or exactly the new bytes and that a re-`open` empties `tmp/`.
7. **Windows interference:** the memory backend's `renameFails(n)` for n=1..7 succeeds after retries, n=9 yields the visible error state with data still in memory; a Windows CI job (`windows-latest`) runs the real-file tests, including a held-open file (a second handle opened without share-delete) to prove retry and the "not saved" state; path-length test with a 120-character root; test on a root containing spaces and non-ASCII characters.
8. **Corruption:** truncated JSON, bad UTF-8, wrong `kind` for the folder, `seqSha256` mismatch, attachment bytes that fail the hash, a stray `<id> (1).json`: each is quarantined or reported, the rest of the library loads, and nothing is rewritten.
9. **Migration contract:** each `migrations` step is pure (run twice, same output; frozen input not mutated), preserves unknown fields, and a record with a newer schema stays byte-identical after a no-op session.
10. **Path confinement:** a table of hostile paths (`../x`, `a/../../x`, `C:\x`, `\\server\share`, `a\b`, NUL, `.clonebio/../x`, symlink out of the root, reserved Windows names) all rejected by `library-fs.js`.
11. **Embedding:** write then read GenBank, EMBL, DDBJ, GFF3, FASTA with IDs; the ID returns; a file with the qualifier read by the existing parser without the change does not break; a foreign ID follows R-7.
12. **Size caps:** over-cap records and attachments are refused cleanly.

## 11 Rollout order (each step shippable)

1. **IDs only.** Add `ids.js`, mint `uid` on features and an `id` on documents at one choke point (`makeDoc` plus the ad hoc literals listed in 2.1), keep the integer feature `id`. Change nothing on disk yet; write and read `clonebio_id`/`clonebio_uid` in GenBank and the other formats. Verify: tests 1 and 11; existing format tests unchanged; open a GenBank, Save, reopen, the ID survives.
2. **Canonical JSON, schema and migration modules, memory backend, store core** with full unit tests. No UI change. Verify: tests 2, 3, 9 and 12.
3. **File backend and IPC** (`library-fs.js`, preload, `lib:*`), atomic writes with Windows retries, moved `recent.json`/`theme.json` onto it. Verify: tests 6, 7, 10, plus a manual write on a real Mac and a real Windows machine, including with antivirus on.
4. **Store behind the app, read side:** `persistence.js`; benches and sequences load from the library while the old localStorage paths still write (dual write of everything for one build only, session included, behind a flag), so the app can be compared before it is trusted. Verify: open the same session both ways and compare.
5. **Import and cut-over:** the one-time importer with backup, journal and verify; stop writing the session to localStorage; remove `CLEAN_BUILD`; settings move to `settings.json`. Verify: tests 4 and 5 against a copy of a real profile; a manual upgrade from the previous release on both OSes.
6. **Library UX:** problems report, Move library, Show in Finder/Explorer, Undo import, portable `CloneBioData` mode. Verify: manual and a portable-exe test on a USB stick.
7. **Cleanup release (N+2):** delete the old keys and `legacy-backup/` after confirmation. Verify: Settings shows the validated library first.

## 12 Risks and mitigations

| Risk | Mitigation |
|---|---|
| Import loses or garbles a user's session | Raw-key backup before anything, journal and verify, original keys kept for two releases, Undo import |
| Antivirus/sync client blocks renames on Windows | Retry with backoff, visible non-fatal state, data kept in memory, never direct overwrite |
| Library in a cloud-synced folder produces conflict copies | One file per entity, strays reported not merged, `rev`/`lastWriter` ready for the later item |
| Large genomes make records huge | Line-chunked `seq`, 64 MiB record cap with clear message, hashes to detect truncation |
| Roaming profile copies a big library at logon | Documented, Move library, owner question 13.1 |
| Dual-write period drifts | One build only, behind a flag, comparison test |
| Removing the CLEAN_BUILD wipe changes expected behaviour | Replace with explicit user-confirmed "reset library" |
| Windows 260-character path limit | Short fixed names, 120-character root cap checked when chosen |
| Portable exe data surprises users | Opt-in `CloneBioData` folder, explicit message naming the active data folder in Settings |
| Foreign file with a copied ID overwrites meaning | R-7: identical relinks, different forks with `derivedFrom` |
| `innerHTML` rendering of untrusted labels | Mandatory escaping in the review checklist; a test that renders a hostile label |

## 13 Open questions for the owner

1. Default library home: `userData` (hidden, safe, but Roaming on Windows) or `Documents\CloneBio` (visible, easy to back up and sync)? Recommended: `userData` for this release, plus a first-run offer to choose a folder.
2. Should Save As create a new entity or write the same one? Recommended: same entity, with Duplicate for copies (4.4).
3. Keep pins per device (recommended) or share them in the library?
4. Should `seq` be stored as 100-character line arrays (recommended, diff-friendly) or one string (smaller)?
5. Is a 30-day soft-delete window right? Recommended: yes, user-adjustable later.
6. Should the migration release also write a GenBank export of every imported sequence to the backup folder? Recommended: yes, because it is the most portable safety net.
7. Dual-write of spaces and pins only (recommended) or none?
8. Should the portable exe default to `CloneBioData` beside it when it can write there? Recommended: no; opt-in.

## 14 Definition of done

- Every requirement R-1 to R-32 has a passing automated test or a recorded manual check (R-19, R-27 on real machines).
- On Mac and Windows (installer and portable), a profile from the previous release upgrades with no loss, verified against fixtures and one real profile each.
- Killing the app at any moment during use never leaves a truncated file; verified by the kill tests and a manual hard-kill on both OSes.
- `app.js` no longer uses localStorage for library data; `CLEAN_BUILD` is gone; settings are in `settings.json`.
- Re-saving an untouched library changes zero bytes.
- A shared-folder smoke test (the library in a sync folder and in a git repository, edited on two machines in turn) shows only expected single-file changes.
- The user guide documents locations, the portable mode, backup, undo import and downgrade.

## 15 Effort estimate

| Step | Size |
|---|---|
| 1 IDs and embedding | M |
| 2 Canonical JSON, schema, migrations, store core, memory backend | M |
| 3 File backend, IPC, Windows retries, Windows CI | M |
| 4 Read side and dual write | M |
| 5 Importer, cut-over, settings move | L |
| 6 Library UX, portable mode | M |
| 7 Cleanup release | S |
