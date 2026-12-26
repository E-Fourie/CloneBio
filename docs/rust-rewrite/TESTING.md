# Testing the Rust app

The Electron app's end-to-end suite (`main:test/e2e`, Electron plus a driver that clicked the real page) could only start `electron/main.js`; it was removed with the Electron app in 2.0.0 and lives in git history. This file says what covers the Rust app, and which e2e behaviours have no Rust counterpart.

## Frozen fixtures: the JavaScript oracle is history

The parity fixtures (`crates/*/tests/fixtures/parity-*.json.gz`, `crates/clonebio-net/tests/fixtures/js-*.json`, `crates/clonebio-host/tests/fixtures/js-*.txt`) and the corpora (`crates/clonebio-core/tests/corpus/{golden,cli-golden,fixtures,regress}`) are **frozen**: they hold what the Electron app's JavaScript produced, and they are the contract the Rust must keep. Nothing regenerates them. `scripts/rust-parity-gen.js` and the oracle scripts under `scripts/parity/` that made them are deleted; the Electron app's JavaScript is on `main` (tip `bd002f8`), and the generator scripts are in commit `d415f88` of the `rust-rewrite` branch (the last commit before they were removed). To regenerate a fixture on purpose, check out that commit, run the generator there, and copy the new fixture in with a note of why.

When the Electron app was removed, the tests that ran the JS beside the Rust (`differential` / `matches the js`) were handled so no test went silent: the net crate's five comparisons (updates, Mac update, the online sequence search, protein fetch, BAM) kept their cases and compare against the JS output committed as `js-*.json`; the CLI's `differential_against_node` and eight host differentials (`drafts`, `folders`, `legacy`, `portable` x2, `roots`, `savefile` x2, `sidecar`, `versions`) were **dropped** because their outputs depend on temporary paths and files the JS wrote, so they could not be frozen. The host behaviours they compared are still covered by the other tests in those files, but the byte-for-byte comparison with the JS for them is gone. Two host comparisons (`crash`, `links`) are kept, frozen.

Run everything with `cargo test --workspace --no-fail-fast`. Clippy: `cargo clippy --workspace --all-targets` (also with `--features clonebio-app/screenshots`).

## What covers the Rust app

| Layer | Where | What it proves |
|---|---|---|
| Parity with the JavaScript | `crates/clonebio-core/tests/parity*.rs`, `crates/clonebio-store/tests`, `crates/clonebio-net/tests`, `crates/clonebio-host/tests`; fixtures made once by `scripts/rust-parity-gen.js` (deleted, see above) | The Rust gives the same results, strings, errors, counts and positions as the JS (stated tolerance where `exp`, `ln`, `pow`, trig differ in the last digit) |
| Project corpora | `crates/clonebio-core/tests/golden_corpus.rs` (`tests/corpus/golden`), `crates/clonebio-cli/tests/cli_golden.rs` (`tests/corpus/cli-golden`) | Same input files, same output bytes as the JS app and CLI |
| Independent oracles (features not in the JS) | `crates/clonebio-core/tests/` (`rnafold`, `crispr`, `gateway_real`, `sbol2`, `sbol3`, `snapgene_*`, `xdna_write`, `alignments`, `structure`, `tracefiles` and more) | Checked against Biopython, Staden io_lib, pySBOL2, RNAfold 2.7.0, published worked examples or brute-force references, each named beside the test |
| Host behaviour | `crates/clonebio-host/tests` (`atomic`, `drafts`, `folders`, `identity`, `legacy`, `portable`, `savefile`, `sidecar`, `versions`, `conflicts`, `crash`, ...) | Atomic writes, drafts and recovery copies, identity stamping, sidecars, conflicts, portable mode, legacy import, with scripted dialogs and a manual clock |
| App logic through the real glue | `crates/clonebio-app/tests/app_parity.rs`, `glue.rs`, `open_real.rs` | Save writes an identifier once; copies with the same identifier are asked about; unsaved work and tab order come back; the quit question; sync conflicts; open, drop, folder pane, recent files; menu shortcuts are unique and every command runs |
| Layout checks | `crates/clonebio-app/tests/layout_checks.rs`, `dialog_fit.rs`, `dropdown_popup.rs`, `menu_popup.rs`, `input_select_width.rs`, `sidebar_sel.rs` | Run headless at real window sizes, light and dark: no two controls partly overlap, nothing interactive leaves the window, text is not truncated or clipped, controls sit where the real app puts them, dialogs measure to their content |
| View tests | `crates/clonebio-app/tests/` (`seqview*`, `workbench`, `gel*`, `cellcount`, `align_views`, `crispr_panes`, `structure_viewer`, `trace_formats`, `tools`, ...) | Each view's model and its drawn controls respond to clicks and keys |
| Glyph and stroke checks | `glyph_coverage.rs`, `ui_glyphs.rs`, `round_strokes.rs` | Every character the interface draws exists in the embedded fonts; icon strokes are round |
| Screenshot scenes | `cargo build -p clonebio-app --features screenshots`, then `target/debug/clonebio-app --screenshot out.png --view <scene> --size 1280x850 --scale 1 [--dark]`; scenes are named in `crates/clonebio-app/src/demo.rs` and the `views/*/demo.rs` files; reference pictures and notes in `docs/rust-rewrite/ui/<group>/` | A person (or an agent) can look at every screen in both themes. These are looked at, not diffed automatically, except the three scenes compared pixel by pixel to the Electron app with `scripts/ui-compare.py` |
| MCP / agent server | `crates/clonebio-cli/tests/mcp.rs`, `mcp_tools.rs`, `mcp_golden.json` | The tool list, argument handling and results of `clonebio mcp` |

## Electron e2e scenarios (removed) and their Rust status

"Logic only" means the behaviour is tested through the app's glue with scripted dialogs and a temporary data folder, not by driving a real window and real OS dialogs.

| e2e scenario | Rust coverage |
|---|---|
| `state-restart` | Logic only: `glue.rs::benches_and_open_files_come_back_after_a_restart`, `app_parity.rs::tab_order_comes_back` |
| `drafts-recovery` | Logic only: `app_parity.rs` (unsaved sequence and edits come back, quit question), `clonebio-host/tests/drafts.rs` |
| `ids-save` | Logic only: `app_parity.rs::save_writes_an_identifier_once`, `a_copy_with_the_same_identifier_is_asked_about`; `clonebio-host/tests/identity.rs`, `savefile.rs` |
| `sidecar` | Logic only: `app_parity.rs::notes_and_attachments_are_kept_beside_the_file`, `clonebio-host/tests/sidecar.rs` |
| `folder-live` | Partly: `app_parity.rs::files_changed_by_other_programs`, `open_real.rs` folder-pane tests, `clonebio-host/tests/folders.rs`. Paged listing of a very large folder is not tested through the window |
| `portable` | Host level only: `clonebio-host/tests/portable.rs`. A real portable launch of the built app is not tested |
| `digest-gel-home` | `glue.rs::show_on_gel_opens_the_gel_with_the_digest` |
| `short-input-gff3` | Format level: `clonebio-core` format tests; not through the window |
| `figures-geometry` | Figure geometry is core-level parity (`parity_figures.rs`); the map and gel drawn in the window are checked by screenshot scenes and layout checks, not by counting titled shapes |
| `history-steps`, `provenance`, `wave2-slice-a/c`, `wave3-slice-d` | Core and host logic have parity tests. The matching window flows are only partly wired: for example recording a digest as a run has no hook in the digest tab yet. No window-level test |
| `blot-total-protein`, `cell-counter-round` | Core parity (`parity_images.rs`), `cellcount.rs` view test |
| `upgrade` | `clonebio-net` update tests; the installer launch and quit-for-update have never been run natively |
| `a11y-audit` | **No Rust equivalent.** AccessKit is enabled, but no screen-reader audit has been done |

## Behaviours with no Rust equivalent yet

- Driving the real built app (window, native menu bar, OS open/save dialogs, drag from Finder). The shell is exercised headless with injected events; the real windowing layer is not.
- Accessibility: names, roles, focus order and keyboard reach as a screen reader sees them (`main:test/e2e/a11y-checks.js`).
- Anything on Windows. The Windows build has not been made or run (`PACKAGING.md`).
- Pixel comparison against the Electron app for most screens (only the empty Alignment tab, digest tab and workspace were compared).
- Restart-with-the-real-binary tests (`state-restart`, `portable`, `upgrade` as launches of the built executable).
- Performance runs (`main:scripts/run-perf.js`, `main:test/perf`).
