# Bug and visual audit of `rust-rewrite` before merging into `main`

Method: every screenshot scene (107 names; 3 guessed names fall back to the workspace scene and are not real scenes) rendered at 1280x850,
1000x700 and 1600x1000, light and dark, with `--features screenshots`; fuzzing of the file readers, the CLI and the MCP tools; save/open round
trips for every writable format; menu, palette and shortcut cross-check against `main`.

**What was actually looked at.** All 107 scenes were rendered in all six size/theme combinations without a failure. They were *looked at*
in: 1000x700 light (all), 1280x850 light (first three contact sheets plus spot checks) and 1280x850 dark (the first four sheets, scenes
align-empty … crispr-cas13). 1600x1000 (both themes), the rest of 1280 light and the rest of 1280/1000 dark were **not** inspected by eye.
The narrow size (1000x700) is where nearly all layout bugs were; 1280 and 1600 only gain room.

## Visual findings

| Scene | Size | Theme | Finding | Fixed? |
|---|---|---|---|---|
| crispr-cas13, crispr-prime | 1000x700 | both | Results list forced to >= 5 rows, ran into the picked-row detail when the dock was short (text overlap) | yes (`snap_rows_h`; tests `snap_room_tests`, `snap_tests`) |
| design-codonopt | 1000x700 | both | "Keep GC between..." row widened the card past the pane | yes (`TextInput` wraps a fixed-width box onto a new line; test `field_wrap`) |
| wb-primers-mut(-sel) | 1000x700 | both | "Target Tm" box ran off the right edge | yes (same fix) |
| bam, bam-noref | 1000x700 | both | BAM view pushed 24 px past the window edge, zoom buttons left the pane | yes (no automated test) |
| cells-empty | 1000x700 | both | Drop-zone text wider than its box | yes (no test) |
| gelimage-empty, gelimage-profile | 1000x700 | both | "Ctrl+V" overflowed the card; profile title ran under the buttons | yes (no test) |
| structure-empty | 1000x700 | both | Hint text cut at both edges of the canvas | yes (wrapped, centred; no test) |
| digest | 1000x700 | both | Table header "Met..." truncated | no (cosmetic) |
| bam variants table | 1000x700 | both | Columns squeezed ("...", "S...") | no (cosmetic) |
| design-lint linear map | all | both | Overlapping enzyme labels | no (needs label placement work) |
| maps (digest, closed, cuts) | all | both | Feature/arrow corners look sharp. The round-join code exists (`round_join_tests`) but at 1 px it is not visible; Electron looks the same. The user's "rounded arrows" request is **not resolved** | no |
| sanger, sanger-plasmid | 1000x700 | - | Harness renders them at half size; passing a doubled `--size` is right. Harness quirk, not the app | no |

## Robustness findings

| Area | Finding | Fixed? |
|---|---|---|
| `structure/cif.rs` | `t[..5]` panicked on multi-byte text (any non-ASCII mmCIF token) | yes, test `cif_tokens_with_multibyte_text_do_not_panic` |
| `structure/pdb.rs` | column slice panicked when a multi-byte char straddled a column | yes, `multibyte_text_in_fixed_columns_and_units_does_not_panic` |
| `formats.rs` EMBL `ID` line | `after[..2]` panicked on a multi-byte unit letter | yes, same test |
| All file readers | 12-round (default) fuzz clean; 250 rounds was clean before the last two fixes | `readers_survive_mangled_input` (`FUZZ_ROUNDS=n` for more) |
| MCP tools | 6118 hostile calls over 61 tools: no panic, no hang | test `mcp_fuzz` |
| CLI | hostile arguments and files, all commands: exit 0/1/2 with JSON | test `cli_fuzz` |

## Save notice

**Bug (fixed):** saving as GenBank showed "4 things could not be written exactly: GFF3 holds no header blocks..." The warnings of *every*
format were gathered, though only one is written. Now only the written format's warnings are counted (`glue/saveid.rs::not_exact_note`,
test `note_tests`). One thing per dropped block is not claimed: GFF3 gives one combined warning, so a GFF3 save says "1 thing"
(test `the_not_written_exactly_notice_counts_each_dropped_block_once_and_says_which`). Singular/plural is right.
Round trip of every writable format (both strands, join across the origin, quotes/newlines in qualifiers, long name): sequence,
topology, features and the note qualifier come back, or the writer warned (`every_writable_format_reads_back_what_it_wrote_or_said_it_could_not`).

## Menu, palette, shortcuts vs Electron

Added: File > "Record Digest as a Run"; palette entries for gel image, five cloning wizards, Find known features, Find in sequence,
New annotation / primer from selection, dock tabs. Stale shortcut hints fixed (Save is Cmd+S, sidebar Cmd+B, in palette, context menu,
shortcuts window, help text). **Still missing from the palette:** "Copy as 1/3-letter amino acids", "Copy translation", and go-to-base
(the first two are in the Edit and context menus). No test covers `record_digest`.
Not ported on purpose: "Annotations on the DNA" / "Primers on the DNA" (no-ops in Electron).

## Not done

Driving the real window (computer use needs an interactive approval that a subagent cannot get); Cmd+S/Cmd+B/Cmd+K, tabs, the open dialog and
drag-reorder were therefore **not** exercised in a live window.
