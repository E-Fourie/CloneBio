# SnapGene and xdna fixtures

Files: `sample-d.dna`, `sample-e.dna`, `sample-f.dna`, `pFA-KanMX4.dna`, `looped_feature.dna` here; `sample-a.xdna`, `sample-b.xdna`,
`sample-c.xprt` in `../xdna`. All come from the Biopython test suite (`Tests/SnapGene`, `Tests/Xdna`), https://github.com/biopython/biopython,
downloaded 2026-12-18. Licence: the Biopython License Agreement / BSD 3-Clause (Biopython's `LICENSE.rst`); the samples were made by
Damien Goutte-Gattat for Biopython. Copyright Biopython contributors; the notice is repeated in NOTICE.md.

`biopython-expected.json.gz`: what Biopython 1.89 (`SeqIO.read(file, "snapgene")` and `"xdna"`) gives for each file: the sequence,
topology and feature list. Made by `scripts/fixtures/snapgene/biopython_expected.py`. It is the independent oracle.
