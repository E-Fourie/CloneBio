# Wave 1 / Spec 07: Rows view, SVG and PDF figures, annotation transfer, accessibility, run provenance, visual structure checks, citation and contributor documents, onboarding

Status: built on 16 November 2026, except where section 9 says otherwise. Scope: S8 (rows), S9 (vector export), S10 (annotation transfer), S17 (accessibility), F4 (run records), F12 (structure and geometry checks in the real-app suite), G5 (citation and publication plan), G8 (contributor and architecture documents), G9 (onboarding). Not in scope: G1 (the update manifest; the owner has not decided).
Baseline: Wave 0 specs 01 to 05 and Wave 1 specs 01 to 03 built. Desktop only. The look of the interface is kept; every new control uses the existing classes. Clean-room: every number below comes from a published standard or from the repository's own code, and nothing here names another program.

---

## 1. Current state (before this work)

| Concern | Where | State |
|---|---|---|
| Sequence rows | `app/js/views/sequence-view.js` | Already a virtual list: only the rows on screen are built (`paint`, `rowAt`), with feature lanes, restriction cuts, primers and amino acids under coding features. The bases per line are worked out from the window width (`computeLayers`, the `perRow` line); the person cannot set them. Nothing prints it. |
| Coding translation | `sequence-view.js` `translateFeature` | Private to the view, so nothing else could draw amino acids. |
| Map | `app/js/views/map-view.js` | SVG built in the page and measured with `getBBox`; saved only as a PNG (`toPng`, File > Save Map as PNG). |
| Gel | `app/js/views/gel-view.js`, `core/gel.js` | Canvas only; PNG, TIFF, JPEG through `Host.saveBinary`. Text in a PNG is not text. |
| Save dialog | `electron/main.js` `file:save-binary`, `EXPORT_TYPES` | png, tif, jpg, webp, csv, fa only. |
| Alignment | `core/align.js` (`pairwise`, modes global, local, overlap) | Used by the Align tab and by reads against a reference. Nothing carries annotations between sequences. |
| Colours | `core/formats.js` `TYPE_COLORS`, the colour a file stores | Pastels that fall together for the common kinds of colour blindness. |
| Keyboard | `workbench.js`: the map pane handles Delete only; the Features table (`renderFeatures`) is mouse only. | The map cannot be used without a pointer. |
| Run records | `store/sidecar.js` (`run` kind, `TOOLS`, `newRun`), `electron/main.js` `sidecar:run`, `app.js` `recordDigest` | The record type and the host call exist, and only a digest can be recorded (File > Record Digest as a Run). No PCR, wizard or assembly writes one. A record has no tool version and cannot be run again. |
| End-to-end suite | `test/e2e/` | Scenarios for state, folders, drafts, identifiers, the sidecar, portable mode and upgrade. Nothing checks what the map, gel or trace draw. |
| Citation | `CITATION.cff` | Title, version, one author, repository, licence, four keywords. No abstract, no identifier, no plan. |
| Contributor documents | none | No `CONTRIBUTING.md`, no architecture document (the layer map is only in `test/arch/layers.json` and the Wave 0 specs). |
| First run | `app/index.html` welcome section | A drop zone and one paragraph. No example, no checklist. |

---

## 2. Requirements

MUST requirements are gates for "done"; each has a test (section 6).

### Rows (S8)

- R-1 MUST: a pure model (`core/rows.js`) cuts a sequence into lines of a chosen number of bases (10 to 500; anything else is clamped; a value that is not a number gives 60). Every base appears once, in order; the last line is short.
- R-2 MUST: each line lists its annotations clipped to the line, with their column range, whether the real start and end are on this line, and a lane; an annotation keeps its lane on every line; annotations that overlap are in different lanes; an annotation over the origin of a circular sequence appears at both ends.
- R-3 MUST: each line lists the amino acids of every coding annotation, each under the middle base of its codon, in the right frame and direction (other strand, `codon_start`, joined parts).
- R-4 MUST: row tops follow the number of lanes on each row, and a binary search gives the rows needed for a scroll position (so a view builds dozens of rows for a two-million-base sequence, not thousands).
- R-5 MUST: rows group into pages of whole rows for printing.
- R-6 MUST: the Sequence view has a "Bases per line" setting (Display); empty fits the window as before; the choice is remembered on the device. A line wider than the window scrolls sideways.
- R-7 MUST: File > Print Sequence Rows puts the pages in the window for the system print dialog and removes them afterwards; a printed page shows the same lines as the saved PDF.

### Vector figures (S9)

- R-10 MUST: a figure is a list of drawing items (`core/scene.js`); `toSvg` and `toPdf` write the same figure. Text is `<text>` in SVG and a text operator in PDF; nothing is turned into outlines or pictures. SVG carries a title and a description and a `<title>` on every annotation and band; the PDF has the document title.
- R-11 MUST: the PDF is valid PDF 1.4 with a correct cross-reference table and stream lengths, uses only the standard Helvetica and Courier faces, supports several pages, transparency and rounded rectangles, and needs no library.
- R-12 MUST: `figures.mapScene` draws the circular and the linear map (ruler, annotations in lanes with direction, primers, enzyme sites, names as text); `figures.rowsPages` draws the rows on A4 pages (the font shrinks, never below 3 px, only when a line would not fit); `figures.gelScene` draws the gel (wells, bands with sizes, ladder sizes, key).
- R-13 MUST: File has Save Map as SVG, Save Map as PDF, Save Sequence Rows as SVG, Save Sequence Rows as PDF, Print Sequence Rows; the Gel tab has Save as SVG and Save as PDF. The rows as SVG is one tall page.
- R-14 MUST: no new dependency; `node scripts/licence-audit.js` still passes.
- R-15 SHOULD: characters outside the PDF's Western alphabet (for example the prime sign) are written as their plain ASCII look-alike in PDF and kept as they are in SVG.

### Annotation transfer (S10)

- R-20 MUST: `core/transfer.js` aligns a source to a target (overlap alignment, both orientations for DNA) and carries each source annotation across by the alignment.
- R-21 MUST: every annotation is reported as identical (every base lines up with the same base), mutated (all bases there, some differ or have bases added or removed inside), truncated (bases missing at an end) or lost (nothing, or under 10%, lines up), with the coverage, identity, number of differing bases and where they are (up to 25), bases added and removed inside, and the bases missing at the 5-prime and 3-prime ends counted along the annotation's own direction.
- R-22 MUST: a reverse-complement target gets the annotations on the other strand at the mirrored places.
- R-23 MUST: a coding annotation also reports whether its length still has the frame it had, whether new stop codons appeared (codon numbers), whether a start codon was lost, and how many amino acids differ. A `translation` qualifier is kept only when the annotation is identical.
- R-24 MUST: nothing is added until the person ticks and adds; the new annotations carry a note saying where they came from and what happened. Sequences too unlike each other (identity under 0.8, or more than a fifth of the aligned stretch made of gaps) are marked weak with a visible warning.
- R-25 MUST: the Features tab has a "Carry annotations from another sequence" block listing the other open DNA sequences; each result is shown with a sign and a word, not by colour.

### Accessibility (S17)

- R-30 MUST: the map pane is a labelled group that takes the arrow keys (right and down next, left and up previous, in reading order, wrapping); the move selects the annotation, scrolls the sequence to it, updates the table and is announced in words through a polite live region.
- R-31 MUST: the Features table is a grid whose rows can be focused; up, down, Home, End, Page Up and Page Down move and select; Enter and Space select; the selected row says so (`aria-selected`) and has a visible edge besides its tint.
- R-32 MUST: Display offers a colour-blind-safe set of annotation colours (the Okabe-Ito set); in it every colour stays at least 12 apart (CIE76) under simulated protan, deutan and tritan vision; text on each colour has at least 4.5 to 1 contrast. The document is never changed by the choice; figures follow it.
- R-33 MUST: nothing is told by colour alone: every annotation has its name, a direction arrow, and a sentence ("gene lacZ, bases 1,001 to 1,500, forward strand, 500 bases") as its title and in the live region; the transfer results carry a sign and a word; the checklist carries a mark and a hidden "Done" or "To do".
- R-34 SHOULD: the first-run checklist and the transfer results are readable by a screen reader (lists and a table with labelled controls).

### Run records (F4)

- R-40 MUST: `core/provenance.js` describes a run as inputs (name, kind, length, shape, SHA-256 fingerprint), settings that never contain a sequence, the tool version and the outputs (fingerprints), for these methods: `pcr`, `restriction`, `golden`, `overlap-assemble`, `overlap-primers`, `ends`, `digest`. Records fit the existing sidecar `run` record; `assembly` joins the sidecar's tool names; the others file under `pcr`, `cloning`, `digest`.
- R-41 MUST: `makeRun` computes its outputs by running the same core call the wizard used, so a record cannot say something the code does not do.
- R-42 MUST: `replay` finds each input among the open sequences by fingerprint, runs the method again and says `same`, `different`, `missing-input` (naming the missing ones) or `not-replayable`; it says when the tool version differs. No method uses a clock, a random number or the network.
- R-43 MUST: a PCR product or a wizard product that is taken forward (Open, Gel) is recorded quietly, but only for a sequence that already has an identifier and a hidden folder; the quiet call makes nothing, asks nothing and skips otherwise. A "Record run" button records on request, with the same questions as a note.
- R-44 MUST: the History tab describes a run ("PCR of tmpl, 1 result, CloneBio 0.3.0") and has "Run again and compare" for it.

### Structure checks (F12)

- R-50 MUST: the real-app suite checks, without pixel comparison: the map has one titled shape per annotation, inside its frame, at the angle of its bases and on or outside the backbone; the rows setting changes the line length; saved SVG and PDF hold the text; the gel and trace draw a sensible share of ink; the keyboard moves between annotations; the transfer block gives the results the guide states; a quiet record is skipped without a folder and an identifier, made with one, and replayed.

### Documents (G5, G8) and onboarding (G9)

- R-60 MUST: `docs/publication-plan.md` sets out the DOI, funding and software-paper plan, with what the owner has to decide, and `CITATION.cff` carries an abstract, a URL and keywords, and no identifier that does not exist yet.
- R-61 MUST: `CONTRIBUTING.md` and `docs/ARCHITECTURE.md` describe the layers, the data model, the checks, and the clean-room rules, and name no other program.
- R-62 MUST: Help has two example benches built from the repository's own small plasmid (cut and run a gel; carry annotations across), a first-run checklist on the welcome screen that ticks itself off and can be hidden, and a "Worked examples" guide topic whose numbers are checked by tests against the code.

---

## 3. Design

**Rows** (`core/rows.js`). `buildModel(doc, { perRow, group, translations, complement })` assigns lanes once for the whole sequence (`layout.assignLanes`), files every annotation part under the rows it touches, and works out the amino acids once, filing each under the row of its letter. `row(i)` clips on demand, so cost follows the rows asked for. `heights` gives the tops (a row's height is its base line plus its lanes), `windowRows` finds the visible range by binary search, and `pages` groups rows for printing. The scrolling view keeps its own drawing code (it also draws cuts and primers); it gains `setPerRow`. The model feeds print and files; it is tested against the same rules (lane stability, origin, frame).

**Figures** (`core/scene.js`, `core/figures.js`). The scene is a list of rect, line, path, circle and text items. `toSvg` is a straight translation. `toPdf` writes the content stream with one flip (`cm`) so the scene's y-down numbers are used as they are, text through a text matrix that flips back, Helvetica widths for anchoring, ExtGState entries for opacity. The map uses sectors made of cubic curves for the ring. A print is the rows pages as SVG in a div shown only under `@media print`.

**Transfer** (`core/transfer.js`). One overlap alignment each way for DNA; the better score wins. Source bases map to target bases through the gapped rows. For each annotation the bases of all parts are collected in order; coverage, matches, inner gaps and end losses give the status; the new annotation spans, for each part, its first to last mapped base. A reverse match flips strands and mirrors coordinates. Coding checks reuse `rows.codonsOf` on both sides, counting only stop codons that the source did not have.

**Palettes and keys** (`core/a11y.js`). The safe palette maps types to the eight Okabe-Ito colours; the check uses the Machado, Oliveira and Fernandes (2009) simulation matrices in linear RGB and CIE76 distance. `recolour` returns a copy for drawing. `neighbour` and `moveIndex` are the key logic, tested without a window.

**Provenance** (`core/provenance.js`, `core/sha256.js`). One `execute(method, docs, settings)` per method calling the wizard's own core function; settings point at inputs by position, so a record holds no sequence. Fingerprint is SHA-256 of `molecule|shape|LETTERS` (a plain implementation, tested against the platform's). The page records through `sidecar:run`, which gained `quiet`; the host strips a run for the page with its params and result so History can describe it and replay it against the open tabs.

**Onboarding** (`core/onboarding.js`, `core/examples.js`, `scripts/gen-examples.js`). The plasmid text is embedded from `test/golden/seq/small-circular.gb` and a test fails if the two differ. The variant is made in code (40 bases off the origin, one codon changed to another amino acid, no annotations). The checklist is six steps kept in device storage; the page marks them as things happen and never lets a failure get in the way.

**Rejected.** A PDF library (weight and a new licence to carry, for a few dozen lines of syntax). Drawing the figures from the screen's SVG (it depends on the window size and on measuring text in the page). Recording a run for every keystroke of a PCR table (spam; only a product taken forward is recorded).

---

## 4. Rollout

Core modules and tests first (rows, scene, figures, a11y, transfer, provenance, onboarding), then the page and host wiring (workbench, gel tab, cloning tab, primers pane, app, menu, `sidecar:run`), then the real-app scenarios, then the documents.

## 5. Risks

- The PDF uses the standard fonts, so characters outside Western text are replaced in PDF (R-15). A desktop PDF viewer without them is not a case: the standard faces are required of every viewer.
- Print goes through the system dialog; it is exercised on a Mac only through the page code, not through a printer. Unverified on Windows.
- The rows setting widens a line past the window; very wide lines scroll sideways.
- An old CloneBio reading a record filed under `assembly` calls it an unknown tool; the record is not changed.

## 6. Test plan

| Test file | Covers |
|---|---|
| `test/sha256.test.js` | R-40 (the fingerprint) |
| `test/scene.test.js` | R-10, R-11, R-15 |
| `test/rows.test.js` | R-1 to R-5 |
| `test/figures.test.js` | R-12 |
| `test/a11y.test.js` | R-30 to R-33 (logic) |
| `test/transfer.test.js` | R-20 to R-24 |
| `test/provenance.test.js` | R-40 to R-42 |
| `test/onboarding.test.js` | R-62 (including the numbers in the guide) |
| `test/e2e/scenarios/figures-geometry.js` | R-6, R-13, R-25, R-30, R-31, R-50 |
| `test/e2e/scenarios/provenance.js` | R-43, R-44, R-50 |
| `test/arch` | layer rules, typed files (the new core files opt in to type checking) |

## 7. Open questions for the owner

1. A DOI: the plan recommends a Zenodo record per release; this needs the owner's account and a decision on the author list and ORCID (see `docs/publication-plan.md`).
2. Whether the software paper should go to a general journal or an open-source software journal, and when (after the first public release with the figures and records).
3. Whether run records should be offered for every product automatically even when no hidden folder exists (the recommendation is no: the hidden folder is made only on an action).

## 8. Definition of done

`node --test test/`, `npm run typecheck`, `npm run check:names`, `node scripts/licence-audit.js` pass; `npm run e2e` scenarios `figures-geometry` and `provenance` pass on a Mac.

## 9. Built and not built

Built: everything in section 2.

Not built, or unverified: printing through a real printer and any Windows behaviour; the PDF has been opened with a command-line viewer on a Mac, not in every viewer; the PDF text of the prime sign; automatic recording for a sequence with no hidden folder (by design); tool-version differences between releases are reported, not reconciled. A hydropathy plot bug (a point with no value drew `NaN`) was found by the new scenario and fixed in `protein-pane.js`.
