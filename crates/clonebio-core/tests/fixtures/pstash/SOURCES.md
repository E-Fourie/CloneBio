# Fixtures copied from pStash (MIT)

`multi_ex.gff`, `cor6_6.gb.bgz`, `example_dos.fastq.bgz`, `flowers.pro.gz` and `sp016` are copied unchanged from
`packages/bio-core/src/parsers/__fixtures__/` of the pStash repository (MIT licence, "Copyright (c) 2026 pStash Contributors";
the notice is in NOTICE.md). pStash took them from the Biopython test suite (BSD-3-Clause / Biopython licence, see NOTICE.md).

`P00750.fasta` and `P56540.fasta` are the UniProt FASTA entries of two of the accessions that `multi_ex.gff` annotates,
downloaded from rest.uniprot.org (UniProt data, CC BY 4.0). They let the test open the GFF with its sequence from another file.
