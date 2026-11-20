# Wave 0 specifications: trust foundations

Wave 0 makes CloneBio safe to rely on for real work: unsaved work can no longer vanish, your own files are the library and are saved safely, files read and write faithfully, numbers show their assumptions, and tests prove it. Nothing here adds a new tool, and the look of the interface stays as it is.

## Build status (12 November 2026)

Built, merged and tested on a Mac (unit tests, a real-file round trip over the owner's plasmid folder, and a real-app end-to-end suite run with `npm run e2e`):

| Spec | Built | Not built or pending |
|---|---|---|
| 01 storage | Steps 1 to 10: session safety, safe saving, device state, folders at scale, drafts and recovery, migration, IDs in files, sidecar folder, portable mode, and the cleanup of the old copy (Settings, General, after a confirmation; the recovered files are listed first) | Everything Windows-specific is unverified on a real Windows machine, including the portable exe |
| 02 formats | Steps 1 to 9 | The Wave 0 warnings now show as notes when a file opens or saves; no dialog asks DNA or protein for very short input (it is said in a note) |
| 03 tests and guardrails | Layer map, budgets, type checking, golden corpus, worked examples, property tests, fuzzing, regression corpus, name guard, CI workflows | Packaged-app smoke tests for the Windows installer and portable exe (the unpacked app is checked by `test/e2e/smoke.js`, passed on a Mac 2026-11-20, not yet run on Windows), the differential-tool job, the store-layer code moves (violations stay on the reviewed allow-list) |
| 04 Tm model | Steps 1 to 7 | Step 8 (default model change) waits for the owner's decision. The alternative salt model stays switched off until its coefficients are checked against the papers |
| 05 governance | Licence inventory and audit, SBOM, generated notices, privacy statement, link and online-search confirmations, installer image text | The optional signed update manifest (owner undecided), a security contact address, the About-window privacy text |

Known findings still marked as to-do in the tests: the Tm model is not strictly monotonic when a G or C is added at the 3′ end of some 20 to 39 base primers; the vertebrate mitochondrial genetic code, the Wallace rule and BAM bin calculation are not implemented. The update-swap test is timing-sensitive and can flake when the machine is busy.

## Decisions these specifications rely on

- **Licence:** Apache License 2.0, with a notices page (`RESPONSIBILITIES.md`) shown in the app next to the licence. Applied to the whole git history. The aim is risk and legal reduction. Contributions are covered by the licence's own section 5.
- **No code signing, ever.** A free, optional, project-signed update manifest is described in spec 05; the owner decided not to adopt it (17 November 2026): anyone must be able to build their own version from the source with no secret key, so updates rely on the release feed and the existing download check.
- **No AI assistant for now, no built-in structure viewer, no machine learning.**
- **Not an ELN or LIMS, and not hosted.** Exports are welcome.
- **Desktop only.** Users run the Mac dmg and the Windows exe (installed and portable). The browser build is a development convenience.
- **Your files are the library.** Spaces map to folders of your own `.gb` files. Nothing important lives in a hidden database or browser storage.
- **Keep the current look.** New features add to the interface in the existing style.
- **`.dna` reading stays,** read only. Writing other programs' formats is deferred.

## The specifications

| File | Covers | Main outputs |
|---|---|---|
| [01-storage-and-ids.md](01-storage-and-ids.md) | Your own files as the library; stable IDs; safe saving | Sidecar folder design, device-local state, atomic saves with changed-on-disk checks and rolling backups, drafts and crash recovery, one-time rescue of the old browser session, portable exe handling, Mac and Windows file behaviour |
| [02-format-fidelity-and-coordinates.md](02-format-fidelity-and-coordinates.md) | GenBank, EMBL, DDBJ and GFF3 round trips; complete location syntax; one coordinate module | 26 confirmed defects with reproducers, location model, `coords.js`, `location.js`, lossless or lossy statement per format |
| [03-tests-architecture-and-guardrails.md](03-tests-architecture-and-guardrails.md) | Layering (`core`, pure `store`, interface, host), type checking without a build step, performance budgets, test programme, name guard | Layer map, budgets, golden corpus plan, property and fuzz plans, packaged-app smoke tests, one licence and data inventory |
| [04-tm-model-and-thermodynamics-display.md](04-tm-model-and-thermodynamics-display.md) | One honest melting-temperature implementation | Single `thermo.js`, conditions schema, generic presets, labelled footer on every Tm |
| [05-update-security-licences-and-governance.md](05-update-security-licences-and-governance.md) | Optional signed update manifest; no-signing decision record; licence adopted record; dependency and data audit; security and privacy statement | Manifest format and key runbook, SBOM design, generated notices, draft statement text tied to the code |

Each specification has the same shape: current state with file and line references, numbered testable requirements, design, test plan, rollout in small shippable steps, risks, open questions with a recommended answer, definition of done, and effort.

## Suggested build order

Items on the same row can proceed in parallel.

1. **Stop the bleeding and add safety nets, no format change.**
   - 01 step 1: replace the silent session wipe with a visible warning, remove the `CLEAN_BUILD` wipe, make the settings and recent-files writes atomic.
   - 03 stages 1 to 3: layer map and import test, the wall-clock test fixes, the first golden corpus entries.
   - 04 step 1: the behaviour-neutral Tm wrapper with regression pins.
   - 02 steps 1 and 2: `coords.js` and `location.js` with their tests, not yet used by the readers.
   - 05 documentation steps: the single licence inventory, generated notices, the privacy statement, the installer image text.
2. **Safe saving.** 01 step 2 (atomic write, changed-on-disk check, backups, conflict and lossy-format dialogs). This is the biggest user-visible safety gain.
3. **Fidelity release.** 02 steps 3 and 4 (writers, reader fixes, edit, clip, assembly and product clipping on the new location model). Property tests and parser fuzzing from 03 join here.
4. **Folders as the library.** 01 steps 3 to 6: device-local state and roots, folders at scale, drafts and recovery, then the one-time rescue of the old browser session. Drafts and recovery must ship before or with the migration, never after.
5. **IDs in the files.** 01 step 7 waits for step 3 above, because it relies on 02's qualifier handling. Then the sidecar (step 8), portable mode and Windows hardening (step 9), and the cleanup release (step 10).
6. **Update safety (optional).** 05's signed manifest, if the owner adopts it. Independent of the rest.
7. **Tm model.** 04's later steps (conditions schema, presets, labels). The default model changes only in the last step, after the owner decides.

## Points still to align

1. **One licence and data inventory.** Specs 03 and 05 both build `licences/inventory.json` (with a `kind` field). One implementer should do both together.
2. ~~**Spec 05 section 2.4** numbers its dependency gaps differently from the table in section 9.2.~~ Done 2026-11-21: section 2.4 now uses the ids of the table in 9.2.
3. ~~**Name guard and the notices file.**~~ Done 2026-11-21: the guard is built (`npm run check:names`, allow-list in `ci/name-allow.json`) and runs clean with `NOTICE.md` in it.
4. ~~**Specs 03 and 05 and the new storage design.**~~ Done 2026-11-21: spec 03's Stage 3 already says the library is files in folders per spec 01, and spec 05's storage claim row now names the files that are built (`device-state.json`, `settings.json`, `roots.json`, drafts and recovery).

## Decisions still open for the owner

Each specification lists its own open questions with a recommended answer. The ones most likely to change the work:

1. ~~Adopt the free signed update manifest~~ Decided: no (17 November 2026); builds must not depend on a secret key.
2. Decided 2026-11-21: recommended answer. Index cache in the sidecar only if it already exists, drafts of existing files in app data, untitled drafts visible in `Documents/CloneBio/Drafts` (spec 01 Q1 to Q3).
3. Decided 2026-11-21: recommended answer. The portable exe opts in with a marker file (spec 01 Q6). Still needs a real portable build to confirm.
4. Decided 2026-11-21: recommended answer. A dirty tab always asks; clean tabs reload quietly (spec 01 Q9, Q10).
5. What to do with a primer whose 3′ end does not pair on read: keep dropping it with a visible warning (recommended) or keep it (spec 02 Q1). Decided 2026-11-21: recommended answer.
6. LOCUS date policy and very short input of unknown type (spec 02 Q3, Q4). Decided 2026-11-21: recommended answer (the very short input is still a note, not a question; see the spec).
7. Default Tm concentration convention (C/4, spec 04 Q3) and the nearest-neighbour model to 120 bases (Q6). Decided 2026-11-21: recommended answer.
8. TypeScript as a dev-only dependency and a hashed name list stored in the repo (spec 03 Q2, Q3). Decided 2026-11-21: recommended answer.

## Things to verify before building

- The portable Windows exe's data location and temporary unpacking behaviour; whether Mac privacy prompts return after an unsigned update (spec 01).
- The pUC19 cut positions, nearest-neighbour sums and the Wallace rule values used as golden numbers (spec 03).
- Every coefficient in the alternative salt model, against the primary papers (spec 04).
- Licence terms of the enzyme data source, before the next public release (spec 05).
- The Windows updater library's behaviour for differential downloads, cache reuse and pre-releases, if the manifest is adopted (spec 05).
- Whether the name `.clonebio` collides with anything, and the qualifier-name length limits in the current feature-table document (spec 01).

## Clean-room reminder

These specifications are written from published standards, papers and the repository itself. They name no other bio-software product. Keep it that way: formulas and data tables cite their published source; nothing in code, comments, commit messages, tests, help text or the interface refers to other programs.
