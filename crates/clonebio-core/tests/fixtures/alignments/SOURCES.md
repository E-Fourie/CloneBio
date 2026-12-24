# Alignment fixtures

`opuntia.aln`, `clustalw.aln`, `hedgehog.aln` (Clustal), `simple.sth`, `pfam2.seed.txt` (Stockholm), `interlaced.phy`, `sequential.phy`,
`hennigian.phy`, `horses.phy`, `reference_dna.phy` (PHYLIP) come from the Biopython test suite (`Tests/Clustalw`, `Tests/Stockholm`,
`Tests/Phylip`), https://github.com/biopython/biopython, downloaded 2026-12-23. Licence: the Biopython License Agreement / BSD 3-Clause
(Biopython's `LICENSE.rst`); copyright Biopython contributors, the notice is repeated in NOTICE.md. They are real files, unchanged.

`biopython-expected.json`: what Biopython 1.89 (`AlignIO.parse`) reads from each (names and gapped rows, `.` shown as `-`). Made by
`scripts/fixtures/alignments/biopython_expected.py`. It is the independent oracle. Biopython cannot read `sequential.phy` as `phylip`
(that is its interleaved reader), so it is read as `phylip-sequential`.

`written-by-clonebio.*`: CloneBio's own output for the opuntia rows (first 130 columns, 3 sequences) in each format. They are checked
by `scripts/fixtures/alignments/check_written.py`, which reads them back with Biopython (result noted in the test).

