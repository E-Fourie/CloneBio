# Wave 0 / 03: Tests, architecture and guardrails (F9, F10, F11, F14)

Status: proposed. Scope: tooling, tests, CI and one licence inventory file (shared with spec 05). No shipped behaviour changes except the three small code moves listed in 4.5.

## 1 Goal and non-goals

### 1.1 Goal

Make correctness, layering, speed and provenance of CloneBio machine-checked, so that every later wave can add features without eroding them:

1. F9: an enforced layer rule (data, core, store, ui, host) with an automated import test, and JSDoc types checked in CI, with no build step for shipped code.
2. F10: performance budgets written as tests, measured stably on shared runners, and a rule for moving slow work to workers.
3. F11: a test programme: golden corpus, worked examples from published sources, property tests, fuzzing, a regression corpus, optional differential checks, and flaky-test control.
4. F14: a CI guard against names of other software products in the repository, a licence inventory (the one file `licences/inventory.json`, with a `kind` field for dependencies, data, matrices and weights, defined with spec 05) and a citation rule for every formula or table.

### 1.2 Product scope

The only supported product is the desktop app: installed macOS (dmg), installed Windows (NSIS setup) and portable Windows (exe). The plain-browser build (`app/js/host.js` falls back to a file input and a download) is a development convenience only. No CI job, test or budget targets it, and no rule below is justified by it. The library is the user's own `.gb`/`.gbk` files in folders (spaces are folders) and the app must not hide sequences in a database: the `store` layer is pure logic over an injected file-access interface, and Node file access lives in the host layer.

The layering rule keeps `core` pure for these reasons: it runs unchanged in Node (the test runner, the main process, worker threads) and in the renderer (page and Web Worker), and a pure function can be tested, fuzzed and benchmarked without a window.

### 1.3 Non-goals

- No bundler, transpiler or TypeScript sources. Shipped files stay plain JS UMD modules.
- No rewrite of existing modules for style. Layer fixes are limited to the violations in 2.3.
- No code signing or notarisation work (separate wave).
- No browser test matrix. No visual-regression (pixel) testing.
- No change to the shipped CSP.

## 2 Current state (measured on this checkout)

### 2.1 Counts

| Item | Value |
|---|---|
| Test files | 32 in `test/` (plus `test/helpers/bamwriter.js`, `test/lib/cellcount-synth.js`, 7 files in `test/fixtures/`, 136 KB) |
| Tests | 264 passing (`node --test`), about 3,186 lines of test code |
| Core modules | 28 files, 5,439 lines in `app/js/core/` (largest: formats 718, gel-image 702, align 554, cellcount 491, cloning 425) |
| Data modules | 10 files, 160 KB in `app/js/data/` |
| Views | 23 files in `app/js/views/`; 11 shell files in `app/js/` |
| Host (main process) | 8 files in `electron/` (main, preload, bam, bam-worker, blast, updates, macupdate, extensions) |
| Run time | 28.5 s wall, 62 s CPU, 225% CPU (files run in parallel); Node 22 in CI, Node 20 locally |
| Coverage (built-in, `--experimental-test-coverage`) | 95.9% lines, 87.8% branches, 95.7% functions, over core and electron only |
| Repo size | `.git` 2.0 MB, 156 tracked files |

The slowest tests are in `cellcount-hard.test.js` (about 21 s of subtests: 5.4 s, 4.4 s, 2.6 s, 1.9 s, ...) and one banded-alignment equivalence test in `align.test.js` (3.0 s).

### 2.2 How modules load

Every core and data module is a UMD wrapper. In Node it uses `require('./dna.js')`; in the renderer it reads the global namespace: `root.CloneBio.<name>` for logic, `root.CloneBioData.<name>` for tables. `app/index.html` loads about 70 `<script>` tags in a hand-ordered list (data, then core, then views, then shell, then `app.js`). Views are not UMD; they attach to `CloneBio.views`. CSP is `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none'`: no network from the renderer, so all network use already lives in the main process (`electron/blast.js`, `updates.js`, `macupdate.js`). A worker is started from the page by `new Worker('js/core/cellcount-worker.js')` (`views/cellcount-tab.js:119`); BAM work uses `worker_threads` in main (`electron/main.js:333`).

### 2.3 Layering-violation table (real, from a dependency scan)

Scan method: a script read every file under `app/js` (minus `vendor`) and `electron/`, extracted `require('...')`, `CloneBio.<ns>` globals and ambient identifiers (`document`, `window`, `localStorage`, `fetch`, `Date.now`, `Math.random`, `importScripts`, `fs`, `electron`). Core is cleaner than expected: no core file touches `document`, `window`, `localStorage`, `fetch`, `fs` or `electron`. Findings:

| # | Location | What | Proposed rule hit |
|---|---|---|---|
| V1 | `core/edit.js:98` and `:101` | `Date.now()` stamps history states (impure; makes history non-deterministic in tests) | core: no ambient clock; inject `now` |
| V2 | `core/cellcount-worker.js:5-13` | `importScripts`, `self.onmessage`, `self.postMessage`: host glue living in `core/` | core must not use worker globals |
| V3 | `data/license.js:2` | `window.CloneBioLicense = ...` (generated file, not UMD, cannot be loaded in Node) | data: pure, UMD |
| V4 | `data/enzyme-sets.js:2-3` | `window.CloneBioData = ...` (same: not UMD) | data: pure, UMD |
| V5 | `app.js:23,27,64,68,75,312,318` | direct `localStorage` use (theme, spaces, session of up to 4 MB) | ui must use the store layer |
| V6 | `views/cellcount-tab.js:143,150` | direct `localStorage` (`clonebio.cellcount`, versioned `v: 2` by hand) | ui must use the store layer |
| V7 | `views/workbench.js:50` | private `LS` wrapper over `localStorage` | ui must use the store layer |
| V8 | `views/alignment-tab.js:355` | reads the raw bridge `root.cloneBioHost` directly, bypassing `host.js` | ui must use the host adapter only |
| V9 | `dialog-windows.js:9` | reads `root.cloneBioHost` directly | same |
| V10 | `electron/bam.js:11-12` | decoding logic (BAM records, CIGAR, bins) mixed with `fs` and `zlib` | candidate: split a pure decoder into core |
| V11 | `app/js/library-store.js:9,14` | the only intended store file; it is the right shape (try/catch, memory fallback) but has no schema version or migration | store: schema and migrations |

Allowed and documented rather than violations: four core files require `../data/*.js` (`align.js:17`, `codon.js:16`, `enzymes.js:12`, `protein.js:12`), which the rule permits (core may depend on data). `core/formats.js` uses the global `TextDecoder`, which exists in Node and in the renderer; the allow-list names such platform globals explicitly.

There is no file-based store yet (sessions and settings are `localStorage` strings; the library design is in spec 01: the user's own `.gb`/`.gbk` files in folders). F9 defines the `store` layer so that work has a place to land.

### 2.4 Time-based and flaky tests

Node's runner runs test files in parallel, so wall-clock assertions are measured under load from the other files.

| Test | Assertion | Measured alone | Headroom |
|---|---|---|---|
| `align.test.js:166` (banded read against 12 kb reference, both strands) | `< 3000` ms | 0.9 s in the suite | 3.3x |
| `align.test.js:178` (12 kb global, plasmid-size) | `< 4000` ms | 0.19 s | 21x |
| `align.test.js:184` (progressive star of three 12 kb sequences) | `< 8000` ms | within the same test | unknown |
| `cellcount.test.js:85` (2400x1800 picture, 300 cells) | `< 4000` ms | about 0.24 s alone | 16x |
| `macupdate.test.js:50` `waitFor(..., 40000)` | polling deadline of 40 s on real file swaps, macOS only (`skip: !mac`) | n/a | an OS-dependent poll, can stall on a loaded runner |
| `align.test.js` "banded path finds the same best alignment" | no time assertion; 3.0 s, the longest single test | 3.0 s | sensitive to any run-level timeout |
| `bam.test.js:12` | random temp file names from a seeded generator plus `process.pid`; files are removed in `finally` (good) | | collision-safe |
| `macupdate.test.js:36` | `mkdtempSync` in `os.tmpdir()`; no cleanup found | | leaks a directory per run |

Findings: three tests assert elapsed time against a fixed millisecond ceiling that is 3x to 21x the unloaded time; one polls for 40 s. The existing blast test is the model of the right approach: it injects a clock and sleeper (`now`, `sleep` options in `electron/blast.js:13`).

Tests that need macOS: `macupdate.test.js` (3 tests with `skip: !mac`, uses `hdiutil`). No other test depends on the OS. Tests that create temp files: `bam.test.js` and `macupdate.test.js`.

### 2.5 Coverage gaps by module

Lowest line coverage: `core/layout.js` 57.8% (tick, column-packing and spread helpers largely untested), `core/gel-image.js` 65.0% (lines 180-310 and 324-340), `core/digest.js` 82.7% (partial-digest and note branches, lines 25-46, 97-99), `core/dna.js` 91.9%, `core/methylation.js` 92.9% (functions 72.7%), `core/gel.js` 92.9%. Lowest branch coverage: `electron/blast.js` 51%, `core/primerlist.js` 63%, `core/abif.js` 68%, `core/enzymelists.js` 72%, `core/aacodes.js` 73%. Not covered at all (no tests, not in the coverage table): all 23 views, all 11 shell files, `electron/main.js`, `electron/preload.js`, and the packaged apps. Parsers have no fuzz tests.

### 2.6 Other-product names in the repository (grounding for F14)

A word-boundary scan finds the following categories (no edits proposed here):

- Network service and database names used factually in code and UI: the NCBI sequence-search service (about 60 hits across `electron/blast.js`, `electron/main.js`, `electron/preload.js`, `app/js/views/blast-pane.js`, `defaults.js`, `settings-dialog.js`, `host.js`, `data/help.js`, README), the enzyme database cited in `NOTICE.md`, `data/enzymes.js`, `core/enzymes.js`, `scripts/gen-enzymes.js`, and a protein database cited in `scripts/gen-proteins.js` and `NOTICE.md`. These are factual, required source or format names.
- Reference-tool names in test fixture file names and comments: `test/fixtures/` has 4 JSON files whose names embed the generating reference tool; `test/protein.test.js`, `test/align.test.js`, `test/primers.test.js`, `core/primers.js` (4 hits), `core/protein.js`, `data/protein-constants.js` and `views/primers-pane.js` mention a reference library or calculator.
- Substring false positives: short names appear inside sequence or accession text in data (for example in `data/protein-features.js`, `test/fixtures/*.json`); only token-aware matching avoids these.

No competing editor names were found by this scan. The guard in section 13 starts from this ground truth.

## 3 Requirements

Numbered, testable. MUST breaks CI; SHOULD is reported as a warning.

Layers (F9)
- R1 MUST: every file under `app/js`, `electron/`, `scripts/` is assigned exactly one layer by `test/arch/layers.json`; an unassigned file fails the test.
- R2 MUST: imports obey the matrix in 4.1; the test fails on any edge not in the matrix or the reviewed allow-list.
- R3 MUST: files in `core` and `data` reference no ambient identifier from the banned list in 4.2 (DOM, storage, network, Node, Electron, clocks, randomness).
- R4 MUST: each UMD global referenced by a file is defined by a file the layer rule allows and, for `index.html`, loaded earlier in script order.
- R5 MUST: `tsc --noEmit -p tsconfig.check.json` passes in CI; no output files are written; shipped files are unchanged by the type work.
- R6 SHOULD: new and modified core files carry JSDoc types for their exported functions (strict per-file opt-in, 5.3).
- R7 MUST: the layer test runs in under 3 s and has no dependency beyond Node and the dev-only TypeScript package.
- R7a MUST: the `store` layer imports no Node module and no browser storage; it reaches files only through an injected file-access interface (list, read, write, rename, delete) that the host layer implements with Node `fs`. Store tests run in Node against an in-memory fake of that interface and against a temporary folder, and one test asserts that after any store operation every sequence is recoverable from the `.gb`/`.gbk` files alone (no hidden database, no sequence data in any other file).

Performance (F10)
- R8 MUST: budgets live in one file (`test/perf/budgets.json`) and each budget names a measured workload, a unit, a warn level and a fail level.
- R9 MUST: a fail-level breach fails the `perf` job; a warn-level breach is annotated, not failed.
- R10 MUST: no unit test asserts wall-clock time; all timing assertions move to `test/perf/`.
- R11 MUST: work longer than 100 ms at the fail budget on a typical input runs off the main thread (rule in 6.6).
- R12 SHOULD: packaged-app budgets (open a large file, render a 1,000-feature map) are measured in the end-to-end job on each OS.

Test programme (F11)
- R13 MUST: every golden corpus file has a manifest entry with a SHA-256, size, licence, origin, and date checked; the test fails on a mismatch or an unlisted file.
- R14 MUST: each worked-example test has a header block with source citation (8.1); a lint test fails if missing.
- R15 MUST: property tests use a seeded generator; a failure prints the seed, case index and a shrunk input; seeds are fixed per commit and rotated nightly.
- R16 MUST: parser fuzzing has a per-input time ceiling and a heap ceiling; a hang or crash fails.
- R17 MUST: every bug fix lands with a minimal file in `test/regress/` and a test whose name carries the issue id.
- R18 SHOULD: optional differential checks run only in a separate job, never in `npm test`, never packaged.
- R19 MUST: the full per-commit `npm test` stays under 60 s wall on a standard runner.
- R20 MUST: unit tests must not depend on elapsed time, the number of CPUs, other test files, `os.tmpdir()` leftovers, or the host OS (except marked macOS-only tests).

Packaged apps
- R21 MUST: a smoke test installs and launches the real macOS dmg app, the Windows NSIS-installed app and the Windows portable exe on a matching runner and checks the app starts, opens a bundled file, and exits cleanly.
- R22 MUST: the smoke tests use the built artefacts from the same workflow run, never a rebuild.

Provenance (F14)
- R23 MUST: a CI step fails if any scanned file contains a token sequence matching the name list, unless a reviewed allow-list entry covers that file and name.
- R24 MUST: the name list is not stored in plain text anywhere in the repository (hashes only).
- R25 MUST: `licences/inventory.json` has an item for every data file in `app/js/data/`, every substitution matrix, every model weight file and every vendored library; a check fails on a missing entry or a stale `checked` date older than 400 days (warn) or 800 days (fail).
- R26 MUST: every formula constant or data table in `core/` or `data/` has a `Source:` comment citing a published reference (author, year, title or table number); a lint test fails if a file listed in the inventory's `codeRefs` lacks it.

## 4 Layering design

### 4.1 Layers and matrix

| Layer | Contents | Globals it may define | May import |
|---|---|---|---|
| data | `app/js/data/*.js` (tables, help text, generated licence) | `CloneBioData.*` | nothing |
| core | `app/js/core/*.js` (pure logic) | `CloneBio.<name>` | core, data |
| store | pure logic for the library (user-owned `.gb`/`.gbk` files in folders, spaces as folders, settings, session): `app/js/library-store.js` today, `app/js/store/**` after spec 01 | `CloneBio.libraryStore`, `CloneBio.bench` | core, data |
| ui | `app/js/views/*.js`, `app/js/*.js` shell | `CloneBio.views.*`, others | core, data, store, host (adapter only) |
| host-renderer | `app/js/host.js` (the adapter) | `CloneBioHost` | nothing from ui |
| host-main | `electron/*.js` (implements the file-access interface the store is given; the only place Node `fs` is used) | none | core, data, store, Node, Electron (via `require`) |

Strict direction: ui to store to core to data; nothing points upward. `store` must not touch `document`, `window`, `localStorage` or Node itself; it takes an injected file-access interface (implemented by the host layer in the app, an in-memory fake in tests), which makes the library, schema checks and migrations testable in Node. Only `host-renderer` may read `window.cloneBioHost` (the contextBridge object); only `host-main` may `require` `fs`, `electron`, `child_process`, `os`, `worker_threads`.

### 4.2 Banned ambient identifiers

```jsonc
// test/arch/layers.json (illustrative)
{
  "layers": {
    "data":  { "globs": ["app/js/data/**"] },
    "core":  { "globs": ["app/js/core/**"] },
    "store": { "globs": ["app/js/library-store.js", "app/js/store/**"] },
    "ui":    { "globs": ["app/js/views/**", "app/js/app.js", "app/js/ctxmenu.js", "..."] },
    "host-renderer": { "globs": ["app/js/host.js", "app/js/workers/**"] },
    "host-main": { "globs": ["electron/**", "scripts/**"] }
  },
  "may": {
    "data": [], "core": ["core", "data"], "store": ["core", "data"],
    "ui": ["core", "data", "store", "host-renderer"],
    "host-renderer": [], "host-main": ["core", "data", "store"]
  },
  "ambient": {
    "core":  ["document", "window", "localStorage", "sessionStorage", "fetch", "XMLHttpRequest", "navigator", "Worker", "importScripts", "postMessage", "Date.now", "performance", "Math.random", "setTimeout", "setInterval", "process", "require:node:*", "require:electron"],
    "data":  ["...same as core, plus window"],
    "store": ["document", "window", "localStorage", "sessionStorage", "fetch", "Date.now", "Math.random", "require:node:*", "require:electron"],
    "ui":    ["localStorage", "sessionStorage", "cloneBioHost", "require"]
  },
  "platformGlobals": ["TextDecoder", "TextEncoder", "Uint8Array", "Float32Array", "structuredClone", "console"],
  "allow": [
    { "file": "app/js/core/edit.js", "ident": "Date.now", "until": "stage 1", "why": "V1: clock injection pending" }
  ]
}
```

`allow` entries are the temporary debt list: each has a reason and a `until` stage; the test fails when an entry is no longer needed (to stop the list rotting) and when a new one appears without a review comment in the file diff (CODEOWNERS rule on `layers.json`).

### 4.3 Import-boundary test algorithm

`test/arch/imports.test.js`, using only Node and the TypeScript compiler API already installed for F9 (accurate tokens: comments and strings are not scanned as code).

1. Collect files by glob; parse each with `ts.createSourceFile(..., allowJs)`. Fail on any file with no layer (R1).
2. Build the namespace map: for each file, find the export statement of the UMD shape `(root.CloneBio = root.CloneBio || {}).<ns> = api` or `root.CloneBioData...<ns>`; record `ns -> file`. Views declare `CloneBio.views.<name>`; the shell files assign `root.CloneBio.<name>` or `window.CloneBioHost`. The same scan covers `data/enzyme-sets.js`-style non-UMD assignments and reports them as V3/V4.
3. Collect edges per file: every string-literal `require(...)` argument resolved to a path; every property access chain starting `CloneBio.` / `root.CloneBio.` / `CloneBioData.` mapped via the namespace map; the dynamic form `load(name)` in `clip.js`, `cloning.js`, `codon.js` is resolved by requiring those files to list the names as a literal array comment annotated `// @needs dna enzymes` (checked against the actual `load('...')` call arguments, which are literals).
4. Check edges against `may`: a file's layer must list the target's layer.
5. Walk the AST for banned identifiers per layer (3 kinds: free identifier, member chain such as `Date.now`, and `require` of banned module specifiers). Skip identifiers that are a local binding, parameter, or property key (for example the parameter named `window` in `core/abif.js:97` and `core/protein.js:93` is a hydropathy window length and must not trip the rule; the algorithm resolves scope with the TypeScript binder, or falls back to a per-file `allowLocal` list).
6. Script-order check: read `app/index.html`, take the ordered `<script src>` list, and for every file require that all namespaces it reads at load time appear earlier (reads inside functions called later are exempt: only top-level destructuring such as `const dna = root.CloneBio.dna` counts). This catches a wrong tag order, which is today checked only by running the app.
7. Cycle check: build the file graph and fail on any cycle.
8. Dead-script check: every file in `app/js` is either loaded by `index.html`, a worker, or marked `unlisted` with reason.
9. Report: print a table `file : layer : edge or identifier : rule`, and the exact allow-list line to add if the reviewer accepts the exception.

Allow-list format is the `allow` array above: exactly one of `ident` or `edge` per entry, always with `why` and `until`.

### 4.4 How it works with UMD globals

The rule is applied to the logical edge, whichever the wrapper uses. `require('./dna.js')` and `root.CloneBio.dna` are the same edge `digest -> dna`; the scan treats the two branches of the ternary as one. The `typeof module === 'object'` guard itself is allowed everywhere (it reads no ambient state beyond `module`). A new file that uses only the global form (no `require` branch) is rejected from `core` and `data` (R-check: "core files must load in Node"), because it cannot be tested.

### 4.5 Staged plan to fix existing violations

- Stage 0 (test lands green): write `layers.json` with every V1-V10 in `allow`; the test passes; nothing in shipped code changes.
- Stage 1 (small, safe): V1 add an `opts.now` clock function to the history constructor (default: a counter that increments by one, so tests are deterministic); `app.js` passes `Date.now`; V3/V4 turn `license.js` generator output and `enzyme-sets.js` into the UMD shape (generator `scripts/gen-license.js` writes the wrapper), so Node can load them. Remove their `allow` lines.
- Stage 2: V2 move `cellcount-worker.js` to `app/js/workers/cellcount-worker.js`, change `importScripts('../core/cellcount.js')` and the `new Worker('js/workers/cellcount-worker.js')` path in `cellcount-tab.js:119`; check the packaged app still starts the worker (CSP `worker-src` falls back to `script-src 'self'`, no change).
- Stage 3: V5-V7 introduce `app/js/store/` with a file-access interface, `schema(name, version, migrations)` and port the five direct `localStorage` users onto it (settings and session through the host's file access, the library as `.gb`/`.gbk` files in folders per spec 01). Each stored item gets a version and a migration table, and a test that feeds the previous shape. V11 lands here.
- Stage 4: V8/V9 route through `CloneBioHost` (add `host.bam.*` to the adapter). Remove the last two `allow` lines.
- Stage 5 (optional): V10 split `electron/bam.js` into a pure record decoder (`core/bam.js`, takes bytes) and a file-reading shell. This makes BAM parsing fuzzable without disk.

Each stage ends with `npm test` and the packaged-app smoke job green; a stage never changes behaviour.

## 5 Type-checking plan

### 5.1 Configuration

Add TypeScript as a dev-only dependency (devDependencies only; the electron-builder `files` list already excludes everything but `electron/**`, `app/**`, `LICENSE`, `RESPONSIBILITIES.md`, `NOTICE.md`, `package.json`, so tooling never ships). Types live outside `app/`, in `types/`, so they are not packaged.

```json
// tsconfig.check.json
{
  "compilerOptions": {
    "allowJs": true, "checkJs": false, "noEmit": true,
    "target": "ES2022", "module": "commonjs", "moduleResolution": "node",
    "lib": ["ES2022", "DOM"], "types": ["node"],
    "strict": false, "noImplicitAny": false,
    "skipLibCheck": true, "incremental": true,
    "tsBuildInfoFile": ".cache/tsc.buildinfo"
  },
  "include": ["app/js/core/**/*.js", "app/js/data/**/*.js", "electron/**/*.js", "types/**/*.d.ts"],
  "exclude": ["app/js/vendor/**", "node_modules"]
}
```

`checkJs: false` globally, with a `// @ts-check` first line per file as the opt-in. `skipLibCheck` and `incremental` (the `.cache/` build-info file is git-ignored and is a cache, not a build artefact of shipped code) keep a full check under about 10 s for 28 core files.

### 5.2 Shared types

`types/clonebio.d.ts` declares `Doc`, `Feature`, `Range`, `Fragment`, `Cut`, `Enzyme`, the UMD wrapper type (`type Root = typeof globalThis & { CloneBio?: Record<string, any> }`), and the namespaces `CloneBio.*` so the global form type-checks. JSDoc in modules uses `@typedef {import('../../types/clonebio').Doc} Doc`.

### 5.3 Incremental annotation order

1. `core/dna.js`, `core/layout.js`, `core/formats.js` (everything depends on `Doc`); then `enzymes`, `digest`, `methylation`, `gel`, `pcr`, `primers`.
2. Then `align`, `assembly`, `cloning`, `cellcount`, `gel-image`.
3. Then `electron/*.js` (IPC payload typedefs shared with `preload.js` and `host.js`).
4. Views last, and only the public factory signatures (`createMapView`, `createWorkbench`).

A file is promoted by adding `// @ts-check`; promotion is a one-line change plus the fixes. A ratchet test (`test/arch/typed-files.test.js`) reads `types/typed-files.json` (the list of opted-in files) and fails if a listed file loses its `@ts-check` or the list shrinks, so coverage only grows. Target: all core exports typed by the end of Wave 1.

### 5.4 CI and no build artefacts

CI step: `npx tsc --noEmit -p tsconfig.check.json`. The step runs on one Ubuntu runner only (types do not vary by OS). The installers never run `tsc`. A grep test fails if any file under `app/` or `electron/` ends in `.ts`, or if `package.json`'s `scripts.start/dist*` mention `tsc`.

## 6 Performance budget design

### 6.1 Measurement baseline (this machine, Node 20, single run)

Synthetic inputs generated with a seeded generator (no files stored):

| Workload | Measured | Notes |
|---|---|---|
| Parse a 10 Mb GenBank (12.9 MB text, 2,000 CDS features) | 240 ms | `formats.parseGenBank` |
| Parse a 1 Mb GenBank | 19 ms | |
| Write the 10 Mb document back as GenBank | 150 ms | |
| Lanes for 1,000 features (`layout.assignLanes`) | 3 ms | DOM render not measurable in Node |
| Digest 100 kb with the full catalogue (569 enzymes) | 1,540 ms (3 runs: 1.49 to 1.60 s) | hotspot, naive motif scan |
| Digest 1 Mb with the full catalogue | 15,600 ms | not acceptable on the main thread |
| Pairwise 12 kb global, banded | 57 ms | |
| Pairwise 1 kb x 1 kb, exact | 24 to 56 ms | |
| Progressive alignment, 4 x 1.5 kb unrelated | 1,940 ms | |
| Progressive alignment, 8 x 1.5 kb unrelated | 9,790 ms | surprising hotspot |
| Cell count, 2400x1800 with 300 cells | 238 ms | |
| Process RSS after the above | 352 MB | heap 36 MB |

### 6.2 Stabilising on shared runners

Absolute milliseconds on shared runners vary by 2x or more. Design:

1. Calibration unit (cu): each budget test first runs a fixed-work microbenchmark (30 M iterations of an integer LCG plus sorting 1 M `Uint32` values), taking the median of 3. It measured 71 to 76 ms here (about 3% spread), so 1 cu is about 72 ms on this machine. Budgets are expressed in cu: the measured time divided by the calibration time on the same runner, which cancels most machine-speed difference.
2. Take the minimum of N runs (N = 5 for fast workloads, 3 for slow), not the mean, to remove scheduling noise. Run budget tests serially in their own job step (`node --test --test-concurrency=1 test/perf`), never beside other tests.
3. Two levels: `warn` (about 3x current) emits a GitHub annotation and a line in the job summary; `fail` (about 10x current for fast workloads, 4x for known hotspots) fails the job. Fail levels are generous because their job is to catch an accident (a quadratic loop), not 20% drift.
4. A trend file (`perf-history.json`, 40 KB, in the nightly artifact only) records cu per run so a slow creep is visible without failing.
5. Algorithmic budgets where possible: count operations (for example comparisons made by a banded aligner, cells filled) with an exported counter; assert `cells <= c * (n * band)`. This is machine-independent and is the preferred form for complexity guarantees.

### 6.3 Initial budgets (cu = 72 ms here)

```json
{
  "calibration": { "workload": "lcg30M+sort1M", "samples": 3, "stat": "median" },
  "budgets": [
    { "id": "parse-genbank-10mb",    "unit": "cu", "measured": 3.3,   "warn": 10,  "fail": 40,  "runs": 3 },
    { "id": "write-genbank-10mb",    "unit": "cu", "measured": 2.1,   "warn": 8,   "fail": 30,  "runs": 3 },
    { "id": "lanes-1000-features",   "unit": "cu", "measured": 0.04,  "warn": 1,   "fail": 5,   "runs": 5 },
    { "id": "digest-100kb-all-enz",  "unit": "cu", "measured": 21,    "warn": 60,  "fail": 120, "runs": 3, "target": 5 },
    { "id": "align-12kb-banded",     "unit": "cu", "measured": 0.8,   "warn": 8,   "fail": 40,  "runs": 3 },
    { "id": "align-1kb-exact",       "unit": "cu", "measured": 0.6,   "warn": 5,   "fail": 25,  "runs": 5 },
    { "id": "progressive-4x1500",    "unit": "cu", "measured": 27,    "warn": 80,  "fail": 160, "runs": 3, "target": 10 },
    { "id": "cellcount-2400x1800",   "unit": "cu", "measured": 3.3,   "warn": 10,  "fail": 40,  "runs": 3 },
    { "id": "heap-parse-10mb-mb",    "unit": "MB", "measured": null,  "warn": 400, "fail": 800, "runs": 1 }
  ]
}
```

The heap budget is recorded with `process.memoryUsage().heapUsed` after a forced collection (`--expose-gc`); its first value is written when the test is first run in CI (the entry stays `warn`-only until then). Two entries carry a `target`: the 100 kb digest and the progressive alignment are known hotspots (1.5 s and 2 s); the fail level is set at four to eight times current, and Wave 1 lowers it as optimisation lands (a ratchet: the fail level may only decrease, enforced by a test comparing with the previous commit's file on pull requests).

The existing wall-clock assertions in `align.test.js` and `cellcount.test.js` are deleted and replaced by `align-12kb-banded`, the banded-read workload (add as `align-read-vs-12kb`, 12.7 cu measured), and `cellcount-2400x1800`.

### 6.4 Packaged-app budgets

Measured in the end-to-end job (`R12`): time from process start to a window showing a 10 Mb file (timestamp logged by the app at `app:ready` and at first paint of the map), and time for `requestAnimationFrame` frames while scrolling a map with 1,000 features (p95 frame time). They are not yet measured; this spec records provisional fail levels (open 10 Mb: 5 s; map p95 frame: 50 ms) and the first nightly run writes the real baseline into `budgets.json` through a reviewed pull request. They are warn-only until that baseline exists.

### 6.5 Where timing code lives

`test/lib/timing.js`: `calibrate()`, `minOfRuns(fn, n)`, `report(id, cu)` and a reporter that writes `perf-summary.md` for `$GITHUB_STEP_SUMMARY`. It uses `process.hrtime.bigint()`, never `Date.now()`.

### 6.6 Rule for workers

1. A function whose fail budget exceeds 100 ms for a typical user input MUST run in a worker (renderer: Web Worker; main process: `worker_threads`). Typical inputs: 10 kb to 150 kb plasmid, 1 Mb genome fragment for search tools.
2. Workers are thin: a message loop calling a pure core function; the core function must not know it is in a worker (V2).
3. Inputs are transferred, not copied (`ArrayBuffer`); progress and cancellation messages are required for anything over 1 s.
4. The budget test calls the core function directly (no worker), and a separate small end-to-end check proves the worker path works in the packaged app.
5. From the measurements: digest (full set, over about 50 kb) and progressive alignment are the first candidates; cell counting and BAM already run off-thread.

## 7 Golden corpus design

### 7.1 Layout

```
test/golden/
  manifest.json            index: one entry per file (below)
  seq/                     sequences (GenBank, FASTA, EMBL, GFF3)
  trace/                   ABIF files
  gel/                     TIFF/PNG gels
  bam/                     tiny BAM+header
  expected/                outputs: <id>.<what>.json
  README.md                how to add or change an entry (the review process)
```

### 7.2 Manifest

```json
{
  "id": "gb-puc19",
  "path": "seq/puc19.gb",
  "sha256": "<64 hex>",
  "bytes": 5400,
  "kind": "genbank",
  "properties": ["circular", "single-record", "feature-table", "MCS"],
  "origin": "NCBI Nucleotide, accession L09137 (record obtained by direct download)",
  "licence": "public-domain-data (INSDC policy: no restrictions on use)",
  "checked": "2026-11-10",
  "expected": ["expected/gb-puc19.parse.json", "expected/gb-puc19.digest-EcoRI-HindIII.json"]
}
```

The test `test/golden/golden.test.js` (a) recomputes each file's SHA-256 and compares; (b) fails on a file not in the manifest or a manifest entry without a file; (c) for each `expected` file, re-runs the named function and deep-compares; (d) round-trips: parse, write, parse again must give an equal document (a property of each entry, not a one-off).

### 7.3 Legal sourcing

Only: INSDC-database records (public-domain-equivalent per their data policy), records released under CC0 or a public-domain dedication, files the author generated for the project (declared CC0 in the manifest), and synthetic files from the seeded generator (preferred for size and edge cases). No files from commercial vendors, no files where terms are unclear. Each entry records origin, accession or generator seed, and the date checked. A file whose terms change is removed in a follow-up commit; the manifest check is the guard.

### 7.4 Size budget

The repository is 2 MB of git history; GitHub Actions storage is 0.5 GB and artifacts retain one day (`build.yml`). Budget: golden corpus total at most 6 MB uncompressed, any one file at most 1 MB, in-repo. Larger fixtures (a 10 Mb GenBank, a large BAM) are generated at test time from a seed and never committed. No Git LFS (LFS bandwidth counts against quotas). Corpus files are not in the packaged app (they live under `test/`, outside the electron-builder `files` list). The nightly job uploads no corpus artifacts.

### 7.5 Expected outputs and review

Expected files are produced by `node test/golden/update.js <id>` which refuses to run unless `UPDATE_GOLDEN=1`, and writes a deterministic, sorted, LF JSON. A change to any file in `expected/` or `manifest.json` requires a pull request whose description has the filled template: why the output changed, which published source or hand calculation agrees, and which user-visible behaviour changes. CODEOWNERS routes these paths to the owner. `golden.test.js` fails if an expected file changed without the manifest `checked` date being updated in the same commit (a cheap proof a human touched it).

### 7.6 Initial entries (about 25, by property)

1. Small circular plasmid (about 2.7 kb), multi-cloning-site features, standard GenBank.
2. Large plasmid (about 10 kb) with 30 or more features and joined locations.
3. Linear record with `join` and `complement` locations including `complement(join(...))`.
4. Feature spanning the origin of a circular molecule (`join(n..end,1..m)`).
5. Record with unknown base codes (N and every IUPAC letter).
6. Lowercase sequence and mixed-case ORIGIN lines.
7. Windows line endings (CRLF) with a final line missing a newline.
8. Byte-order mark at start of file.
9. Multi-record file (3 records) with different topologies.
10. Record with very long qualifier values wrapped over many lines.
11. Record with `/translation` qualifiers and a `/codon_start=2` feature.
12. Protein GenPept record.
13. FASTA: single, multi-record, wrapped at 60, wrapped at 80, unwrapped.
14. FASTA protein with terminal `*` and `X` letters.
15. EMBL record with `FT` lines and `SQ` header counts.
16. GFF3 with an embedded `##FASTA` block and a CDS with parent/child lines.
17. Legacy binary `.dna`-style file for the read-only reader (made by a test-only helper under `test/`, never shipped, declared CC0; no writer for that format exists in the product).
18. ABIF trace: short (200 bases) with quality values and a poor tail.
19. ABIF trace with no `PCON` quality (older instrument version).
20. TIFF gel image, 8-bit, 600 x 400 (synthetic, generator seed recorded).
21. TIFF gel image, 16-bit, large dynamic range (synthetic).
22. BAM: 50 reads, both strands, with an indel and a soft clip, plus a damaged-footer variant.
23. Sequence with no restriction sites for a common 6-cutter set, for zero-cut behaviour.
24. Sequence with a Dam- and Dcm-overlapping site (methylation notes).
25. Palindromic repeat region (homopolymer runs and tandem repeats for alignment and primer tests).
26. Empty and one-base files (edge: must produce a clear error, not a crash).

Generated entries are committed with their generator seed in `origin` and a check that regeneration reproduces the same SHA-256.

## 8 Worked-example test convention

### 8.1 Header

Each file in `test/worked/` begins:

```js
// WORKED EXAMPLE W07: unified nearest-neighbour thermodynamics of a short duplex.
// Source: SantaLucia J Jr (1998) "A unified view of polymer, dumbbell, and oligonucleotide DNA
//   nearest-neighbor thermodynamics", Proc Natl Acad Sci USA 95:1460-1465, Table 1.
// Derivation: sum of the nearest-neighbour terms for 5'-GCGC-3' plus initiation per terminal G-C pair
//   plus the symmetry correction, as worked in the comment below.
// Checked: 2026-11-10 by <initials>. Tolerance: exact for dH/dS, 0.1 C for Tm.
```

`test/worked/header.test.js` reads every file in the folder and fails unless it contains `WORKED EXAMPLE`, `Source:` with a year, `Derivation:` and `Checked:`.

### 8.2 The first 15 examples

Where values are given, they follow from the cited public table; items marked "confirm on implementation" must be re-derived from the primary source when the test is written.

1. W01 Restriction fragments of the 2,686 bp pUC19 reference (INSDC L09137, Yanisch-Perron et al. 1985 Gene 33:103): EcoRI plus HindIII digest gives two fragments, 51 bp (the MCS) and 2,635 bp. Cut positions: EcoRI G^AATTC after 396, HindIII A^AGCTT after 447 (confirm against the record).
2. W02 Compatible cohesive ends: BamHI (G^GATCC) and BglII (A^GATCT) both leave 5' GATC overhangs; the hybrid sites GGATCT and AGATCC are cut by neither enzyme (the database cited in `NOTICE.md`; Roberts et al.). Test: ligate in silico, assert both original sites are lost.
3. W03 Methylation sensitivity: with Dam methylation GATC blocks the enzyme that is blocked by Dam and not the isoschizomer that is insensitive; a site that needs methylation to cut is not cut on unmethylated DNA (Roberts et al., database notes). Expected: the digest note lists the blocked site.
4. W04 Golden Gate overhang: a Type IIS enzyme with recognition GGTCTC and cut offsets (1/5) leaves a 4-nt 5' overhang; for top strand `GGTCTCA|AATG...` the overhang is `AATG` (Engler et al. 2008 PLoS ONE 3:e3647; Engler et al. 2009 PLoS ONE 4:e5553). Expected: `overhangOf` returns `AATG`, kind `5'`.
5. W05 Genetic code tables: standard table (NCBI table 1: 64 codons, ATG to M, TGA/TAA/TAG stop); vertebrate mitochondrial (table 2: TGA W, ATA M, AGA and AGG stop). Source: NCBI Taxonomy genetic codes, Elzanowski and Ostell. Expected: the full 64-entry maps compared with a table literal checked against the source.
6. W06 Translation of ATGGCCATTGTAATGGGCCGCTGA gives `MAIVMGR` plus stop (standard code, six codons then TGA).
7. W07 Unified nearest-neighbour thermodynamics (SantaLucia 1998 Table 1): 5'-GCGC-3' = GC/CG (-9.8 kcal/mol, -24.4 cal/K/mol) + CG/GC (-10.6, -27.2) + GC/CG (-9.8, -24.4) = (-30.2, -76.0); initiation with terminal G-C pair twice (+0.1, -2.8 each); symmetry correction (-1.4 on dS). Expected dH = -30.0 kcal/mol, dS = -83.0 cal/K/mol; Tm from `Tm = dH / (dS + R ln(CT)) - 273.15` at a stated 0.5 uM total strand concentration (compute in test from the formula, tolerance 0.1 C). Correction made while implementing: GCGC is self-complementary, so the concentration term is CT, not CT/4 (SantaLucia 1998 Eq. 3 uses CT/4 only for non-self-complementary duplexes).
8. W08 Wallace rule (Wallace et al. 1979 Nucleic Acids Res 6:3543): Tm = 2(A+T) + 4(G+C), so ATGCATGC gives 24 C (if the rule is implemented; otherwise skip).
9. W09 BLOSUM62 self-scores (Henikoff and Henikoff 1992 PNAS 89:10915): diagonal values A 4, C 9, D 6, W 11; the ungapped score of ACDW against itself is 30.
10. W10 Kyte-Doolittle hydropathy (Kyte and Doolittle 1982 J Mol Biol 157:105): Ile 4.5, Arg -4.5; a 9-residue window of Ile gives 4.5 and of Arg -4.5; window of IR repeating (5 I, 4 R) gives (22.5 - 18)/9 = 0.5.
11. W11 Peptide average mass (published residue average-mass table; IUPAC atomic weights): Gly residue 57.0519, water 18.0153; GG gives 132.118 (tolerance 0.01).
12. W12 Semilog gel calibration (Helling, Goodman and Boyer 1974 J Virol 14:1235): a band whose mobility is midway between 1,000 bp and 100 bp bands is sized at sqrt(1000 x 100) = 316.2 bp by log-linear interpolation (tolerance 0.5).
13. W13 BAM bin calculation (the SAM/BAM specification, `reg2bin`): the interval [0, 16384) has bin 4681; [0, 1) has bin 4681; [16384, 16385) has bin 4682.
14. W14 INSDC feature-table location grammar (INSDC Feature Table specification v11): `join(complement(1..5),10..20)` parses to two parts, first on the minus strand; `complement(join(1..5,10..20))` parses to the reversed order on the minus strand; `<1..>100` marks partial ends; `100^101` is a site between bases.
15. W15 IUPAC ambiguity codes (NC-IUB 1985, Cornish-Bowden, Nucleic Acids Res 13:3021): complement of R (A/G) is Y (C/T); of B (C/G/T) is V (A/C/G); of N is N; every code complemented twice returns itself; `matchesCode('A','R')` is true and `matchesCode('C','R')` false.

Further candidates for the next batch: PCR product length with a 5' tail (Saiki et al. 1988 Science 239:487; length = amplicon + both tails), the IUPAC-IUB one- and three-letter amino-acid code table, ABIF directory entry layout (Applied Biosystems ABIF File Format Specification, 28-byte entries).

## 9 Property-test catalogue

Generator: a 32-bit seeded generator in `test/lib/prng.js` (`mulberry32(seed)`), with helpers `dnaString(r, minLen, maxLen, alphabet)`, `plasmid(r)` (random circular doc with features), `enzymeSubset(r, k)`, `mutate(r, s, rate)`. No dependency; the existing tests already use a hand-written LCG (`test/bam.test.js:10`, `test/align.test.js`), which this replaces with one shared generator.

Seeds: each property runs a fixed base seed list `[1, 2, 3, 4, 5]` in `npm test`; the nightly job runs 200 seeds derived from the run id. A failure prints `PROPERTY name seed=S case=I input=<shrunk>`; reproduce with `CB_SEED=S CB_CASE=I node --test test/property/<file>`.

Shrink strategy: bisect length (keep the first half, then the second half), remove one element at a time, then replace each letter with `A`; stop after 200 steps. Shrink operates on strings and on the list of edits.

Properties (iterations are per seed for the per-commit run):

| # | Property | Generator | Iterations |
|---|---|---|---|
| P1 | `reverseComplement(reverseComplement(s)) === s` for every IUPAC string | dna with full IUPAC | 500 |
| P2 | `translate(s)` length is `floor(len/3)`; no stop inside except the last in `strict` mode | DNA 0 to 300 | 300 |
| P3 | Digest fragment lengths sum to the sequence length (linear: n cuts give n+1 fragments; circular: n cuts give n fragments, zero cuts gives the whole circle) | plasmid + 1 to 5 enzymes | 100 |
| P4 | Digest of a rotated circular sequence gives the same multiset of fragment lengths | plasmid, random rotation | 100 |
| P5 | Digest results are identical for a sequence and its reverse complement (same multiset of lengths) | plasmid | 100 |
| P6 | `parse(write(doc))` is equal to `doc` for GenBank, EMBL, GFF3 and FASTA (sequence, features, locations, topology) | plasmid with features | 100 per format |
| P7 | `write` is idempotent: `write(parse(write(doc)))` equals `write(doc)` byte for byte | same | 100 |
| P8 | Global alignment score is symmetric: `score(a,b) === score(b,a)` | DNA 0 to 80 | 200 |
| P9 | Stripping gaps from either alignment row returns the input sequence | DNA/protein pairs, mutated | 200 |
| P10 | The banded and exact aligner agree on score when the true alignment lies inside the band | mutated copy with indels at most `band/2` | 60 |
| P11 | Self-alignment identity is 1 and score equals the sum of diagonal values | random sequence | 100 |
| P12 | Edit then undo returns the original document; redo returns the edit (`core/edit.js` history, with injected clock) | random edits 1 to 20 | 100 |
| P13 | Insert of text `t` at position `p` then delete `[p, p+|t|)` is the identity, features shift and shift back | plasmid + edit | 100 |
| P14 | Primer Tm is monotonic in length when extending with G or C at the 3' end at fixed salt | primers 12 to 40 | 300 |
| P15 | A PCR product from primers designed on a template has length `end - start` and contains both primers at its ends | template + primers | 100 |
| P16 | Assembly: Golden Gate parts built from random sequences with distinct, non-palindromic overhangs always give a circle of the expected total length | 2 to 6 parts | 60 |
| P17 | `layout.assignLanes`: items sharing a lane never overlap; lane count is at most the maximum overlap depth plus one | random intervals | 300 |
| P18 | Gel size interpolation is monotone: a larger band mobility never gives a larger size | ladder + queries | 200 |

Budget: the whole `test/property` folder MUST stay under 8 s per commit (serial); nightly under 5 min.

## 10 Fuzzing plan

Targets (parsers and decoders): `formats.parse` (all text formats and the legacy binary reader), `abif.parse`, `gel-image` loaders (TIFF and PNG paths), `electron/bam.js` (header and record decoding), the location parser, the enzyme-name and range parsers.

Mutation operators on seed files (the golden corpus): flip a random bit; overwrite a byte with 0x00, 0xFF or a random value; delete a random span; duplicate a span; truncate at a random point; insert a random span of 1 to 256 bytes; swap two spans; replace a digit run by a very large number (2^31, 2^53, -1); repeat a line 10^4 times; insert a lone CR or NUL; splice two corpus files at random points.

Harness shape (`test/fuzz/harness.js`):

```js
// illustrative
function fuzz({ name, seeds, target, accept, cases, seed, timeMs, heapMb }) {
  // for each case: mutate -> run target in a worker_threads Worker with
  //   resourceLimits: { maxOldGenerationSizeMb: heapMb }, kill after timeMs
  // pass = returns a value OR throws an Error whose message is accepted (a plain,
  //   user-readable parse error); fail = hang, heap exceeded, TypeError/RangeError
  //   from inside the module (a crash), or a non-Error throw
}
```

Ceilings: 200 ms per input for inputs under 100 KB, 2 s for inputs up to 5 MB (budget warn level), heap 256 MB; a hang (time ceiling) is a failure and the input is saved as `test/regress/fuzz-<target>-<hash>.bin` after minimising. The worker boundary makes a runaway loop killable. Errors: a thrown `Error` with a message is acceptable; an `undefined is not a function` style `TypeError` is not.

Schedule: per commit, 300 cases per target with a fixed seed, under 15 s total; nightly, 20,000 cases per target with a rotating seed, capped at 20 minutes, uploading only newly found failing inputs (kilobytes) with 7-day retention. Findings enter the regression corpus (section 11).

## 11 Regression-corpus convention

- Every fixed bug adds exactly one minimal input file under `test/regress/<area>/<id>-<slug>.<ext>` (target at most 2 KB, hard limit 50 KB) and one test in `test/regress/<area>.test.js`.
- Test name format: `regress <id>: <what was wrong, in plain words>`; `<id>` is the issue or commit short hash (for example `regress 08c9387: damaged BAM footer is rejected, not read past`).
- The file header (or a sidecar `.why.md` for binaries) states: symptom, root cause in one line, fix commit.
- `test/regress/index.json` lists id, file, sha256, area; a lint test fails when a file has no entry, an entry has no test, or a test name lacks its id.
- Bugs found before this convention (the two sweep commits, `140fa7a` and `08c9387`) are back-filled with minimal files for: damaged BAM, origin-spanning overhang, minus-strand join, pre-release versions, cell-counter race (as a unit-level repro), narrow-window sidebar (UI, goes to the end-to-end suite instead).
- Fuzz-found inputs are minimised (delta-debugging by halving) before commit.

## 12 Differential-testing job design

Purpose: compare CloneBio output against independent implementations on the same inputs, as a second opinion beyond the published tables.

- Separate workflow job `differential` (nightly and manual only), on Ubuntu. It installs reference tools from the distribution's package manager or a pinned package index; nothing is vendored, nothing is added to `package.json`, nothing is built into the app, and the job is never a required check.
- Oracles are found by role, not name, in `test/diff/oracles.json`:

```json
{
  "pairwise-alignment": { "probe": ["<command>", "--version"], "env": "CB_ORACLE_ALIGN", "minVersion": "x.y" },
  "primer-thermo":      { "probe": [...], "env": "CB_ORACLE_THERMO" },
  "restriction-map":    { "probe": [...], "env": "CB_ORACLE_RMAP" }
}
```

  The runner resolves each oracle via the environment variable, then `PATH` lookup; if absent, the check reports `SKIP (oracle not installed)` and the job passes only if at least the oracles that the workflow installed were found (the workflow sets `CB_REQUIRE_ORACLES=pairwise-alignment,...`).
- Inputs: golden corpus entries plus 200 seeded random cases per check. Each check calls the oracle through `child_process.execFile` with an argument array (never a shell string), a 30 s timeout, and parses its text output.
- Tolerated-difference registry `test/diff/tolerated.json`: each entry has `check`, `case` (id or predicate), `field`, `delta` (numeric tolerance or `ignore`), `reason` (cited, for example a known convention difference in end gap scoring) and `expires` (a date at most one year out). A difference without an entry fails the job; an entry that no longer triggers fails too, so the registry cannot rot.
- Output: a markdown table in the job summary (check, cases, agree, tolerated, failed). Failures upload a small JSON (under 100 KB) with 7-day retention.
- Licensing: the oracle packages are only executed, never copied or linked; the licence inventory (section 14) has a `kind: "dependency"`, `role: "test-oracle"` item for each, with `bundled: false`.
- The tolerated differences also feed back: a difference traced to CloneBio becomes a regression-corpus entry.

## 13 The name-scan guard

### 13.1 Design

`scripts/scan-names.js` (CI only, not in the app) walks every tracked text file (`git ls-files`), skipping binaries (a NUL byte in the first 8 KB), `package-lock.json`, and the `node_modules`, `dist`, `.git` folders. For each file it:

1. Lowercases the text and splits it into tokens on any non-alphanumeric character; splits camelCase and digits boundaries as extra variants (a name written in CamelCase such as `FooBarBaz` yields `foo`, `bar`, `baz`; also the unsplit lowercase form).
2. Forms every run of 1 to 3 consecutive tokens, joined with nothing (so a two-word name and the same name written as one word collapse to the same key), and also each whole file path segment.
3. Hashes each candidate with SHA-256 over a fixed salt plus the key and checks membership in a set loaded from `ci/name-hashes.json`.

### 13.2 Keeping the names out of the repository

The list is stored as hashes only, in `ci/name-hashes.json` (not under `app/` or `electron/`, so never packaged; the CI file is the only place that lists entries). Format:

```json
{
  "salt": "clonebio-names-v1",
  "algo": "sha256",
  "entries": [
    { "hash": "ab12...64hex", "kind": "product", "added": "2026-11-10", "ref": "WAVE0-F14" }
  ]
}
```

Adding a name: `node scripts/name-hash.js "<name>"` prints the hash; the name is typed once on the maintainer's terminal and never committed. A hash of a name can be recovered by guessing, which is acceptable: the aim is to keep names out of text search, source scanning and review diffs, not to hide them from an attacker. Because the names are in no file, the scan does not flag itself, and the CI log prints only the matching file, line and a neutral label.

### 13.3 Allow-list

Factual uses are listed in `ci/name-allow.json`. Because the match is by hash, each entry carries a neutral human label:

```json
{
  "entries": [
    { "hash": "<hash>", "label": "sequence-search service (feature name)",
      "paths": ["electron/blast.js", "electron/main.js", "electron/preload.js", "app/js/views/blast-pane.js", "app/js/defaults.js", "app/js/settings-dialog.js", "app/js/data/help.js", "test/blast.test.js"],
      "kind": "factual-service", "reviewed": "2026-11-10" },
    { "hash": "<hash>", "label": "enzyme database cited as data source",
      "paths": ["NOTICE.md", "app/js/data/enzymes.js", "app/js/core/enzymes.js", "scripts/gen-enzymes.js"],
      "kind": "factual-source", "reviewed": "2026-11-10" },
    { "hash": "<hash>", "label": "reference tool named in fixture file name",
      "paths": ["test/fixtures/*.json", "test/align.test.js", "test/protein.test.js", "test/primers.test.js"],
      "kind": "factual-test-source", "reviewed": "2026-11-10" },
    { "hash": "<hash>", "label": "reference-tool disclosure in NOTICE.md",
      "paths": ["NOTICE.md"],
      "kind": "licence-notice", "reviewed": "2026-11-10" }
  ]
}
```

Rules: an allow entry covers one hash in listed paths only (no `**`); `kind` is one of `factual-service`, `factual-source`, `factual-format`, `factual-test-source`, `licence-notice`; an entry for a competing editor or any commercial tool is not permitted (the checker rejects `kind: product` entries in the allow-list); every entry needs a review date and CODEOWNERS approval; an entry that matches nothing fails (rot check). Names of the reference tools used for differential tests appear only in `ci/` workflow variables, so they need no allow entry in shipped code. Where a source name is not needed (the citation can say the database and year), prefer rewording to an allow entry.

`NOTICE.md` keeps the true sentence that a reference tool was used only during development as a value check and that none of its code is included (the owner has not asked to remove it). It is covered by the neutral `licence-notice` entry above, with `NOTICE.md` as its only path; the same name in any other file still fails. The phrase "the same approach as ..." in the same paragraph of `NOTICE.md` is covered by that entry as well. The label in the allow-list names no product.

### 13.4 Failure message

```
NAME GUARD: forbidden name (label: <label>) in app/js/views/foo.js:42:17
  "...matching text excerpt, 40 chars..."
Fix: remove or reword the reference. If this is a factual file-format, service or
data-source name, ask the owner to add a reviewed entry to ci/name-allow.json.
```

The excerpt is printed because it is already in the file; the hash list is never expanded in output.

### 13.5 Tests of the guard

`test/arch/name-guard.test.js` runs the scanner over a temp directory containing synthetic files (using a throwaway hash for an invented word) and checks detection of plain, camelCase, spaced and joined forms, the allow-list, the rot check and binary skipping.

## 14 Licence inventory

`licences/inventory.json` (not shipped; repo only). It is the single inventory shared with spec 05 section 9.4, which defines the file and the audit script `scripts/licence-audit.js`; there is no separate registry. One item per npm exception, vendored library, test oracle, data set, matrix or model weight file, each with a `kind`:

```json
{
  "schema": 1,
  "items": [
    {
      "id": "enzymes",
      "files": ["app/js/data/enzymes.js"],
      "kind": "data",
      "source": "Restriction enzyme database release file (see NOTICE.md)",
      "version": "release stored in data.rebaseVersion",
      "terms": "permissive-attribution",
      "termsText": "as stated by the database; confirm before relying (spec 05 G3-4)",
      "termsUrl": "<url>",
      "checked": "2026-11-10",
      "checkedBy": "EF",
      "attribution": "NOTICE.md#data",
      "bundled": true
    }
  ]
}
```

`kind` is one of `dependency` (npm exception, vendored library with `vendored: true`, or a test oracle with `role: "test-oracle"` and `bundled: false`), `data`, `matrix`, `weights`. Required fields for `bundled: true` items of kind `data`, `matrix` and `weights`: `files`, `source`, `version`, `terms`, `checked`, `attribution`; for `dependency`: `licence` (SPDX) and `files` or `package`.

CI check (`test/arch/licences.test.js`):
- every file in `app/js/data/` and `app/js/vendor/` appears in some item's `files`, and every listed file exists;
- every entry has the required fields; `checked` parses as an ISO date; age over 400 days is a warning, over 800 days a failure;
- `attribution` points to a heading that exists in `NOTICE.md` (the file already holds a data table, a software table, and one section each for the Cell Counter and Gel Image Editor);
- any future model-weight file (an extension in a list: `.onnx`, `.bin`, `.safetensors`, `.npz`) found outside the inventory fails (no weights exist today and none are planned);
- `terms` must be one of an allowed vocabulary (`public-domain`, `permissive-attribution`, `author-own`, `restricted`, `unknown`); `unknown` fails; `restricted` (terms that do not allow redistribution under Apache-2.0) fails unless the item is marked `bundled: false`.

### 14.1 Citation rule for formulas and tables

Every constant table or published formula in `core/` or `data/` has a block comment starting `Source:` with author, year, title or table number (and a page or equation number where one exists), for example in `core/primers.js` for the nearest-neighbour table and in `core/protein.js` for the hydropathy and mass tables. Enforcement: `test/arch/citations.test.js` reads `licences/inventory.json -> codeRefs` (a list of `{ file, symbol, source }`) and checks that each file contains the exact `source` string in a comment near the symbol; and a heuristic rule fails a core or data file containing an array or object literal of 20 or more numeric entries with no `Source:` comment in the file. Generated data files cite their source in the generator and in the generated header (already the practice in `scripts/gen-*.js`).

## 15 CI changes

Today `.github/workflows/build.yml` runs on tags and manual dispatch only: matrix of macOS and Windows runs `npm ci`, `npm test`, icons, `npm run dist`, uploads artifacts with 1-day retention, and a release job on tags. There is no per-commit check.

Proposed workflows (all on the free tier):

| Workflow / job | Trigger | OS | What | Approx minutes |
|---|---|---|---|---|
| `check` | every push and pull request | ubuntu-latest | `npm ci`, `npm test` (unit, worked, regress, golden, property per-commit, fuzz per-commit), architecture tests, `tsc --noEmit`, name guard, licence check | about 3 |
| `perf` | pull requests touching `app/js/core/**`, `electron/**`, `test/perf/**`; nightly | ubuntu-latest | `node --test --test-concurrency=1 test/perf`, writes step summary | about 3 |
| `nightly` | cron once a day | ubuntu-latest | property with 200 seeds, fuzz with 20,000 cases, perf history; uploads failing inputs only (7-day retention) | up to 25 |
| `differential` | cron weekly and manual | ubuntu-latest | oracles installed from the package manager, compare | about 10 |
| `desktop` (existing) | tags and manual | macOS, Windows | build, add `npm test`, then packaged-app smoke (below) | existing, plus about 6 |
| `release` (existing) | tags | ubuntu-latest | unchanged | unchanged |

Packaged-app smoke tests (R21, R22), added to the existing `desktop` matrix after `npm run dist`, using the artefacts of that same job:

- macOS: mount the dmg with `hdiutil attach`, copy the app to a temporary applications folder, run `xattr -cr`, start the binary with `--remote-debugging-port=0` and a bundled test file path argument, drive via the debugging socket (Node 22's built-in `WebSocket` client; no dependency), assert: window title, a document tab with the expected feature count, a digest result, a map frame, clean exit on a quit request. Runs once per runner architecture (the build is universal).
- Windows installed: run the NSIS setup with `/S /D=<temp dir>`, launch the installed exe with the same script, then run the uninstaller silently and assert the folder is gone.
- Windows portable: run the portable exe directly (it unpacks itself to a temp folder), same script; assert it leaves no files in the working directory other than its own temp folder.
- Shared script `test/e2e/smoke.js` takes `--exe` and `--platform`; the three variants differ only in how the executable is obtained. The same script records the packaged-app budgets of 6.4.
- Each smoke test runs under a 180 s timeout and uploads nothing except a screenshot on failure (under 1 MB, 1-day retention).

Free-tier minutes: for a public repository the standard runners are free; for a private repository the monthly allowance is 2,000 Linux minutes, where macOS minutes count 10x and Windows 2x. The estimated per-commit cost is about 3 min Linux; a tagged release adds about 6 macOS minutes (60 charged) and 6 Windows minutes (12 charged) for smoke on top of the existing build, which is within the allowance for a few releases a month. Storage: no new artifact larger than 1 MB is kept; retention stays at 1 day for builds and 7 days for nightly failure inputs, far below 0.5 GB. A repository-level cache of `~/.npm` is already used; add `.cache/tsc.buildinfo` to `actions/cache`.

## 16 Rollout steps (small, shippable order)

1. S: shared seeded generator `test/lib/prng.js`, timing helper `test/lib/timing.js`; move the two ad-hoc generators onto it. No behaviour change.
2. S: perf tests: add `test/perf/` with the nine budgets; delete the wall-clock assertions from `align.test.js` and `cellcount.test.js`; add `perf` job. Fixes flaky tests. Add temp-dir cleanup to `macupdate.test.js`.
3. M: architecture test and `layers.json` with every V1-V10 allow-listed (Stage 0); add `check` workflow.
4. S: Stage 1 and 2 fixes (clock injection, UMD data files, move the worker).
5. M: type-check config, `types/clonebio.d.ts`, first six core files annotated, CI step.
6. M: name guard, hash list, allow-list; seed list with the names in section 2.6 categories (hashed).
7. S: licence inventory (`licences/inventory.json`, shared with spec 05 step 10) with current data, matrices and vendored libraries; test.
8. M: worked examples W01 to W15 and header lint.
9. M: golden corpus, manifest test, first 12 entries; remaining entries as follow-ups.
10. M: property tests P1 to P18.
11. M: fuzz harness and per-commit run; nightly workflow.
12. M: store layer (Stage 3) with schema and migrations; then Stage 4.
13. L: packaged-app smoke tests on both operating systems including portable; record packaged-app budgets.
14. M: differential job and tolerated-difference registry.
15. S: regression-corpus back-fill and index lint.

Steps 1 to 4 can ship in one week; every step is independently releasable.

## 17 Risks

- False positives in the name guard (short common words). Mitigation: token-level match, allow-list by path, `kind` review.
- Layer test too clever (a scope resolver bug blocks a release). Mitigation: a `--explain` mode, a small hand-written fixture suite for the algorithm, and an escape hatch only through the reviewed `allow` list.
- CI calibration fails on a very slow runner and gives false failures. Mitigation: fail levels at 4x to 10x, warn first, retry once when only the perf job fails.
- Type checking becomes a drag. Mitigation: opt-in per file, non-strict, ratchet only upwards, no emitted output.
- Packaged-app smoke tests are the flakiest (installer, portable unpacking, security prompts on macOS). Mitigation: fixed timeouts, one automatic retry, screenshots on failure, run on tags and manual dispatch only at first.
- Corpus licensing mistakes. Mitigation: manifest `licence` and `origin` required, owner review, removal procedure.
- Nightly fuzz cost and noise. Mitigation: 20 minute cap; only new unique failures are reported.
- macOS minutes cost on a private repo (10x). Mitigation: smoke only on tags and manual dispatch.
- Moving the worker file could break the packaged app's worker start. Mitigation: smoke test includes a cell count.
- The shipped CSP does not change, but a test must prove it (add a check that the CSP string in `index.html` matches the expected one).

## 18 Open questions for the owner (recommended answer)

1. Is the repository public or private (changes macOS minute cost and attestation)? Recommended: treat it as private for budgeting.
2. Accept TypeScript as a dev-only dependency? Recommended: yes; it is not shipped. Decided 2026-11-21: recommended answer.
3. Accept hashed name list stored in `ci/`? Recommended: yes. Decided 2026-11-21: recommended answer.
4. Should the three factual categories (search service, enzyme database, fixture tool names) stay in shipped text? Recommended: keep the first two; reword the third in code comments and rename fixtures to neutral names (`align-reference.json`) with the source in the header.
5. May the 100 kb full-catalogue digest (1.5 s) be optimised in Wave 1? Recommended: yes, make it the first user of the worker rule, and tighten its fail budget afterwards.
6. Run packaged-app smoke on every pull request or only on tags? Recommended: tags and manual at first.
7. Where do large synthetic fixtures live? Recommended: generated at test time, never committed.
8. Do we need real-world corpus files from the lab (consented, owned by the author)? Recommended: add 3 to 5 with a CC0 declaration, small.
9. Is Windows on ARM supported? Recommended: no for now (the build is x64 only); say so in the README.
10. CODEOWNERS on `golden/expected`, `layers.json`, `name-allow.json`? Recommended: yes, owner only.

## 19 Definition of done

- `npm test` passes in under 60 s wall on the CI runner, with no wall-clock assertions in any test file outside `test/perf/` (a grep test enforces `Date.now`/`hrtime` absent from non-perf tests, with `test/lib/timing.js` the only user).
- The layer test passes with an `allow` list containing only entries with a `until` stage that is in the future; after Stage 4 the list is empty.
- `tsc --noEmit -p tsconfig.check.json` passes; at least `dna`, `layout`, `formats`, `enzymes`, `digest`, `pcr` carry `@ts-check`; no `.ts` file or `tsc` call exists in the shipped path.
- `test/perf` has the nine budgets with measured values from CI, and the `perf` job is green on the default branch for 5 consecutive runs.
- Golden corpus with at least 12 of the 26 entries, all with manifests and expected files; worked examples W01 to W15 pass with header lint; P1 to P18 pass for 5 seeds and a nightly run of 200 seeds; fuzz harness runs for the five targets.
- Regression corpus index lint is green and the back-fill is complete.
- Name guard and licence inventory run in `check`, with the allow-list reviewed.
- The packaged-app smoke test passes for the macOS dmg, Windows installed and Windows portable in one tagged run.
- The README (or `docs/`) lists how to add a golden entry, a worked example, a regression file and an allow-list entry.

## 20 Effort estimate

| Step | Size | Notes |
|---|---|---|
| 1 shared generator and timing helper | S | half a day |
| 2 perf tests and removal of flaky assertions | S | one day |
| 3 architecture test, `layers.json`, `check` workflow | M | 2 to 3 days |
| 4 stages 1 and 2 code moves | S | one day |
| 5 type-check set-up and first files | M | 2 days |
| 6 name guard | M | 1 to 2 days |
| 7 licence inventory | S | one day |
| 8 worked examples W01 to W15 | M | 3 days (each needs a source check) |
| 9 golden corpus | M | 3 days (sourcing and review) |
| 10 property tests | M | 3 days |
| 11 fuzz harness and nightly | M | 2 days |
| 12 store layer and Stage 4 | M | 3 days |
| 13 packaged-app smoke tests (macOS, Windows installed, portable) | L | 5 to 8 days |
| 14 differential job | M | 3 days |
| 15 regression back-fill | S | one day |

Total: about 35 to 40 working days for one engineer, 12 of them optional (steps 13 and 14 can lag the rest).
