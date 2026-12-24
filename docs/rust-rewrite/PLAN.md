# The Rust branch: what it is now

Branch `rust-rewrite`. `main` still ships the Electron app (`app/`, `electron/`), and those folders stay on this branch as the reference until the owner accepts the rewrite. Nothing on this branch is pushed or merged.

This file replaces the original plan. It describes what exists; for details see `PACKAGING.md`, `ui/README.md` and `TESTING.md`.

## What it is

A native app with no webview and no JavaScript: Rust, drawn with egui/eframe (MIT / Apache-2.0). The decision, taken when the owner asked for the smallest and fastest result, was against Electron (about 198 MB dmg) and against Tauri (still starts a web engine). Slint was rejected for its licence. The window, widgets, theme and icons are rebuilt by hand from `app/css/theme.css` and `app/js/icons.js`; the fonts (Inter, Hack, and a 15-symbol fallback) are embedded (`crates/clonebio-app/assets/fonts/NOTICE.txt`).

Owner decisions that apply: freeware, no code signing, no telemetry, the library is the user's own files.

## Crates

Line counts are of `src/` only (tests and data not counted). Measured on this branch.

| Crate | Role | Size |
|---|---|---|
| `clonebio-core` | Pure sequence logic: no I/O, no clock, no network. Ports every module of `app/js/core`, plus the modules listed under "Beyond the Electron app". Data tables are JSON in `crates/clonebio-core/data/` (sources recorded in `NOTICE.md` and `data/*SOURCES*`). | 137 files, about 43,000 lines |
| `clonebio-store` | Port of `app/js/store`: sidecars, drafts, versions, identity. Clocks, ids and file contents are inputs. | 19 files, about 2,500 lines |
| `clonebio-host` | The file-system half of `electron/main`: atomic writes, save flows, roots and folders, drafts, sidecars, versions, conflicts, inventory, portable mode, crash host, legacy import, recents. A `Dialogs` trait lets tests script the user. | 22 files, about 4,200 lines |
| `clonebio-net` | BLAST, protein fetch, update check and staging, BAM reading. HTTP/TLS through ureq + rustls, to allow-listed hosts only. | 8 files, about 1,500 lines |
| `clonebio-cli` | `clonebio` command line (port of `bin/clonebio.js`) and the local agent server `clonebio mcp` (`docs/AGENT.md`). | 22 files, about 3,500 lines |
| `clonebio-app` | The native window: theme, icons, widgets, shell, menus, settings, help, every view, and the glue to host/store. | 112 files, about 31,800 lines |

## How correctness is checked

- **Parity with the JavaScript.** `scripts/rust-parity-gen.js` runs the JS and pins its output as gzip-compressed fixtures under `crates/clonebio-core/tests/fixtures/`; the Rust must match exactly. Results, strings, error messages, counts and positions are exact. Numbers that pass through `exp`, `ln`, `pow`, `sin`, `cos` or `log2` can differ from V8 in the last digit; those comparisons use a stated tolerance written beside each test. The project's own `test/golden` and `test/cli-golden` corpora are reused.
- **Independent oracles for new features.** Each addition beyond the JS app is checked against something other than itself: a published worked example, a format specification, a brute-force reference inside the test, or an external tool's output stored as a fixture with its source named (Biopython, Staden io_lib, pySBOL2, RNAfold 2.7.0).
- **Layout and screenshot tests** for the app; see `TESTING.md`.
- `cargo clippy --workspace --all-targets` is clean. The deliberate style exceptions (index loops that mirror the JS, NaN-aware comparisons and so on) are listed with reasons in the root `Cargo.toml` under `[workspace.lints.clippy]`.

## What is ported

- **Core:** all 92 modules of `app/js/core` (formats, readers, edit/oplog/idpatch, digest, thermo, primers, PCR, cloning, assembly, alignment, gel, traces, cell counter, gel image, figures, QR and the rest).
- **Store and host:** the modules of `app/js/store` and the file-system half of `electron/`.
- **CLI:** byte-identical to `test/cli-golden`, plus argument lines run through both the Node CLI and the Rust binary.
- **App:** map and sequence views, workbench (Cuts, Digest, Features, History), Primers, Protein, Transfer, BLAST, Cloning, Simulate Gel, Gel Image Editor, Cell Counter, Alignment, Sanger, Trace, BAM; open/save, drafts and recovery, disk-change handling, sidecars, inventory, folder pane, saved benches, update bar, menus (in-window everywhere, native menu bar on macOS), settings, help.
- **Packaging:** macOS `.app` and dmg from `scripts/package-native.sh` into `dist/` (done, unsigned). Windows script exists (`scripts/package-windows.ps1`).

## Added beyond the Electron app

Taken from the owner's request (2026-12-18) to cover the feature set seen in the pStash project. Rules: clean room, re-derived from primary sources, no invented numbers, sources recorded (`NOTICE.md`).

- **SnapGene files:** read `.dna`, `.rna`, `.prot`, `.ftrs` (feature library); write `.dna`, `.rna`, `.prot`; SnapGene history shown in the History tab.
- **More formats open and export:** Clustal, Stockholm, PHYLIP, FASTQ, GCG, ApE, Geneious, SBOL 2, SBOL 3, `.xdna`, Benchling-style zips, CSV/TSV sequence tables, gzip/BGZF.
- **Genome editing design:** CRISPR guides with CFD and MIT specificity scores, Cas13 guides, prime editing (pegRNA), Sanger ICE-style trace decomposition, amplicon NGS.
- **Assay design:** qPCR primers and probe, LAMP primer sets, RNA folding (Turner 2004 parameters).
- **Gateway cloning (BP and LR)** with att-site finding.
- **Structure viewer** (PDB, DSSP).
- **Local agent server** (`clonebio mcp`) with tools for diff, motif search, editing, TA/blunt design and the above tools.

## Known differences and limits

- Text uses embedded Inter, not the system font; glyph shapes and spacing differ by a pixel or two from the Electron app (`ui/README.md`).
- Save Map as PNG writes SVG: there is no rasteriser in core.
- Reading the old app's browser storage (Chromium LevelDB) is not possible natively; a legacy import from files exists.
- Store: `time.rs` reads ISO 8601 only, not JS's free-form date parser. CLI: some I/O error text comes from Rust, not Node.
- A `.ftrs` file cannot be saved from a document (see the note on `SAVE_FORMATS` in `formats.rs`): it is read-only.
- Data whose provenance the owner must confirm is flagged in `crates/clonebio-core/data/crispr-SOURCES.txt` (the CFD tables carry no licence statement; the PAM list was entered from memory of the papers and is labelled "check the paper" in the app).

## Not done

- **Windows:** nothing has been built or run on Windows by this project's machines. The build and packaging script are untested; the custom title bar, dialogs, recycle bin, hidden sidecar folder, DPI and file associations are unverified; there is no installer or file-association registration (`PACKAGING.md`).
- **macOS universal binary** (arm64 only today).
- **Accessibility:** egui exposes AccessKit, but no screen-reader test pass has been done.
- **Pixel comparison:** only the empty Alignment tab, digest tab and workspace were compared with the real app pixel by pixel; the rest were checked by eye.
- **Real file dialogs and the menu bar** have been driven in logic (scripted dialogs) and key tests, not exhaustively by hand.
- Recording a digest as a run in the History tab was only just wired (see `AUDIT-BUGS.md`) and has no test yet.
- **Electron end-to-end scenarios** have no Rust replacement for several behaviours; see `TESTING.md`.
- **Retiring `app/` and `electron/`** waits for the owner's acceptance.
