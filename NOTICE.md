# Notices and credits

CloneBio, Copyright 2026 Elliott Fourie, is licensed under the Apache License 2.0 (see `LICENSE`). Please also read `RESPONSIBILITIES.md`. The Apache License 2.0 does not grant any right to use the name or logo of CloneBio (its section 6): a modified copy should not present itself as CloneBio.


## Data

| Data | Source | Terms |
|---|---|---|
| Restriction enzyme recognition sites, cut positions and suppliers (`app/js/data/enzymes.js`) | REBASE, the Restriction Enzyme Database, http://rebase.neb.com (Roberts RJ, Vincze T, Posfai J, Macelis D. Nucleic Acids Res.) | Only commercially sold enzymes' recognition sequences and cut positions are used, with attribution. REBASE's own terms apply to any bulk redistribution of the database; confirm them before making this project public |
| "Common Lab Set" enzyme preset (`app/js/data/enzyme-sets.js`) | Compiled by Elliott Fourie for his own lab's working set | Author's own selection; a list of enzyme names |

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

Protein property constants (`app/js/data/protein-constants.js`) are the published values used by ExPASy ProtParam and Biopython's ProtParam: IUPAC residue masses, pK values for charge and isoelectric point, Kyte-Doolittle hydropathy (Kyte J, Doolittle RF. J Mol Biol 157:105, 1982), the dipeptide instability weights (Guruprasad K et al. Protein Eng 4:155, 1990), extinction coefficients (Pace CN et al. Protein Sci 4:2411, 1995) and the aliphatic index (Ikai A. J Biochem 88:1895, 1980). BLOSUM62 (`app/js/data/blosum62.js`) is Henikoff S, Henikoff JG. Proc Natl Acad Sci USA 89:10915, 1992. Biopython (Cock PJA et al. Bioinformatics 25:1422, 2009) was used only to check results and to read these tables out; it is not part of CloneBio.

The built-in feature library (`app/js/data/feature-library.js`, made by `scripts/gen-features.js` and `scripts/curate-features.js`) has two parts: 16 features picked by name from public GenBank records at NCBI (J01749 pBR322, X06403 pACYC184, X65304 pGEM-3Z, U13852 pGEX, J02400 SV40, V01146 T7 phage and V00296 lacZ), and well-known elements that recur across many plasmids, found in public cloning-vector records at NCBI and given their usual names. Only the name, type and sequence of each element are kept; no file, plasmid or project names.

Reference proteins for feature detection (`app/js/data/protein-features.js`, made by `scripts/gen-proteins.js`) are UniProt entries (UniProt Consortium, CC BY 4.0): Q99ZW2, J7RUA5, A0Q7Q2, U2UMQ6, P42212, P06956, P03870, P00573, P00552, P62593, P00722, P03023, P08659, P13249, P00557, P22629, P0AEX9 and P62554.

Peptide tags and protease sites (`app/js/data/protein-tags.js`) are short published amino-acid sequences in common use (for example His, FLAG, HA, Myc, V5, Strep-tag II, and the TEV and thrombin cleavage sites); only the sequences are used.

The BAM reader (`electron/bam.js`) was written for CloneBio from the published BAM and BGZF format specifications (SAM/BAM specification, samtools). Its coverage and variant logic follows the author's own MIT-licensed BAM Snapshot tool.

