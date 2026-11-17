# Spec W2-03: bench quantification, plates, inventory, sequencing reports, scripting and accessibility (Wave 2 slice C: B5, B10, B13, B15, B17, L9, L5, L4, Q6, Q7, Q10, A1, G7, G10)

Status: built and tested in the same change as this document (pure modules and their tests first, then the smallest interface that uses them). Target: the desktop app only. The look of the interface is unchanged: every new control reuses an existing class (`cl-grid`, `wb-table`, `wb-search`, `wb-check`, `wb-btn`, `pp`, `cc-sec`, `tv-bar`, `fd-note`, `cl-note`), and the only new tab is the Plate tool, because nothing that reads a plate exists. `views/cloning-tab.js`, the Digest and Gel tabs and the CRISPR, synthesis and domestication code are not touched (another change owns them).

Rules used throughout, as in Wave 1 and slice A: a number or table that rests on a published source names it; one written from memory and not compared with its source is marked UNVERIFIED in the data or code, in the program, and in a test that fails if something is marked verified without a source and a check date. A value is never invented silently: where a typical value is offered (a standard series, a wavelength) it is an editable template, labelled UNVERIFIED. Section 9 lists what is unverified.

## 1 Goal and non-goals

Goals. Summarise replicates honestly (asking whether they are biological or technical); write a report of a gel or blot measurement that a reviewer could follow; add viability, colony counting, confluence and size distribution to the cell counter; read a scale from a picture's own metadata or a known length; read a plate-reader or qPCR export (and refuse what it does not understand); fit a standard curve (linear, quadratic, four- and five-parameter logistic) and read concentrations off it; list a folder of the person's own sequence files with what they hold and where the tubes are; fill a simple protocol card with amounts from the open construct; edit a base call in a sequencing trace with every change recorded; summarise a read file's quality and split a barcoded run; give scripts a documented, stable, read-mostly object; check the app for accessibility; write the changelog in plain words.

Non-goals. No machine learning, no network, no hosted service (owner decisions, November 2026). Not an electronic lab notebook or a LIMS: the inventory is a view over files the person already has and writes no database. No instrument control. No mapping of long reads, no read mapping of any kind (Q8, Q9, Q11 skipped); P8, P9, P14, S11, S12 skipped. No QR codes (section 9, question 4). No vessel, kit or catalogue table is shipped as fact.

## 2 Current state (before this change), with file references

| Topic | State | Where |
|---|---|---|
| Replicates | Nothing computes a mean, SD, SEM or interval of replicates; the cell counter's `dispersion` handles counts of squares only | `app/js/core/cellstats.js` |
| Blot report | The edit log, provenance and integrity notes exist (Wave 1); the band table exports as CSV; there is no single report | `app/js/core/blot.js`, `app/js/views/gel-image-tab.js` (`b-csv`) |
| Figures | Scenes for the map, rows and gel; `toSvg` and `toPdf` | `app/js/core/figures.js`, `app/js/core/scene.js` |
| Cell counter | Count, live and dead from two colours, chamber concentration with an exact interval, dispersion; no colony or CFU arithmetic, no confluence figure, no size distribution; sizes in pixels only | `app/js/core/cellstats.js`, `app/js/core/cellcount.js`, `app/js/views/cellcount-tab.js` |
| Picture scale | None; no pixel size is read from a file | `app/js/core/gel-image.js` |
| Plates | No plate reader import, plate map or standard curve | (gap) |
| Instrument exports | None | (gap) |
| Library list | The folder pane lists files with name, length and kind from the file start; find is by name in an index; nothing lists features, notes or where a tube is kept | `app/js/folder-pane.js`, `electron/folders.js` |
| Identity in a file | `/clonebio_id` on the source feature | `app/js/core/docid.js` |
| Notes | Notes and attachments live in the hidden folder beside a file and show in the History tab | `app/js/views/workbench.js` (history tab), `electron/sidecar-host.js` |
| Trace editing | None: the trace view marks differences, trims and shows mixed peaks; base calls cannot be changed | `app/js/views/trace-view.js`, `app/js/core/trace-qc.js` |
| Read files | `readers.js` streams FASTQ (summary of counts and means only); no screen | `app/js/core/readers.js` |
| Scripting | The command line runs a fixed list of commands and prints JSON; there is no object to call from a script and nothing records its shape | `bin/clonebio.js` |
| Accessibility | Structure and colour checks for the palette; a written rule in CONTRIBUTING; no audit of the running app, no statement | `app/js/core/a11y.js`, `test/a11y.test.js` |
| Changelog | Release notes are written by hand | (gap) |

## 3 Requirements

"MUST" is a test. Each identifier appears in a test name.

### 3.1 Replicate statistics (B5), `core/repstats.js`

- **B5.1 MUST** `summarise(values)` returns n, mean, sample SD (n - 1), SEM (SD over root n), the coefficient of variation (SD over mean, null when the mean is 0) and the two-sided confidence interval of the mean from Student's t (default level 0.95). Hand check: 2, 4, 4, 4, 5, 5, 7, 9 has mean 5 and sample variance 32/7. With n of 1 the SD, SEM and interval are null and a reason is given, never zero.
- **B5.2 MUST** `tQuantile(p, df)` agrees with the closed forms for 1 degree of freedom (tan(pi (p - 1/2))) and 2 (the formula in the code) to 1e-9, and with the standard table values for 4, 10 and 30 degrees of freedom to 5 significant figures.
- **B5.3 MUST** `replicates(groups, { kind })` requires `kind` to be `biological` or `technical`; without it the result is `{ needsKind: true, prompt }` holding the plain question, and no number is returned. A group is `{ name, values }` or, for nested data, `{ name, units: [{ name, values }] }` (technical replicates inside biological ones). For nested data with `kind: 'biological'` each unit's technical values are averaged first and the statistics are over the unit means, so technical replicates are never counted as independent; the result says n is the number of units.
- **B5.4 MUST** With `kind: 'technical'` on flat data the result carries the warning that technical replicates describe the measurement, not the experiment, and that an interval from them must not be read as a biological one.
- **B5.5 MUST** Missing, non-numeric and non-finite values are counted and listed as left out, never changed to zero.
- **B5.6 MUST** `compare(a, b)` gives Welch's t statistic, its degrees of freedom (Welch-Satterthwaite) and a two-sided p computed from the t distribution; it needs at least 2 values on each side and says that it is only as independent as the replicates are. Hand check on two samples worked in the test.

### 3.2 Gel and blot report (B10), `core/benchreport.js`

- **B10.1 MUST** `build({ title, version, provenance, log, quant, calibration, normalisation, ladder, notes })` returns a report object with sections: what was measured (name, SHA-256 and size of the original, picture size), the settings (polarity, background method and parameters, size model), the edit log (each entry numbered, with its class and parameters) and the integrity findings from `blot.integrity`, the software name and version, and the table of bands. It reads no clock: any time stamp comes from the log entries given.
- **B10.2 MUST** `toText` and `toCsv` write the report; the CSV has one header row and one row per band, repeats the original's SHA-256 and background method in every row, and quotes every text field (a comma, a quote or a line break in a label does not break the file).
- **B10.3 MUST** A report with a resampling step in the log says so in the findings text; a report whose display settings are not neutral states them (the figure note of `blot.integrity`).
- **B10.4 MUST** `figures.reportScene(report)` returns a scene with every sentence and number as real text, which `scene.toSvg` and `scene.toPdf` write.

### 3.3 Cell counter additions (B13), `core/cellstats.js`

- **B13.1 MUST** `viability({ live, dead, dilution, ...chamber })` gives the share of live cells with the Wilson score interval (Wilson 1927), live and total cells per mL by `concentration` when a chamber is named (a missing input there is reported as `concentrationError` with the field, and the proportion still stands; the dilution is never assumed). Hand check: 90 live and 10 dead is 0.9 with the interval 0.8256 to 0.9448 (95%; the closed form is written in the test). A total of 0 is an error.
- **B13.2 MUST** `cfu({ colonies: [..per plate], volumePlatedMl, dilutionFactor })` gives CFU per mL as total colonies over total volume times the dilution factor, the exact Poisson interval on the total, and a note on every plate outside the usual countable range (default 30 to 300; UNVERIFIED as a general rule, it is the figure often quoted for a 90 mm dish and is an option). Hand check: plates of 40 and 60 colonies, 0.1 mL each, dilution factor 1e4 give 5.0e6 per mL. A plate with no colonies gives an upper limit and never zero.
- **B13.3 MUST** `confluence({ coveredPixels, totalPixels })` is covered over total as a percentage, refuses totals of 0 or covered above total, and its description states that it is the area of the objects found, not a segmentation of a cell layer.
- **B13.4 MUST** `sizeDistribution(diametersPx, { umPerPixel, binWidth })` returns n, mean, median, SD, the smallest and largest, and histogram bins (half open, first bin starting at 0) whose counts add up to n; sizes are in micrometres only when `umPerPixel` is given and in pixels otherwise (and say which).
- **B13.5 MUST** Each method carries a citation string in `C.METHODS` (Wilson 1927; Garwood 1951; the countable-range convention marked UNVERIFIED), and the screen shows them under the result.

### 3.4 Image scale and ROIs (B15), `core/imagecal.js`

- **B15.1 MUST** `readCalibration(bytes)` finds a pixel size in a PNG (`pHYs`, metres), a TIFF (`XResolution`, `YResolution`, `ResolutionUnit`; inch or centimetre; either byte order) or a JPEG (JFIF density with units), and returns `{ source, pixelsPerUnit, umPerPixel }`. Hand check: 2835 pixels per metre is 352.7 micrometres per pixel; 300 per inch is 84.667. An unknown unit (or "no unit", aspect ratio only) gives `null` with the reason; nothing is guessed. A truncated file gives `null`, never an exception.
- **B15.2 MUST** `fromKnownLength(pixels, length, unit)` gives micrometres per pixel (units nm, um, mm, cm, m) and refuses a non-positive pixel count or length.
- **B15.3 MUST** `scaleBar(umPerPixel, maxWidthPx)` picks the longest 1, 2 or 5 times a power of ten (in micrometres) whose width is not over `maxWidthPx` and labels it in nm, um or mm. Hand check: at 0.5 um per pixel and 100 pixels the bar is 50 um long (100 pixels exactly).
- **B15.4 MUST** `zProject(stack, mode)` for `max`, `mean` and `sum` over equal-size planes, refusing unequal planes; the input is not changed. `roiStats(raw, w, h, rois)` gives the area in pixels, the mean, the sum and the minimum and maximum of rectangle and ellipse regions inside the picture (a region partly outside is clipped and said so; fully outside is an error). Hand-checked on a small picture.

### 3.5 Plates and curves (B17), `core/plate.js`, `core/curves.js`, `core/assays.js`

- **B17.1 MUST** Plate geometry for 96 (8 by 12) and 384 (16 by 24) wells: `wellName(row, col, fmt)`, `parseWell('B7')`, `range('A1:B3')`, `wells(fmt)` in row order; a well outside the plate is an error.
- **B17.2 MUST** A plate map assigns each well a role (`blank`, `standard`, `sample`, `control`, `empty`), a sample name and an optional concentration; `mapToCsv` and `mapFromCsv` round-trip it; replicates are the wells with the same sample name and role.
- **B17.3 MUST** `curves.fit(model, points)` for `linear`, `quadratic`, `4pl` and `5pl` returns the parameters, the residual sum of squares, R squared and the model's form as text. The logistic forms are `y = d + (a - d) / (1 + (x / c)^b)` (four-parameter) and `y = d + (a - d) / (1 + (x / c)^b)^g` (five-parameter; Gottschalk and Dunn 2005 asymmetry parameter g). Data made exactly from known parameters is recovered to 1e-6 (relative) for the linear, quadratic and four-parameter models and the five-parameter model's fitted curve reproduces the points to 1e-6; fewer points than parameters plus one is an error saying so; points with a non-positive x are left out of the logistic fits and listed.
- **B17.4 MUST** `curves.inverse(fit, y)` gives the x that reads y, `outside: true` when y lies beyond the standards' signal range or beyond the logistic asymptotes (then no number is returned for the asymptote case), and for the quadratic the root inside the standards' range or an error when there is none. Hand check: four-parameter with a 0, d 2, c 10, b 1 gives y 1 at x 10, and the inverse of 1 is 10.
- **B17.5 MUST** `curves.quantify({ model, standards, samples, blank })` subtracts the blank (the mean of the blank wells, stated), fits, and returns for each sample its concentration, a flag when it lies outside the standards, the replicate mean and SD (through `repstats`), and the dilution-corrected value when a dilution is given.
- **B17.6 MUST** Assay templates (ELISA, Bradford, BCA) are editable generic starting points: each lists a model, a standard series, a wavelength, a replicate count and a `status` of `UNVERIFIED` (a test fails if any is `verified` without a `source` and `checked` date). Their text says that the series and wavelength are typical and must be replaced by the values on the kit's own sheet.

### 3.6 Imports of instrument exports (L9), `core/plate.js`

- **L9.1 MUST** `parsePlateText(text)` reads a plate-reader export as a grid (a header row of column numbers, a row letter then values) or as a list (a header row naming a well column and a value column; the synonym table is in the code); delimiters tab, comma or semicolon (a semicolon file may use a decimal comma); lines before the header are kept as `preamble`. Over-range markers and empty cells become `null` and are listed in `flags` by well. Unknown layout or unknown headers throw an error with a `code` and (where there is one) the 1-based `line`, listing the headers it found and the ones it accepts; it never guesses and never throws a `TypeError`.
- **L9.2 MUST** `parseQpcrText(text)` reads a table of wells with a quantification-cycle column (synonyms `Cq`, `Ct`, `Cp`, with or without a following `Mean`), a sample column and a target column when present; "Undetermined" and its relatives are `null` with `undetermined: true`, never 0 or 40; an unknown header row throws as above. `qpcrGroups(rows)` groups by sample and target and summarises with `repstats`; a group with an undetermined replicate says how many were undetermined.
- **L9.3 MUST** Both parsers refuse input over a size limit (default 5 million characters), a zero byte, and a line over 100,000 characters, and are fuzzed with random text (no exception other than the documented error).

### 3.7 Inventory over the person's own files (L5), `core/inventory.js`

- **L5.1 MUST** `entry(doc, meta)` returns name, file, length, molecule, topology, identifier, a count of each feature type, the feature names, the notes (definition and comment), and the location text kept in the file as `/clonebio_location` on the source feature (nothing when absent).
- **L5.2 MUST** `filter(entries, { text, feature, location })` matches the text against name, notes, feature names and location, case-insensitive and whole input trimmed; `feature` matches a type or a name; an empty query returns every entry; the input list is not changed.
- **L5.3 MUST** `toCsv(entries)` quotes every text field and neutralises a leading `=`, `+`, `-` or `@` so a spreadsheet does not run it.
- **L5.4 MUST** The inventory dialog is built from the existing folder listing and reads each file once; it keeps nothing on disk, says how many files it could not read, and caps the scan (default 3,000 files, stated on the screen). It shows the location but does not edit it: the location is set with the feature editor on the source feature, so it stays in the file.

### 3.8 Protocol cards and linked notes (L4), `core/protocol.js`

- **L4.1 MUST** A card is `{ id, title, steps, status: 'UNVERIFIED' }` with text containing `{name}`-style fields; `render(card, context)` replaces each field from the construct (`name`, `bp`, `ng_per_pmol`, and fields the card declares as inputs such as `pmol` or `ng`) and throws naming a field that has no value; a field is never filled with a default.
- **L4.2 MUST** Amounts follow `calc.dsDnaNg` (650 g/mol per base pair, stated as an approximation): 3,000 bp at 650 g/mol per bp is 1,950,000 g/mol, so 1 pmol is 1,950 ng (a test). The digest card lists the enzymes the user chose and the sizes of the fragments from `digest`, computed from the live sequence.
- **L4.3 MUST** Cards carry the line "Generic starting point: set times, temperatures and volumes from your own enzyme or kit sheet" and every unit stated in the card is typed in the template, with the template's status UNVERIFIED.
- **L4.4 MUST** In the History tab a card is chosen, its inputs entered, shown as text, and added as a note to the file through the existing notes call (so it stays beside the file, linked by the identifier) or copied; nothing else is stored.

### 3.9 Trace editing with a change log (Q6), `core/trace-qc.js`

- **Q6.1 MUST** `traceqc.createEditor(trace)` never changes the trace it was given. `set(index, base, reason, at)` (A, C, G, T or N), `remove(index, reason, at)` and `insert(index, base, reason, at)` change the working calls only; each returns the log entry (numbered from 1, operation, position, old and new base, quality before, the reason, the injected time stamp). The log is append-only through the API (entries are frozen; there is no way to remove one).
- **Q6.2 MUST** An edited base gets quality 0 in the working copy and is marked edited; an inserted base is placed halfway between its neighbours' scan positions; the other three channels are not touched, so the picture of the peaks is unchanged and an edit never claims a peak that is not there.
- **Q6.3 MUST** `undo()` removes the last change from the working calls and appends an `undo` entry (the history stays complete); `original()` is the calls as read; `diff()` lists the positions where the working calls differ; `logText()` writes the log as plain text with the original's length and the number of changes.
- **Q6.4 MUST** In the trace view a selected base can be changed with A, C, G, T or N (Delete removes it, Insert before it with a shifted letter key is not offered; an Insert button is), the changed bases are marked on the read, a change log table lists every change with an Undo button, and "Open all bases as a sequence" uses the working calls.

### 3.10 FASTQ summary and barcode report (Q7, Q10), `core/fastqreport.js`, `workers/fastq-worker.js`

- **Q7.1 MUST** `summarise(text)` streams the reads (through `readers.fastqRecords`) and returns the number of reads and bases, the length histogram (log-spaced bins, counts add to reads), the mean quality at each position (up to 500 positions, then the rest pooled and said so), the share of bases at or above Q20 and Q30, the mean read quality, the GC share and the number of reads that are all N; its memory does not grow with the number of reads (a test streams 100,000 generated reads through a generator). A malformed file throws the reader's error with its line.
- **Q7.2 MUST** The work runs in a worker (`app/js/workers/fastq-worker.js`) in chunks so the window stays responsive; the worker calls the same module and returns the same object (a test runs the worker's message function directly).
- **Q10.1 MUST** `barcodeReport(text, barcodes, { maxMismatch, where })` assigns each read to the barcode whose sequence is at its start (`where: 'start'`, default) or end, allowing up to `maxMismatch` substitutions (default 1); a read whose best barcode is tied with another within the allowance is counted as ambiguous, one with no barcode as unassigned. It returns per barcode the reads, bases, mean length and mean quality, plus ambiguous and unassigned counts that add up with the barcodes to the total. Barcodes must be unique A, C, G, T strings of equal length 4 or more, and two barcodes closer than twice the allowance are accepted with a warning (reads between them are counted as ambiguous).
- **Q10.2 MUST** The report exports as CSV with quoted fields. The Sanger tab gets one section for "Read file quality (FASTQ)", with a file box, the summary table, a barcode box (one `name,sequence` per line) and the report; nothing is mapped and nothing is called.

### 3.11 Scripting API (A1), `core/scripting.js`, `bin/clonebio.js`, `docs/SCRIPTING.md`

- **A1.1 MUST** `scripting.create(io)` returns one frozen object `clonebio` with `version`, `apiVersion` (1) and namespaces `parse`, `dna`, `digest`, `thermo`, `stats`, `plate`, `curves`, `image`, `reads`, `inventory`, each of read-mostly functions (they return new values and change nothing they were given; none writes a file). The command line exports it as `api` (and `node bin/clonebio.js api` prints its surface as JSON).
- **A1.2 MUST** A snapshot test (`test/scripting-surface.snapshot.json`) lists every namespace and function name with its declared length; adding, removing or renaming one fails the test until the snapshot and the apiVersion note are updated on purpose (`UPDATE_SURFACE=1`).
- **A1.3 MUST** Every function listed has a section in `docs/SCRIPTING.md` (a test reads the file), and the document says what is stable, what is read-only, and how errors look (an `Error` with a `code`).
- **A1.4 MUST** The returned object and its namespaces are frozen; calling a function with the wrong kind of argument throws an `Error` with a `code` (never a bare `TypeError` from inside).

### 3.12 Accessibility audit and statement (G7), `test/e2e/scenarios/a11y-audit.js`, `docs/ACCESSIBILITY.md`

- **G7.1 MUST** `docs/ACCESSIBILITY.md` holds the checklist (each item with how it is checked: automatic, by hand, or not yet), an honest statement of what is known to work and what is not (including that a screen reader has not been used on this version, and that the contrast of every colour pair has not been measured against a standard beyond the checks in `a11y.js`), and a way to report a problem.
- **G7.2 MUST** The real-app scenario opens every tool in turn (a sequence with its dock tabs, Simulate Gel, Cell Counter, Gel Image Editor, Alignment, Cloning, Sanger, Plate, Settings, the User Guide and the keyboard shortcuts) and checks in the page: every button, link and form control has an accessible name (text, `aria-label`, `aria-labelledby`, a `<label>`, or `title` as a last resort); every image and canvas that carries information has a label; every dialog has a role and a name and takes focus when it opens; tab lists use the tab roles and `aria-selected`; no element with a positive `tabindex`; ids are unique; live results use `aria-live`; the page has a language. The scenario prints a count of findings per tool and fails on any that is not on the reviewed list in the scenario, so the list can only shrink.
- **G7.3 MUST** A unit test checks the statement exists, names every item the scenario checks, and does not claim conformance to a standard (the word "conforms" is absent; it says what was and was not tested).

### 3.13 Plain-language changelog and release notes (G10), `CHANGELOG.md`, `scripts/release-notes.js`

- **G10.1 MUST** `CHANGELOG.md` has one section per released version (newest first) headed `## Version x.y.z (date)` with items under "New", "Better" and "Fixed" in plain words (no commit hashes, no names of other programs); an `Unreleased` section may come first.
- **G10.2 MUST** `scripts/release-notes.js <version>` prints the notes for that version as plain text (headings, bullets, a download reminder line) and exits 1 with a message for an unknown version; `parse(text)` is exported and tested on a sample and on the real file (the current `package.json` version has a section or Unreleased exists).

## 4 Design

New pure modules in `app/js/core` (UMD, `// @ts-check` where they pass, no clock, no network, no DOM): `repstats.js`, `benchreport.js`, `imagecal.js`, `curves.js`, `assays.js`, `plate.js`, `inventory.js`, `protocol.js`, `fastqreport.js`, `scripting.js`. Extended: `cellstats.js` (B13), `trace-qc.js` (Q6), `figures.js` (`reportScene`). Worker: `app/js/workers/fastq-worker.js`. Interface: `views/plate-tab.js` (the Plate tool: import, plate map, standard curve, replicates; a sidebar button and the command palette entry), `views/inventory-dialog.js` (opened from a button in the folder pane's footer), a "More results" section in `views/cellcount-tab.js`, a "Report" button in the Gel Image Editor's export row, protocol card section in the History tab (`views/workbench.js`), the change log and keys in `views/trace-view.js`, the FASTQ section in `views/sanger-tab.js`. Layer map unchanged. Scripts are listed in `app/index.html` after the modules they read.

Plate and curve maths stay in plain JavaScript: the logistic fits use Levenberg and Marquardt damped least squares with a numeric Jacobian from several starting points, and the best residual wins; if no start converges the fit says so and returns no parameters.

## 5 Test plan

`test/repstats.test.js`, `test/benchreport.test.js`, `test/cellstats-wave2.test.js`, `test/imagecal.test.js`, `test/curves.test.js`, `test/plate.test.js` (geometry, maps, both parsers, a seeded fuzz of the parsers and the assay templates), `test/inventory-protocol.test.js`, `test/traceedit.test.js`, `test/fastqreport.test.js`, `test/scripting.test.js` (with `test/scripting-surface.snapshot.json`), `test/release-notes.test.js`, `test/wave2-slice-c-docs.test.js` (this document, the accessibility statement, the unverified rule and the inventory host). Every expected number has its derivation beside it. The real-app scenario `test/e2e/scenarios/wave2-slice-c.js` opens the inventory dialog on a small folder (location read from a file, filter, CSV, no hidden folder, no byte changed), a protocol card in the History tab, the Plate tool (a grid, a template, a fitted curve and a concentration read off it, the biological-or-technical question, a refused file), the trace view's editor and change log, a FASTQ file and barcodes in the Sanger tab, and the cell counter's viability and colony sections; `test/e2e/scenarios/a11y-audit.js` is the accessibility run.

## 6 Verification status of tables and constants

| Item | Status |
|---|---|
| Student t quantiles, Welch test, Wilson interval, Garwood interval, four- and five-parameter logistic forms | Standard formulas worked by hand or against closed forms in tests; the papers were not re-read |
| Countable colony range 30 to 300 | UNVERIFIED (a convention quoted from memory; an option) |
| ELISA, Bradford and BCA templates (standard series, wavelengths, replicate counts) | UNVERIFIED (typical values from memory, editable; the kit's own sheet rules) |
| Protocol card amounts and times | UNVERIFIED generic starting points; the 650 g/mol per base pair is the existing `calc` approximation |
| Header synonyms for plate and qPCR exports | Written from the general shape of such files, not compared with any instrument's own export; unknown headers fail loudly |
| Mean-quality bins, Q20 and Q30 | Definitions (Phred, Ewing and Green 1998) |
| JFIF, TIFF and PNG resolution fields | Read from the published format descriptions (PNG specification `pHYs`; TIFF 6.0 tags 282, 283, 296; JFIF 1.02 density units); not checked against files from real microscopes |

## 7 Rollout

One change. The only stored thing is the optional `/clonebio_location` qualifier on the source feature, which older versions keep as an unknown qualifier (Wave 0 spec 02 round-trips unknown qualifiers) and the notes added by the protocol card (ordinary notes). Nothing else is written by this change.

## 8 Risks

- A fitted curve looks authoritative; the Plate tool shows the form, the R squared, the standards used and which samples are outside them.
- The replicate prompt adds a click; it prevents the commonest misuse of replicates.
- Instrument exports vary; the parsers refuse what they do not know, so the risk is a refusal, not a wrong number.
- The inventory reads many files; it is capped and says so.

## 9 Open questions for the owner

1. Compare the three assay templates, the colony range and the protocol card volumes with the sheets the lab actually uses, then mark them verified (or replace them).
2. Which plate-reader and qPCR export layouts matter most? Send a small example of each (no data needed) so the header table is checked against real files.
3. Location of a tube: kept in the file as `/clonebio_location` on the source feature (done). Should a per-folder CSV of locations be read as well? Not built.
4. QR labels: not built. A correct encoder needs Reed-Solomon coding, mask scoring and format words, and there is no independent decoder here to check the output against known vectors; a wrong code would print a label that does not scan. Recommended: add it with a decoder-backed test later.
5. Accessibility: a screen-reader pass on a real Mac (VoiceOver) and Windows (Narrator) is needed before the statement can say more.
6. Should the scripting object also be offered inside the app (a console)? Recommended no: keep it a command-line and Node object.

## 10 Definition of done

Every MUST above has a passing test; `node --test test/`, `npm run typecheck`, `npm run check:names`, `node scripts/licence-audit.js` and `npm run e2e` pass; behaviour from earlier waves is unchanged.
