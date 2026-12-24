# Notices and credits

CloneBio, Copyright 2026 Elliott Fourie, is licensed under the Apache License 2.0 (see `LICENSE`). Please also read `RESPONSIBILITIES.md`. The Apache License 2.0 does not grant any right to use the name or logo of CloneBio (its section 6): a modified copy should not present itself as CloneBio.


## Data

| Data | Source | Terms |
|---|---|---|
| Restriction enzyme recognition sites, cut positions and suppliers (`app/js/data/enzymes.js`) | REBASE, the Restriction Enzyme Database, https://rebase.neb.com (Roberts RJ, Vincze T, Posfai J, Macelis D. Nucleic Acids Res 51:D629-D630, 2023) | Checked 2026-11-26 against REBASE's own page, which says: "REBASE is an open database provided to benefit the scientific community. Adaptation or distribution of information from REBASE should also remain open and accessible to the public." CloneBio is distributed openly, under the Apache License 2.0, and cites the paper REBASE asks for. Only commercially sold enzymes' recognition sequences and cut positions are used |
| "Common Lab Set" enzyme preset (`app/js/data/enzyme-sets.js`) | Compiled by Elliott Fourie for his own lab's working set | Author's own selection; a list of enzyme names |
| RNA folding energy parameters, Turner 2004 (`crates/clonebio-core/data/rna_turner2004.par`, read by `rnafold.rs`) | The parameter file `rna_turner2004.par` distributed with the Vienna RNA Package 2.7.0 (Lorenz R, Bernhart SH, Höner zu Siederdissen C, Tafer H, Flamm C, Stadler PF, Hofacker IL. ViennaRNA Package 2.0. Algorithms Mol Biol 6:26, 2011), which transcribes the nearest-neighbour tables of Turner and Mathews: Mathews DH, Disney MD, Childs JL, Schroeder SJ, Zuker M, Turner DH. Incorporating chemical modification constraints into a dynamic programming algorithm for prediction of RNA secondary structure. Proc Natl Acad Sci USA 101:7287-7292, 2004; and the NNDB, https://rna.urmc.rochester.edu/NNDB | The Vienna RNA Package licence permits research, educational and commercial use and modification so long as the package and derived works are not redistributed for any fee other than media costs and credit is given to the authors and the Institute for Theoretical Chemistry of the University of Vienna. CloneBio is free of charge. The full licence text is in `crates/clonebio-core/data/LICENSE-ViennaRNA.txt` and ships inside the app (Resources). This one data file is under that licence, not Apache 2.0: it may not be redistributed for any fee (other than media costs) and must keep its credit, so anyone who redistributes CloneBio must keep it free of charge or remove the file. The file is included unchanged; the folding code in `rnafold.rs` is CloneBio's own, written from the published algorithm (Zuker and Stiegler 1981) and checked against RNAfold 2.7.0 output (`tests/fixtures/rnafold_crosscheck.json`) |
| CRISPR off-target (CFD) score tables (`crates/clonebio-core/data/crispr-cfd.json`) | The mismatch and PAM score tables of the authors' CFD calculator, supplementary code of Doench JG et al. Nat Biotechnol 34:184, 2016 (doi:10.1038/nbt.3437). Provenance in `crates/clonebio-core/data/crispr-SOURCES.txt` | The supplement states no licence; the numbers are published for use with the score. Recorded there as awaiting the owner's confirmation; deleting the file makes the CFD score report "pending" |

## Software components

This table names the main tools and runtime parts only. The complete list of everything that ships in the installers (all 16 npm packages inside the app, Electron with Chromium and Node.js, the two vendored libraries and every built-in data set), with versions, licences and licence texts, is in `THIRD-PARTY-NOTICES.txt`, which is generated from `licences/inventory.json` and shipped with the app.

| Component | Licence |
|---|---|
| Electron | MIT |
| electron-builder | MIT |
| electron-updater (and the 15 small packages it needs) | MIT, ISC, BlueOak-1.0.0 and Python-2.0, per package: see `THIRD-PARTY-NOTICES.txt` |
| Chromium and Node.js (built into Electron) | their own licences, listed in Electron's licence files |
| @resvg/resvg-js (build-time icon rendering only) | MPL-2.0 |

The top-bar icons are simple line drawings made for CloneBio (`app/js/icons.js`); no outside icon set is used.

Each component remains under its own licence. Nothing in `LICENSE` changes those licences.

## Cell Counter

The Cell Counter (`app/js/core/cellcount.js`, `app/js/core/cellcount-worker.js`, `app/js/views/cellcount-tab.js`, `app/css/cellcount.css`) was written for CloneBio from standard image-analysis methods (box-blur background removal, Otsu's threshold, connected components, a distance transform for splitting touching cells). It uses no code from anyone else.

## Gel Image Editor

The Gel Image Editor (`app/js/views/gel-image-tab.js`, `app/js/core/gel-image.js`, `app/css/gel-image.css`) was written by the author of CloneBio, from scratch (first as a separate single-file tool, then built in here and its lane and band finding reworked). It uses two third-party libraries, kept unchanged in `app/js/vendor/` with their licence texts in `app/js/vendor/LICENSES.txt`:

| Library | Used for | Licence |
|---|---|---|
| UTIF.js (https://github.com/photopea/UTIF.js, (c) 2017 Photopea) | reading TIFF files | MIT. It includes a JPEG decoder (for JPEG-compressed TIFFs) that appears to be derived from the one in Mozilla's pdf.js (Apache License 2.0, https://github.com/mozilla/pdf.js); the Apache License 2.0 text is reproduced in `app/js/vendor/LICENSES.txt` |
| pako inflate (https://github.com/nodeca/pako, (c) 2014-2017 Vitaly Puzrin, Andrei Tuputcyn) | zlib decompression of TIFF data | MIT, with the zlib licence ((c) 1995-2013 Jean-loup Gailly and Mark Adler) for the ported zlib core |

The small tool icons are line drawings in the common 24-pixel stroke style; where a shape coincides with Feather (MIT, (c) 2013-2017 Cole Bemis) or Lucide (ISC, (c) Lucide Contributors) their licences apply (texts in `app/js/vendor/LICENSES.txt`). The Gel Image Editor makes no network requests: images are read and written on your own computer.

## Ladders

Band sizes for the standard DNA ladders in `app/js/core/gel.js` follow the manufacturers' published values. Product names appear only to say which ladder is meant; CloneBio is not affiliated with or endorsed by those companies. Check sizes against your own lot's datasheet.

## Methods

Melting temperatures use the nearest-neighbour parameters of SantaLucia (1998, Proc Natl Acad Sci USA 95:1460) with the monovalent-equivalent salt correction for magnesium of von Ahsen et al. (2001, Clin Chem 47:1956), the same approach as Primer3. Primer3 was used only during development, as a reference to check values against; no Primer3 code is included.
Dam/Dcm methylation sensitivity (`app/js/core/methylation.js`) is taken from the manufacturers' published methylation-sensitivity tables (Takara Bio; Promega), compared for agreement. Only facts (which enzymes are blocked by which methylation) are used. It covers the enzymes those tables document, so absence from the list is not proof that an enzyme is insensitive.

Codon usage tables (`app/js/data/codon-usage.js`) are counts of codons in GenBank coding sequences from the Codon Usage Database (Kazusa DNA Research Institute, https://www.kazusa.or.jp/codon/; Nakamura Y, Gojobori T, Ikemura T. Nucleic Acids Res 28:292, 2000). They describe a typical gene of each organism.

Protein property constants (`app/js/data/protein-constants.js`) were copied from the tables of the Biopython project (`Bio/Data/IUPACData.py`, copyright 2000 Andrew Dalke; `Bio/SeqUtils/IsoelectricPoint.py` and `Bio/SeqUtils/ProtParamData.py`, copyright 2003 Yair Benita; copyright (c) 1999-2026 The Biopython Contributors). Those files are offered under the Biopython License Agreement or the BSD 3-Clause License at the user's choice, and CloneBio takes the BSD 3-Clause License; its text is in `THIRD-PARTY-NOTICES.txt`. The project's name is used here only to say where the numbers came from, not to endorse or promote CloneBio. The values themselves are published: IUPAC residue masses, the pK values of Bjellqvist B et al. (Electrophoresis 14:1023, 1993 and 15:529, 1994), Kyte-Doolittle hydropathy (Kyte J, Doolittle RF. J Mol Biol 157:105, 1982) and the dipeptide instability weights (Guruprasad K et al. Protein Eng 4:155, 1990). The extinction coefficients (Pace CN et al. Protein Sci 4:2411, 1995) and the aliphatic index (Ikai A. J Biochem 88:1895, 1980) are a few constants each, inline in `app/js/core/protein.js`.

The pK sets offered for charge and isoelectric point (`app/js/data/pka-sets.js`) are the Bjellqvist set above, the default table of the EMBOSS `iep` and `pepstats` programs (nine published pK values; EMBOSS states no terms for its data files, and none of the file itself is reproduced), and the averages of Grimsley GR, Scholtz JM, Pace CN (Protein Sci 18:247, 2009).

Feature types and variant consequences are named with terms of the Sequence Ontology (`app/js/core/so.js`, `app/js/core/variant.js`), so that a saved GFF3 file says what each feature is in the vocabulary the format expects. The Sequence Ontology is published by the Sequence Ontology project (Eilbeck K, Lewis SE, Mungall CJ, Yandell M, Stein L, Durbin R, Ashburner M. The Sequence Ontology: a tool for the unification of genome annotations. Genome Biology 6:R44, 2005) under the Creative Commons Attribution 4.0 International Licence (https://creativecommons.org/licenses/by/4.0/). Only the accession and the term name of each type are used, not the ontology file itself. All sixty-one were compared with so.obo, data-version 2026-08-07, on 2026-11-27: every accession exists, none is obsolete, and every term name matches the ontology's own.

Golden Gate overhang fidelity (`app/js/data/ligation-data.js`, made by `scripts/gen-ligation.js`) uses the measured ligation frequency of every pair of four-base overhangs, read from tables S1 to S4 of Pryor JM, Potapov V, Kucera RB, Bilotti K, Cantor EJ, Lohman GJS. "Enabling one-pot Golden Gate assemblies of unprecedented complexity using data-optimized assembly design." PLoS ONE 2020, 15(9):e0238592, doi:10.1371/journal.pone.0238592. Copyright (c) 2020 Pryor et al., open access under the Creative Commons Attribution 4.0 licence (https://creativecommons.org/licenses/by/4.0/); the counts were read from the published spreadsheets into this program's own form, and nothing else from the article is reproduced. There is one table for each of BsaI-HFv2, BsmBI-v2, Esp3I and BbsI-HF, measured in a one-pot reaction cycled between 37 C and 16 C (42 C and 16 C for BsmBI-v2) for 30 cycles, and the table matching the assembly's own enzyme is the one used. The article's SapI table is not used, because SapI leaves a three-base overhang.

The built-in feature library (`app/js/data/feature-library.js`, made by `scripts/gen-features.js` and `scripts/curate-features.js`) has two parts: 16 features picked by name from public GenBank records at NCBI (J01749 pBR322, X06403 pACYC184, X65304 pGEM-3Z, U13852 pGEX, J02400 SV40, V01146 T7 phage and V00296 lacZ), and well-known elements that recur across many plasmids, found in public cloning-vector records at NCBI and given their usual names. Only the name, type and sequence of each element are kept; no file, plasmid or project names.

Reference proteins for feature detection (`app/js/data/protein-features.js`, made by `scripts/gen-proteins.js`) are UniProt entries, copyright (c) 2002-2024 UniProt Consortium, used under the Creative Commons Attribution 4.0 licence (https://creativecommons.org/licenses/by/4.0/) and reformatted and annotated for CloneBio: Q99ZW2, J7RUA5, A0Q7Q2, U2UMQ6, P42212, P06956, P03870, P00573, P00552, P62593, P00722, P03023, P08659, P13249, P00557, P22629, P0AEX9 and P62554.

Peptide tags and protease sites (`app/js/data/protein-tags.js`) are short published amino-acid sequences in common use (for example His, FLAG, HA, Myc, V5, Strep-tag II, and the TEV and thrombin cleavage sites); only the sequences are used.

The BAM reader (`electron/bam.js`) was written for CloneBio from the published BAM and BGZF format specifications (SAM/BAM specification, samtools). Its coverage and variant logic follows the author's own MIT-licensed BAM Snapshot tool.


Test files for the SnapGene, .xdna and trace readers (`crates/clonebio-core/tests/fixtures/snapgene`, `xdna`, `tracefiles`): the SnapGene and xdna samples are from the Biopython test suite (BSD 3-Clause / Biopython License Agreement, copyright The Biopython Contributors). The SCF and ZTR files were written by the Staden io_lib 1.14.14 (BSD licence, copyright Genome Research Ltd) from Biopython's `Tests/Abi/310.ab1`, and their expected values are what io_lib reads back. SnapGene file writing (`crates/clonebio-core/src/snapgene.rs`, the `write` half) follows the approach of pStash (https://github.com/jameshyojaelee/pStash, MIT licence, Copyright (c) 2026 pStash Contributors): which packets are rebuilt on writing (sequence, features, primers, notes) and which are kept verbatim (everything else) for a lossless round trip. Only that logic is taken; no code or data tables are copied, and the XML is written from the layout the Biopython sample files show. The file layouts for `.dna`, `.xdna` follow Damien Goutte-Gattat's "Binary Sequence Formats" (CC BY-SA 3.0); SCF and ZTR follow the Staden Package format specifications. SnapGene is a trademark of GSL Biotech LLC, named only to say CloneBio reads files made by it.

The native app embeds fonts: Inter (SIL Open Font License 1.1), Hack (MIT over Bitstream Vera / DejaVu), and a 15-symbol fallback font built from glyphs of Inter, Hack and Google's Noto Emoji (SIL Open Font License 1.1). The terms and what each is used for are in `crates/clonebio-app/assets/fonts/NOTICE.txt`, with the licence texts in `crates/clonebio-app/assets/fonts/LICENSES/` (Inter, Hack with Bitstream Vera, Noto Emoji: "Copyright 2013 Google Inc."); the packaged app carries them in its `font-licences` folder and the Rust crate notices in `THIRD-PARTY-NOTICES-RUST.txt`.

## Genome-editing design tools (Cas13, prime editing, Sanger ICE, amplicon NGS)

`crates/clonebio-core/src/crispr/{cas13,prime,ice,amplicon}.rs` were written for CloneBio from the published methods below. No code or data table was copied from another tool. Every default that is our own choice (windows, ranks, scores, alignment penalties) is marked as such in the code and is a heuristic, not a published value.

| Part | Published method or parameter used |
|---|---|
| Cas13 | LwaCas13a: 28-nt spacer, 5' direct repeat, mammalian activity largely PFS-independent (Abudayyeh et al. 2017, Nature 550:280; Gootenberg et al. 2017, Science 356:438). 3' PFS "H" preference for LshCas13a (Abudayyeh et al. 2016, Science 353:aaf5573). RfxCas13d/CasRx: 22-30 nt spacers (30 nt used), 5' direct repeat, no PFS requirement (Konermann et al. 2018, Cell 173:665). Accessibility matters (Wessels et al. 2020, Nat Biotechnol 38:722); their model is not reproduced, and the accessibility score here is our own greedy stem finder (a heuristic). No direct-repeat sequences are included |
| Prime editing | PE2/PE3/PE3b design rules, PBS about 8-15 nt (13 nt start), RTT, nick-to-edit distance, no C as first RTT base, PE3 nick 40-90 nt away, PE3b matching only the edited sequence (Anzalone et al. 2019, Nature 576:149). PBS Tm: SantaLucia 1998 nearest neighbour (as a proxy for the RNA/DNA hybrid). The sgRNA scaffold is the common one of the pX330 cassette (Ran et al. 2013, Nat Protoc 8:2281). epegRNA motifs (Nelson et al. 2022, Nat Biotechnol 40:402) are not embedded; supply your own |
| Sanger ICE | Decomposition of a mixed trace into indel alleles by non-negative least squares, knockout score (out of frame or 21+ bp), R squared (Hsiau et al. 2019, bioRxiv 251082, and Conant et al. 2022, CRISPR J 5:123, "Inference of CRISPR Edits from Sanger Trace Data"; Brinkman et al. 2014, Nucleic Acids Res 42:e168, TIDE). NNLS: Lawson and Hanson 1974 |
| Amplicon NGS | The quantities of CRISPResso2 (Clement et al. 2019, Nat Biotechnol 37:224): quantification window around the cut, NHEJ / HDR / mixed by comparison with the donor. Alignment (banded affine-gap, our penalties) and merging are our own implementation |

### pStash (MIT)

The set of genome-editing tools (Cas13 guides, pegRNA design, amplicon NGS and Sanger ICE analysis) was chosen to match the feature set of pStash (the copy examined was a local download of pStash-main), whose source was read as a reference for what each tool reports. pStash is distributed under the MIT licence, reproduced here as its terms require for anything derived from it:

> MIT License. Copyright (c) 2026 pStash Contributors. Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions: The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

The full licence text with the copyright line is under "pStash (MIT) and the other file-format sources" below. The one exception is the set of twenty per-position mismatch weights of the MIT off-target score (`HSU_WEIGHTS` in `crates/clonebio-core/src/crispr.rs`): the numbers were taken from pStash (`packages/bio-core/src/crispr/offtarget.ts`), because the original MIT tool is offline and the paper does not print them; they are published parameters of Hsu et al. 2013 (Nat Biotechnol 31:827, doi:10.1038/nbt.2647) and the pStash licence above applies to that copy. No other pStash code or data table is used by the genome-editing tools.

## Assay design (qPCR, LAMP, RNA folding)

`qpcr.rs`, `lamp.rs`, `assay.rs` and `rnafold.rs` in `crates/clonebio-core/src`, and `views/tools/assay.rs`, were written for CloneBio. pStash (https://github.com/jameshyojaelee/pStash, MIT licence) was read as a reference for what such a tool offers; no code, table or data of pStash is used, so no MIT notice is carried. Methods followed: SantaLucia 1998 for DNA stacking energies (already in `thermo.rs`); for LAMP, Notomi et al. 2000 (Nucleic Acids Res 28:e63) and Nagamine et al. 2002 (Mol Cell Probes 16:223), with the primer geometry limits of Eiken's PrimerExplorer V5 manual; for qPCR, the widely published primer and hydrolysis-probe guidance (Tm 58-62 C, probe 6-10 C above the primers, no 5' G on a probe). The RNA energy parameters are described in the table above.

Gateway cloning (`crates/clonebio-core/src/gateway.rs`, `docs/GATEWAY.md`): the list of what a BP / LR simulation should cover was informed by reading pStash's Gateway module (https://github.com/pStash, MIT License, Copyright (c) 2026 pStash Contributors). No pStash code or data is copied: the att sequences were taken from public NCBI GenBank records (accessions in `docs/GATEWAY.md`) and the reaction was written from the recombination mechanism. The record fixtures in `crates/clonebio-core/tests/fixtures/gateway` are public NCBI/INSDC sequence records (EU360963, GQ231553, LC090755, LC217877, LC498629, LT739448, MG188316).

## pStash (MIT) and the other file-format sources

Format notes and test files for the readers and writers added in `crates/clonebio-core` (`alignfmt.rs`, `ape.rs`, `archive.rs`, `geneious.rs`, `interchange.rs`, `sbol2.rs`, `seqfiles.rs`, `xmlmini.rs`, and the writers in `xdna.rs`) were taken by reading the pStash project (https://github.com/jameshyojaelee/pStash), which is under the MIT licence. What was used: the names of the XML elements pStash's Geneious reader looks for, the shape of its feature and sequence CSV tables, the list of closed formats it only gives guidance for, and the test files in `crates/clonebio-core/tests/fixtures/pstash/` (copied unchanged from pStash's `packages/bio-core/src/parsers/__fixtures__/`, which pStash itself took from the Biopython test suite). No pStash source code is included. The licence text, as required by it:

> MIT License
>
> Copyright (c) 2026 pStash Contributors
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

Alignment test files (`crates/clonebio-core/tests/fixtures/alignments`: Clustal, Stockholm and PHYLIP samples) are from the Biopython test suite (https://github.com/biopython/biopython, BSD 3-Clause / Biopython License Agreement, copyright The Biopython Contributors), unchanged; the expected values beside them were produced by Biopython 1.89 and are the independent check. The `.xdna` writer is checked against the same Biopython `.xdna` samples (byte for byte) and Biopython's reader, and the `.xdna` layout is Damien Goutte-Gattat's "Binary Sequence Formats" (CC BY-SA 3.0, https://www.incenp.org/). The SBOL 2 reader and writer follow the SBOL 2 data model (https://sbolstandard.org); the example SBOL 2 file in `tests/fixtures/sbol2` was generated and validated with pySBOL2 1.4.1 (used only as a checker, none of its code is included) from made-up content, and CloneBio's output was loaded and validated with it too (`scripts/fixtures/sbol2_check.py`). The GCG checksum was compared with Biopython's `Bio.SeqUtils.CheckSum.gcg`; the GCG header layout follows EMBOSS's documentation of the format. `P00750.fasta` and `P56540.fasta` in `tests/fixtures/pstash` are UniProt entries (copyright UniProt Consortium, CC BY 4.0).

SnapGene history is unpacked with `lzma-rs` (https://github.com/gendx/lzma-rs, MIT licence), a pure-Rust XZ/LZMA decoder.

The local MCP server's additional tools (`construct_diff`, `construct_search_motif`, `construct_edit_sequence`, `design_ta_blunt_clone`, the Dam/Dcm filter on digests, and the match of tool names and arguments to pStash's `packages/mcp-server`) were chosen by reading pStash's tool list and descriptions (MIT licence, text above). No pStash source code, data table or test data was copied: the regular-expression engine, the PROSITE pattern translator (written from PROSITE's published pattern syntax, https://prosite.expasy.org/prosuser.html), the diff, the edit and the TA/blunt design are CloneBio's own or reuse CloneBio's existing core functions.
