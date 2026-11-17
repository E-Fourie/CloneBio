# Scripting CloneBio

CloneBio has one documented object for scripts. It runs the same code as the window and the command line, needs no Electron and no network, and works from Node 20 or later:

```js
const { api: clonebio } = require('./bin/clonebio.js');      // from a checkout of the source
const { docs } = clonebio.parse.sequence('plasmid.gb', fs.readFileSync('plasmid.gb'));
const cut = clonebio.digest.run(docs[0], ['EcoRI', 'HindIII']);
console.log(cut.fragments.map(f => f.length));
```

`node bin/clonebio.js api` prints the names of everything below with each function's declared number of arguments.

## What is stable

- This is **apiVersion 1**. A function name, a namespace name or a declared number of arguments changes only with a new `apiVersion`. A test (`test/scripting.test.js`, with `test/scripting-surface.snapshot.json`) fails when the surface changes by accident.
- The fields of the values returned may gain new members; existing members keep their meaning. Fields marked in a function's section as "text for people" (notes, footers) are wording and may be improved.
- Everything is **read-mostly**: a function returns new values and changes nothing it was given, never touches a file, the clock or the network, and the object and its namespaces are frozen. Reading and writing files is the caller's job: functions take text, bytes and documents, not paths.
- Positions inside documents are as in the app: 0-based, half open. The command line, which prints 1-based positions, is a separate thing.
- An unsourced number stays marked: where a result carries `status: 'UNVERIFIED'` (the assay templates, the countable colony range) it is a starting point, not a rule.

## Errors

Every failure is an `Error` with a string `code` (for example `BAD_ARGUMENT`, `NOT_A_DOCUMENT`, `BAD_WELL`, `UNKNOWN_HEADER`) and a message in plain words. A parser error also has the 1-based `line`. A wrong kind of argument (`null` where a document belongs) is `BAD_ARGUMENT`, never a bare `TypeError`. Functions that can fail in the ordinary course of data (a fit with too few points, a missing field) return `{ error, field }` instead of throwing; each section says which.

## parse

### `parse.sequence`
`parse.sequence(name, textOrBytes)` reads a GenBank, EMBL, DDBJ, GFF3, FASTA or plain sequence file by its name and content and returns `{ format, docs }`; each document is `{ name, molecule, seq, circular, features, primers, meta }`. A trace or a `.dna` file is read for its sequence only. Throws with a code when nothing can be read.

### `parse.gtf`
`parse.gtf(text, options)` reads GTF lines into `{ records, truncated, warnings }`; positions stay 1-based as written. Options: `maxRecords`, `maxLineLength`.

### `parse.bed`
`parse.bed(text, options)` reads BED with 3 to 12 columns into `{ records, header, truncated }`.

### `parse.vcf`
`parse.vcf(text, options)` reads VCF 4.0 to 4.3 into `{ version, meta, samples, records, truncated }`.

### `parse.fastq`
`parse.fastq(text, options)` reads FASTQ into `{ records, truncated }` (up to `maxRecords`, default 200,000). For a big file use `reads.summarise`, which streams.

## dna

### `dna.reverseComplement`
`dna.reverseComplement(sequence)` returns the reverse complement, keeping IUPAC ambiguity codes.

### `dna.translate`
`dna.translate(sequence, frame)` translates with the standard code from `frame` 0, 1 or 2 (default 0) and returns the protein letters.

### `dna.gcFraction`
`dna.gcFraction(sequence)` is the share of G and C among the unambiguous bases, from 0 to 1.

## digest

### `digest.run`
`digest.run(doc, enzymeNames, options)` is the virtual digest the Digest tab shows: `{ fragments, cuts, perEnzyme, unknown, notes, circular, partial }`. `options`: `partial`, `dam`, `dcm`, `skipBlocked`. A fragment is `{ from, to, length, leftEnzyme, rightEnzyme, leftEnd, rightEnd }` in 0-based positions.

## thermo

### `thermo.tm`
`thermo.tm(sequence, conditions)` is the nearest-neighbour melting temperature with its assumptions: `{ tm, model, conditions, energies, assumptions, warnings }`. `conditions` may name a `preset` and give `mono_mM`, `mg_mM`, `dntp_mM`, `primer_nM`.

## stats

### `stats.summarise`
`stats.summarise(values, { level })` gives `{ n, mean, sd, sem, cv, ci, leftOut, reason }`. The interval is from Student's t (default level 0.95). One value gives no SD, SEM or interval and a `reason`. Values that are not numbers are listed in `leftOut`, never changed to zero.

### `stats.replicates`
`stats.replicates(groups, { kind, level })` asks the question that decides what n is. Until `kind` is `'biological'` or `'technical'` the result is `{ needsKind: true, prompt }` and no number. A group is `{ name, values }`, or `{ name, units: [{ name, values }] }` for technical values nested in biological units; for biological replicates the technical values of each unit are averaged first. Technical replicates carry a warning that their interval is not a biological one.

### `stats.compare`
`stats.compare(a, b)` is Welch's two-sample t test: `{ t, df, p, meanDiff, a, b, note }`, or `{ error }` with fewer than two values on a side.

### `stats.tQuantile`
`stats.tQuantile(p, degreesOfFreedom)` is the quantile of Student's t distribution.

### `stats.poissonInterval`
`stats.poissonInterval(k, level)` is the exact interval for the mean of a Poisson count (Garwood 1951): `{ lo, hi, level }`.

### `stats.wilson`
`stats.wilson(k, n, level)` is the Wilson score interval for k of n: `{ p, lo, hi, level, z }`.

### `stats.concentration`
`stats.concentration({ count, squares, dilution, chamber, depthMm, sideMm, level })` is cells per mL from a counting chamber, with the exact interval. Every input is required; a missing one gives `{ error, field }`. The dilution is never assumed.

### `stats.viability`
`stats.viability({ live, dead, level, chamber, squares, dilution })` is trypan-blue viability with a Wilson interval; give a chamber, squares and dilution to also get live and total cells per mL.

### `stats.cfu`
`stats.cfu({ colonies, volumePlatedMl, dilutionFactor, level })` is colony-forming units per mL from counts on one or more plates, with the exact interval on the total and a note for every plate outside the countable range (UNVERIFIED, 30 to 300 by default).

### `stats.sizeDistribution`
`stats.sizeDistribution(diametersPx, { umPerPixel, binWidth })` describes sizes: `{ n, unit, mean, median, sd, min, max, binWidth, bins }`. The unit is micrometres only when `umPerPixel` is given.

## plate

### `plate.parsePlateText`
`plate.parsePlateText(text, options)` reads a plate-reader export, as a grid or as a list with a well column: `{ layout, format, preamble, values, wells, flags, plates }`. Over-range markers and empty cells are `null` and listed in `flags`. An unknown layout or header throws (`UNKNOWN_LAYOUT`, `UNKNOWN_HEADER`) with the headers found and the headers accepted; it never guesses.

### `plate.parseQpcrText`
`plate.parseQpcrText(text, options)` reads a table of wells with a quantification-cycle column: `{ preamble, columns, rows }`, each row `{ well, sample, target, cq, undetermined }`. "Undetermined" is `cq: null`, never 0 or 40. An unknown header row throws `UNKNOWN_HEADER`.

### `plate.qpcrGroups`
`plate.qpcrGroups(rows)` groups the rows by sample and target and summarises each (through `stats.summarise`), saying how many replicates were undetermined.

### `plate.wells`
`plate.wells(96 or 384)` lists every well name, row by row.

### `plate.range`
`plate.range('A1:B3,H12', format)` lists the wells in a rectangle or a comma list, in row order.

### `plate.templates`
`plate.templates()` returns the assay templates (ELISA, Bradford, BCA) as editable copies. All are `UNVERIFIED` generic starting points.

## curves

### `curves.fit`
`curves.fit(model, points)` fits `'linear'`, `'quadratic'`, `'4pl'` or `'5pl'` to `[{ x, y }]` and returns `{ model, params, rss, r2, n, form, xRange, yRange, leftOut, converged }`, or `{ error }` when there are too few points. The logistic forms are `y = d + (a - d) / (1 + (x / c)^b)` and, with an asymmetry g, `y = d + (a - d) / (1 + (x / c)^b)^g`.

### `curves.predict`
`curves.predict(fit, x)` is the fitted curve's y at x.

### `curves.inverse`
`curves.inverse(fit, y)` is the x that reads y: `{ x, outside, reason }`. `outside` is true beyond the standards; beyond an asymptote `x` is `null`.

### `curves.quantify`
`curves.quantify({ model, standards, samples, blank })` subtracts the blank (the mean of the blank wells, said in `notes`), fits the standards `[{ conc, signal }]` and reads each sample `{ name, values, dilution }`: `{ fit, blank, rows, notes }`.

## image

### `image.readCalibration`
`image.readCalibration(bytes)` reads a pixel size from a PNG (`pHYs`), TIFF (resolution tags) or JPEG (JFIF density): `{ source, pixelsPerUnit, unit, umPerPixel }`, or `{ umPerPixel: null, reason }` when the file has no unit or no scale. Nothing is guessed.

### `image.fromKnownLength`
`image.fromKnownLength(pixels, length, unit)` is micrometres per pixel from a measured distance (`unit` nm, um, mm, cm or m): `{ umPerPixel }` or `{ error }`.

### `image.scaleBar`
`image.scaleBar(umPerPixel, maxWidthPx)` picks the longest bar of 1, 2 or 5 times a power of ten that fits: `{ lengthUm, widthPx, label }`.

## reads

### `reads.summarise`
`reads.summarise(fastqText, { maxRecords })` streams the reads and returns counts, the length histogram, the mean quality at each position, the shares at Q20 and Q30, GC and the number of reads that are all N. It holds one read at a time.

### `reads.barcodeReport`
`reads.barcodeReport(fastqText, barcodes, { maxMismatch, where })` assigns each read to the barcode at its `'start'` (or `'end'`), allowing substitutions, and returns reads, bases, mean length and mean quality per barcode plus `ambiguous` and `unassigned`, which add up with the barcodes to the total. `barcodes` is `[{ name, seq }]`.

### `reads.parseBarcodes`
`reads.parseBarcodes(text)` reads one `name,sequence` per line (comma, tab or space) into `[{ name, seq }]`.

## inventory

### `inventory.entry`
`inventory.entry(doc, { rel })` describes one document: name, length, topology, identifier, feature types and names, notes and the location kept in the file as `/clonebio_location` on the source.

### `inventory.filter`
`inventory.filter(entries, { text, feature, location })` returns the entries that match; an empty query returns all.

### `inventory.toCsv`
`inventory.toCsv(entries)` writes a CSV with every field quoted and a leading `=`, `+`, `-` or `@` neutralised.
