# Spec W1-06: Blots, size calibration, ladders, the cell counter and unit-aware calculators (Wave 1, B1 + B2 + B3 + B4 + B6 + B7 + B11 + B12 + B20)

Status: built in the same change as this document, as pure core modules with tests first and then small additions to the two existing tabs. Target: the desktop app only (Mac dmg, Windows installer and portable exe). The look of the interface is unchanged: every new control is an existing control type (a select, a number box, a note line, a small table) placed in an existing card.

Nothing here needs the network. Nothing here adds a file format. The numbers a person publishes from a blot or a cell count are the point of this spec, so the rule throughout is: the program states what it did, never silently improves a number, and says plainly when a number is outside what the method supports.

## 1 Goal and non-goals

Goals.
1. **B1 integrity.** The original picture is kept exactly and identified by its SHA-256. Every change is written to an edit log. Quantification reads the raw pixel values only; the black point, white point, gamma and invert that change what the screen shows never reach a measurement. Edits that would make a measurement dishonest are refused.
2. **B2 saturation and linear range.** A band that sits on saturated pixels, or outside the range where signal follows load, is flagged next to its number.
3. **B3 background.** The background method is a choice, is recorded with the result, and a table shows how much the answer moves when the method moves.
4. **B4 normalisation.** Normalise to a loading control or to total protein, give relative quantities against a reference lane, and carry a calibrator lane across blots.
5. **B6 size calibration.** Choose log-linear, piecewise or polynomial; see the residuals; be told when a band is outside the markers.
6. **B7 ladders.** A ladder library with a source field, help to decide which ladder band is which, and no invented numbers.
7. **B11 counting statistics.** An exact Poisson interval on a count, the chamber's counting rules, required depth and dilution, and a flag when counts across squares scatter more than counting alone explains.
8. **B12 validation.** A harness that scores the cell counter on pictures made from scratch and checks the chamber arithmetic against a second, independent route.
9. **B20 calculators.** Unit-aware dilution, mass and mole conversions, and a seeding and passaging planner.

Non-goals. No change to how lanes and bands are found. No automatic choice of "the right" background. No claim that a blot is quantitative: the tool flags, the scientist decides. No datasets are downloaded and none ship. No machine learning. Not an electronic lab notebook: the edit log is a plain list kept with the tab and exported with the table.

## 2 Current state (before this change), with file references

| Topic | State | Where |
|---|---|---|
| Gel and blot picture editor | Levels, orientation, crop, lane and band finding, labels, CSV | `app/js/views/gel-image-tab.js`, `app/js/core/gel-image.js` |
| What quantification reads | `gray()` builds a grey picture from the stored pixels (`S.img.data`); display levels are applied only when drawing (`disp`) and when exporting "as shown". So measurement already reads stored pixels, but nothing says so, nothing stops a later change doing otherwise, and a straighten or crop replaces the stored pixels with no record | `gel-image-tab.js` (`gray`, `getProf`, `recomputeBand`), `gel-image.js` (`laneProfile`, `prepProfile`, `bandStats`) |
| Original picture | `S.orig` keeps the decoded first state in memory for "Revert image". No hash, no log, lost on close | `gel-image-tab.js` (`replaceImage`, revert handler) |
| Edit history | Undo stack of whole states; not shown, not exported | `gel-image-tab.js` (`pushUndo`) |
| Saturation | A "show saturated" toggle on the display (`S.showSat`); no number, no flag in the table | `gel-image-tab.js` |
| Background | One method: a rolling-ball style baseline per lane profile (`A.baseline`, window set by "Background window"); on or off | `gel-image.js` (`baseline`, `prepProfile`) |
| Normalisation | None. Table has Lane, #, Rf, Size, % lane, Int. density | `gel-image-tab.js` (`renderBandTable`) |
| Size calibration | One method: log-linear between neighbouring markers, ends extended and flagged "outside" (`A.sizeFromMarkers`), shown with a wave sign. No residuals (interpolation fits its markers exactly) | `gel-image.js` (line ~690), `gel-image-tab.js` (`calMarkers`, `sizeText`) |
| Ladders | DNA lists in `core/gel.js` (`LADDERS`), protein lists in `gel-image.js` (`PROTEIN_LADDERS`), "Custom sizes". Matching is from the top, band for band. The protein comment says "check them against the sheet for your lot" but nothing is marked in data | `gel.js`, `gel-image.js` |
| Cell count result | Count; chamber table (`CHAMBERS`) with volume per square in microlitres; squares, dilution (default 1) and suspension volume; cells per mL | `app/js/views/cellcount-tab.js` (lines 23 to 28, 296 to 310, 453 to 460) |
| Counting uncertainty | None | (gap) |
| Counter validation | Tests build pictures from seeded noise and compare counts (`test/cellcount.test.js`, `test/cellcount-hard.test.js`); no shared harness, no precision and recall, no independent arithmetic check | `test/` |
| Calculators | None | (gap) |
| Hashing in the renderer | Only the host uses `crypto`; core code has no hash | `app/js/store/versions.js`, `sidecar.js` |

## 3 Requirements

"MUST" is a test. "SHOULD" is explained where it is not tested. Each ID appears in a test name.

### 3.1 B1 original and edit log

- **R-B1.1 MUST** `hash.sha256Hex(bytes)` equals the standard SHA-256 (checked against the published test vectors for "", "abc" and the two-block message, and against `node:crypto` on random data).
- **R-B1.2 MUST** `blot.provenance(bytes, meta)` records name, byte length, SHA-256, width, height, bit depth and channel count of the file as opened; `blot.verifyOriginal(prov, bytes)` is true only for the identical bytes.
- **R-B1.3 MUST** The edit log is append-only: entries are numbered from 1, cannot be changed or removed through the API, and hold the operation, its parameters, the class of the operation and an injected time stamp (the module reads no clock).
- **R-B1.4 MUST** Operations are classed `display` (black, white, gamma, invert, zoom, colour map: change nothing measured), `geometry` (crop, rotate by 90 degrees, flip: move pixels without changing a value), `resample` (straighten by a non-right angle, resize: new values are computed, flagged), `analysis` (find lanes, find bands, move a lane or band, choose background, normalise: these change what is measured, never a pixel) and `forbidden` (clone, erase, paint, local brightness, local contrast, blur or sharpen, selective edit of a region, any edit to a measured region). Appending a `forbidden` or unknown operation throws, and says why.
- **R-B1.5 MUST** `blot.quantify` never accepts display parameters: passing `black`, `white`, `gamma` or `invert` is refused with an error naming the key; the function reads the raw typed array given to it and writes nothing to it (the array is bit-identical afterwards).
- **R-B1.6 MUST** `blot.integrity(log)` returns plain findings: how many `resample` steps there were (and that values changed), that display changes are not in the numbers, and a figure note stating the display settings so a published picture can be described honestly. Nonlinear display (gamma other than 1) is named as such.
- **R-B1.7 MUST** A measurement result carries the original's SHA-256, the log length at the time, the background method and its parameters.

### 3.2 B2 saturation and linear range

- **R-B2.1 MUST** `blot.saturation(raw, rect, opts)` reports the number and fraction of pixels in the rectangle at the top of the data range. The range is the bit depth given, or, when none is given, 255 for data that never exceeds 255 and 65535 otherwise. `saturated` is true when the fraction is at least 0.5 per cent of the rectangle (default, an option).
- **R-B2.2 MUST** A band on saturated pixels is flagged `saturated`; a result also carries `nearSaturation` when the brightest pixel is within 5 per cent of the top of the range.
- **R-B2.3 MUST** For polarity `dark` (dark bands on a light field) saturation is at the bottom of the range, and the function says which end it looked at.
- **R-B2.4 MUST** `blot.linearRange(points, opts)` takes dilution points `{ load, signal }`, finds the widest run of consecutive loads, from the low end or anywhere, in which a straight line through the points leaves no point further than the tolerance (default 15 per cent) from the fitted value, with at least three points, and returns `{ lo, hi, slope, intercept, r2, points, outside }`. Fewer than three usable points returns `null` with a reason.
- **R-B2.5 MUST** `blot.flagBands(results, range)` marks each result `belowRange`, `aboveRange` or `inRange` by its signal against the signal range of the linear stretch.

### 3.3 B3 background

- **R-B3.1 MUST** Background methods: `none`, `constant` (a number given), `ring-median` (the median of the pixels in a frame of given width round the band, other bands excluded), `lane-percentile` (a percentile, default 10, of the lane strip outside every band), `edge-line` (the means of a strip just above and just below the band, joined by a straight line down the band). Each is exact on the worked examples in the tests.
- **R-B3.2 MUST** `blot.quantify` returns raw sum, net sum (raw minus background per pixel), pixel count, mean background, whether any net pixel was negative (counted, never clamped away silently), and the method with its parameters.
- **R-B3.3 MUST** `blot.sensitivity(raw, w, h, rect, ctx, methods)` returns one row per method with the net signal, its ratio to the median of the rows, and a `spread` (largest over smallest, minus one); `unstable` is true when spread exceeds 10 per cent (an option).
- **R-B3.4 MUST** Every result that used a method other than `none` says so in `method`; the CSV and table notes name it.

### 3.4 B4 normalisation

- **R-B4.1 MUST** `blot.normalise(lanes, opts)` takes `{ id, target, control }` per lane, divides each target by its control (loading control or total protein), and returns `{ id, normalised, relative }`, where `relative` is against the reference lane (the first lane, or the one named), whose relative value is exactly 1.
- **R-B4.2 MUST** A control of zero or less, or missing, gives no number and a reason; it is never replaced by 1.
- **R-B4.3 MUST** The control is checked: when the control lanes vary by more than a set coefficient of variation (default 30 per cent) a warning is returned; a control that is flagged saturated or outside its range (supplied by the caller) is a warning on that lane.
- **R-B4.4 MUST** `blot.calibrate(blots, opts)` rescales the values of every blot so that the calibrator lane has the same value on each: the factor for a blot is the first blot's calibrator value divided by that blot's, and the factor is returned. A blot with no calibrator value, or a zero one, is left out with a reason.
- **R-B4.5 SHOULD** Total protein is the stain measured in the whole lane on a second picture; the interface also offers the whole-lane signal of the picture open, and says that this is only as good as the stain.

### 3.5 B6 size calibration

- **R-B6.1 MUST** `sizecal.fit(markers, model, opts)` supports `loglinear` (one straight line of log size against position, least squares), `piecewise` (straight line of log size between neighbouring markers, the current behaviour) and `polynomial` (degree 2 or 3 in position, least squares on log size).
- **R-B6.2 MUST** A model needs enough markers: `loglinear` 2, `piecewise` 2, `polynomial` degree plus 2 (so a fit is never exact by construction). Fewer returns `{ error }`.
- **R-B6.3 MUST** A fit returns `predict(positions)`, the markers' residuals (fitted size over true size minus one, per cent) with the root-mean-square, and leave-one-out residuals (the marker dropped, predicted from the rest) so an interpolating model's zero residuals are not mistaken for accuracy.
- **R-B6.4 MUST** A prediction outside the first and last marker positions has `outside: true`; a polynomial that turns round inside the marker range (not monotonic) returns the warning `not-monotonic`, and positions beyond the turning point are `outside`.
- **R-B6.5 MUST** The piecewise model gives the same sizes as the existing `gelimage.sizeFromMarkers` on a shared worked example.
- **R-B6.6 MUST** Known-answer: markers generated exactly from a straight line in log size give residuals of zero (to 1e-9) under loglinear and under piecewise.

### 3.6 B7 ladders and band identification

- **R-B7.1 MUST** Every library entry has `id`, `name`, `unit`, `sizes`, `verified`, `source`. An entry with `verified: true` and no non-empty `source` fails the test. Every built-in entry is `verified: false` unless a source is recorded.
- **R-B7.2 MUST** `ladders.fromUser(name, text, unit)` makes an entry from typed sizes, sorted largest first, `verified: false`, `source: 'entered by the user'`; a nonsense entry (fewer than two positive numbers, duplicates) is refused.
- **R-B7.3 MUST** `ladders.assign(positions, sizes, opts)` proposes which ladder sizes the observed marker positions are: when the counts match it is band for band; when more ladder sizes than bands, the order-preserving choice with the straightest log-size against position line (lowest residual) wins, and the best three are returned with their rms residual. `ambiguous` is true when the runner-up's residual is less than twice the best's.
- **R-B7.4 MUST** `ladders.nearest(size, sizes)` returns the nearest ladder size and the per cent difference, for naming a band.
- **R-B7.5 MUST** Positions and sizes are checked for order: a ladder runs larger at the top, so size must fall as position rises; an assignment that does not is refused.

### 3.7 B11 counting statistics

- **R-B11.1 MUST** `cellstats.poissonInterval(k, level)` is the exact (Garwood, 1936) two-sided interval for the mean of a Poisson count, found by solving the Poisson tail equations, not by a normal approximation. `k = 0` gives lower 0 and upper -ln(alpha/2). `k = 1` at 95 per cent gives 0.025318 and 5.5716 (closed forms in the tests). The tail probabilities at the returned limits equal alpha/2 to 1e-9.
- **R-B11.2 MUST** `cellstats.concentration(input)` requires `count`, `squares`, `dilution` and the chamber's `depthMm`; a chamber with a built-in depth supplies it, a custom chamber must have it entered. Missing or non-positive values give `{ error }` naming the field; a dilution of 1 must be entered, it is never assumed.
- **R-B11.3 MUST** Concentration is count over (squares times square area times depth) times dilution, in cells per mL, with the interval scaled the same way (the dilution error and pipetting error are not included, and the result says so).
- **R-B11.4 MUST** Chamber rules (square sizes, depth, boundary rule, as set by the owner on 2026-11-18: a cell on a line counts when more than 25% of it lies inside the square) are data in the module, each stated for the chamber, and `chambers` is the one list the interface reads.
- **R-B11.5 MUST** `cellstats.dispersion(counts)` takes counts of several squares and returns the index of dispersion (variance over mean), the chi-square statistic with n - 1 degrees of freedom and its upper-tail probability; `overdispersed` is true when that probability is below 0.05 (an option). The chi-square tail is computed by the module (regularised incomplete gamma) and agrees with closed forms for 2 degrees of freedom (e^(-x/2)).
- **R-B11.6 MUST** The result flags a total count too small to be useful: relative half-width of the interval above 20 per cent (default) is `lowCount`, with a plain sentence.

### 3.8 B12 validation harness

- **R-B12.1 MUST** `cellvalidate.plate(spec)` makes a picture from scratch from a seed: cell centres no closer than a gap, an uneven background, noise; it returns the RGBA picture and the true centres. The same seed gives the same bytes.
- **R-B12.2 MUST** `cellvalidate.score(found, truth, radius)` matches found to true cells one to one by nearest distance, and returns true positives, false positives, false negatives, precision, recall and the count error.
- **R-B12.3 MUST** `cellvalidate.run(analyse, specs)` scores the counter on a set of plates and returns per plate and summary figures (mean absolute count error, bias, minimum recall).
- **R-B12.4 MUST** The shipped counter is run on a fixed set of plates and must reach a stated floor (recall and precision each at least 0.95 on the clean set, and at least 0.85 on the noisy set).
- **R-B12.5 MUST** `cellvalidate.hemocytometer(counts, chamber, dilution)` computes cells per mL by a second route (cubic millimetres, times 1,000 per mL) and equals `cellstats.concentration` to a relative 1e-12 on a table of cases, including a hand-checkable case: 100 cells in one large Neubauer-type square (1 mm x 1 mm x 0.1 mm) at dilution 1 is 1.0 x 10^6 cells per mL.

### 3.9 B20 calculators

- **R-B20.1 MUST** `calc.parse('5 mg/mL')` returns a quantity with its dimension (mass, volume, amount, molarity, mass concentration, cell concentration, time) and its value in base units. Micro is accepted as `µ`, `u` and `μ`. An unknown unit or a unit of the wrong dimension is an error, never a guess.
- **R-B20.2 MUST** `calc.convert(q, unit)` converts within a dimension and refuses across dimensions unless a molar mass is given, in which case mass concentration and molarity convert both ways.
- **R-B20.3 MUST** `calc.dilution({ c1, c2, v2 })` solves C1 V1 = C2 V2 for the stock volume and the diluent volume; a final concentration above the stock is an error; a stock volume under 1 microlitre (default) carries a pipetting warning.
- **R-B20.4 MUST** `calc.dsDnaPmol(ng, bp)` and `calc.dsDnaNg(pmol, bp)` use an average mass per base pair, default 650 g/mol, stated as an approximation and overridable; 1,000 bp at 650 g/mol per bp is 650,000 g/mol, so 650 ng is 1 pmol (a test).
- **R-B20.5 MUST** `calc.seeding({ areaCm2, densityPerCm2, stock, finalVolumeMl })` returns cells needed, stock volume and medium volume (final minus stock, an error when negative); `calc.passage({ harvested, viabilityPct, areaCm2, densityPerCm2 })` returns the split ratio and the number of vessels that can be seeded; `calc.growth({ n0, n1, doublingHours })` returns the hours to grow from n0 to n1 and, given hours, the expected count.
- **R-B20.6 MUST** Vessel areas are entered by the user (or computed from a well diameter); no vessel table is shipped, so no catalogue number can be wrong.

## 4 Design

Six files in `app/js/core/` (and the harness in `test/lib/`), each UMD, pure, no clock, no random source of its own except a seeded generator in the harness:

| File | Global | Holds |
|---|---|---|
| `hash.js` | `CloneBio.hash` | `sha256Hex(bytes)` |
| `blot.js` | `CloneBio.blot` | provenance, edit log, quantify, saturation, linear range, background methods, sensitivity, normalise, calibrate, integrity |
| `sizecal.js` | `CloneBio.sizecal` | calibration models, residuals, leave-one-out |
| `ladders.js` | `CloneBio.ladders` | library (all unverified), user ladders, assignment, nearest |
| `cellstats.js` | `CloneBio.cellstats` | Poisson interval, chambers, concentration, dispersion |
| `test/lib/cellvalidate.js` | `cellvalidate` (test harness, not shipped) | synthetic plates, scoring, hemocytometer route |
| `calc.js` | `CloneBio.calc` | units, dilution, DNA mass and moles, seeding, passage, growth |

Interface changes, all in existing places:

- **Gel Image Editor, Crop and original card:** one note line with the original's SHA-256 (first 12 characters; the full value in the tooltip and the CSV) and a "Edit log" `details` listing the steps. Quantification notes say "Measured on the stored pixel values; levels, gamma and invert change only the screen."
- **Bands card, More band options:** a "Background method" select (the first option, the present rolling baseline, keeps today's numbers), a "Sensitivity table" button that opens a small table in the same card, and, in the results, a flag mark (S saturated, L outside linear range) after the density.
- **Size standard card:** a "Model" select (piecewise is the default and equals today's behaviour), residual note line.
- **Results card:** a "Normalise" `details` with target band, control band, reference lane and optional calibrator value, adding a Relative column when used.
- **Cell Counter, Concentration section:** a depth field (from the chamber, required for another volume), dilution left empty until entered, the Poisson interval and the low-count and dispersion notes under the concentration, and a new "Plan seeding" `details` using the calculators.

The one quantity the existing table calls "Int. density" is left alone under the default method, so nothing a person already published changes.

## 5 Test plan

- `test/hash.test.js` (R-B1.1), `test/blot-integrity.test.js` (R-B1.2 to R-B1.7), `test/blot-quant.test.js` (R-B2, R-B3, R-B4), `test/sizecal.test.js` (R-B6), `test/ladders.test.js` (R-B7, including the failing-if-verified-without-source rule), `test/cellstats.test.js` (R-B11), `test/cellvalidate.test.js` (R-B12), `test/calc.test.js` (R-B20), `test/blot-ui.test.js` (the views load the modules and the pieces the tabs call exist).
- Worked examples in comments next to each test, small enough to check by hand: a 3 x 3 band of 100 on a background of 10 has net 810; a 100-cell square is 10^6 per mL; markers at 1,000, 100 and 10 at positions 0.2, 0.5 and 0.8 are exactly log-linear.
- Test files read no clock. No network. No downloaded data.

## 6 Not built in this change

- (Built 2026-11-21, see section 6.1.) Total-protein picture import and automatic selection of the linear range.
- Chamber rules beyond Neubauer-type and Fuchs-Rosenthal-type grids (no other chambers are listed because their dimensions have not been checked).
- No generic ladder size lists: none could be sourced offline. The built-in lists are the ones already in the program, now marked unverified.

### 6.1 Added 2026-11-21: total-protein picture and automatic linear range

Tests: `test/blot-totalprotein.test.js`. The look of the interface is unchanged: a select option, a button, number boxes and note lines inside the existing "Normalise and compare" card.

- **R-B4.6 MUST** `blot.mapLanes(lanes, from, to, { dx, dy })` lays the lanes found on the blot onto a second picture lane for lane: scaled by the ratio of the two picture sizes, then shifted by the given pixels. A lane that falls wholly outside is dropped and named; a lane cut at the picture edge, a scaled picture and a picture of a different shape each give a plain warning. The same size and no shift is the identity.
- **R-B4.7 MUST** `blot.totalProtein(raw, w, h, lanes, opts)` returns the whole-lane net signal of each lane on the stain picture from its stored values (background: none, a fixed value, or a low percentile of the lane itself, default 10), with the saturation of each lane and the SHA-256 of the stain file. It refuses display settings by name and leaves the array bit-identical, like `quantify`. A lane that cannot be measured is an error row (NaN with the reason), never zero.
- **R-B4.8 MUST** In the interface "Total protein from a second picture" takes the stain picture (any picture the program opens), reads it for numbers only, shows its name, size and SHA-256 prefix, offers a polarity choice (auto, dark on light, light on dark) and a shift across and down, and divides each target band by its lane's stain signal through `blot.normalise`. A saturated stain lane is flagged as a control warning. The stain picture's SHA-256 goes into the CSV (`total_protein_sha256`), the report notes and the edit log (`total-protein-picture`, an analysis step: no pixel of either picture is changed). If the blot picture changes size afterwards the lanes no longer match and the program says so instead of measuring.
- **R-B2.6 MUST** `blot.seriesLoads(first, factor, count)` gives the loads of a dilution series across the lanes (a step of 2 is two-fold, 0.5 halves); a zero or negative load, a step of 1 or a non-whole count is refused.
- **R-B2.7 MUST** `blot.autoLinearRange(points, opts)` first sets aside, and names, points on saturated pixels, with no signal or with no usable load, then takes the widest run that stays within the tolerance of a straight line exactly as `blot.linearRange` does. Bands are then flagged below, inside or above the range. The signal of the series can be the target band or the whole lane on the stain picture.
- **R-B11.7 MUST** The defaults that are conventions (15 per cent from the line, 10 per cent background spread, 30 per cent control variation, 0.5 per cent saturated pixels, the 20 per cent interval width and the 5 per cent dispersion level) are listed in `blot.CONVENTIONS` and `cellstats.CONVENTIONS`, and the notes shown next to a number that used them say it is a convention of this program, not a published standard.

Still not done: the lanes of the second picture are the blot's lanes carried over by size and shift; they are not found again on the stain picture, so a stain that was cropped or turned differently needs the shift boxes (or both pictures cropped the same way).

## 7 Open questions for the owner

1. Ladder lists: supply the manufacturer sheets (or approve a source) so entries can be marked verified. Until then every built-in list says UNVERIFIED in the interface.
2. Should "Revert image" be refused once an analysis has been exported, so a published number always has its picture? Recommended: no, but the CSV carries the hash so a mismatch is detectable. Decided 2026-11-21: recommended answer (Revert is never refused; the CSV carries the hash).
3. Default background method for new tabs: keep today's rolling baseline (recommended) or ask the person to choose. Decided 2026-11-21: recommended answer (rolling baseline stays the default).
4. Chamber rule defaults (the 15 per cent linear tolerance, the 10 per cent background spread, the 20 per cent interval width, the 0.5 per cent saturated fraction) are conventions, not published standards; confirm them or tell the program which your lab uses. Decided 2026-11-21: recommended answer (they stay as defaults, labelled as conventions in the interface and in `CONVENTIONS`, see R-B11.7).
5. Should the edit log be saved in the sidecar folder beside an image? Not done: images are not yet library items. Decided 2026-11-21: recommended answer (the edit log is not saved in the sidecar).

## 8 Unverified

- The average mass of a base pair (650 g/mol) is the commonly used rule of thumb, entered as a default that the user can change; it was not checked against a printed source here.
- The boundary rule text for counting chambers states the usual convention; it should be read against the chamber maker's sheet.
- Garwood (1936), "Fiducial limits for the Poisson distribution", Biometrika 28:437-442, is cited for the method; the closed-form cases and the tail equations are tested, the paper was not re-read.
- Everything Windows-specific is untested on a real Windows machine; none of this change is Windows-specific.
