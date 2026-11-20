# Wave 0 / C1: One honest Tm model, with its conditions shown

Status: proposed. Owner: CloneBio maintainer. Scope: melting temperature (Tm) only. Hairpin and dimer estimates are touched only where they share the nearest-neighbour (NN) table.

## 1. Goal and non-goals

**Goal.** Every melting temperature the interface shows or uses for a decision comes from one implementation, is labelled with the model that produced it and the conditions assumed, says which part of the oligo was used, and is computed with salt and concentration terms taken from the published literature. Polymerase/buffer presets feed the same thermodynamic model and are labelled as approximations of vendor behaviour. Annealing-temperature guidance is separate from Tm and worded as advice.

**Non-goals.**
- Not a full thermodynamic fold or a mismatch-aware duplex predictor (internal mismatch tables stay out of scope; mismatched sites get a warning, not a number).
- No vendor-specific Tm "calculators" or proprietary buffer formulas. Presets are generic.
- No new design algorithm. Primer ranking logic in `pcr.js` keeps its structure; only the Tm it consumes changes.
- No change to hairpin/dimer scoring in step 1 to 3.
- No claim that a displayed Tm predicts the best annealing temperature of a given polymerase.

## 2. Current state

### 2.1 Model actually implemented (`app/js/core/primers.js`)

Measured by reading the code and running it (read-only scripts in the scratchpad).

- **NN set.** The unified parameters of SantaLucia (1998), table 1 (lines 18 to 23). I compared all ten unique stacks, both terminal initiation terms (G·C: ΔH 0.1, ΔS -2.8; A·T: 2.3, 4.1) and the symmetry term (-1.4 cal/K/mol) against the table as I remember it: they match. These values are from memory; **verify against the paper** (Proc Natl Acad Sci USA 95:1460-1465, table 1) before the golden tests are frozen.
- **Initiation.** Applied per terminal base pair, by whether the terminal base is G/C or A/T, which is the SantaLucia 1998 convention. The terminal-A·T penalty is applied to each end (so a primer ending in A or T at both ends gets it twice).
- **Salt.** `effectiveMonovalent` (line 34) = `mono + 120*sqrt(max(0, mg - dntp))` mM, the von Ahsen et al. (2001) form. The entropy correction is `0.368 * (N-1) * ln([Na+eq]/1000)` per line 48, where N-1 is the number of stacks. That equals the paper's `0.368 * N/2 * ln[Na+]` with N phosphates in the duplex. Tris is not counted (the von Ahsen form adds Tris/2). dNTP is treated as 1:1 chelator of Mg2+ (free Mg = Mg - dNTP, floor 0). Nothing checks the 0.05 to 1.1 M validity range.
- **Concentration.** `ct = conc/4` (non-self-complementary) or `conc` (self-complementary) with `conc` in nM; the symmetry term is applied only for self-complementary sequences. `DEFAULT_CONDITIONS` is `{mono 50, mg 1.5, dntp 0.8, conc 500}`. The settings label says "Primer (nM)" and the code comment says "each primer"; the equation uses it as the total strand concentration C_T in C_T/4. This is ambiguous (see 2.4).
- **Gas constant** 1.9872 cal/K/mol.
- **Cleaning.** `clean` deletes every character outside ACGT (line 28). `tm('ACGTNACGTACGTAGCT')` therefore silently equals the Tm of the 16-mer with the N removed (verified).
- **Failure modes.** `mono=0` with `mg<=dntp`, or `conc=0`, returns -273.15 (log of zero) instead of NaN plus a warning. Length < 2 returns NaN. Mg below dNTP is silently clamped to zero free Mg.
- **Ends.** No dangling-end or terminal-mismatch terms; tails are excluded by the callers (see 2.2), but nothing says so in the output.
- **Long DNA.** `dnaFacts` (line 152) uses NN up to 70 bases and `81.5 + 16.6 log10[Na+eq] + 0.41 GC% - 675/len` above that. This is a different model with a visible step: a 70-mer and a 71-mer of the same composition differ by 1.7 °C (80.2 vs 78.5), and the UI does not say which model applied (only the `method` string, which no view prints).
- **Test provenance.** `test/primers.test.js:7` compares 67 sequences under 5 condition sets against a reference-values fixture in `test/fixtures` (worst difference allowed 0.01 °C). It proves agreement with an external reference implementation of the same model, not agreement with the paper. NOTICE.md line 45 cites SantaLucia 1998 and von Ahsen 2001 and also names that reference program; the name must be removed from NOTICE.md in step 5 (it is outside this spec's output file, so no edit is made now).

### 2.2 Every call site of `tm()` and every display or decision that uses a Tm

| # | File:line | What | Tm of what | Decision or display |
|---|---|---|---|---|
| 1 | `app/js/core/primers.js:40` | definition `tm(seq, cond)` | perfect duplex of ACGT-only part | n/a |
| 2 | `primers.js:134` | `describe()` | whatever string it is given | field `tm` returned |
| 3 | `primers.js:156` | `dnaFacts()`, 8 to 70 bases | whole selection | displayed (workbench) |
| 4 | `primers.js:157` | `dnaFacts()` over 70 bases, own formula using `effectiveMonovalent` | whole selection | displayed |
| 5 | `app/js/core/pcr.js:64` | `bindingSites` `make()` | 3′ matched part (`annealed = p.slice(L-k)`) | site.tm, displayed |
| 6 | `pcr.js:136` | gapped sites | `p.slice(tail)`, includes mismatched/gapped primer bases treated as paired | site.tm; over-estimates for imperfect sites |
| 7 | `pcr.js:206-207` | `primerPenalty` via `describe` | binding part | decision: penalty `abs(tm - targetTm)` |
| 8 | `pcr.js:227, 265-266` | `designPair` | binding parts | decision: `maxTmDiff` 3 °C, penalty `1.5*diff` plus `3*(diff-3)` |
| 9 | `pcr.js:299, 304` | mutagenesis `grow()` | candidate flank | decision: first length with `Tm >= targetTm` |
| 10 | `pcr.js:321` | back-to-back mode | down vs up flank | warning if differ by > 3 °C |
| 11 | `pcr.js:323` | result `tm` | annealed part; **NaN in overlap mode** (no `annealed` key), so the table shows a dash | displayed |
| 12 | `app/js/core/cloning.js:307-308` | `bindBest` via `primerPenalty` | binding part | decision, then `tm` stored |
| 13 | `cloning.js:322-323` | primer objects | binding part, tail excluded | displayed |
| 14 | `cloning.js:339` | junction `tm` of the shared overlap | overlap, treated as equimolar duplex | displayed |
| 15 | `app/js/views/cloning-tab.js:326` | `designOverlapPrimers(pieces, { overlap })` | **no `conditions` passed**, so cloning always uses the built-in defaults and ignores Settings | displayed at 325-326 |
| 16 | `app/js/views/primers-pane.js:85, 88` | primer chips and hint | chips use `describe`; hint says tail is not counted | displayed |
| 17 | `primers-pane.js:101` | checklist, `tm(seq.slice(tail))` | pairing part | displayed |
| 18 | `primers-pane.js:134, 136-137` | PCR products, lowest Tm, hint "3 to 5 °C below it" | pairing part | displayed; advice text |
| 19 | `primers-pane.js:155, 206, 462, 190, 233` | target Tm input and pass-through to design | n/a | decision input |
| 20 | `primers-pane.js:179-180` | designed pairs | binding part | displayed |
| 21 | `primers-pane.js:219` | mutagenesis table "Tm (pairing part)" | annealed part | displayed |
| 22 | `primers-pane.js:287, 330` | site rows and the add-primer dialog | pairing part | displayed |
| 23 | `app/js/views/workbench.js:524-525, 700, 1137` | status bar, insert/edit preview, insert dialog | selection or inserted bases via `dnaFacts` | displayed |
| 24 | `app/js/library-store.js:22` and `settings-dialog.js:71-73, 130` | conditions storage and form | four numbers only | settings |
| 25 | tests: `test/primers.test.js:7-21, 64-75`; `test/pcr.test.js:28, 124-138, 167-189`; `test/cloning.test.js:266` | pin behaviour | | |

Search of `test/primerlist.test.js` and `test/primeralign.test.js` found no Tm use. `app/js/data/help.js:61, 67, 118, 126` mention melting temperature in prose only; line 126 says conditions are "in Settings > Primers" (not true for cloning, row 15).

### 2.3 Measured outputs (current code, default conditions 50 mM mono, 1.5 mM Mg, 0.8 mM dNTP, 500 nM)

"Mono-only" is the same oligo at 50 mM mono, no Mg or dNTP, 500 nM. "1 M ref" is the SantaLucia 1998 form at 1 M Na+ with the same concentration term. ΔH in kcal/mol, ΔS in cal/K/mol including initiation (and symmetry for self-complementary), ΔG at 37 °C from ΔH - 310.15 ΔS.

| Oligo | n | GC% | ΔH | ΔS | ΔG37 | Tm default | mono-only | 1 M ref |
|---|---|---|---|---|---|---|---|---|
| GTAAAACGACGGCCAGT | 17 | 53 | -133.6 | -360.7 | -21.73 | 58.00 | 52.76 | 67.42 |
| TAATACGACTCACTATAGGG | 20 | 40 | -148.8 | -411.2 | -21.27 | 53.14 | 47.72 | 62.90 |
| ACGTCAGTCAGGCTAGCTAC | 20 | 55 | -156.2 | -421.6 | -25.44 | 61.73 | 56.29 | 71.52 |
| ATTATAAATTTATAATAT (AT-rich) | 18 | 0 | -122.0 | -353.9 | -12.24 | 33.89 | 28.66 | 43.33 |
| GCCGGCGCCGGGCGCCGC (GC-rich) | 18 | 100 | -159.6 | -407.4 | -33.24 | 80.86 | 75.53 | 90.41 |
| GAATTCGAATTC (self-comp.) | 12 | 33 | -89.2 | -252.6 | -10.86 | 35.39 | 30.71 | 43.80 |
| CGCGAATTCGCG (self-comp.) | 12 | 67 | -101.2 | -273.8 | -16.28 | 52.99 | 48.37 | 61.25 |
| ACGTACGT (self-comp.) | 8 | 50 | -57.4 | -158.5 | -8.24 | 25.48 | 21.14 | 33.26 |
| CCATGGAGCTCAAGCTTGGATCCT | 24 | 54 | -185.2 | -496.9 | -31.09 | 66.97 | 61.24 | 77.28 |
| ATGCGTACGTTAGCCTAGGATCCAGTCAAT | 30 | 47 | -234.1 | -632.5 | -37.93 | 68.95 | 63.17 | 79.36 |
| GAATTC + 17-mer tail example (full 23-mer) | 23 | 48 | -183.6 | -497.1 | -29.42 | 64.34 | 58.89 | 74.13 |
| CGTTGA (hand-checkable) | 6 | 50 | -41.2 | -115.4 | -5.41 | 0.65 | -2.98 | 7.15 |

Other measurements:
- Same 17-mer, concentration convention: 500 nM gives 58.00 °C; 2000 nM (equivalent to using C instead of C/4 at 500 nM) gives 60.28 °C, so the convention is worth 2.3 °C.
- Mg step: 17-mer at 50 mM mono: no Mg 52.76; Mg 1.5 with dNTP 1.5 52.76 (all chelated); Mg 2.0 with dNTP 0.8 58.91; Mg 3.0 with dNTP 0.8 60.02.
- Reverse-complement symmetry holds to 1e-12 °C. Case and whitespace invariance holds.
- Prefix extension is **not** monotonic: in a 16-base repeating sequence, Tm falls when one base is added at n = 17, 28, 33 and 37 (for example 58.98 to 58.71 at 17), because a new terminal A·T pair swaps a favourable terminal G·C for an A·T penalty. Tandem-repeat extension by a whole unit was monotonic in all 49 tested cases. Property tests must therefore use whole repeat units, not single bases.
- Salt comparison with the literature corrections (my from-memory implementation of section 4.4; **verify against the papers**): at 50 mM mono only, the Owczarzy 2004 form gives 24.3 versus 28.7 °C for the AT-rich 18-mer and 80.9 versus 75.5 °C for the GC-rich one (current 0.368-term). For 0.7 mM free Mg with 50 mM mono, the Owczarzy 2008 form gave 60.1 versus 58.0 °C for the 17-mer and 89.5 versus 80.9 °C for the GC-rich 18-mer. Differences of 2 to 9 °C, strongly composition dependent, are the main reason users may see different numbers elsewhere; the model choice must be visible.

### 2.4 Suspicious or wrong things found

1. **Cloning ignores Settings** (row 15). Tm there always uses defaults.
2. **Mutagenesis overlap mode shows no Tm** (row 11) and `grow()` makes each flank separately reach the target, so the real primer is far hotter than the target with no number to say so.
3. **Imperfect sites** (row 6) get the Tm of a perfect duplex of the primer bases: an upper bound shown as a plain number.
4. **N and other symbols are deleted** by `clean`, silently shortening the oligo.
5. **Zero salt or zero concentration** returns -273.15, a plausible-looking number.
6. **`conc` semantics are ambiguous.** It is used as C_T in C_T/4. For a primer in large excess over template (PCR), the physically appropriate term is ln(C_primer - C_template/2) ≈ ln(C_primer), which is ln 4 larger inside the log than the code's. The code's convention is common but should be a named choice, not an accident.
7. **dnaFacts model switch at 70/71 bases** with a 1.7 °C step and no label.
8. **No validity-range checks** (the 0.368 correction is derived for roughly 0.05 to 1.1 M Na+; the von Ahsen conversion for up to a few mM Mg; the equivalent of 1.5 mM Mg with 0.7 mM free is 150 mM, outside the original fit range of the paper's monovalent correction but inside typical use).
9. **Terminal A·T penalty applied at both ends** is correct per the paper but the first-base rule makes Tm depend on where the primer starts; the interface should not suggest a precision beyond about ±1 °C.
10. **Help text** line 126 and the hint at `primers-pane.js:137` assert generic advice ("3 to 5 °C below") without saying which Tm.

## 3. Requirements

Numbering is stable for tests (`R-n`).

- **R1 (MUST)** One function `thermo.tm` is the only place that evaluates an NN Tm. `primers.js`, `pcr.js`, `cloning.js`, mutagenesis and all views obtain Tm through it or through wrappers that call it. A test greps `app/js` for `NN[`, `INIT_GC` and `Math.log(` near `dH` outside the module and fails on any other copy.
- **R2 (MUST)** Every result carries `model` (string id), `assumptions[]` (human-readable lines), `warnings[]`, and `parts` (which sequence and which role).
- **R3 (MUST)** Every Tm shown in the interface has an adjacent or hover label of the model and conditions (section 7). No unlabelled Tm column remains.
- **R4 (MUST)** The conditions object is complete (section 5), persisted, and the same object is passed by every caller. Cloning must use the stored conditions (fixes 2.4 item 1).
- **R5 (MUST)** Salt handling follows section 4: monovalent entropy correction, Mg2+ via the selected model, free Mg after dNTP chelation, with range checks.
- **R6 (MUST)** The concentration model is explicit: `equimolar` (C_T/4), `primerExcess` (ln of C_primer - C_template/2) and self-complementary (C_T with symmetry term ΔS -1.4). Selection of self-complementary is by sequence, not by user.
- **R7 (MUST)** Zero or negative inputs, non-ACGT symbols and length < 2 return `tm: NaN` with a warning; no -273.15 results. Symbols other than ACGT are not silently deleted (case and whitespace are removed).
- **R8 (MUST)** Terminal and dangling-end policy (section 4.7) is stated in `assumptions[]` on every result.
- **R9 (MUST)** Additive corrections (DMSO, formamide) are applied only when set, are returned separately (`additiveShift`), and are labelled advisory; the core NN Tm is shown without them alongside.
- **R10 (MUST)** The result distinguishes `full`, `binding` (template-binding part), `overlap` roles, and says which was used in each view.
- **R11 (MUST)** Imperfect sites are marked `upperBound: true` with a warning; the view prefixes "up to".
- **R12 (MUST)** Annealing-temperature guidance is a separate function, worded as advice (section 8); no Tm column is renamed "annealing temperature".
- **R13 (MUST)** Numbers from different models or different conditions are never shown in one column without a label (7.4). If a column mixes them the view must split it or add a per-row model tag.
- **R14 (MUST)** Step 1 changes no number at the default conditions (tolerance 1e-9 °C) for any existing test.
- **R15 (SHOULD)** Presets are defined in a data module and are selectable in Settings; selecting one writes the numeric fields and records `preset` id; editing a numeric field sets preset to `custom`.
- **R16 (SHOULD)** `dnaFacts` names its method and gives a label; the 70/71 step is either removed (single NN model to 120 bases, then length formula) or labelled.
- **R17 (SHOULD)** The Owczarzy-form salt models are selectable after golden values are verified; default stays on the current model until the owner decides (Open question Q1).
- **R18 (SHOULD)** Design target-Tm search and pair matching use `binding` Tm only, as now, and state so in the design form.
- **R19 (MAY)** Equilibrium free-Mg solver using a dNTP-Mg association constant.

## 4. The thermodynamic model

### 4.1 Symbols and units
- n: bases of the paired region, S: its sequence 5′→3′ (A,C,G,T).
- ΔH in kcal/mol; ΔS in cal/(K mol); ΔG in kcal/mol; T in K.
- R = 1.9872 cal/(K mol) (SantaLucia 1998 uses 1.987; the difference is below 0.01 °C in typical cases; keep 1.9872 for continuity and say so in the test tolerances).
- Concentrations: mM for ions, nM for oligos at the API; molar in equations.

### 4.2 Duplex sums
ΔH = Σ_{i=1..n-1} ΔH(S_i S_{i+1}) + ΔH_init(5′ end) + ΔH_init(3′ end), same for ΔS. The ten distinct stacks are read from table 1 of SantaLucia (1998), reproduced in `NN` (values listed in 2.1; verify against the paper). Initiation: for each terminal pair, if G·C use (ΔH 0.1, ΔS -2.8); if A·T use (2.3, 4.1). If S equals its reverse complement, ΔS += -1.4 (symmetry correction).

### 4.3 Tm equation (two-state, 1 M reference then salt corrected)
Tm(K) = 1000·ΔH / (ΔS_salt + R ln(C_eff)) with ΔS_salt = ΔS + 0.368 · (n-1) · ln([Na+]_eq / 1 M).
- Equimolar non-self-complementary: C_eff = C_T / 4, C_T the sum of both strand concentrations (Marky and Breslauer 1987, and SantaLucia 1998).
- Self-complementary: C_eff = C_T where C_T is the total strand concentration (symmetry term applied).
- Primer in excess of template (C_primer > C_template): C_eff = C_primer - C_template/2, approximated as C_primer when template is below about 10 percent of primer. (Derivation: at the midpoint half of the limiting strand is duplexed, so the free excess strand is C_primer - C_template/2.)
- Tm in °C = Tm(K) - 273.15.
- ΔG(37 °C) = ΔH - 310.15·ΔS/1000 (for display and for the hand-calculation tests).

### 4.4 Monovalent and divalent salt (what to transcribe)
Models, selectable as `saltModel`:

1. **`sl98-vonahsen` (current, default through step 4).** [Na+]_eq = [Mono] + [Tris]/2 (Tris optional, default 0 to preserve numbers) + 120 · sqrt([Mg]_free) in mM, with [Mg]_free = max(0, [Mg] - [dNTP]); entropy correction as 4.3. Sources: SantaLucia 1998 (the 0.368 per-phosphate-pair coefficient), von Ahsen, Wittwer, Schütz 2001 (Clin Chem 47:1956, the 120·sqrt term, dNTP chelation 1:1).
2. **`owczarzy`.** Monovalent: Owczarzy et al. 2004 (Biochemistry 43:3537), equation form
   1/Tm(Na) = 1/Tm(1 M) + (4.29 f_GC - 3.95)·1e-5 · ln[Na+] + 9.40e-6 · (ln[Na+])², with [Na+] in M, f_GC fraction of G·C, Tm in K. Stated range about 0.05 to 1.1 M. Divalent: Owczarzy et al. 2008 (Biochemistry 47:5336) (verify coefficients against the paper before coding):
   1/Tm(Mg) = 1/Tm(1 M) + a + b·ln[Mg] + f_GC·(c + d·ln[Mg]) + (1/(2(N_bp - 1)))·(e + f·ln[Mg] + g·ln²[Mg]),
   with a = 3.92e-5, b = -9.11e-6, c = 6.26e-6, d = 1.42e-5, e = -4.82e-4, f = 5.25e-4, g = 8.31e-5 (these are from memory; **verify against the paper**). The paper's mixed-cation regime uses R = sqrt[Mg]/[Mon]: R < 0.22 use the monovalent equation; 0.22 ≤ R < 6 use a, d, g modified by [Mon] (the three modified expressions are in the paper; do not rely on memory, transcribe them); R ≥ 6 use the Mg equation above. The Tm(1 M) in those formulas is the NN Tm at 1 M Na+ with the same concentration term. Stated Mg range about 0.5 to 600 mM (verify).
3. **`sl98-mono-only`** reference: [Mg] ignored; for comparison tests only.

**Free Mg.** `freeMg = 'subtract'` (current): max(0, Mg - dNTP). Optional `'equilibrium'`: solve Mg_f from Mg_tot = Mg_f + C, dNTP_tot = d_f + C, C = K·Mg_f·d_f with K the Mg-dNTP association constant (order 1e4 M⁻¹ at neutral pH; verify; expose as a parameter, default 3e4 pending verification). The subtract rule is the K → ∞ limit. Primer and template phosphate binding of Mg is neglected (state this in assumptions).

**Ranges and out-of-range behaviour.** Compute anyway but add a warning when: [Na+]_eq or mono outside 0.05 to 1.1 M (for `sl98-*`), Mg_free > 10 mM or Mg_free = 0 with mono < 20 mM (very low salt), length < 8 or > 60, any concentration ≤ 0 (then NaN), primer concentration outside 10 nM to 10 µM. The warning text says "outside the range the published correction was fitted to; treat the number as a rough guide".

### 4.5 Tm of tailed primers
`tmTailed(full, { annealedLength | template })` returns three roles: `binding` (the 3′ matched part, used for annealing in the first cycles and for design targets), `full` (the whole primer against its perfect complement, which is what binds in later cycles once the tail has been copied) and, if requested, `tail` excluded. Both numbers are always given; views choose by role.

### 4.6 Overlap Tm
`tmOverlap(overlapSeq, cond)` treats the overlap as a fully complementary equimolar duplex: C_eff = C_T/4 with C_T taken from `cond.overlapConc_nM` (default = `primer_nM` until the owner decides, Q4). It carries `role: 'overlap'`. The overlap region is not extended by a polymerase in the same way, so no annealing-temperature advice is derived from it (section 8).

### 4.7 Terminal mismatch and dangling-end policy
- Tm is for a perfectly paired region only. Primer bases beyond it (5′ tails, unpaired bases) are excluded.
- Dangling-end and terminal-mismatch contributions (Bommarito, Peyret, SantaLucia 2000, Nucleic Acids Res 28:1929; Peyret et al. 1999, Biochemistry 38:3468; Allawi and SantaLucia 1997-1998) are not included in the default model. `assumptions[]` says so. A later step may add a `dangling` option reading those tables; it is not required here.
- Imperfect sites: `upperBound: true`, warning "contains mismatches or gaps; Tm of a perfect duplex of these bases is an upper bound".

### 4.8 Additives (advisory)
Applied after the core Tm and returned as `additiveShift`, never mixed into `tm`:
- DMSO: about -0.5 to -0.75 °C per 1 percent (v/v) (from the literature, verify before shipping; default -0.6).
- Formamide: about -0.6 to -0.7 °C per 1 percent (v/v) for DNA (default -0.65, verify).
- Betaine or others: no correction; shown as "no correction available".
The interface shows both "Tm (model)" and, when additives are set, "adjusted by about -X °C (advisory)". The coefficients are user-editable in a "Custom correction" field.

### 4.9 Citations to transcribe from
1. SantaLucia J Jr (1998) Proc Natl Acad Sci USA 95:1460-1465: NN table, initiation, symmetry, salt coefficient 0.368.
2. SantaLucia J Jr, Hicks D (2004) Annu Rev Biophys Biomol Struct 33:415-440: review, conventions.
3. von Ahsen N, Wittwer CT, Schütz E (2001) Clin Chem 47:1956-1961: Mg and dNTP effective monovalent.
4. Owczarzy R et al. (2004) Biochemistry 43:3537-3554: monovalent.
5. Owczarzy R et al. (2008) Biochemistry 47:5336-5353: Mg2+ and mixed.
6. Marky LA, Breslauer KJ (1987) Biopolymers 26:1601-1620: concentration term.
7. Bommarito S, Peyret N, SantaLucia J Jr (2000) Nucleic Acids Res 28:1929-1934: dangling ends.
8. Peyret N et al. (1999) Biochemistry 38:3468-3477 and Allawi HT, SantaLucia J Jr (1997) Biochemistry 36:10581: mismatches (reference only).
9. Rychlik W, Spencer WJ, Rhoads RE (1990) Nucleic Acids Res 18:6409-6412: annealing-temperature relation (section 8).
10. Additive coefficients: cite the specific studies chosen after verification (candidates: Chester and Marshak 1993, Anal Biochem 209:284; Blake and Delcourt 1996, Nucleic Acids Res 24:2095). **verify against the papers**.

## 5. Conditions object

```json
{
  "schema": 2,
  "preset": "generic-taq",
  "nn": "sl98",
  "saltModel": "sl98-vonahsen",
  "freeMg": "subtract",
  "mono_mM": 50, "tris_mM": 0, "mg_mM": 1.5, "dntp_mM": 0.8,
  "primer_nM": 500, "template_nM": 0,
  "strandModel": "ct4",
  "overlapConc_nM": null,
  "additives": { "dmso_pct": 0, "formamide_pct": 0, "customShiftPerPct": null }
}
```

- `strandModel`: `"ct4"` (current behaviour: C_T = primer_nM, C_eff = C_T/4, the default so step 1 is neutral), `"primerExcess"` (4.3), or `"equimolar"` (C_T = 2 × primer_nM). Labels say "each primer 500 nM, C/4 form" so the ambiguity of 2.4(6) disappears.
- Old stored object `{mono, mg, dntp, conc}` (key `clonebio.pcrConditions`, or the same object in the settings file once spec 01 ships): `normalise()` maps `mono to mono_mM, mg to mg_mM, dntp to dntp_mM, conc to primer_nM`, sets `schema: 2`, `preset: "custom"` unless the numbers equal a preset exactly, in which case that preset id. The old key is read, never rewritten with fewer fields; the new object is written under the same key (the loader accepts both shapes), so a downgrade still finds `mono, mg, dntp, conc` because the writer also writes those four legacy fields.
- Defaults equal the current `DEFAULT_CONDITIONS` so every existing test passes unchanged.

### 5.1 Presets (generic; labelled as approximations)

Presets set numeric fields and an `annealRule` (section 8). They do not claim to reproduce any manufacturer's buffer or Tm rule.

| id | Label | mono_mM | mg_mM | dntp_mM | primer_nM | annealRule | Note shown in UI |
|---|---|---|---|---|---|---|---|
| `generic-taq` | Standard thermostable polymerase, generic buffer | 50 | 1.5 | 0.8 | 500 | Tm(lower) - 5 | "Generic approximation. Your enzyme's own instructions take priority." |
| `generic-taq-highmg` | Same, higher Mg2+ | 50 | 2.5 | 0.8 | 500 | Tm(lower) - 5 | as above |
| `generic-proofreading` | Proofreading high-fidelity polymerase, typical buffer | 50 | 2.0 | 0.8 | 500 | Tm(lower) + 3 (capped) | "Approximation only: these enzymes often work best a few degrees above the lower primer Tm, and their buffers are not fully described by these numbers." |
| `reference-1M` | Reference: 1 M Na+, no Mg | 1000 | 0 | 0 | 1000 | none | for checking against the paper's tables |
| `custom` | User-defined | any | any | any | any | user rule | |

The exact numbers of the proofreading and high-Mg presets are placeholders chosen to be typical; Q2 asks the owner to confirm or edit them. The buffer's monovalent content is often not published, so the proofreading preset must keep its disclaimer.

**Persistence.** Stored through the `store` layer as part of the app's settings (spec 03 layer rule): today in `localStorage` under `clonebio.pcrConditions` via `libraryStore.setConditions`, and after the files-as-library work (spec 01) in the settings file in the app's data folder, with the same object and the same migration; the conditions are never written into the user's `.gb` files and nothing depends on browser storage; `getConditions()` returns the normalised schema-2 object. A preset change writes all fields. `onChange` redraw already exists (`primers-pane.js:476`).

**Showing a preset.** The footer (7.2) shows "Preset: Standard thermostable polymerase, generic buffer (approximation)" or "Custom" when edited. The settings pane shows the preset select, the numeric fields, and the annealing rule in a read-only line.

## 6. API

New module `app/js/core/thermo.js` (UMD, pure, no DOM). `primers.js` keeps its exports.

```js
// Core
thermo.tm(seq, conditions?) -> {
  tm: Number|NaN,            // °C, core model, no additives
  model: 'sl98+vonahsen',    // id, includes salt model and strand model
  conditions: {...},         // the normalised object actually used
  assumptions: String[],     // e.g. 'Nearest-neighbour set: SantaLucia 1998 (unified)', 'Na+ equivalent 150 mM (50 mM + Mg 0.7 mM free)', 'No dangling ends or mismatches', ...
  warnings: String[],
  parts: { role: 'full'|'binding'|'overlap', seq: String, from: Number, to: Number },
  upperBound: Boolean,
  additiveShift: Number|null // advisory °C, only if additives set
}
// Tail-aware
thermo.tmPrimer(fullSeq, { annealedLength|template, site? }, conditions?) -> {
  full: Result, binding: Result, usedFor: 'binding', tail: String
}
// Overlap
thermo.tmOverlap(overlapSeq, conditions?) -> Result   // role 'overlap', strand model equimolar
// Helpers
thermo.normaliseConditions(old|new) -> schema 2 object
thermo.describeConditions(conditions) -> { footer: String, tooltip: String, lines: String[] }
thermo.annealing(results, conditions) -> { suggestion: Number|NaN, text: String, basis: String }   // section 8
thermo.PRESETS, thermo.MODEL_IDS
```

**Backward compatibility.** `primers.tm(seq, cond)` becomes `thermo.tm(seq, cond).tm` and keeps its present contract (a number; NaN for length < 2; case and whitespace tolerant). `primers.conditions`, `DEFAULT_CONDITIONS` and `effectiveMonovalent` remain exported and delegate. In step 1 (behaviour-neutral) the new module wraps the existing code; the wrapper preserves the quirk that non-ACGT characters are removed (flagged in a warning, not a number change); the NaN-on-zero fix (R7) is its own step because it changes an edge-case output.

Callers migrate by replacing `pr.tm(x, cond)` with `thermo.tm(x, cond)` or `thermo.tmPrimer`; `pcr.js:64, 136`, `cloning.js:339`, `pcr.js:299` get the richer object stored on the site (`site.tmInfo`) alongside the existing `site.tm` number so views and tests continue to read `tm`.

## 7. Interface requirements

### 7.1 Where the model appears
- **Tooltip on every Tm:** title text from `describeConditions().tooltip`, for example "Tm 58.0 °C. Nearest-neighbour (SantaLucia 1998), 50 mM K+/Na+, 1.5 mM Mg2+ (0.7 mM free after 0.8 mM dNTP), 500 nM primer, no additives. Of the pairing part (17 bases)."
- **Footer line under every table or panel that shows Tm** (exact wording, see 7.2).
- **Details popover** (a small "i" next to the footer, keyboard reachable): lists `assumptions[]`, `warnings[]`, the equations in one line each with the citations, the equivalent monovalent concentration, and ΔH, ΔS, ΔG37 for the part used.

### 7.2 Standard footer (exact text)
`Tm: nearest-neighbour model (SantaLucia 1998), {saltLabel}; {mono} mM Na⁺/K⁺, {mg} mM Mg²⁺, {dntp} mM dNTP, {primer} nM primer ({strandLabel}){additives}. Preset: {presetLabel}. Part used: {partLabel}. Calculated Tm is an estimate; other tools can differ by several °C.`

- `{saltLabel}`: "salt correction of von Ahsen 2001" or "Owczarzy 2004/2008".
- `{strandLabel}`: "C/4 form" | "primer in excess" | "equimolar strands".
- `{additives}`: empty, or "; DMSO 5% (advisory shift about -3 °C, not included in the Tm shown)".
- `{partLabel}`: "pairing part of each primer (a 5′ tail is not counted)" | "whole primer" | "shared overlap".
- When Mg² is 0 and dNTP > 0 or free Mg is zero, add "No free Mg²⁺ after dNTP binding".

### 7.3 Per-view requirements
- Primer chips, check list, site rows, add-primer dialog: label "Tm (pairing part)"; show "up to" for `upperBound`.
- Design pairs: "Tm of the pairing part".
- Mutagenesis table: overlap-mode primers show Tm of each flank and of the whole primer (fixes 2.4 item 2), each labelled.
- Cloning primers table: column "Tm (pairing part)"; joints column "Tm (shared overlap)". Both must receive stored conditions.
- Status bar and insert preview: "Tm {x} °C ({method})" where method is "nearest-neighbour" or "long-DNA formula (rough)".
- Settings: preset select; the numeric fields; the salt model select; additive fields with "advisory" help text.

### 7.4 Mixing rule
A table column or sentence may contain Tm values from only one (model, conditions, part) triple. If a view has to show two roles (pairing part and whole primer, or core and additive-adjusted) it uses separate labelled columns or inline text with the label. A test walks the view modules and fails if a `Tm` header lacks a part label.

## 8. Annealing-temperature guidance

**Defined.** A starting suggestion for the annealing step, from `annealRule` of the active preset applied to the lower of the two binding-part Tm values of a pair:
- standard rule: Tm(lower) - 5 °C, shown as a range Tm - 5 to Tm - 3 (today's text says 3 to 5 °C below);
- proofreading-style rule: Tm(lower) + 3 °C, capped at the extension temperature minus 2;
- optional two-step approximation for long, high-Tm primers: Ta = 0.3·Tm(primer, lower) + 0.7·Tm(product) - 14.9 (Rychlik, Spencer and Rhoads 1990), where Tm(product) uses the long-DNA formula with the preset's salt. Offered only when a product exists and clearly labelled as one published empirical relation.

**Not defined.** No "optimal annealing temperature", no per-polymerase promise, no use of the full-primer or overlap Tm for annealing guidance, no guidance for overlap assembly steps.

**Wording** (exact): "Starting point for annealing: {x} to {y} °C. This is advice from a general rule for the chosen preset, based on the lower primer Tm of the pairing parts ({tm} °C); follow your polymerase's own instructions and optimise with a gradient." If a primer has an imperfect site: "One primer pairs imperfectly; the real Tm is lower."

## 9. Test plan

**9.1 Regression pins (step 1, before any change).** Add `test/tm-regression.test.js` that stores today's outputs for the 12 oligos in 2.3 under the default conditions and under the five fixture condition sets, to 1e-9 °C, in a checked-in JSON. Also pin: `dnaFacts` at 69, 70, 71 bases (including the 1.7 °C step), cloning junction Tm, and mutagenesis `tm` fields (NaN in overlap mode). Differences introduced later must edit this file deliberately with a note in the commit message.

**9.2 Hand-derivable golden values** (computed by hand from the table and checked with the code today):
- CGTTGA: stacks CG, GT, TT, TG, GA give ΔH -43.6, ΔS -116.7; terminal C·G adds (0.1, -2.8), terminal A·T adds (2.3, 4.1); total ΔH -41.2, ΔS -115.4; ΔG37 = -41.2 + 310.15·0.1154 = -5.41 kcal/mol (tolerance 0.01). At 1 M Na+, 1000 nM (C/4 form) Tm = 9.80 °C (tolerance 0.05, R differences). **verify against the paper's tables before freezing.**
- CGCGAATTCGCG (self-complementary): includes symmetry -1.4; ΔG37 -16.28 before salt; Tm at 1 M, 1000 nM, C_eff = C_T is 62.78 °C (tolerance 0.05).
- GTAAAACGACGGCCAGT at 1 M, 1000 nM: 68.62 °C (tolerance 0.05); at 50 mM mono, no Mg, 250 nM: 51.67 °C.
- ACGTCAGTCAGGCTAGCTAC at 1 M, 1000 nM: 72.57 °C; ΔG37 -25.44.
- Owczarzy forms: golden values are to be taken from the worked examples in the papers when the coefficients are verified; until then, tests assert only properties (below) for `owczarzy`.

**9.3 Property tests.**
- Reverse-complement symmetry: Tm(S) = Tm(rc(S)) to 1e-9.
- Case, whitespace and RNA-U invariance (U rejected, with a warning, not converted unless the owner says so).
- Salt monotonicity: Tm increases with mono and with free Mg, for each salt model. Mg with dNTP ≥ Mg gives the no-Mg value.
- Concentration monotonicity: Tm increases with primer_nM, for each strand model.
- Length: Tm(U×(k+1)) > Tm(U×k) for tandem repeats of ≥4-base units (49/49 today). Single-base extension is explicitly **not** asserted (2.3).
- Self-complementarity: a palindrome gets the symmetry term and C_T (not C_T/4); a near-palindrome does not.
- Zero or negative salt/concentration, length < 2, symbols outside ACGT: NaN plus a warning.
- Additive shift is returned separately and never alters `tm`.
- `strandModel: primerExcess` at 500 nM equals `ct4` at 2000 nM (algebraic identity, today's 60.28 °C for the 17-mer).

**9.4 Routing tests.** A source-scan test fails if any file outside `thermo.js` contains an NN table, `INIT_GC`/`SYMMETRY`, or a Tm equation. A second test stubs `thermo.tm` and checks that `bindingSites`, `designPair`, `designMutagenesis` (both modes), `designOverlapPrimers`, `dnaFacts` and `describe` each call it (spy count > 0). A test that `designOverlapPrimers` called through the view passes stored conditions (extract and unit test the argument builder; fixes 2.4 item 1).

**9.5 Interface tests (jsdom or string tests of the view builders).** Every rendered Tm header contains a part label; the footer text matches the exact template in 7.2 for each preset; changing preset changes the footer; imperfect sites render "up to".

**9.6 Fixture.** The existing 67-case reference-values fixture remains and runs against the `sl98-vonahsen` model forever; add a note in the test that it checks the model implementation, not the published table.

## 10. Rollout (small, shippable)

1. **Behaviour-neutral.** Add `thermo.js` as a wrapper delegating to the current code; add `describeConditions`; add the regression pins (9.1); route all callers through `thermo.tm` (R1) with no number changes; add the source-scan test. No UI change. Size S.
2. **Wire cloning to stored conditions** and fix the overlap-mode mutagenesis Tm display (adds numbers where there were dashes; documented). Size S.
3. **Labels:** footer, tooltips, part labels, "up to" for imperfect sites, `dnaFacts` method label, the mixing rule test. No number changes. Size M.
4. **Conditions schema 2 and presets** with normalise and migration, settings form, annealing guidance text from the preset rule, replacing the hint at `primers-pane.js:137`. Numbers unchanged for `generic-taq`. Size M.
5. **Edge-case honesty:** NaN plus warnings (R7), range warnings, non-ACGT warning, NOTICE.md and help text revised (remove naming of other software; cite the papers in 4.9). Changes edge outputs only. Size S.
6. **Literature salt models and strand models:** `owczarzy` and `primerExcess`, free-Mg equilibrium option, golden values taken from the papers, selectable in Settings. Defaults unchanged. Size L.
7. **Additives (advisory)** and the optional product-based annealing relation. Size M.
8. **Decision step:** if the owner chooses (Q1/Q3), switch the default model; this is the only step that changes default numbers, with a changelog entry and a one-time notice in the interface. Size S.

## 11. Risks

- **Users compare with other calculators** and see differences of 2 to 9 °C from salt model, concentration convention, NN set and ΔG-vs-Tm rounding. Mitigation: the footer and popover state the exact model; the popover includes a plain paragraph: "Different tools use different nearest-neighbour sets, salt corrections and concentration conventions, so the same primer can show several degrees' difference. What matters is using one model consistently when comparing your own primers." The reference-1M preset lets users reproduce textbook tables.
- **Preset misread as vendor-validated.** Mitigation: the word "approximation" and the generic names; no vendor names; owner reviews text (Q2).
- **Default-change shock** (step 8). Mitigation: keep defaults until the owner decides; changelog.
- **Coefficients mis-transcribed from memory.** Mitigation: every from-memory number in this spec is tagged "verify"; golden values from the papers are a gate for step 6; the Owczarzy models ship disabled until then.
- **Persisted objects.** Old key shape must keep loading (migration test).
- **Design behaviour shifts.** Target Tm search and 3 °C pair thresholds respond to any model change; step 1 to 5 keep numbers; step 6+ affects only non-default selections.
- **Tm of imperfect sites** over-promising: handled by `upperBound`.

## 12. Open questions for the owner (with recommended answers)

- **Q1.** Make the Owczarzy salt model the default after verification? Recommended: no for now; keep `sl98-vonahsen`, offer Owczarzy as selectable, revisit with user feedback.
- **Q2.** Are the preset numbers (esp. proofreading, 2.0 mM Mg, +3 °C rule) acceptable? Recommended: ship as generic placeholders with the disclaimer, allow editing, no vendor claims.
- **Q3.** Concentration convention default: C/4 with C = primer (today) or primer-in-excess? Recommended: keep C/4 as default (continuity and common practice), expose primer-in-excess; label both. Decided 2026-11-21: recommended answer.
- **Q4.** Concentration for overlap duplexes: primer concentration or a separate default (for example 10 nM)? Recommended: separate `overlapConc_nM`, default equal to primer_nM until you choose.
- **Q5.** Show additive corrections at all? Recommended: yes, advisory, off by default.
- **Q6.** Should `dnaFacts` extend NN to 120 bases and drop the 70/71 step? Recommended: yes, NN to 120 with a "rough above 60" warning, long formula beyond. Decided 2026-11-21: recommended answer.
- **Q7.** Tris term (Tris/2) in the equivalent monovalent: include? Recommended: field present, default 0, so numbers do not change.
- **Q8.** Accept "up to" for imperfect sites or hide the Tm? Recommended: show with "up to".

## 13. Definition of done

- Only `thermo.js` contains an NN Tm implementation (R1 test green).
- Every Tm in the interface has the footer or tooltip with model, conditions and part (R3, 9.5 tests green).
- Cloning, mutagenesis (both modes), design and PCR all honour stored conditions and show labelled Tm.
- Conditions migrate from the old shape without loss; presets work and are labelled approximations.
- Annealing guidance is separate, worded per section 8.
- Golden values from the papers verified (or flagged as deferred) and the regression pins updated deliberately.
- NOTICE.md and help text updated; no other software or company name appears in the spec or the interface text.
- `node --test` is green; step 1 shows zero numeric diff.

## 14. Effort estimate

| Step | Size |
|---|---|
| 1 Wrapper, routing, pins | S |
| 2 Cloning conditions, mutagenesis Tm | S |
| 3 Labels, footer, tooltips, tests | M |
| 4 Schema 2, presets, annealing text | M |
| 5 Edge-case honesty, notices | S |
| 6 Literature salt and strand models, golden values | L |
| 7 Additives, product-based annealing relation | M |
| 8 Default change (owner decision) | S |
