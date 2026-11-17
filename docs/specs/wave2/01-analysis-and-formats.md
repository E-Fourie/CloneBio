# Spec W2-01: analysis and formats (Wave 2 slice A: S5, S13, S14, S15, S18, Q13, Q14, P5, P6, A4)

Status: built and tested in the same change as this document (pure modules and their tests first, then the smallest interface that uses them). Target: the desktop app only. The look of the interface is unchanged: every new control reuses an existing class (`cl-grid`, `wb-table`, `wb-search`, `wb-check`, `pp-stats`, `al-tools`, `tr-box`, `keys`), and no new tab is added. The Digest and Gel tabs and `views/cloning-tab.js` are not touched (another change is consolidating them), so the explanations (A4) are core-only for now.

Rule used throughout, as in Wave 1: a number or table that rests on a published source names it; one written from memory and not compared with its source is marked UNVERIFIED in the data or code, in the program, and in a test that fails if something is marked verified without a source and a check date. Section 9 lists what is unverified.

## 1 Goal and non-goals

Goals. Read the common annotation and read files safely; say what a change does to a coding feature; open one record of a multi-record file, or one window of a long sequence; compare two sequences with their features; translate a coding feature across its joins with any of the NCBI genetic codes; add sequences to an alignment and align coding sequences by codon; draw a distance tree, a sequence logo and conservation; show simple rule-based protein features honestly labelled; explain a digest or a construct in plain words with every number traceable.

Non-goals. No machine learning and no structure prediction (owner decision, November 2026). No network use. No writing of GTF, BED, VCF or FASTQ. No read mapping or variant calling from reads. No maximum-likelihood or Bayesian trees. No model that writes text: explanations are fixed templates.

## 2 Current state (before this change), with file references

| Topic | State | Where |
|---|---|---|
| Annotation files | GFF3 only (with an embedded sequence); nothing reads GTF, BED, VCF or FASTQ | `app/js/core/formats.js` (`parseGff3`) |
| Translation | The standard code only, as one string; the Protein pane joined the parts of a feature and reverse-complemented the whole, which is wrong for a minus-strand join listed in reading order | `app/js/core/dna.js` (`CODON`), `app/js/views/protein-pane.js` |
| Variant effect | None | |
| Many records | A file with several records opened every record as a tab at once; the whole file was parsed first | `app/js/app.js` (`addFile`) |
| Long sequences | Always whole | |
| Comparing documents | `docdiff.diff` (features by what they are) used only for versions | `app/js/core/docdiff.js`, `views/workbench.js` (`showDiff`) |
| Alignment | Pairwise, star, progressive (UPGMA guide tree with profile alignment inside); `profileAlign` was private; no codon-aware mode; no tree or logo | `app/js/core/align.js`, `views/alignment-tab.js` |
| Protein features | Properties and calculators; no stretch-finding | `app/js/core/protein*.js` |
| Explanations | Digest and cloning results are tables and notes only | `core/digest.js`, `core/cloning.js` |
| Wallace rule, BAM bins, mitochondrial code | Pending (`todo`) tests W05, W08, W13 | `test/worked/` |

## 3 Requirements

"MUST" is a test.

### 3.1 Readers (S5), `core/readers.js`

- **S5.1 MUST** GTF: nine tab-separated columns (eight accepted); start and end whole numbers from 1 with end not before start; score a number or a dot; strand `+`, `-` or a dot; frame 0, 1, 2 or a dot, and a CDS line must have one; attributes `key "value";` with quotes, escaped quotes, a `;` inside quotes, repeated keys as a list. Positions stay as written.
- **S5.2 MUST** BED with 3 to 12 columns (10 and 11 are refused, no BED layout has them); the column count must be the same on every line; score 0 to 1000; strand; thick range inside the feature; itemRgb `0` or three numbers up to 255; blocks (BED12) with a count that matches the lists, the first at 0, in order, not overlapping, the last ending at the feature end. `track`, `browser` and `#` lines are kept as header.
- **S5.3 MUST** VCF 4.0 to 4.3: `##fileformat=VCFv4.x` first; the `#CHROM` header with the eight fixed columns (and FORMAT with at least one sample); POS a whole number; REF bases; ALT bases, symbolic, breakend or `*`; QUAL; FILTER; INFO with flags and percent-decoding; sample calls split on `:`. A sites-only file is accepted.
- **S5.4 MUST** FASTQ: four lines per read (`@name`, letters, `+` with the same name or none, quality of the same length with characters `!` to `~`). `fastqRecords` is a generator that holds one read; `fastqSummary` streams counts and means in constant memory; `parseFastq` stops at `maxRecords`.
- **S5.5 MUST** Every reader: reads line by line (`\n`, `\r\n`, lone `\r`, a leading byte order mark), refuses a line longer than `maxLineLength` (1,000,000), stops at `maxRecords` (200,000) and says `truncated`, refuses a zero byte as not text, and throws an error with a `code` and the 1-based `line` and never a `TypeError`, a hang or a heap blow-up on bad input (fuzzed, section 6). No pattern that can back-track on unbounded input.
- **S5.6 MUST** `gtfToFeatures`, `bedToFeatures`, `vcfToFeatures` give document features in CloneBio's positions (0-based, half open); exon and CDS lines of one transcript become one joined feature in reading order (reversed for the minus strand); BED blocks become a join; features outside the sequence are listed as skipped, never clipped.

### 3.2 Variant effect (S13), `core/variant.js`

- **S13.1 MUST** `effect(doc, feature, { pos, ref, alt })` works on the coding sequence (joins, strands, codon_start, transl_table) and returns one of synonymous, missense, stop gained, stop lost, start lost, frameshift, in-frame insertion, in-frame deletion, in-frame replacement. Precedence: start lost, frameshift, stop gained, stop lost, then the others.
- **S13.2 MUST** A VCF-style anchor base is trimmed (`A` to `AGGG` is an insertion of `GGG`). A change made on the minus strand gives the same consequence and the same protein change as the same change on the plus strand of the reverse-complemented record.
- **S13.3 MUST** A change outside the feature, between two parts (intron), or touching or spanning a join is reported as such and no protein change is claimed. A "bases now" text that differs from the sequence is reported (`refMatches: false`).
- **S13.4 MUST** The protein change is written in the HGVS protein style (p.Ala2Val, p.Trp4Ter, p.Ala2=, fs, p.Met1?). Sequence Ontology identifiers are marked UNVERIFIED.
- **S13.5 MUST** An in-frame insertion or deletion moves the old stop by the length change; only a stop earlier than that is "gained".

### 3.3 Records and windows (S14), `core/records.js`

- **S14.1 MUST** `scan` lists the records of a GenBank, EMBL or FASTA file (name, stated or counted length, offsets) in one pass without parsing features; the records tile the file; 20,000 records scan in one call; `read` parses only the chosen record and equals the same record of a full parse.
- **S14.2 MUST** The app asks which records to open when a file has more than 8 (or is over 64 KB and has more than 8 by `scan`), with a Find box, all/none, and a stretch for one record over 1,000,000 bases. A single record opened from a many-record file has no path, so Save asks where and never overwrites the many-record file.
- **S14.3 MUST** `windowOf(doc, from, to)` returns a new linear document of that stretch; features that touch it are cut at its edges and marked in a note and by open ends (the cut end follows the strand); primers lying wholly inside are kept, shifted; the original is untouched; an empty or outside window is refused.

### 3.4 Comparing sequences (S15), `core/compare.js`

- **S15.1 MUST** `compare(a, b)` returns `docdiff.diff`, the share of the longer sequence that is common in order, segments (same and changed, with positions in both), gapped text rows with a mark line, and the feature differences as plain lines. A feature that only follows the bases around it is not a difference.
- **S15.2 MUST** Neither input is changed. The alignment tab offers "Compare features" when exactly two open DNA sequences are in a whole-sequence alignment.

### 3.5 Genetic codes and translation across joins (S18), `core/gencode.js`, `data/genetic-codes.js`

- **S18.1 MUST** Tables 1 to 6, 9 to 16 and 21 to 25 with their start codons; `codonAa` with ambiguity codes (X unless every reading agrees) and U as T.
- **S18.2 MUST** Each table is checked in a test against an independently written list of its differences from table 1, and carries a status: `verified` needs a source and a check date (a test enforces it), anything else is `UNVERIFIED`. The vertebrate mitochondrial code (W05) is implemented and its test no longer pending.
- **S18.3 MUST** `cdsSequence` joins the parts in reading order, each from its own strand, across the origin; `translateCds` honours `codon_start` and `transl_table` (an unknown table falls back to table 1 with a note), reports codons split by a join, a partial last codon, an internal stop and whether the first codon is a start; `cdsToGenomic` maps a coding offset to the record. The Protein pane uses it, so spliced and minus-strand joined features translate correctly.
- **S18.4 MUST** The Wallace rule (`primers.wallace`, W08) and the BAM bin function (`reg2bin` in `electron/bam.js`, W13) exist and match the hand and specification values.

### 3.6 Alignment upgrades (Q13), `core/align.js`, `core/codonalign.js`

- **Q13.1 MUST** `alignProfiles(rowsA, rowsB)` aligns two groups of aligned rows; rows keep their letters and order; gap-only columns are added to a group where the other needs room; with the gap-only columns removed the first group is what it was (property test). `addToAlignment` adds sequences one at a time and never realigns the existing rows. Limits are explicit (about 2,000 by 2,000 columns) and errors say why.
- **Q13.2 MUST** `codonAlign` translates (any table), aligns the proteins, and writes each column back as its codon, so every gap is a multiple of three and no codon is split; a final stop is dropped, a partial codon is left out, an inner stop is noted; removing the gaps restores each input.
- **Q13.3 MUST** The existing alignment tool is kept. The only new controls are "Keep codons together" (with the genetic code) under More options and "Add N more ticked sequences to this alignment" on a whole-sequence result.

### 3.7 Trees, logos and conservation (Q14), `core/phylo.js`, `core/logo.js`

- **Q14.1 MUST** Distances: the proportion of differing compared columns (gaps and, for DNA, ambiguity codes skipped), or Jukes-Cantor (DNA) and the Poisson correction (protein); a pair too different for the correction is an error, not a number.
- **Q14.2 MUST** Neighbour-joining (Saitou and Nei 1987) recovers an additive tree exactly: tip-to-tip path lengths equal the input matrix (worked five-tip example; random additive trees as a property test). Negative branches are set to zero and said so. Newick is written with quoting and read back; the reader is bounded.
- **Q14.3 MUST** The tree is drawn from the midpoint of its longest path (all tip-to-tip distances kept) as a figure for `core/scene.js`: names are text, branches to scale, a scale bar. Written as SVG or PDF, and the Newick text can be saved.
- **Q14.4 MUST** Logo columns: R = log2(s) - (H + e), e = (s-1)/(2 ln2 n) (Schneider and Stephens 1990), gaps left out of frequencies and scaling a column by the share of rows with a letter. Worked: four identical A give 2 bits uncorrected and 1.4590 corrected; 2 A and 2 C give 1 bit, each letter 0.5. The logo is text letters stretched to height (`sx` on the text item in `scene.js`), in SVG and PDF.

### 3.8 Protein features by simple rules (P5, P6), `core/protein-heuristics.js`

- **P5.1 MUST** Low complexity (entropy of a sliding window; defaults window 12, trigger 2.2 bits), a heptad-repeat estimate for coiled-coil-like stretches (best register, a and d against the other positions), and a charge-hydropathy composition test for unfolded-chain composition (whole chain and windows). Each result has `label: 'HEURISTIC'`, the rule in words, its parameters and `status: 'UNVERIFIED'`.
- **P6.1 MUST** A motif-only modification scanner over a catalogue of published consensus patterns (N-X-S/T, casein kinase 2, cyclic-AMP kinase, 14-3-3 mode 1, SUMO, N-terminal Gly); each entry cites its source with a year and every one is UNVERIFIED; every match says it does not show the site is modified.
- **P5.2 MUST** The Protein tab shows them in one table, with the heuristic label and the unverified statement above it. They are never drawn on the map and never written into a file.

### 3.9 Explanations (A4), `core/explain.js`

- **A4.1 MUST** `explainDigest({ doc, result })` and `explainConstruct({ spec, result })` return sentences built from fixed templates. Each number in a sentence is read from the computed context at a stated path; the writer throws if the value is not a whole number there; the test re-reads the finished text for numerals (after removing names copied from the input and the primes in 5' and 3') and checks that they are exactly the declared numbers, and that each declared path holds that value.
- **A4.2 MUST** A claim the result cannot support is not made (an overhang sentence only when the result holds the overhang; no sentence about sizes when nothing cuts).

## 4 Design

Pure modules in `app/js/core` (UMD, `// @ts-check`, no clock, no network, no DOM): `readers.js`, `variant.js`, `records.js`, `compare.js`, `gencode.js`, `codonalign.js`, `phylo.js`, `logo.js`, `protein-heuristics.js`, `explain.js`; data in `app/js/data/genetic-codes.js` (inventory entry `genetic-codes`). `align.js` gains `alignProfiles` and `addToAlignment`; `scene.js` gains the optional `sx` on a text item; `primers.js` gains `wallace`; `electron/bam.js` gains `reg2bin`. Interface: `views/record-picker.js` (one small dialog, called from `app.js`), a section in `views/protein-pane.js` (effect of a change; the pane's translation now goes through `gencode`), a table in `views/protein-tools.js`, an "annotations from a file" box in `views/transfer-pane.js` (GTF, BED or VCF, read in the page with a file input, nothing added until the button), and the section "Add, tree and logo" plus the codon option in `views/alignment-tab.js`. Layer map unchanged: core reads core and data only. All scripts are listed in `app/index.html` after `docdiff.js`.

## 5 Test plan

`test/readers.test.js`, `variant.test.js`, `records.test.js`, `compare.test.js`, `gencode.test.js`, `align-wave2.test.js`, `phylo.test.js`, `logo.test.js`, `protein-heuristics.test.js`, `explain.test.js`; the three worked examples W05, W08 and W13 now run the application code. Every expected number has its derivation beside it. Fuzz targets `reader-gtf`, `reader-bed`, `reader-vcf` and `reader-fastq` are added to `test/fuzz` (300 cases per commit; 4,000 cases at one extra seed were run by hand without a failure).

## 6 Verification status of tables

| Item | Status |
|---|---|
| Genetic code tables 1 to 6, 9 to 16, 21 to 25 (`aas` strings) | Marked verified on 2026-11-17: read from the NCBI Taxonomy page through a summarising fetch tool (not by eye), and every string cross-checked in a test against a separately written list of differences from table 1. All 19 agree. |
| Genetic code `starts` strings | Read from the same page; shape-checked only (no second list). Compare by eye before relying on an alternative start codon. |
| Sequence Ontology identifiers for consequences | UNVERIFIED (from memory). The names are not in doubt; the numbers should be compared with the ontology. |
| Low complexity defaults, heptad score and threshold, charge-hydropathy constants (1.151 and 2.785) | UNVERIFIED (from memory of the cited papers) |
| Modification consensus patterns (six) | UNVERIFIED (from memory of the cited papers) |
| Jukes-Cantor, Poisson correction, neighbour-joining formulas, Schneider-Stephens correction | Standard formulas worked by hand in tests; the papers were not re-read |

## 7 Rollout

One change; no stored format changes (nothing here is saved in a sequence file or the sidecar). A window document and a single record opened from a many-record file are ordinary new documents with no path.

## 8 Risks

- The record picker changes what opening a big file does; files with 8 records or fewer behave as before.
- The Protein pane's translation now follows joins and strands; a feature that was read wrongly before (a minus-strand join) now reads correctly, so a number on screen may change.
- A distance tree from a few short sequences looks authoritative; the figure says what it is.

## 9 Open questions for the owner

1. Mark the SO identifiers, the pattern catalogue and the heuristic constants verified only after comparing them with their sources (a short task for a person with the papers). Until then the program says UNVERIFIED next to each.
2. Explanations (A4) have no screen yet because the Digest and cloning tabs are being reworked; the sentences should be shown there, under the table, with a "How this was worked out" line listing the rules (`E.RULES`).
3. Read FASTQ has no screen; a quality summary of a read file could go in the Sanger tab. Recommended: leave it until reads of that kind are in scope.
4. Should a very large single record (over about 50 million bases) be refused rather than windowed? Today it opens whole unless the person picks a stretch.
5. The tree is drawn from the middle of the longest path. Offer an outgroup choice later, from the open sequences, if people ask.

## 10 Definition of done

Every MUST above has a passing test; `node --test test/`, `npm run typecheck`, `npm run check:names`, `node scripts/licence-audit.js` and `npm run e2e` pass; the Wave 0 to 1 behaviour is unchanged for files with 8 records or fewer.
