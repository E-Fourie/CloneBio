# Numerical verification of the newer analysis modules (2026-12-24)

Reference tools lived in a throw-away venv: primer3-py 2.4.0, Biopython 1.89, ViennaRNA 2.8.0 (wheel), scipy/numpy, the official `mcp` Python SDK 2.4.1.
Scripts that reproduce every number are in `scripts/verify/` (run each with the venv's python and the path to a built `clonebio`).
Committed offline tests: `crates/clonebio-core/tests/verify_primer3.rs`, `verify_independent_crispr.rs`, `rnafold.rs`; fixtures in `tests/fixtures/` (`primer3_crosscheck.json`, `nnls_scipy.json`, `rnafold_crosscheck.json`, `independent/`).

## A. Verified against an independent tool

| Claim | Method | Result | Deviation |
|---|---|---|---|
| qPCR/LAMP primer Tm = SantaLucia 1998 NN + Owczarzy salt (+ von Ahsen free Mg) | 79 oligos (19 real: M13, T7, SP6, pUC… + 60 random 18-30 nt, GC 30-70 %) through `clonebio tm`, under 3 buffer conditions, vs `primer3.calc_tm(tm_method=santalucia, salt_corrections_method=owczarzy)` | identical | max 0.00 C on the CLI's 2-decimal output (0.05 C on the 1-decimal values the designers store). vs primer3's *default* salt method (`santalucia`): up to 2.3 C with Mg, 4.2 C without — a different salt model, not an error. Module docs now say which model is used. |
| GC % of oligos | same 79 oligos | identical | 0.0 |
| Primer hairpin dG, self-dimer dG (qPCR/LAMP screens) | same 79 oligos vs `calc_hairpin` / `calc_homodimer` (37 C, same salts) | **screen only, not the same model**: Pearson r 0.86 (hairpin), 0.81 (dimer); means -0.48 vs -0.89 (hairpin) and -5.1 vs -5.7 kcal/mol (dimer) | per-oligo up to 3.0 (hairpin) and 7.7 kcal/mol (dimer). Ours is the more permissive screen: at dG < -2, 74/79 flags agree and the 5 differences are all primer3-only; at dimer < -6, 66/79 agree (11 primer3-only, 2 ours-only). Do not read these two numbers as primer3 values; the Tm and the pairing limits are the trustworthy part. |
| LAMP geometry and assembly (F3/F2/F1c/B1c/B2/B3, FIP, BIP, LF, LB) | `scripts/verify/lamp_check.py`: 5 templates (3 random of GC 0.40/0.50/0.55, 2 golden-corpus records), 15 sets, 855 independent checks with Biopython reverse_complement: FIP = rc(F1 region)+TTTT+F2; BIP = B1c+TTTT+rc(B2c); order along the target; amplicon 120-160, loops 40-60, outer gaps 0-60; lengths, GC, Tm windows (primer3), uniqueness on both strands, 5-base end dG (own SL98 table), loop primer placement and strand | 0 failures | Tm vs primer3 max 0.05 C; end dG within 0.2 kcal/mol of the table sum |
| Cas13 design | `design_check.py`: 20 random targets (Lwa 28/23 nt, Rfx 30/22 nt), 3958 guides: spacer = rc(site), 1-based coordinates, RNA letters, GC, 5'/3' flanks (PFS), "passing" count by an independent filter (GC window, no UUUU/GGGG in the spacer) | 0 failures | none |
| Prime-edit design (substitution, deletion, insertion; both strands) | `design_check.py`: 20 random targets, 85 pegRNA designs, Biopython recomputation: spacer+NGG position, nick = 3 bp 5' of PAM, `nick_after` in top-strand coordinates for both strands, `nick_to_edit`, PBS (8-15 nt) = rc of the bases 5' of the nick, RTT = rc of the *edited* sequence from the nick through the edit + 10 nt homology, RTT-first-C warning, pegRNA = spacer+scaffold+RTT+PBS, nicking guides on the opposite strand, PE3 40-90 and PE3b >= 10 nt, PE3b guides absent from the unedited sequence | 0 failures (about 26 000 checks with Cas13) | none; no off-by-one found |
| RNA folding MFE and loop-by-loop energy | existing 49-sequence fixture re-run, plus 20 new random sequences (25-160 nt, GC 35/50/65 %) folded with ViennaRNA 2.8.0 `RNA.fold` (the first fixture was RNAfold 2.7.0) | all 69 MFEs and all `eval` energies equal | 0.00 kcal/mol |
| Non-negative least squares behind ICE | 25 random problems (20-120 rows, 2-24 columns) vs `scipy.optimize.nnls` | same solution | < 1e-4 per coefficient |
| ABIF files from the independent generator are valid | Biopython `SeqIO.read(..., "abi")` parses all 40 generated traces and returns the generator's base calls | pass | n/a |
| SnapGene `.dna` writer | `clonebio convert small-circular.gb -> .dna`, read with Biopython `snapgene`: sequence, topology (circular), and all 5 features (type, start, end, strand) equal the GenBank source | pass | 0 |
| MCP server over stdio | official `mcp` SDK 2.4.1: initialize (negotiates 2025-11-25), tools/list (61 tools, all with object input schemas), tools/call for qpcr_design, lamp_design, fold_rna, cas13_design, prime_edit_design (outputs equal the CLI's); `write_sequence_file` refused with `WRITE_DISABLED` without `--allow-write`, file not created; path outside `--root` refused; with `--allow-write` creates a new file, refuses to overwrite it, refuses outside root; unknown tool is a protocol error. Raw JSON-RPC also checked for the 2026-07-28 stateless revision (`server/discover`, `tools/call`), which the SDK does not speak | pass | n/a |

## B. Verified against data from an independent generator (not the repo's own), truth known by construction

| Claim | Method | Result | Deviation |
|---|---|---|---|
| Amplicon NGS allele frequencies (single and paired reads) | Biopython-written FASTQ, 6000 reads of a 273 bp amplicon, 9 alleles (WT 31 %, -1, +1, -2, +2, -3, -7, -12, -20), 0.3 % base errors, half the reads reverse-complemented; paired: 2 x 150 bp | single-end: unmodified 30.35 % + 0.62 % substitution-only (the sequencing errors) vs truth 30.95 %; indel 69.03 vs 69.05 %; frameshift share 84.36 vs 84.34 %. Paired: 30.94 vs 30.95 %, 69.04 vs 69.05 % | every per-size class within 0.02 percentage points; cut site found at the right base |
| Sanger ICE indel % (forward and reverse-strand traces) | own ABIF writer + physical peak model (Gaussian peaks, per-position height variation, baseline noise), allele mixtures with 8 indel alleles, 0/10/30/60/90 % editing, two noise levels, fwd and rev; 20 trace pairs | indel % error: 0.0 at 0 %; -1.9 to -3.1 at 10 %; -0.7 to -0.9 at 30 %; -0.3 to -0.6 at 60 %; +0.0 to +0.3 at 90 %. R² 1.00 throughout | worst 3.1 points (at 10 % true editing, under-called); per-allele share error <= 1.2 points (<= 0.7 above 30 %). Matches the module's own note that < 5 % is inside the noise. Knockout score tracks truth within 2.5 points. |

## C. Real public data (ENA)

- Source: ENA study PRJNA390407 (human HEK293T, MYC sgRNA4 locus, ciCas9 time course; NextSeq single-end amplicon, 150 bp). Files (md5 checked against ENA): SRR5694198 (-A3 control, 85 745 reads), SRR5694342 (+A3 24 h, replicate 3), SRR5694191 (+A3 24 h, replicate 2). Not committed (3-4 MB each); reproduce with the ENA filereport URLs.
- No reference or guide is published with the runs. The amplicon was taken as the dominant read (150 bp); the cutting site was located from the deletion hot-spot, and it falls exactly 3 bp from an NGG on the reverse strand (CCN at 61-63, cut at 66|67), spacer TCGCTCCCTCTGCCTCTCGC.
- Result: control 0.26 % indel (98.0 % unmodified, 1.7 % substitution-only); 24 h +A3 replicates 11.45 % and 11.09 % indel (difference between replicates 0.36 points). An independent naive estimator (reads with both flanks present whose 52-base window differs from the reference, control background subtracted) gave 11.6 / 11.3 %, within 0.4 point.
- **Not done:** comparison with "the study's reported editing". The editing percentages sit in the paper's figures/supplement and are not in the ENA metadata, and I did not have a verified copy of them; I will not quote a number from memory. So this shows plausibility and internal consistency on real data (clean control, a single cut hot-spot at the expected position, replicate agreement), not agreement with a published value.

## D. Could not verify / verified only against our own model

- ICE and amplicon analysis on *real* Sanger traces (no public ab1 pair with known allele composition was obtained).
- Hairpin/dimer energies in absolute terms (see A: a different, simpler model than primer3's; only trends agree).
- Cas13 and prime-edit *activity* scores (documented heuristics; there is no ground truth to compare to). Only the geometry and sequence derivation is verified.
- Cas13 PFS and prime-editing rules (PBS 8-15, RTT first base not C, PE3 40-90) are checked for being implemented as documented, not that the literature rules themselves are optimal.
- SnapGene `.rna` and `.prot`: Biopython's `snapgene` parser reads only the DNA packet and raises "No DNA packet in file" for both. What was confirmed independently (own packet walker): the cookie packet kind (3 = RNA, 2 = protein), a sequence packet of type 0x20 / 0x15, length-prefixed packets that end exactly at end of file, and the sequences round-trip through `clonebio convert`. Whether SnapGene itself opens them cannot be tested here (no SnapGene); the block numbers rely on the module's notes.
- The `clonebio info` command reports an RNA `.rna` file's molecule as "DNA" (RNA is read as DNA letters with a flag; `convert` back to FASTA correctly gives U). Left unchanged: `info` output is held identical to the JS CLI.

## E. Bugs found and fixed

1. `crispr-ice` printed `"indel_percent": -0.0` (and `knockout_score`) for an unedited sample: an empty float sum is -0.0 in Rust. `crispr::common::round` now returns +0.0; test `an_unedited_sample_reports_zero_not_negative_zero`.
2. Documentation only: the qPCR and LAMP module docs said the Tm used "a salt correction"; they now name it (Owczarzy 2004/2008 + von Ahsen), with the measured agreement with primer3.

No other numerical bug was found in the modules checked.
