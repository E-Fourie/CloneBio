# Wave 1 / Spec 04: Cloning design

Status: built in the same change as this document (see section 9). Scope: items C2 (hairpin, self-dimer and 3' stability from a nearest-neighbour fold), C3 (template-masked primer design), C6 (Golden Gate overhang fidelity and design), C9 (overlap design optimiser with kit presets), C11 (mutagenesis method picker, deletions, insertions, saturation wizard), C12 (degenerate-codon library designer), C17 (diagnostic digest designer and a "what could go wrong" report).
Baseline: Wave 0 specs 01 to 05 and Wave 1 specs 01 to 03 built. Desktop only. The look of the interface is not changed: new tools are extra method buttons and extra blocks in the existing Cloning wizards tab, using its existing classes. Clean-room: no other program is named in code, comments, tests or commits. The library is the person's own `.gb` files; nothing here reads or writes anything else.

---

## 1. Goal and non-goals

**Goal.** Move the cloning wizards from "join what I have" to "help me design what I need": choose overhangs that ligate faithfully, choose overlaps that anneal well, choose a mutagenesis method and get its primers, design degenerate libraries and say how many clones to pick, design primers on a masked template, pick enzymes that tell a right clone from a wrong one, and list what could go wrong before the person goes to the bench. Every core function is pure (sequence in, plain objects out), tested on numbers a person can check by hand, and every estimate says what it rests on.

**Non-goals.** No structure or machine-learning prediction. No AI. No network lookups. No vendor buffer or protocol claims beyond a published range. No genome-wide off-target search (only the template given). No change to how files are saved.

---

## 2. Current state (file references are to the tree before this change)

| Concern | Where | State |
|---|---|---|
| Golden Gate | `app/js/core/cloning.js` `goldenGate` (about line 167) | Cuts parts, keeps the site-free piece, reports ends, palindromic ends, a repeated overhang, ambiguity. No measure of how well the overhangs separate; no design of an overhang set. |
| Overlap assembly | `cloning.js` `designOverlapPrimers` (about line 294) | One global overlap length for every joint (default 30), Tm reported, nothing is optimised. No kit presets. |
| Mutagenesis | `app/js/core/pcr.js` `designMutagenesis` (line 317) | Back-to-back and complementary-pair modes for a substitution, deletion or insertion given as `{from,to,replacement}`. No choice of method, no single-primer or inverse mode, long insertions are not split across the primers, no degenerate codons. No UI. |
| Degenerate codons | none | `dna.js` has IUPAC codes; nothing counts what a degenerate codon encodes. |
| Hairpin and dimer | `app/js/core/primers.js` `hairpinEstimate`, `dimerEstimate` | Hand-built walks: a hairpin stem read with a stacking sum and a half-weight stack after a mismatch, a dimer read along one diagonal. The comment says "not a full thermodynamic fold". No 3' stability value. |
| Primer design | `pcr.js` `designPair` (line 252) | Designs a pair for a region with a slide window. No product-size range, no clamp control, no masks or variants, no explanation when nothing is found. |
| Digest design | none | `digest.js` can digest; nothing chooses enzymes. |
| Warnings about an assembly | `cloning.js` notes | Scattered notes in each wizard. No single "what could go wrong" list. |
| Tm model | `app/js/core/thermo.js` | The only place Tm and nearest-neighbour parameters (`NN`, `stackDG`, `duplexDG`) live. |

---

## 3. Requirements

MUST requirements are gates for "done". Each has a test (section 7). "UNVERIFIED" is a state a number can be in; section 5.1 says how it is guarded.

**C6 Golden Gate fidelity**
- R-G1 `fidelity.setFidelity(set)` returns, for each overhang, the share of ligation events at that overhang that pair with its true partner, given every overhang (and its reverse complement) in the set, and the product of these shares as the set fidelity. The formula is that of Potapov et al. 2018 (cited in the code): fidelity of a junction = correct / (correct + all incorrect), set fidelity = product over junctions.
- R-G2 The affinity of two four-base overhangs comes from one data module. The shipped data is a structural placeholder, marked `verified: false`, and every result carries `basis: 'placeholder'` and a sentence saying the numbers are an estimate, not measured data.
- R-G3 A test fails loudly if the data is marked verified without a named source that has been checked, with measured counts present for all 256 four-base overhangs. A test fails if a result drops the `basis` field.
- R-G4 Palindromic overhangs, overhangs that are the reverse complement of another in the set, repeated overhangs and non-ACGT overhangs are reported as problems and give set fidelity 0 where the set cannot work.
- R-G5 `fidelity.designSet(n, opts)` returns `n` overhangs with the highest set fidelity it can find, keeping any `fixed` overhangs and avoiding any `exclude`d ones. The result is the same on every run.
- R-G6 `fidelity.designJunctions(seq, positions, opts)` picks, for each requested split point of a sequence, the four bases (inside a window around the point) whose set has the best fidelity; the overhang is read from the sequence itself so no base changes.
- R-G7 The Golden Gate wizard shows the set fidelity, the weakest junction, and the basis, under the existing notes.

**C9 Overlap optimiser**
- R-O1 `overlapdesign.PRESETS` holds generic presets for Gibson-style, HiFi-style, In-Fusion-style, SLIC, CPEC and USER. Each has a length range, a Tm target, a method citation, and `status: 'generic'`. A test fails if a preset has no citation or claims a vendor protocol.
- R-O2 `optimiseJunction(left, right, preset, opts)` returns the overlap (length, how many bases come from each side) with the lowest penalty: Tm distance from target, GC outside 40 to 60 %, runs, hairpin or self-dimer from the fold, and any repeat of the overlap elsewhere in the pieces. A side that is not amplified contributes all of the overlap.
- R-O3 `planAssembly(pieces, presetId, opts)` returns for each joint the chosen overlap and for each PCR piece forward and reverse primers (tail plus binding part) so that annealing the products reconstructs the sequence. A test checks that every junction's two tails equal the overlap on the right strands.
- R-O4 Presets set numbers only; the interface says "generic starting values, check your own protocol".

**C11 Mutagenesis**
- R-M1 `mutagenesis.chooseMethod(change, template)` ranks back-to-back, overlapping, single-primer and inverse PCR with a score and plain reasons and cautions, from the change type (substitution, deletion, insertion), its size and the template (circular or linear).
- R-M2 `mutagenesis.design(doc, change, opts)` returns primers for the chosen method. A change is `{ type, from, to, replacement }` (half-open, 0-based) or `{ type: 'insertion', at, insert }`. `apply(seq, change)` gives the expected product, and a test checks that the primers' annealing parts match the template and that the product has the change.
- R-M3 Long insertions are split across the two 5' tails (back-to-back) or carried whole by both tails (inverse with overlapping tails), never silently truncated.
- R-M4 `mutagenesis.saturation(doc, spec)` makes one primer set per chosen codon with a degenerate codon (any scheme from C12), checks that the codon is in frame with the given coding sequence, and lists what each position encodes.

**C12 Degenerate libraries**
- R-D1 `degenerate.analyse(codon)` expands an IUPAC codon and returns the number of codons, the amino acids with how many codons each, the stop count, and the frequency of each amino acid, using the standard genetic code (`dna.js`).
- R-D2 Named schemes: NNN, NNK, NNS, NDT, DBK, and the two published mixtures "22c-trick" (NDT, VHG, TGG at 12:9:1) and "small-intelligent" (NDT, VMA, ATG, TGG at 12:6:1:1) as mixtures with ratios.
- R-D3 `degenerate.clonesForCoverage(N, P)` = ln(1-P) / ln(1-1/N), the number of clones needed so that one given variant of N equally likely variants is present with probability P (Bosley and Ostermeier 2005, Biomol Eng 22:57). `expectedCoverage(freqs, T)` = mean over variants of 1-(1-p)^T. `clonesForAll(freqs, P)` solves for T so that the product over variants of (1-(1-p)^T) reaches P (an independence approximation, stated in the result).
- R-D4 `degenerate.findCodon({ want, maxExtra, allowStop })` searches all 3,375 degenerate triplets for the one that encodes every wanted amino acid with the fewest extras, then fewest stops, then fewest codons.
- R-D5 `degenerate.multiSite(schemes)` gives the number of variants, the diversity at DNA and protein level, and the clones needed for a chosen coverage.
- R-D6 `degenerate.expandPrimer(seq)` lists the real primers behind a degenerate one (refusing above a stated limit). Primers for a degenerate codon come from `mutagenesis.saturation` (R-M4), which uses the C11 designs with the degenerate codon as the replacement, so there is one primer designer, not two.

**C2 Fold**
- R-F1 `fold.hairpin(seq)` finds the most stable single hairpin: a stem of at least 3 base pairs, a loop of 3 or more bases, with stacking energies from `thermo.js`, a loop table, a flat cost for a single internal mismatch, a terminal AT penalty. It returns `{ dg, stem, loop, pairs, structure }`.
- R-F2 `fold.dimer(a, b)` finds the most stable duplex of two oligos in the same terms and returns `{ dg, length, endsAt3, pairs }`.
- R-F3 `fold.threePrimeStability(seq, n = 5)` returns the free energy of the last `n` bases paired with their complement, by `thermo.duplexDG`.
- R-F4 `primers.hairpinEstimate` and `primers.dimerEstimate` keep their names and return shapes and call `fold`. `primers.describe` adds `threePrime` and a warning when the last five bases are more stable than -9 kcal/mol. Every existing primer test still passes.

**C3 Masked primer design**
- R-P1 `primerdesign.designPrimers(template, opts)` takes a target range that the product must contain, a product size range, primer length, Tm and GC limits, a G or C clamp range (count in the last five bases), and masks and variants. No primer may overlap a mask. A variant may not fall in the last `variantEnd3` bases of a primer (default 5) and, with `variantAvoid: 'anywhere'`, not anywhere in it. Lower-case bases are a mask when `softMask` is true.
- R-P2 Each returned pair has product size, each primer's Tm, GC, clamp, hairpin, self-dimer, 3' stability, the number of places the primer binds in the template, and notes. When no pair passes, the result counts the candidates lost to each rule so the person can see which to relax.
- R-P3 Output is ranked by a stated penalty and is the same on every run.

**C17 Diagnostic digest and risks**
- R-X1 `diagnostic.designDigest(expected, alternatives, opts)` ranks enzyme choices (one, or two together) by how many wrong products they tell apart from the right one, with every fragment inside a size window and neighbouring bands far enough apart to see on a gel.
- R-X2 `diagnostic.assemblyRisks(spec)` returns a list of `{ severity, code, message }` covering, for the methods that apply: recut sites left in the product, overhang problems and low fidelity, weak or repeated overlaps, repeated sequence in the product that can recombine, extreme GC, very small or very large pieces, many pieces, single-enzyme cloning, and a blunt end. Nothing is reported without a reason a person can read.

---

## 4. Design

### 4.1 Files

| File | Layer | Holds |
|---|---|---|
| `app/js/core/fold.js` | core | R-F1 to R-F3 |
| `app/js/data/ligation-data.js` | data | the overhang affinity data and its status (section 5.1) |
| `app/js/core/fidelity.js` | core | R-G1 to R-G6 |
| `app/js/core/overlapdesign.js` | core | R-O1 to R-O4 |
| `app/js/core/degenerate.js` | core | R-D1 to R-D5 and `expandPrimer` |
| `app/js/core/mutagenesis.js` | core | R-M1 to R-M4 |
| `app/js/core/primerdesign.js` | core | R-P1 to R-P3 |
| `app/js/core/diagnostic.js` | core | R-X1, R-X2 |
| `app/js/core/primers.js` | core | delegates to `fold` (R-F4) |
| `app/js/core/cloning.js` | core | `goldenGate` result gets a `fidelity` field |
| `app/js/views/cloning-tab.js` | ui | extra method buttons and blocks, existing classes only |

All are UMD modules like their neighbours, read only `core` and `data`, use no clock or random value, and are listed in `app/index.html` in dependency order.

### 4.2 Fold energy model

Stacks come from `thermo.stackDG` (the table in `thermo.js`, SantaLucia 1998). The hairpin loop table is the one already used by `primers.js` (SantaLucia and Hicks 2004, hairpin loops of 3 to 10 bases at 37 °C; above 10 the log extrapolation already in the code). A single internal mismatch costs a flat 1.0 kcal/mol and replaces the two stacks next to it. Each terminal A-T pair at the end of a helix costs 0.05 kcal/mol. These constants are approximations meant for ranking and flagging primers, as before, and the module says so. A stem needs at least three base pairs, and at most two mismatches. Dangling ends, bulges and multi-branch folds are not modelled.

### 4.3 Overhang fidelity

Overhang `x` pairs with overhang `y` (both written 5' to 3'); the true partner of `x` is its reverse complement. `affinity(x, y)` is the product over the four positions of a pair weight: a Watson-Crick weight, a G with T weight, any other mismatch weight. For a set `S` the ends are every member and its reverse complement. For member `o` the correct signal is `affinity(o, rc(o))`, the wrong signal is the sum of `affinity(o, y)` over the other ends `y`, and `fidelity(o) = correct / (correct + wrong)`. With measured counts (when the data module carries them and is verified) the same formula runs on the counts.

### 4.4 Overlap optimiser

A joint between piece i and piece i+1 has an overlap `O = last a bases of i + first b bases of i+1`. If piece i is amplified its reverse primer carries `rc(first b bases of i+1)` as a tail and if piece i+1 is amplified its forward primer carries `last a bases of i`. A piece that is not amplified cannot take a tail, so the other side carries all of the overlap. Candidates are every (a, b) with a + b in the preset's range, scored as in R-O2, ties broken by shorter then by the more even split.

### 4.5 Mutagenesis geometry

Back-to-back: forward primer = (replacement part) + bases after the change; reverse primer = reverse complement of (bases before the change + replacement part). A replacement over the tail limit is split. Overlapping: forward = left flank + replacement + right flank, reverse its reverse complement. Single-primer: the forward primer of the overlapping design only, with a note that product builds up linearly. Inverse: back-to-back geometry, ends ligated, or, for insertions of 15 or more bases, both tails carry the whole insertion so the ends join by their overlap.

### 4.6 Rules of thumb in the method picker

The picker's scores are rules of thumb (stated in its output): complementary pairs suit substitutions and small insertions or deletions, back-to-back suits deletions and larger insertions, inverse suits large changes and linear templates, single-primer is chosen only when a second primer is unwanted and is always the lowest-ranked for deletions.

---

## 5. Honesty rules

### 5.1 Data that cannot be verified from memory

The measured four-base ligation data of Potapov et al. 2018 (ACS Synth Biol 7:2665, doi 10.1021/acssynbio.8b00333) is not reproduced here because it could not be checked against the paper. `app/js/data/ligation-data.js` therefore holds a structural placeholder: three pair weights for Watson-Crick, G with T, and other mismatches. These three numbers are **UNVERIFIED** and are marked as such in the data, in every result (`basis: 'placeholder'`) and in the interface ("estimate from a simple model, not measured data"). `test/cloning-fidelity.test.js` fails if `meta.verified` is true and any of the following is missing: `meta.source.checkedAgainst` (the table or file compared), `meta.source.checkedBy`, and measured counts for all 256 overhangs. The same test fails if a result loses its `basis`.

### 5.2 Presets

The kit presets are generic parameter sets, not vendor protocols. Each carries the citation of the method paper and `status: 'generic'`. The numbers in them are starting values. They are marked UNVERIFIED in the data (`rangeChecked: false`) until an owner compares them with the published ranges; `test/cloning-overlap.test.js` asserts that the flag exists so it cannot be dropped silently.

### 5.3 Rules of thumb

Penalty weights, the method picker's scores and the risk thresholds are design choices, listed in one `LIMITS` object per module, shown in results as "rule of thumb", and open to change by the owner (section 8).

---

## 6. Interface

Within the existing Cloning wizards tab, new method buttons (same card style as the existing ones): "Mutagenesis", "Degenerate library", "Primer design", "Diagnostic digest". The overlap and Golden Gate wizards get small additions: a kit preset selector (overlap) and a fidelity line (Golden Gate). Every result block ends with the shared "What could go wrong" list. No new window, no change to colours, fonts or layout rules. Results use the existing `cl-notes`, `wb-table cl-table` and `cl-product` classes.

---

## 7. Test plan

Files: `test/cloning-fold.test.js`, `test/cloning-fidelity.test.js`, `test/cloning-overlap.test.js`, `test/cloning-mutagenesis.test.js`, `test/cloning-degenerate.test.js`, `test/cloning-primerdesign.test.js`, `test/cloning-diagnostic.test.js`.

Hand-checkable numbers:
- Fidelity of the set {AATG, ACCT} with weights Watson-Crick 1, G with T 0.5, other 0.1: for AATG the wrong signals are 0.01 (against AATG), 0.001 (against ACCT) and 0.005 (against AGGT), so fidelity = 1 / 1.016.
- NNK: 32 codons, 20 amino acids, 1 stop; L, R, S have 3 codons, A, G, P, T, V have 2, twelve have 1. NNN: 64 codons, 3 stops. NDT: 12 codons, 12 amino acids, no stop.
- Coverage: N = 32, P = 0.95 gives ln(0.05) / ln(31/32) = 94.35, so 95 clones. Three NNK sites: N = 32,768 variants.
- A perfect hairpin `GCGCGCAAAAGCGCGC` folds with stem 6 and loop 4; the energy is five stacks plus the loop value, summed in the test from `thermo.stackDG` and the loop table.
- Back-to-back primers for deleting bases 100 to 110 of a test plasmid: forward starts at base 110, reverse is the reverse complement of the bases ending at 100; the product length is the plasmid length minus 10.

Properties: every designed junction's tails equal the overlap; saturation primers cover every codon of the library once; designed overhang sets are free of palindromes and reverse-complement collisions; every function gives the same output twice.

---

## 8. Open questions for the owner

1. Ligation data. Supply the measured overhang table (or a file hash of it) to replace the placeholder. Until then fidelity numbers are estimates, labelled so.
2. Kit presets. Confirm or correct the numbers in each preset against the ranges you want to publish.
3. Penalty weights in the overlap optimiser and primer design (section 5.3): keep, or adjust after trying them on real constructs?
4. Whether the default Golden Gate fidelity warning thresholds (below 0.9 medium, below 0.8 high) suit the lab.
5. Whether the mutagenesis picker should ever prefer single-primer methods; today it ranks them last for deletions and below the complementary pair for substitutions.
6. Whether the "What could go wrong" list should be saved into the sequence's notes; today it is shown only.

---

## 9. Build status

Built: every item above in core with tests, `primers.js` delegation, the Golden Gate `fidelity` field, and the interface additions listed in section 6. Not built: measured ligation data (section 5.1), checking of the kit preset numbers (section 5.2), a real-app end-to-end run of the new panels (run `npm run e2e` on a Mac), any Windows check.
