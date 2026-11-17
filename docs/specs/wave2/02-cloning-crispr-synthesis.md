# Wave 2 / Spec 02: domestication, synthesis check, CRISPR guides, screening notice

Status: built in the same change as this document (section 9). Scope: items C8 (domestication assistant), C14 (synthesis feasibility checker, fragment splitter, order exports), C15 (CRISPR guide finder), A6 (sequence screening notice).
Baseline: Wave 0 specs 01 to 05 and Wave 1 specs 01 to 08 built. Desktop only (Mac dmg, Windows exe). The look of the interface is not changed: new blocks use the existing Cloning wizards classes. Clean-room: no other program is named in code, comments, tests or commits. The library is the person's own `.gb` files. Nothing here uses the network.

---

## 1. Goal and non-goals

**Goal.** Remove enzyme sites from a coding sequence without changing the protein; check a sequence against synthesis limits and split it; find and clone CRISPR guides; and be reminded, at the moment of ordering, to screen what is ordered.

**Non-goals.** The owner dropped the design canvas (C19): nothing here adds a canvas, card or screen for it. No vendor protocol, price or limit claimed as fact. No machine-learning or published-model efficiency score (section 5.3). No genome-wide off-target search. No home-made hazard database and no logging of any sequence (section 5.5). No network access.

---

## 2. Current state (references are to the tree before this change)

| Concern | Where | State |
|---|---|---|
| The four joining methods | `app/js/core/cloning.js` (`restrictionClone`, `goldenGate`, `overlapAssemble`, `designOverlapPrimers`, `endClone`), `app/js/views/cloning-tab.js` | Each is its own wizard. Nothing compares them for the same parts. |
| Overlap design | `app/js/core/overlapdesign.js` `planAssembly`, `PRESETS` | Overlaps and primer tails for a preset. |
| Overhang sets | `app/js/core/fidelity.js` `designSet`, `setFidelity` | Estimates with `basis: 'placeholder'` until measured data is entered. |
| Risk list | `app/js/core/diagnostic.js` `assemblyRisks`, `designDigest`, `repeats` | A list of `{ severity, code, message }` per method, and a digest designer. |
| Removing sites | `app/js/core/codon.js` `backTranslate` `avoid` | Works while turning a protein into DNA only. Nothing edits an existing coding sequence. |
| Synthesis | none | No limits, no splitter, no order file. |
| CRISPR | none | Nothing finds guides or designs guide oligos. |
| Ordering | none | Nothing exports primer or fragment lists, and nothing mentions screening. |

---

## 3. Requirements

Every requirement has a test (section 7). "UNVERIFIED" is a state a number can be in; section 5 says how it is guarded.

### C8 Domestication (core: `app/js/core/domesticate.js`)

- R-D1 `domesticate(seq, opts)` takes `{ enzymes: [names], cds: { from, to } (default: whole sequence from `frame`), frame, strand (1 or -1), host (optional codon table id), circular }` and returns `{ seq, changes: [{ position, codonIndex, aa, from, to, enzyme }], remaining: [{ enzyme, from, to, reason }], proteinSame: true, notes }`.
- R-D2 The protein is unchanged: translating the coding range of `seq` equals translating the input's coding range, for every input. Only bases inside the coding range change, and only whole codons are swapped for synonymous codons (stop stays stop).
- R-D3 A change never creates a new site of any chosen enzyme: after each change the total number of sites of the chosen enzymes (both strands, over the origin when circular) is lower than before.
- R-D4 When no single codon change is safe, pairs of neighbouring codons are tried; when nothing works the site is listed in `remaining` with a plain reason (outside the coding range, only codons with no synonym such as Met and Trp, or every synonym makes another site). The function never makes an unsafe change to get a count of zero.
- R-D5 The choice among safe changes is deterministic: fewest changed bases, then (when `host` is given) the codon the host uses most, then alphabetical order of the codon.
- R-D6 `strand: -1` works on the reverse complement of the range and maps the result back.

### C14 Synthesis check (core: `app/js/core/synthesis.js`, data: `app/js/data/synthesis-profiles.js`)

- R-Y1 The data file holds profiles `{ id, label, kind: 'oligo' | 'fragment', limits: { name: { value, ... } } }`. Every limit carries `value`, `unit`, `status`, `source`, `dateChecked`, `dateEntered`. Every value in the shipped file has `status: 'UNVERIFIED'`, `source: null` and `dateChecked: null`. A profile also has `basisText`.
- R-Y2 A test fails if any limit has `status: 'VERIFIED'` without a non-empty `source` and a `dateChecked` that is a real date not before `dateEntered`, or has any other status string. A test fails if a profile names a vendor in its id or label. A test fails if a result loses `basis`.
- R-Y3 `synthesis.check(seq, profile)` returns `{ ok, issues: [{ severity, code, message, from, to }], stats, basis, basisText, profile }` covering: length outside the range, whole-sequence GC outside its range, windowed GC outside its range (windows of the profile size), homopolymer runs longer than the limit, repeated stretches of at least the repeat limit (direct and inverted, from `diagnostic.repeats`), and optionally internal sites of named enzymes. Every issue says which limit and which value.
- R-Y4 Limits are editable: `synthesis.withLimits(profile, { limitName: number })` returns a copy with the value replaced, `status` `'UNVERIFIED'` and `source` set to `'edited by the person'`; the interface uses it for its number boxes.
- R-Y5 `synthesis.split(seq, profile, opts)` splits a sequence longer than the profile's maximum into the fewest fragments whose lengths are within the profile's range, with overlaps of `overlap` bases (default 30) between neighbours. Cut points are chosen inside a window around the even position by the lowest score (overlap GC away from 50 %, homopolymers, repeats, windowed GC limits). Joining the fragments on their overlaps gives back the sequence exactly. The result is the same on every run.
- R-Y6 `orderexport.oligosCsv(list)` and `orderexport.fragmentsCsv(list)` make generic comma-separated text (columns in section 4.4), quoted where needed, with a guard so that a name that starts with `=`, `+`, `-` or `@` is not read as a formula. No vendor column names, no vendor claims.

### C15 CRISPR guides (core: `app/js/core/crispr.js`, data: `app/js/data/crispr-data.js`)

- R-C1 The PAM table lists nuclease, PAM (IUPAC), side of the protospacer, guide length, source citation and `verified: false` for each entry (section 5.4). `crispr.PAMS` is read from the data file.
- R-C2 `crispr.findGuides(seq, opts)` finds every protospacer with a matching PAM on both strands of a linear or circular sequence, inside an optional region, and returns for each `{ id, strand, from, to, protospacer, pam, pamStart, cut, gc, score, reasons[], flags[] }`. `from`, `to` and `cut` are top-strand positions (half-open); the protospacer is written 5' to 3' as the guide would be.
- R-C3 The score is a transparent heuristic of fixed rules (section 5.3), 0 to 100, with every deduction in `reasons`, `basis: 'heuristic'` on the result, and a sentence saying it is not a measured or published model.
- R-C4 `crispr.offTargets(guide, pamSpec, searchSeq, opts)` counts the sites in a supplied sequence (both strands, circular optional) that match the guide with at most `maxMismatch` mismatches (default 3, at most 5) and a matching PAM, excluding the on-target site when its position is given. It returns counts by mismatch number, the sites (capped), the number of mismatches in the seed (PAM-proximal `seedLength` bases, default 12), and `scope` text: "searched only the sequence you gave, not a genome". No bulges are searched (said in the result).
- R-C5 `crispr.cloningOligos(guide, opts)` returns `{ top, bottom, notes }` for a chosen overhang option. Annealing the two gives a duplex with the stated overhangs and the guide between them (test: the insert part of `top` equals the reverse complement of the insert part of `bottom`). An extra 5' G is added when the guide does not start with G and `extraG` is `'auto'` (or always, or never); a guide that contains a site of the cloning enzyme is flagged.
- R-C6 Every function is deterministic and gives the same answer twice.

### A6 Screening notice

- R-S1 `orderexport.SCREENING` holds a notice and a short list of open screening services (name, address, what it is), each marked `verified: false` and with no date. The notice says CloneBio does not screen sequences, sends nothing anywhere and keeps no copy, and that the person is responsible for screening what they order. It is shown wherever an order file is made (synthesis check, guide oligos) and its links open through the existing link confirmation.
- R-S2 No function in these modules writes a sequence to a log, a file the person did not ask for, or the network. A test scans the new core files for `fetch`, `XMLHttpRequest`, `console.` and file-writing calls.

---

## 4. Design

### 4.1 Files

| File | Layer | Holds |
|---|---|---|
| `app/js/core/domesticate.js` | core | R-D1 to R-D6 |
| `app/js/data/synthesis-profiles.js` | data | R-Y1 profiles |
| `app/js/core/synthesis.js` | core | R-Y3 to R-Y5 |
| `app/js/core/orderexport.js` | core | R-Y6, R-S1 |
| `app/js/data/crispr-data.js` | data | R-C1 PAM table |
| `app/js/core/crispr.js` | core | R-C2 to R-C5 |
| `app/js/views/cloning-tab.js` | ui | two new method cards (synthesis check, CRISPR guides) and their blocks, existing classes only |

All are UMD modules, read only `core` and `data`, use no clock or random value, and are listed in `app/index.html` in dependency order.

### 4.2 Interface

Two new method buttons in the existing Cloning wizards tab, in the existing card style: **Synthesis check** and **CRISPR guides**. Domestication has no card of its own: it is a button in the synthesis check (shown when the sequence has sites of a named enzyme and a coding feature), and it opens the result as a new unsaved sequence like every other product.

- Synthesis check: a sequence, a profile, the limits as editable number boxes each marked UNVERIFIED, **Check**; issues; **Split into fragments** with a fragment table and **Save fragment order list**; the screening notice sits under the save button.
- CRISPR guides: a sequence and optional region, a nuclease from the PAM table, **Find guides**: a table ranked by score with the reasons; for the chosen guide, off-target counts against a chosen sequence and the cloning oligos with overhang options and **Save oligo order list**.

### 4.3 Domestication algorithm

Find the sites of the chosen enzymes in the whole sequence. For each site (leftmost first) list the codons of the coding range that overlap the site. For each such codon and each synonymous codon, apply the swap and keep it if the site is gone and the total site count fell (R-D3). Pick by R-D5. Repeat until no sites are left or a full pass changes nothing. Then try pairs of codons for sites still present, and then report what remains. Only the recognition sequence is tested, because the cut site follows from it. A site near the end of a linear sequence counts even when its cut would fall outside, since the sequence will be flanked by more DNA when it is used.

### 4.4 Order CSV columns

Oligos: `name,sequence_5to3,length_nt,gc_percent,notes`. Fragments: `name,sequence_5to3,length_bp,gc_percent,overlap_with_next_bp,notes`. Plain text, UTF-8, comma separated, `\r\n` line ends, quotes doubled inside quoted cells.

### 4.5 Heuristic guide score

Start at 100. Deductions (all in `crispr.LIMITS`, all rules of thumb): GC outside 40 to 70 % (0.8 points per percentage point outside); a run of four or more T (a stop signal for the common U6 promoter: 30 points, flagged); a run of five or more of any base, or four or more G (10 points); seed (PAM-proximal 8 bases) GC under 25 % or over 75 % (8 points); a hairpin in the guide at or below the `fold.hairpin` threshold (10 points); a guide that does not start with G when `u6` is set is reported as a note, not a deduction. The result is called a heuristic everywhere.

---

## 5. Honesty rules

### 5.1 Synthesis limits are not vendor facts

No vendor's current limits could be checked from here, so the shipped profiles are **generic starting values chosen for this program**, each marked `status: 'UNVERIFIED'`, `source: null`, `dateChecked: null`, with `dateEntered` set. The interface shows "UNVERIFIED generic starting value, check your supplier's current limits" beside every number and in every result. A person who has checked a limit edits the value in the data file, sets `status: 'VERIFIED'`, names the source and the date; the test of R-Y2 insists on all three.

### 5.2 Domestication and the table

Domestication changes only synonymous codons, but a synonymous change can still alter expression, splicing in a eukaryotic host, or a regulatory element. The result says so.

### 5.3 No published efficiency model

On-target models in the literature rest on fitted coefficients. They are not reproduced here because the values could not be checked from memory. The score is a set of plain rules (4.5). It is not a prediction of cutting.

### 5.4 PAM table

PAM sequences and citations were written from memory and are marked `verified: false` (the citation could be wrong in a volume or page); a test fails if an entry says `verified: true` without a `checkedAgainst` field. The table can be edited in the data file.

### 5.5 Screening

CloneBio does not build or keep a screening database and does not screen. The services named are open ones run by others; the entries are `verified: false` until the owner has checked the addresses. Opening one goes through the existing link confirmation. No sequence is sent by CloneBio.

---

## 6. Test plan

Files: `test/cloning-domesticate.test.js`, `test/cloning-synthesis.test.js`, `test/cloning-crispr.test.js`.

Hand-checkable numbers:
- Domestication: `ATG GGT CTC AAA TAA` (M G L K stop) has a BsaI site (GGTCTC) at base 4 (0-based 3). Swapping GGT for GGC, GGA or GGG, or CTC for CTA, CTT or CTG, each break it with one changed base; ties go to the alphabetical codon, so CTC becomes CTA (`ATGGGTCTAAAATAA`). Protein stays `MGLK*`.
- A site made only of Met and Trp codons cannot be removed (`remaining` has it).
- Property: random coding sequences of 300 to 900 bases, for BsaI, BsmBI, BbsI and SapI together, translation equal before and after, no codon outside the range changed, sites at or below the input count, and `remaining` equal to the sites actually still present.
- Synthesis: a 100 base sequence with a run of 12 A against a homopolymer limit of 10 reports one issue at the right range; splitting 2,000 bases with maximum 800 and overlap 30 gives 3 fragments whose joined overlaps rebuild the input (n = ceil((2000 - 30) / (800 - 30)) = 3).
- CRISPR: in `AAAA` + 20 bases + `TGG` + `CCCC` there is one forward guide with PAM TGG, and its cut is 3 bases before the PAM; the reverse complement gives one reverse guide at the mirrored place; guide oligos for a guide starting with A are `CACCG` + guide and `AAAC` + rc(guide) + `C`; a planted site with one mismatch is counted under 1.

---

## 7. Open questions for the owner

1. Synthesis limits: supply the limits you want as starting values for the suppliers you use, with the page and date, so they can be marked VERIFIED.
2. Whether the PAM table and its citations should be checked against the papers before release.
3. Whether the two new cards (synthesis check, CRISPR guides) are acceptable or should be sections of an existing card.
4. Which open screening services to name, and whether to name any.
5. Whether a guide's off-target search should accept a whole genome file (very large) or stay at the size of a plasmid or a locus.
6. Heuristic score weights (4.5): keep or adjust after trying real guides.

---

## 8. Not built (version 1)

The design canvas (C19) is dropped by owner decision. No bulge search. No Cas12a cloning oligo preset (custom overhangs work).

---

## 9. Build status

Built: every requirement above in `core` with tests (`test/cloning-domesticate.test.js`, `cloning-synthesis`, `cloning-crispr`), the two cards in `app/js/views/cloning-tab.js`, the order-list save (through `saveFile` in `app/js/app.js`), the Cloning user guide text, two inventory entries, and a real-app scenario (`test/e2e/scenarios/wave2-cloning-tools.js`).

Changed outside the new files: `app/js/core/diagnostic.js` `repeats` looks at no more than the first 60 places of a k-mer, because a tandem repeat made it very slow; results for ordinary sequences are unchanged.

Not built: see section 8. Not opted in to `// @ts-check` (the typed list is being changed by another change; add the new core files to `types/typed-files.json` afterwards). Not checked against the papers: the PAM table, the screening service addresses. Not seen by eye: the result tables of the three cards (the window was captured only down to the form; the structure is checked by the scenario). Not run on Windows.
