# Wave 0 specifications: trust foundations

Wave 0 makes CloneBio safe to rely on for real work: no user data lost to a storage change, files that read and write faithfully, numbers that show their assumptions, updates the project can vouch for, and tests that prove it. Nothing here adds a visible tool. Everything later depends on it.

CloneBio is a desktop program. The supported product is the installed Mac app, the installed Windows app and the portable Windows exe. The browser build is a development convenience only and gets no migration or fallback work.

## The specifications

| File | Covers | Main outputs |
|---|---|---|
| [01-storage-and-ids.md](01-storage-and-ids.md) | Stable IDs; a versioned, file-based library replacing browser storage | ID format, on-disk layout, storage API, one-time import with backup, Windows write safety |
| [02-format-fidelity-and-coordinates.md](02-format-fidelity-and-coordinates.md) | GenBank, EMBL, DDBJ and GFF3 round trips; complete location syntax; one coordinate module | 26 confirmed defects with reproducers, location model, `coords.js`, `location.js`, lossless or lossy statement per format |
| [03-tests-architecture-and-guardrails.md](03-tests-architecture-and-guardrails.md) | Layering rules, type checking without a build step, performance budgets, test programme, name guard | Layer map, budgets in calibration units, golden corpus plan, property and fuzz plans, packaged-app smoke tests |
| [04-tm-model-and-thermodynamics-display.md](04-tm-model-and-thermodynamics-display.md) | One honest melting-temperature implementation | Single `thermo.js`, conditions schema, generic presets, labelled footer on every Tm |
| [05-update-security-licences-and-governance.md](05-update-security-licences-and-governance.md) | Signed updates; code-signing decision; licence and dependency audit; licence FAQ; security and privacy statement | Manifest format, key management runbook, SBOM design, notices generation, draft statement text |

Each specification has the same shape: current state with file and line references, numbered testable requirements, design, test plan, rollout in small shippable steps, risks, open questions with a recommended answer, definition of done, and effort.

## Suggested build order

Dependencies run in this order. Items on the same row can proceed in parallel.

1. **Safety nets first, no behaviour change.**
   - 03 stages 1 to 3: layer map and import test, wall-clock test fixes, the first golden corpus entries.
   - 04 step 1: the behaviour-neutral Tm wrapper with regression pins.
   - 02 steps 1 and 2: `coords.js` and `location.js` with their tests, not yet used by the readers.
   - 05 documentation steps: dependency inventory, generated notices, privacy statement, licence FAQ for a lawyer.
2. **Fidelity release.**
   - 02 steps 3 and 4: writers, reader fixes, edit, clip, assembly and product clipping on the new location model. This is the first user-visible release of Wave 0 and the one that removes the origin-spanning and minus-strand bug class.
   - 03: property tests and parser fuzzing using the cases from 02.
3. **Storage release.**
   - 01 steps in order: IDs only, then the file store, then the one-time import. The ID embedding in GenBank, EMBL and GFF3 files depends on 02's qualifier handling, so it comes after step 2.
4. **Update security.**
   - 05 manifest and verification on both update paths. Independent of 01 and 02, so it can run alongside step 3 once the owner has settled the key questions.
5. **Tm model.**
   - 04 later steps (conditions schema, presets, labels). The default model changes only in the last step, after the owner decides.

## Points to settle between the specifications

These were found by reading the five specifications together.

1. **Where the storage logic lives.** Spec 01 puts it in `app/js/core/`; spec 03 defines a separate `store` layer between `core` and the interface. Recommended: a new `app/js/store/` layer that is pure (no Node, no page), with the Node-backed file access in the host layer, as spec 03 describes. Spec 01's module names move accordingly.
2. **One licence and data registry.** Spec 03 proposes a registry for data, matrices and model weights; spec 05 proposes `licences/inventory.json` for dependencies. Recommended: one file with a `kind` field (dependency, data, matrix, weights), checked by the same script.
3. **ID qualifiers versus qualifier handling.** Spec 01 stores IDs in `/clonebio_id` and `/clonebio_uid` qualifiers; spec 02 rewrites how qualifiers are read, ordered and preserved. Spec 01's embedding step must wait for spec 02 step 3.
4. **The name guard and the notices file.** Spec 03's guard scans for other products' names; the current notices file names one reference tool used during development. Spec 04 schedules removing that mention. Whether to keep a true development-time disclosure or remove it is the owner's decision; the guard's allow-list must match the answer.
5. **Conditions schema and settings storage.** Spec 04's conditions schema 2 migrates stored settings. It should use whatever settings storage exists when it ships; step 1 of spec 04 does not touch storage and can go first.

## Decisions the owner is asked to make

Each specification lists its own open questions with a recommended answer. The ones most likely to change the work:

1. Library home on disk: the hidden app-data folder (recommended) or a visible Documents folder (spec 01 Q1).
2. Whether the portable Windows exe keeps its data beside itself or in app data (spec 01 Q8). Needs a real portable build to confirm how it behaves.
3. What to do with a primer whose 3′ end does not pair on read: keep dropping it with a visible warning (recommended) or keep it (spec 02 Q1).
4. LOCUS date policy: keep the file's date and clear it on edit (recommended) or always use today (spec 02 Q3).
5. Short input of unknown type: ask the user (recommended) or default to DNA (spec 02 Q4).
6. Offline signing of the update manifest with a hardware token (recommended) or signing in CI (spec 05 Q1, Q6).
7. Whether to pay for a lawyer to read the licence FAQ and contributor certificate before the project is announced widely (spec 05 Q8).
8. Restrict external links to an allow-list, and make the BLAST confirmation explicit (spec 05 Q12, Q13).
9. Default Tm concentration convention and whether to extend the nearest-neighbour model to 120 bases (spec 04 Q3, Q6).
10. TypeScript as a dev-only dependency and a hashed name list stored in `ci/` (spec 03 Q2, Q3).

## Things to verify before building

- The portable Windows exe's data location and temporary unpacking behaviour (spec 01).
- The pUC19 cut positions, nearest-neighbour sums and the Wallace rule values used as golden numbers (spec 03).
- Every coefficient in the alternative salt model, against the primary papers (spec 04).
- Licence terms of the enzyme data source, before the next public release (spec 05).
- Prices, eligibility and policy details for code signing for an owner in Australia (spec 05).
- The Windows updater library's behaviour for differential downloads, cache reuse and pre-releases (spec 05).

## Clean-room reminder

These specifications are written from published standards, papers and the repository itself. They name no other bio-software product. Keep it that way: formulas and data tables cite their published source; nothing in code, comments, commit messages, tests, help text or the interface refers to other programs.
