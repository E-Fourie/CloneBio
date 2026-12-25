# Gateway cloning (BP and LR)

Code: `crates/clonebio-core/src/gateway.rs`. Tests: its `tests` module and `crates/clonebio-core/tests/gateway_real.rs` (real GenBank records in `tests/fixtures/gateway/`). In the program: Cloning wizards, "Gateway (BP / LR)" card, the palette ("Gateway cloning"), the menu Cloning Wizards. Command line: `clonebio gateway-sites <file>` and `clonebio gateway-react BP|LR <vector> <insert> [--name n] [--out prefix]`. For other code: `gateway::detect`, `gateway::react`, `gateway::references` with serde request and result types (`DetectRequest`/`DetectResult`, `GwRequest`/`GwResult`).

## What it does

- Finds att sites (attB, attP, attL, attR; numbers 1 and 2) on both strands, on circles over the origin, with their orientation. A site needs its exact 15-base core and recognisable arms; a core with unrecognised arms is listed as a "loose core". A single changed, missing or extra base in an arm is accepted and reported as a variant (`edits`).
- BP: attB1-attB2 DNA (linear or circular) x donor (attP1 ... ccdB ... attP2) -> entry clone (attL1, attL2) + attR by-product.
- LR: entry clone (attL1, attL2) x destination (attR1 ... ccdB ... attR2) -> expression clone (attB1, attB2) + attP by-product.
- Both molecules need their two sites facing each other (1 on one strand, 2 on the other). A molecule given the other way round is read on its other strand. Two sites pointing the same way (which would delete or invert) are refused with a message. A product is a circle when one of its parents is a circle and it keeps the circle's own origin where it can.
- Reports where ccdB (annotated, or as the protein in any of six frames) and a chloramphenicol-resistance gene sat, whether they left with the by-product, and warns if ccdB is still in the product. Strains, antibiotics and growth are not simulated.
- Not done: MultiSite Gateway (attB3-5, attL3-5, attR3-5, and the 3- and 4-fragment reactions), the reading frame across a scar, primers on the starting molecules (they are not carried), features that run into the att region (listed, not carried).

## How a product is written (why no att sequence is typed into one)

`attB = B-O-B'`, `attP = P-O-P'`, `attL = P-O-B'`, `attR = B-O-P'`, where O is the 15-base core (core 1 `TTTGTACAAAAAAGC`, core 2 `TTTGTACAAGAAAGC`). A reaction joins pieces of the two molecules at their cores; the arms stay on their own sides. The entry clone is the donor from its second core round to the end of its first core, then the attB DNA between its cores. The by-product is the other join. The new att sites are read back out of the products by the same detector. The product and by-product together hold every base of the two parents exactly once; a test checks this on real vectors.

This is also why the one-base disagreement below cannot reach a product: whichever form of the left arm the donor has is the form the entry clone gets.

## The reference sequences, and where they came from (read 2026-12-23)

Built from four pieces so there is one source for each: `B` arms (5 bases: `ACAAG`, `ACCAC`), `B'` arms (`AGGCT`, `TGGGT`), the 80-base left P arms (site 1 and 2 differ at three bases), and the 105-base right P' arm (the same for 1 and 2). `gateway::references()` returns all eight sites (attB 25, attL 100, attR 125, attP 200 bases) with their provenance text.

| Site | What it was compared with |
|---|---|
| attB1, attB2 | Hartley, Temple, Brasch 2000 primer tails and the Invitrogen MultiSite Gateway manual 25-0541 primer table (existing entries in `data/recombinase.json`), and as the B arm + core + B' arm inside every record below |
| attL1, attL2 | NCBI LC090755: attL1 569..668 and attL2 1339..1438 (reverse strand) are exactly the 100 bases used. The test `bp_into_a_real_donor...` makes an entry clone from the donor EU360963 and requires its attL1 and attL2 to equal those two records' text base for base |
| attR1, attR2 | NCBI MG188316 (3844..3968), MH048881 (1067..1191), LC498629 (305..429) and OR217441 (8306..8430): attR1 identical in all four. attR2 in LC498629 (1662..1787, the record adds one base). The test `the_attr_byproduct...` requires the by-product of a real BP to equal LC498629's attR1 and attR2 |
| attP1, attP2 | NCBI EU360963 (pDONR-A-Hyg: attP1 335..566, attP2 2516..2747 reverse) and GQ231553 (pDONRamp). The records annotate 232 bases; CloneBio compares the 200 bases from the start of the left arm to 105 bases after the core |

Records scanned: 206 NCBI nucleotide records found by searching titles and text for Gateway, pDONR and pENTR (entry, donor, destination and ORFeome vectors, plus unrelated hits), 81 of which hold at least one att site with a P arm. The search was not exhaustive and is biased to the records NCBI ranks first.

## The one-base discrepancy: what was found

Earlier work (CHANGELOG 0.7.x, `main:app/js/data/recombinase-data.js`) found two printed copies of attL1 that differ by one base and did not ship any long att site. Resolved by counting real records:

- Records scanned: 206 distinct NCBI nucleotide records, of which 81 hold at least one Gateway P arm (the 15-base run around `CAACAAATTG` plus `GCAATGC`). Counting the arm of site 1 (`...TTGATGAGCAATGCTTTTTTATAATGCC`): **43 records read CAACAAATTG and 3 read CAACACATTG**. In the arm of site 2 (`...TTGATAAGCAATGCTTTCTTATAATGCC`) all **80 read CAACAAATTG**; none has the variant. Phage lambda J02459 reads CAACAAATTG at the matching place (reverse strand, 20717; its natural attP differs from the engineered Gateway arm elsewhere, so this only supports the plain `CAACAAATTG` run).
- The 3 records with **CAACACATTG** are LC217877 (an entry vector, pDONR Zeo-derived), GQ231553 (pDONRamp) and JA808045 (a patent record, sequence 2). In each of them the same record's other site (attP2 or attL2) carries the common form. All three belong to the pDONR lineage.
- The evidence therefore says the common form is `CAACAAATTG`, but it cannot say whether `CAACACATTG` is a real variant of a vendor donor (the three records are consistent with that) or a copying error shared through the lineage, because no supplier sequence file could be read. So: **detection accepts both and says which it saw; the reference uses the common form for matching only; nothing CloneBio writes depends on the choice.**
- Other one-base differences seen: attL1 in LT739448 (pENTR223 records) has `TTGATAAGC` in place of `TTGATGAGC` in a short arm; OR217441's attR2 has one base missing in the right arm (`ATATATT` read as `ATAATT`). Both are found as variants (edit distance, not exact match).

## Comparison with pStash (MIT, github pStash, read in `/packages/bio-core/src/cloning/gateway.ts`)

Compared against pStash on 2026-12-23:

| | pStash | CloneBio |
|---|---|---|
| att sequences | typed constants; attB1, attB2, attL1, attR1, attR2 match the records above; attP1 matches except one base at the start; attL2 and attP2 do not: their left arm reads `...GATGAGCAATTAATTTTTTATAATG...` where LC090755 and EU360963 read `...GATAAGCAATGCTTTCTTATAATG...` (three differences and one extra base), so pStash's attL2 is not the real one | arms are never typed into a product; references built from records, with provenance |
| finding sites | exact string, then core only, first hit | both strands, arms checked with edit distance, variants reported, loose cores listed, over the origin |
| BP/LR | cuts from the first att start to the last att end of the vector and writes pStash's own attL/attB text; no by-product; orientation not checked | joins at the cores so the arms of the starting DNA stay; by-product written; orientation checked and refused when wrong |
| ccdB | the first 24 bases of the gene | annotation or the protein in six frames, plus chloramphenicol; warns if ccdB remains |
| MultiSite (attB3-5, up to 4 fragments) | yes (the sequences for sites 3-5 were not checked) | not done |

No pStash code or sequence is used. (The pStash header names which products and checks it aims for; the design here follows the chemistry and the records.)

## Decision (2026-12-24): canonical form of the site-1 P arm

Owner decision: match pStash. pStash's attP1 (`packages/bio-core/src/cloning/gateway.ts`, MIT) carries `CAACAAATTG` in the left arm, the same form as phage lambda (J02459) and 43 of the 46 site-1 records examined here. That form is the reference for matching. The rarer `CAACACATTG` (3 records, all pDONR lineage) is still detected and reported as a one-base variant (`edits: 1`); nothing CloneBio writes depends on it, because products are joined at the conserved 15-base cores. (pStash's attL2 and attP2 left arms do not match the real records, see the table above; those are not copied.)
