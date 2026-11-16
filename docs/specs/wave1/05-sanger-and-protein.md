# Spec W1-05: Sanger reads and protein tools (Wave 1, Q1 to Q5, P1 to P4, P7, P15)

Status: built and tested on a Mac in the same change as this document (pure modules and their tests, then the interface). Target: the desktop app only. The look of the interface is unchanged: every new control reuses an existing class (`cl-grid`, `wb-table`, `wb-search`, `wb-check`, `cl-product`, `pp-stats`, `pp-svg`), and the new tab is one more tab in the sidebar like the alignment tab. Nothing here changes a file format or the sidecar.

Rule used throughout: a number that rests on a published source names it; a number written from memory and not checked against its source is marked UNVERIFIED in the data file, in the program, and in a test that fails if a set is marked verified without a source and a check date. Section 9 lists what is unverified.

## 1 Goal and non-goals

Goals. A plasmid can be checked from its sequencing reads with a verdict that shows its evidence; the trimming window and the mixed peaks are visible and adjustable; gaps lead to a primer plan. A protein gets concentration, charge and pI range, helical wheel, digest and mass, gel-size and import tools, each citing its method.

Non-goals. No structure prediction, no machine learning (owner decision, November 2026). No base calling from raw data. No mass-spectrum matching. No send of anything to the network except the one user-triggered, confirmed accession request. No change to how a trace file is read.

## 2 Current state (before this change), with file references

| Topic | State | Where |
|---|---|---|
| Trace reading | `abif.parse` gives bases, quality, peak positions, four traces; `abif.goodRegion` trims ends by a window mean | `app/js/core/abif.js` |
| Trace view | Four traces, quality bars, reverse complement, compare with one reference, a single "Reliable at Q" number; no adjustable window, no blob handling, no mixed-peak marks | `app/js/views/trace-view.js` |
| Several reads | Only the alignment tab (reads against one reference, a table of differences); no contig, no consensus, no verdict, no coverage | `app/js/views/alignment-tab.js`, `app/js/core/align.js` (`readAgainstReference`) |
| Protein properties | Mass, pI (one pK set), extinction (reduced and all-oxidised), GRAVY, instability, aliphatic index, hydropathy plot | `app/js/core/protein.js`, `app/js/data/protein-constants.js`, `app/js/views/protein-pane.js` |
| Residue masses | A table of free amino-acid masses; no element masses, no modifications, no digests | `app/js/data/protein-constants.js` |
| Importing a protein | Open a file or paste a sequence; no source recorded; the only online service is the online search through a confirmation box | `app/js/core/formats.js`, the online-search host file, `electron/main.js` (the search channel) |
| Gel size of a protein | None (the gel tab is for DNA) | `app/js/core/gel.js` |

## 3 Requirements

"MUST" is a test.

### 3.1 Sanger reads

- **Q1.1 MUST** Reads from either strand are joined by overlap alignment into contigs; a read that overlaps nothing stays alone and is listed.
- **Q1.2 MUST** Each consensus column is decided by the posterior rule in `contig.js`: a call is right with probability 1 - 10^(-Q/10); likelihood of each possible base is the product over reads of (1 - e) or e/k; consensus is the largest posterior; its quality is -10 log10(1 - P), capped at 60. Two Q20 calls that agree give Q44.7; Q30 against Q10 gives the Q30 base at Q20.2 (hand-worked in the test).
- **Q1.3 MUST** A column where a call of quality 20 or more differs from the consensus is flagged; it is `high` when a call of 30 or more disagrees with another of 30 or more. A weak consensus (under Q20) is flagged `weak`. Low-quality dissent is outvoted without a flag.
- **Q1.4 MUST** Depth and strand evidence (forward, reverse, both) are kept per consensus position. Insertions become their own columns.
- **Q2.1 MUST** The trimming window is automatic (`abif.goodRegion` at the chosen Q) until the person types a start and end; a typed window is clamped to the read and an inverted one becomes empty. The automatic suggestion is kept beside it and "Automatic window" returns to it. The window is shown on the trace (shading) and by two numbers in the toolbar.
- **Q2.2 MUST** A dye blob is a run of base calls whose peaks are wider than 1.6 times the base spacing at half height and whose quality is under 25 (defaults, adjustable). Blob bases (with one base of padding each side) are drawn hatched, written as N with quality 0 in anything derived from the read (contigs, reports, "Open reliable part"), and cannot vote or be reported as variants. A wide peak of good quality is not a blob. Hiding can be switched off.
- **Q3.1 MUST** At each base the height of each channel near the peak is read; a channel with its own local peak reaching 25 percent of the tallest (and at least 50 units) is part of the call; two or more make a mixed position, written as its IUPAC code. The shoulder of a neighbouring peak and a tall trace's small noise are not mixed. Five mixed positions in ten bases make a region, reported as a stretch (second template, or an insertion or deletion in one copy).
- **Q3.2 MUST** The marks are optional ("Mark mixed peaks"), listed with the ratio and quality, and carried into "Open reliable part" as ambiguity codes.
- **Q4.1 MUST** `verify` aligns every read to the expected sequence (both strands, over the origin of a circular one) and gives a verdict: MISMATCH (a confirmed difference), REVIEW (reads disagree at a position), INCOMPLETE (no read matched, or the sequence to check is not covered to the thresholds), MATCH (covered, no confirmed difference). Priority in that order.
- **Q4.2 MUST** A difference is `confirmed` when at least one read at or above the quality threshold supports it and no read at or above it agrees with the reference; `conflict` when both exist; `unconfirmed` when only low-quality reads show it (listed, never decisive). Insertions are checked against reads that span the same junction without the insertion.
- **Q4.3 MUST** The report states thresholds (quality, depth, both strands, minimum identity and aligned length), depth per position, the fraction of the checked sequence covered, each read's strand and identity, reads not used with the reason, uncovered ranges (over the origin as one range), and each difference with its evidence. "Only check bases" limits the verdict to a region; depth and strand requirements change coverage.
- **Q5.1 MUST** For each uncovered stretch the planner proposes forward primers (3′ end placed so reliable read starts before the stretch, by `skip` 40 plus `margin` 20 bases) and reverse primers, each step moving on by the reliable read length (default 700) until the stretch and margin are covered. Options are ordered by completeness, then fewest steps, then penalty.
- **Q5.2 MUST** Every primer is exact reference text (or its reverse complement), within 12 bases of the ideal place, scored on Tm 52 to 64, GC 40 to 60, 3′ G or C, runs of four, GC clamp, and uniqueness in the reference (both strands). What is not ideal is listed in its notes; nothing is hidden. A gap at the end of a linear sequence cannot be walked from outside the sequence and is reported incomplete.

### 3.2 Protein

- **P1 MUST** Extinction at 280 nm is nTrp 5500 + nTyr 1490 + nCystine 125 M-1 cm-1 (Pace et al. 1995, after Gill and von Hippel 1989), with disulfides none, all pairs, or a number (capped at the pairs available, said so). Concentration is (A - baseline) x dilution / (e x l); mg/mL uses the mass less 2 H per bond. No Trp or Tyr is warned about. The caveat (unfolded, about 5 percent) is shown.
- **P2 MUST** Charge against pH and pI are shown across several pK sets, each with name, source, status. A set marked verified must have a source and a check date (test). The pI is shown as a range with the spread; disulfide Cys carry no charge.
- **P3 MUST** Instability (Guruprasad 1990, 40 threshold), aliphatic (Ikai 1980) and GRAVY (Kyte and Doolittle 1982) are returned with sources; helical wheel positions (default 100 degrees per residue) and hydrophobic moment (Eisenberg, Weiss and Terwilliger 1982) with a sliding scan for the most amphipathic stretch. Two Ile 100 degrees apart give 4.5 x 2 cos 50 = 5.785 (hand-worked in the test).
- **P4 MUST** Cleavage-site finder and digest for 14 protease or chemical rules with proline-rule handling (blocked sites are shown, not hidden), missed cleavages, length limits, fixed Cys alkylation, monoisotopic and average masses from element counts, and m/z for charges. Intact mass with modifications (19 changes by formula), disulfides, start Met removal, C-terminal amide, warnings when more sites are asked for than exist. A digest's pieces sum to the whole plus one water per cut (test).
- **P7 MUST** An accession is checked (RefSeq, GenBank protein, keyed-line forms). The request is one URL holding the accession and tool name. The call goes through `protein:fetch` in the main process, behind a native confirmation box in the style of the existing online-search one, and the page cannot press it. Records (GenPept, FASTA, keyed text) are parsed with saved samples; the source (database, accession, retrieved date, format, address) is written into the document comment and survives saving as GenPept. Pasting a record is the fallback and is labelled as pasted. No network in tests.
- **P15 MUST** A size estimate uses mass with modifications (and a glycan range from N-X-S/T sites at an adjustable mass per glycan) and flags known anomalies with the rule behind each: acidic (slower), basic (possible slower), membrane-like (Kyte and Doolittle window of 19 averaging at least 1.6, faster), very hydrophobic, proline rich, glycosylation (smear), phosphorylation, lipids, unreduced Cys, under 10 kDa. A straight-line calibration of log10 size against mobility is provided (Weber and Osborn 1969).

## 4 Design

Pure modules in `app/js/core` (UMD, no clock, no network, no DOM): `trace-qc.js` (Q2, Q3), `contig.js` (Q1, Q4, Q5), `protein-calc.js` (P1, P3), `protein-charge.js` (P2), `proteolysis.js` (P4), `protein-import.js` (P7 parsing), `gelmw.js` (P15). Data in `app/js/data`: `pka-sets.js`, `mass-data.js`. Host: `electron/protein-fetch.js` (injected fetch, 20 second limit, 2 MB limit), IPC in `electron/main.js`, `preload.js`, `host.js`. Interface: `views/sanger-tab.js` (new tab, File menu Sanger Reads…), `views/protein-tools.js` (calculators under the Protein tab, including the import box), additions to `views/trace-view.js` (window numbers, Automatic window, Hide dye blobs, Mark mixed peaks). The trace tab keeps its window in `tab.trim` so the Sanger reads tab uses the window the person set. Layer map unchanged (core reads core and data only).

Assembly is greedy: seed with the highest total quality, repeatedly add the best-scoring overlapping read (at least 20 aligned bases, 85 percent identity), stored as columns of calls so insertions are shared.

## 5 Test plan

`test/trace-qc.test.js`, `test/contig.test.js`, `test/protein-wave1.test.js`, `test/proteolysis.test.js`; synthetic traces from `test/helpers/synthtrace.js`; saved records in `test/fixtures/protein-import/`. Hand-worked values are in the comments (column posterior, triglycine 189.074956, AAK 288.179755, phospho 79.966331, moment 5.785, aliphatic 292.5, calibration 31.6 kDa). Honesty tests: pK sets and protease rules fail if marked verified without a source and date; the mass formulae must reproduce the residue table already in the program. The name guard, licence audit (two new inventory items), layer map, typecheck and the whole suite run as before.

## 6 Rollout

One change; the new tab and the Protein tab additions appear immediately. No settings were added.

## 7 Risks

Dye-blob and mixed-peak thresholds are heuristics tuned on synthetic traces only; real traces may need other values (the thresholds are exposed and printed). Greedy assembly can mis-join repeats (plasmids with repeated elements): identity and overlap thresholds apply and a high disagreement is flagged, but a repeat is not detected as such. The planner assumes the expected sequence is right where primers sit. Gel flags are rules of thumb.

## 8 Open questions for the owner

1. Dye-blob and mixed-peak defaults: accept the ones here, or collect a few of your own difficult .ab1 files so the numbers can be tuned on real data?
2. Plasmid verification default: depth 1 at Q20 on one strand, as shipped, or require both strands (a stricter default)?
3. Planner defaults (read start 40, reliable length 700, Tm 52 to 64): do they match your sequencing provider's reads?
4. Show the UNVERIFIED pK sets by default, or only the verified one until the others are checked?
5. Import source: NCBI protein only (as built), or also the second protein service (a second host in the privacy statement)?
6. Gel flags: show them always, or only after a first click, to avoid noise on ordinary proteins?

## 9 Unverified, stated plainly

- Four of five pK sets (Open-suite iep table, textbook Lehninger values, Sillero and Ribeiro, Grimsley et al.) were written from memory and are marked UNVERIFIED. The iep table was partly read from a summary of its data file and the two recollections of its amino-end value disagree. Only the first set (Bjellqvist, already in the program and tested) is marked verified.
- The Eisenberg consensus hydrophobicity scale is UNVERIFIED; Kyte-Doolittle is the program's own table.
- All 14 protease and cleavage rules are UNVERIFIED against a primary source (textbook rules from memory; the proline exception for trypsin is switchable). Thrombin, Factor Xa, enterokinase and the 3C site come from supplier-style site descriptions.
- Element masses, the proton mass and modification formulae were written from memory of the cited sources and cross-checked only against the residue table already in the program and by arithmetic in the tests, not against the printed tables.
- The citations themselves (volume and page numbers) were written from memory and have not been looked up.
- All gel-flag and blob and mixed-peak thresholds are CloneBio choices, not published constants.
- Windows behaviour is untested; the interface additions were syntax-checked and loaded through the layer test, and were not driven in the running application in this change.
