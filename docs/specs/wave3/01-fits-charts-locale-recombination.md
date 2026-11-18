# Spec W3-01: analysis maths, charts, localisation, recombinase cloning and primer specificity (Wave 3 slice D: B18, B19, B21, G11, C10, C5)

Status: built and tested in the same change as this document (pure modules and their tests first, then the smallest interface that uses them). Target: the desktop app only. The look of the interface is unchanged: every new control reuses an existing class (`cl-grid`, `cl-actions`, `cl-note`, `cl-product`, `wb-table`, `wb-search`, `wb-select`, `wb-check`, `pp-section`, `pp-card`). No new tab and no new tool: qPCR analysis, fits and charts are sections of the Plate tab, the recombinase planners are one new card in the Cloning wizards, and the specificity check is one section of the Primers tab (PCR sub-tab).

Rules used throughout, as in the earlier waves: a formula or table names its published source; a number written from memory and not compared with its source is marked UNVERIFIED in the data or code, in the program and in a test that fails if it is marked verified without a source and a check date; a value is never invented silently. Section 9 lists everything unverified. Skipped on purpose (not in this slice): S19, S20, C16, C18, Q12, Q15, Q16, Q17, P13, P16, B8, B9, B16, L3, L7, L8, L10, L11, L12, A2.

## 1 Goal and non-goals

Goals. Give qPCR users an efficiency-aware relative quantification with a reference-gene choice and a melt-peak call; fit growth curves, enzyme kinetics and dose-response curves with intervals; draw publication charts that show every point and save them as SVG and PDF; make every typed number safe for a decimal comma and put a message catalogue and a test language in place; plan Cre-lox, FLP-FRT, Gateway-style and TOPO-style cloning; and show where else a primer could bind in sequences the person supplies.

Non-goals. No translation of the interface (G11 adds the framework and the number handling only). No genome-wide search, no read mapping, no machine learning, no network, no hosted service. No att site sequence other than the two attB sites named in the data file, and no product sequence that contains an att junction. No vendor vector sequences. No other bio-software product is named anywhere (`npm run check:names`).

## 2 Current state (before this change), with file references

| Topic | State | Where |
|---|---|---|
| qPCR import | `parseQpcrText` reads well, sample, target and Cq (Undetermined stays empty); `qpcrGroups` summarises replicates; nothing computes an efficiency, a ratio or a reference-gene choice | `app/js/core/plate.js`, `app/js/views/plate-tab.js` (`qpcrHtml`) |
| Melt data | Not read | (gap) |
| Curve fitting | `curves.js` fits linear, quadratic, 4PL and 5PL standard curves with a private Levenberg-Marquardt; no intervals; no growth or kinetics model | `app/js/core/curves.js` |
| Replicate statistics | Student t, intervals, Welch test | `app/js/core/repstats.js` |
| Figures | Scenes for the map, rows, gel and a text report; SVG and PDF writers | `app/js/core/scene.js`, `app/js/core/figures.js`, `app/js/views/gel-image-tab.js` (saving) |
| Typed numbers | Every view read numbers with `Number(...)`, `parseFloat`, `parseInt` or a unary plus: a comma decimal in a text field became `NaN` or a wrong value; the plate reader handled a decimal comma only in `;` files | `app/js/views/*.js`, `app/js/app.js`, `app/js/core/plate.js` (`number`) |
| Number display | A fixed `toLocaleString('en-US')` in 25 places | `app/js/views/*.js`, `app/js/app.js`, `app/js/folder-pane.js` |
| Messages | Interface text is typed into the code; there is no catalogue | (gap) |
| Cloning wizards | Restriction, Golden Gate, overlap, TA or blunt, ligation, mutagenesis, library, primers, diagnostic, synthesis, CRISPR; no recombinase planner | `app/js/views/cloning-tab.js` |
| Primer specificity | The Primers tab finds binding sites of the chosen primers on the open sequence only (for products); there is no check against other sequences | `app/js/views/primers-pane.js`, `app/js/core/pcr.js` |

## 3 Requirements

"MUST" is a test. Each identifier appears in a test name.

### 3.1 Numbers and messages (G11), `core/numfmt.js`, `core/i18n.js`, `data/messages-en.js`

- **G11.1 MUST** `parseNumber` reads a dot or a comma as the decimal mark, groups of three separated by spaces, no-break spaces, apostrophes or the other mark ("1,234.5", "1.234,5", "1 234,5"), a Unicode minus and an exponent; it refuses empty text, words, "Infinity", hexadecimal, underscores, repeated marks that do not group in threes, and returns `NaN`, never 0.
- **G11.2 MUST** A single separator that could be a thousand or a decimal ("1,234", "1.234": one to three digits other than 0, then exactly three) is reported as `ambiguous` and is settled only by the `decimal` option; "0,500" and "1234,567" are not ambiguous.
- **G11.3 MUST** `parseInteger` accepts whole numbers only. `num` and `int` read a stored string with a dot as the decimal point; `fromInput(element)` reads a `type="number"` input as a dot-decimal string whatever the computer's language and a text input with the computer's decimal mark.
- **G11.4 MUST** `format` writes a number for a locale (`en-US` by default; `setLocale` changes it), and for 4 locales and 6 values the text reads back to the same number. `toInputString` always uses a dot.
- **G11.5 MUST** The message catalogue fills `{placeholders}`, picks `key_one` or `key_other` from the count, falls back to English for a key a locale lacks, returns `[key]` for a key found nowhere and lists it in `missing()`.
- **G11.6 MUST** The pseudo-locale wraps every message, changes every Latin letter outside a placeholder, keeps `{placeholders}` and adds about 40 percent in length; `lint` reports missing keys, extra keys and changed placeholders; every message of the English catalogue passes through the pseudo-locale with no unfilled placeholder.
- **G11.7 MUST** `test/numeric-inputs-audit.test.js` scans every file of the interface layer and fails when a line reads a number from text with `Number`, `parseFloat`, `parseInt`, a unary plus, `valueAsNumber` or arithmetic on `.value` unless the argument is something the program wrote (a data attribute, a length, a regular-expression group, a stored setting) or the line says `num-ok` with the reason; it fails on a fixed `toLocaleString('en-US')`; it is run on bad examples so that it cannot pass by finding nothing.
- **G11.8 MUST** A plate-reader file with a decimal comma is read when its columns are split by tabs as well as by semicolons.

### 3.2 qPCR analysis (B18), `core/qpcr.js`

- **B18.1 MUST** `efficiencyFromSlope(slope)` is 10^(-1/slope); a slope of -1/log10(2) is exactly 2 (100 percent); a slope of 0 gives none.
- **B18.2 MUST** `standardCurve` regresses Cq on log10(quantity), gives slope, intercept, r2, the efficiency and its interval from the slope's standard error and Student t (hand-worked in the test); it refuses fewer than 3 different quantities, a flat or positive slope, lists wells with no Cq and quantities at or below zero as left out, and warns outside an UNVERIFIED efficiency range and below 5 points.
- **B18.3 MUST** `relativeQuant` gives E_target^(Cq calibrator - Cq sample) over the same for the reference (Pfaffl 2001); with E = 2 it equals 2^-ddCq (Livak and Schmittgen 2001), checked on arbitrary values; the spread is one standard deviation either side carried in log space from the replicate SDs, and absent (with the reason) when a replicate is single.
- **B18.4 MUST** Several reference genes are combined by their geometric mean (Vandesompele 2002).
- **B18.5 MUST** A missing or undetermined Cq gives no ratio and the reason, never a number; no reference, no calibrator, a gene used as both target and reference, and an efficiency above 2 are refused or noted; an efficiency not given is assumed 2 and the result says so.
- **B18.6 MUST** `geNorm` gives stability M (mean over the other genes of the SD across samples of the log2 ratio), drops the least stable gene stepwise, says the last two cannot be told apart, needs at least 3 genes and 3 complete samples, and lists samples it left out. Hand check in the test (A and B parallel: M = 0; the odd gene: sqrt 2).
- **B18.7 MUST** `parseMeltText` reads a well, temperature and signal table (comma, semicolon or tab, decimal comma) and tells derivative from fluorescence by the header; a table it does not understand is refused with the headers it accepts, marked UNVERIFIED.
- **B18.8 MUST** `callPeaks` finds peaks in -dF/dT (calculated by central differences from fluorescence, or taken as given), smoothed by a moving average, locates each by a parabola through three points (exact to 0.05 degrees on a logistic melt centred on 80), calls none, single or multiple, and checks the tallest against an expected Tm.
- **B18.9 MUST** Every setting of the melt call and the efficiency range is marked UNVERIFIED with no source; the assumed efficiency is labelled an assumption.

### 3.3 Fits (B19), `core/curves.js` (`nls`, `intervals`), `core/modelfits.js`

- **B19.1 MUST** `curves.nls` fits any model by damped least squares and `curves.intervals` gives Wald t intervals; for a straight line they equal the textbook standard errors and intervals (worked in the test); with no degrees of freedom there is no interval.
- **B19.2 MUST** `fitGrowth` fits the logistic and Gompertz forms of Zwietering et al. (1990) to ln(OD / first reading) and gives mu, lag, plateau, doubling time ln 2 / mu, intervals and R-squared; the test recovers known parameters from generated curves.
- **B19.3 MUST** `maxSlope` is the steepest straight line through a window of consecutive points of ln(OD): pure exponential growth gives its own rate (0.3 gives a doubling time of 2.3105); zero or negative readings are listed as left out.
- **B19.4 MUST** Growth fits refuse too few readings, no rise, an unknown model and non-numbers.
- **B19.5 MUST** `fitMichaelisMenten` recovers Vmax and Km exactly from exact data, gives intervals, kcat and kcat/Km from an enzyme concentration, and warns when the plateau was never reached; it refuses fewer than 3 points or 3 concentrations.
- **B19.6 MUST** `fitDoseResponse` uses the four-parameter curve of `curves.js`, reports the EC50 or IC50 as the midpoint between the fitted plateaus with an interval from ln c (always above zero), the slope, the plateaus and the direction; it warns when the midpoint lies outside the doses, when the direction is unusual for the name, and lists doses of zero as left out.

### 3.4 Charts (B21), `core/charts.js`, `core/figures.js`

- **B21.1 MUST** A dot plot draws one circle for every value, including values that coincide (spread sideways in a fixed pattern, no random numbers), never fewer, and has no bar of the mean.
- **B21.2 MUST** Each group shows a mean line, an interval (Student t, SD or SEM, or none), `n`, and a legend that says which; a group of one has no interval and says so. The bars are in proportion to the intervals (read back from the axis in the test).
- **B21.3 MUST** A curve plot draws every point, the fitted curve, an optional band, the axis labels and notes, and a description for a screen reader.
- **B21.4 MUST** Both charts are scenes that `scene.toSvg` and `scene.toPdf` write with real text, through `figures.dotPlotScene` and `figures.curveScene`.
- **B21.5 MUST** Ticks use steps of 1, 2 or 5 times a power of ten and cover the data.
- **B21.6 MUST** A log axis puts ticks on the powers of ten, spaces equal ratios equally, and leaves out points not above zero, saying so.

### 3.5 Recombinase-type cloning (C10), `core/recombinase.js`, `data/recombinase-data.js`

- **C10.1 MUST** Every recognition sequence says whether it was verified; a verified one has a source, what it was compared with and a date, and a tampered copy fails `checkData`. Today only loxP was compared (with a printed description of its arms and spacer, 2026-11-18); FRT, attB1, attB2 and the two TOPO-style sequences are UNVERIFIED. The FRT entry records that a page checked on the same day printed the right arm differently.
- **C10.2 MUST** `findSites` finds a site on either strand with its direction, on a circle across the origin (flagged and not used), and nothing else.
- **C10.3 MUST** Cre-lox and FLP-FRT: two sites in the same direction excise (a circle with one site, and the rest with one site left; no base is lost), two in opposite directions invert (equal to reverse-complementing the block of site, segment and site); a loxP pair is not an FRT pair.
- **C10.4 MUST** `integrate` joins a circle with one site into a molecule with one site (reversed when the sites oppose); `exchange` swaps the cassettes between two sites of each molecule; both say what they assume.
- **C10.5 MUST** `gatewayPlan` pairs sites by number, keeps the insert and the backbone exactly as given, says when the insert enters reversed, refuses wrong classes, unmatched numbers, repeated numbers and unknown names, and writes no att site sequence.
- **C10.6 MUST** `attbPrimers` puts the named attB sites before gene-specific primers, says they are UNVERIFIED, and leaves the reading frame to the person.
- **C10.7 MUST** `topoPlan` checks TA (a 3-prime A, not from a proofreading polymerase), blunt and directional (CACC before the forward primer, no CACC that lets the insert enter backwards) cloning, and says the overhang is UNVERIFIED.
- **C10.8 MUST** No run of 8 or more bases is typed into `core/recombinase.js`, and the data file holds exactly four site sequences and no att site other than attB1 and attB2.

### 3.6 Primer specificity (C5), `core/primerspec.js`

- **C5.1 MUST** `buildIndex` holds every k-mer position of every target (two bits a base, skipping unreadable bases, wrapping on a circle).
- **C5.2 MUST** `check` finds each primer on both strands by its 3-prime seed (default 8 bases, exact), compares the rest base by base, gives each mismatch a weight of 4 at the last base falling to 1 beyond ten bases (UNVERIFIED), keeps sites up to a score limit, ranks them, ignores a 5-prime tail, handles several targets and the origin of a circle, and reports a primer with other letters or too short instead of searching. A mismatch inside the seed is not found, and the text says so.
- **C5.3 MUST** A pair gives the products that face each other on one target within a size limit, the intended (both perfect) first.
- **C5.4 MUST** The result and the settings say it is not genome-wide and the scoring is UNVERIFIED; a target set over the limit is refused.
- **C5.5 MUST** Every setting is UNVERIFIED with no source; one marked VERIFIED without a source and a date would fail.

### 3.7 Wiring and records (W3D)

- **W3D.1 MUST** Every new core module is in `app/index.html` (loaded before what reads it) and in `types/typed-files.json`; the new data files are in `licences/inventory.json`; the specification names every new module.
- **W3D.2 MUST** Every requirement above has a test whose name starts with its identifier, every file this document names exists, and `CHANGELOG.md` has an Unreleased section in plain words.

## 4 Design

- `numfmt.js` is pure and has no clock: `parse` returns `{ ok, value, ambiguous, reason }`; `num` and `int` are the form for stored strings; `fromInput(el)` is the form for an element, because a `type="number"` input always holds a dot-decimal string while a text input is typed in the person's language. `format` wraps `Intl.NumberFormat`. All views call `CloneBio.numfmt`.
- `i18n.js` keeps the English catalogue in `data/messages-en.js` (layer: data) and builds locales from `{ locale, messages }`. The pseudo-locale is a test aid.
- `qpcr.js` takes the output of `plate.qpcrGroups` unchanged; melt parsing reuses the reading helpers of `plate.js` (exported as `textTools`) so there is one set of rules for delimiters, numbers and refusals. Header words for temperature and signal are added to `plate.HEADERS` and are UNVERIFIED like the others.
- `curves.js` gains the general fitter (`nls`) and `intervals`; `modelfits.js` builds the growth, kinetics and dose-response fits on it, and the dose-response reuses `curves.fit('4pl')` for its starting values and its curve. Nothing is duplicated.
- `charts.js` builds scenes only; `figures.js` exposes them next to the map, rows, gel and report scenes. The Plate tab saves them with `Host.saveBinary` (SVG as text, PDF as bytes).
- `recombinase.js` works on coordinates and plain slicing; a site that crosses the origin is reported and not used. The Gateway planner returns symbolic products (layout, insert, backbone) because the att junction sequences are not stated anywhere in the program.
- `primerspec.js` indexes the targets once per check; the seed is looked up on the top strand for forward-type sites and by reverse complement for reverse-type sites.
- Interface: `views/plate-analysis.js` holds the qPCR, fits and chart sections of the Plate tab (the Plate tab only calls it); the Recombinases card is `recombinaseForm` and `recombinaseRun` in `views/cloning-tab.js`; the specificity section is `specHtml` and `specCheck` in `views/primers-pane.js`.

## 5 Test plan

Unit tests with worked expected values: `test/numfmt-i18n.test.js`, `test/numeric-inputs-audit.test.js`, `test/qpcr.test.js`, `test/modelfits.test.js`, `test/charts.test.js`, `test/recombinase.test.js`, `test/primerspec.test.js`, and `test/wave3-slice-d-docs.test.js` (this document and the wiring). The existing suites (architecture, typed files, names, licences, scripting snapshot, accessibility statement) run unchanged. The real-app scenario `test/e2e/scenarios/wave3-slice-d.js` opens the Plate tab, fits a growth curve and a dose-response, runs a qPCR analysis from a pasted file, opens the Recombinases card and the Primers specificity section, and checks the figure structure (point counts), not pixels.

## 6 Rollout

One change; nothing stored in a person's files or the hidden folder changes, so no migration. The a11y audit scenario covers the new Plate sections because every control has an accessible name.

## 7 Risks

- A comma decimal typed into a text field and a three-digit tail ("1,234") is ambiguous; `fromInput` reads it with the computer's mark and a stored string reads a dot as the decimal point. The one case it cannot settle is a stored text value of exactly three decimals typed with a comma on a computer set to a dot language; Section 8 question 1.
- Intervals of non-linear fits are linearised approximations; each result says so.
- A Gateway-style plan without the junction sequences cannot be opened as a sequence; that is deliberate.

## 8 Open questions for the owner

1. Should text fields that hold a number show the person's decimal mark back (formatting what they typed), or keep what they typed? Recommended: keep what they typed.
2. Which source should the FRT, attB1, attB2, CACC and topoisomerase sequences be checked against before they are marked verified (the original papers, or a supplier manual)? Recommended: the original papers; the vendor manual only for the directional overhang.
3. Should the melt-call settings and the efficiency range be fixed from a named guideline, or stay editable and unverified? Recommended: stay editable until a guideline is chosen.
4. Is a 5000000-base cap on the specificity check right, or should it be lower so that nobody pastes a chromosome? Recommended: keep it; the text already says it is not genome-wide.
5. Should the Recombinases card also take the att sites from feature annotations instead of typed positions? Recommended: yes, in a later change.

## 9 Unverified, listed

| Item | Where | Why |
|---|---|---|
| FRT, attB1, attB2 sequences | `app/js/data/recombinase-data.js` | Written from memory; FRT disagreed with a page checked the same day |
| CACC overhang and topoisomerase site | `app/js/data/recombinase-data.js` | Written from memory |
| loxP | `app/js/data/recombinase-data.js` | Compared only with a secondary printed description (2026-11-18) |
| Efficiency range, melt settings | `app/js/core/qpcr.js` | Rules of thumb and program settings |
| Melt and temperature header words | `app/js/core/plate.js` | Not compared with any instrument file |
| Mismatch weights, seed length, score limit, size limit | `app/js/core/primerspec.js` | Settings chosen for this program |
| Pseudo-locale growth of 40 percent | `app/js/core/i18n.js` | A test setting, not a measured figure |

## 10 Definition of done and effort

Done when the unit tests, the type check, the name guard, the licence audit and the real-app scenarios all pass and the items above are listed as built or not built in the hand-over. Effort: large; the numeric-input audit touched 27 interface files.
