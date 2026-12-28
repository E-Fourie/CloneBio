# What changed in CloneBio

Each version lists what is new, what works better and what was fixed, in plain words. Older versions are shorter because their notes were written afterwards from the project's own record; where that record did not say, nothing is claimed. The release workflow points the draft release at this file; copy the version's section into the release text by hand.

## Unreleased

## Version 2.0.5 (2026-12-28)

- Cmd W (Ctrl W) with no tabs open hides CloneBio on a Mac, like the red button, and closes the window elsewhere.
- Closing a tab with unsaved changes and confirming now really discards them: the draft copy is thrown away too, and the question no longer says a copy stays in your Drafts folder.
- The Drafts folder is no longer added to an ordinary bench (it showed a "Find a file…" box on a bench that was not an opened folder).
- In the edit, insert and delete window, a tile such as "Length 8,060 → 8,010 bp" now widens to fit its value instead of running out of its box.

## Version 2.0.4 (2026-12-28)

- Clicking the sequence or an annotation did nothing, because an invisible layer laid over the sequence took every click for the right-click menu. Clicks now place the cursor, select an annotation, and start a drag; right-click still opens the menu, on the map as well as the sequence. This is also why typing, Delete and Paste seemed dead (there was no cursor to act on).
- Shift-click on the sequence now selects from the cursor to the click. Shift-click on an annotation or on the bare map stretches the selection to it.
- After a typing, delete or paste window closes, the sequence keeps the keyboard, so the next key works without another click.
- One typed base no longer goes in twice.
- The little "In frame with ..." card is gone.
- On the map, Copy, Cut, Paste, Delete and Backspace now work, and Left and Right step through the annotations. Delete on a selected annotation removes the annotation. Undo and Redo work from the sequence and the map too.
- Right-click now depends on what is under the pointer. On an annotation or primer: Edit, Select its bases, Copy its sequence or reverse complement, Copy its translation (1- or 3-letter), Delete. On a cut site: Go to this cut site and Hide the enzyme. Elsewhere: Copy, Cut, and Paste, which now really pastes from the clipboard.
- Clicking a primer selects the bases it pairs with, not its 5' tail.
- The sequence scrolls to what Find, the base-number box, the Features table, annotation stepping and Undo select.
- A new sequence, and each window you close (Insert bases, annotation), gives the keyboard back to the sequence.
- On a protein, Copy as amino acids copies the residues you selected; on a DNA selection that is exactly a reverse-strand CDS it reads the right strand. Copy reverse complement and Copy as amino acids are in the command palette.
- The details card of a coding region has a Copy protein button.
- Features table: Home, End, Page Up and Page Down walk the list.
- Sidebar tabs: double-click renames, middle-click closes.
- A notice that follows another within a few seconds now stays for its full time.
- Restriction cloning by copy and paste is back: shift-click two cut sites to copy the stretch between them, shift-click two sites on another map, then paste, and the restriction cloning wizard opens with the vector and insert filled in and runs.
- Hovering a primer (or any arc-shaped annotation) on the circular map no longer draws a long thin line across the ring: the hover outline was being closed on shapes that are open arcs.
- A file dropped on the alignment, cell counter, gel image or cloning tab is taken by that tab and no longer also opens as a new tab. The cloning wizard adds dropped files to its list of sequences.
- Cloning wizard: touching the vector or an insert moves the highlight in the step bar and the diagram to it.
- New primer window: the name box has the keyboard when it opens, Enter moves to the sequence, and Enter in the sequence adds the primer.
- Settings: Up and Down move between pages, and the window opens on the page you last looked at.
- Hovering the status bar over a selection names the melting-temperature method. With a sidebar tab focused, Delete or Backspace closes it.
- The map hover text now gives the location, and a primer reads "Primer name 100..120".

## Version 2.0.3 (2026-12-27)

- On a Mac, the pop-up message boxes now show the CloneBio icon instead of the system's generic speech bubble.
- On a Mac, double-clicking a sequence file in Finder (or dropping it on the Dock icon, or Open With) now opens it in CloneBio. It used to be refused with "CloneBio cannot open files in the 'Sequence file' format".

## Version 2.0.2 (2026-12-27)

- On a Mac, the red close button now hides CloneBio (like Cmd+H) instead of quitting, as the 1.x app did. Click the Dock icon to bring it back; Cmd+Q (or CloneBio > Quit) quits.

## Version 2.0.1 (2026-12-26)

- If the window cannot open because the graphics driver lacks OpenGL 2.0 (some virtual machines, Remote Desktop, PCs without a driver), CloneBio now says so in a message box instead of closing without a word.
- The Dock (and Windows taskbar) show CloneBio's own icon instead of a generic "e". On the Mac the system now sizes and styles the icon itself.
- Opening a protein record whose description line held unusual characters could crash the reader; fixed.
- Settings: General had two buttons for checking for updates; there is one now.
- Checking for updates by hand now answers in a dialog that comes to the front (it was hidden behind the Settings window). If an update is found, the dialog offers Update now or Download.

## Version 2.0.0 (2026-12-24)

CloneBio is now a native program written in Rust, with the same look and files as version 1 and many additions (see the README). Highlights of this release:

- Screen readers: the window now publishes an accessibility tree (AccessKit) for its standard controls. No screen reader has been tried with it yet, and the drawn pictures (map, gel, traces) have no text alternative.

- The Electron app is replaced. Version 2 is the native program only: the Electron, JavaScript and npm code, its tests and its build tooling are removed from the repository (the version 1 source stays in the git history of the `main` branch). Installed version 1 copies are offered the new release by their own update check: on a Mac the `.dmg` replaces the app, on Windows the new setup program removes the old Electron install and keeps your data folder. Releases are now built by `.github/workflows/release.yml` (a Mac `.dmg` for Intel and Apple silicon, a Windows setup program, portable exe and zip, with `SHA256SUMS.txt`); the name guard now runs as `scripts/scan_names.py`.


- Housekeeping on the Rust build: the code analyser (clippy) now reports nothing across the whole workspace, with the few deliberate style exceptions listed with their reasons in `Cargo.toml`; no behaviour or drawing changed. Settings > About now credits the Turner 2004 RNA folding parameters (Vienna RNA Package 2.7.0, under its own licence), the Noto Emoji glyphs in the fallback font, and the published sources of the CRISPR off-target scores (Doench 2016 CFD tables, Hsu 2013). `docs/rust-rewrite/PLAN.md` was rewritten as a status document and `docs/rust-rewrite/TESTING.md` added, listing what tests the native app in place of the Electron end-to-end scenarios. SnapGene `.ftrs` files stay read-only: a document cannot be saved as one without dropping most of it, so it is not offered in Save As.
- Licence notices for the native app: `THIRD-PARTY-NOTICES-RUST.txt` lists every Rust crate linked into the app and the command line (317, with version, licence and the full licence and notice text; made by `scripts/gen-rust-notices.py`), and the macOS app and Windows zip now carry it, plus the Inter, Hack/Bitstream Vera and Noto Emoji licence texts (in `font-licences`). Where a crate publishes no licence file, its upstream repository's text is used; for two crates (dispatch, r-efi) none exists and none was invented.
- The twenty weights of the MIT off-target score are now credited to pStash (MIT), where they were taken from, instead of CRISPOR (restricted licence); they cannot be read in the Hsu 2013 paper itself.
- CRISPR nuclease list re-checked against the papers: the CjCas9 PAM is corrected to NNNNRYAC; SpCas9-VQR (NGAN), -VRER (NGCG) and -EQR (NGAG) are confirmed against the full text of the paper; St1Cas9 is still marked "[unverified PAM]" in the app (and `verified: false` in the MCP nuclease list).

- Keyboard: Save is now Cmd/Ctrl+S and Save As is Shift+Cmd/Ctrl+S (the original app used Cmd+S for the sidebar and Cmd+Alt+S for Save). Show or Hide Sidebar moved to Cmd/Ctrl+B.
- SnapGene files can be saved. Save and Save As write `.dna`, `.rna` and `.prot` (and `convert --format dna|rna|prot` does the same). A `.dna` file opened and saved without changes comes back byte for byte; if edited, the history, enzyme sets and other settings CloneBio does not understand are kept as they were, and a feature, primer or note you did not touch keeps SnapGene's own text for it. Features over the origin of a circular sequence and the colours a SnapGene file gives its features are now read too. Written files have been checked by reading them back with CloneBio and against the Biopython sample files; they have not been opened in SnapGene itself.

- New tool, Assay Design (Tools menu, sidebar, command box): qPCR primers with or without a hydrolysis probe, LAMP primer sets (F3, B3, FIP, BIP, loop primers LF and LB), and RNA folding. qPCR checks size window, Tm balance, GC clamp, probe 6 to 10 degrees above the primers, no 5' G on the probe, hairpins and dimers, exon-junction spanning, and specificity against the template and any other sequences you give. LAMP follows the published geometry (120 to 160 bases amplified, 40 to 60 base loops) and end-stability limits. RNA folding uses the full Turner 2004 nearest-neighbour model and was checked against ViennaRNA's RNAfold on 55 sequences. Command line: `clonebio qpcr`, `clonebio lamp`, `clonebio rna-fold`.

- Gateway cloning (BP and LR) in the Cloning wizards, the palette and the command line (`gateway-sites`, `gateway-react`): att sites are found on both strands with their orientation and variants, and the entry clone, expression clone and by-products are written from the starting DNA with their att sites annotated. The one-base difference in the attL1 left arm is settled by counting records (site 1: `CAACAAATTG` in 43 records, `CAACACATTG` in 3 pDONR-lineage records; site 2: `CAACAAATTG` in all 80); both are recognised and nothing written depends on the choice. MultiSite Gateway is not done. See `docs/GATEWAY.md`.

- More file formats open: Clustal, Stockholm and PHYLIP alignments (each sequence opens on its own, the gapped row is kept), FASTQ reads, GCG files, ApE files with their colours, Geneious documents and archives, Benchling-style zips of sequence files, a CSV or TSV table of sequences, gzip and BGZF compressed files (`.gb.gz`, `.fastq.bgz`), SBOL 2, Swiss-Prot entries named `.dat`, and a GFF3 file with no sequence of its own opens on the FASTA or GenBank file of the same name beside it. The closed formats (Clone Manager, Vector NTI binary, CLC, SnapGene's ancestors) say plainly that they cannot be read and what to export instead.
- File > Export writes more: ApE, SBOL 2, DNA Strider / Serial Cloner (.xdna), GTF, a feature table as CSV, FASTQ and GCG; `clonebio convert` also writes the alignment formats, and `clonebio formats --all` lists them. The PDB writer keeps the title, method, resolution, SEQRES, helices, sheets, CONECT records and all models, not only the atoms.
- Each new reader and writer is tested against real sample files (Biopython's and pStash's MIT test files) or against Biopython and pySBOL2 reading what CloneBio wrote; files made by hand for a test are marked as such in the test.

- SnapGene history can be read. The earlier states SnapGene keeps inside a `.dna` file now appear in the History tab, in the same list as CloneBio's own steps and marked "from SnapGene", with Open this version (a new tab named like "pUC19 (history 3)") and Compare with now. `clonebio snapgene-history <file> [--history-dir dir]` prints the history tree as JSON and can write each earlier version as GenBank. A state is only available when SnapGene stored its sequence in the file; where it did not, the row says so. The history packets are kept untouched when a file is saved.

## Version 1.0.0 (2026-12-03)

First release that is not a beta, and the first with the source open to read. Nothing in the program changed on the way to this number: 1.0.0 is the 0.9.0 code with the changes below, released under the Apache License 2.0 with its history, tests and data records open. What it says about itself can now be checked against the code that does it, which is the point of the number.

- The Features tab shows the annotations again. The three tools that put annotations into a sequence — finding known features, carrying them across from another sequence, and reading them out of a GTF, BED or VCF file — sat above the list with their explanations, so on a plasmid with thirty-odd annotations the list itself was off the bottom of the screen. The list now comes straight after the search box and takes the room; each tool is folded away under it, one job to a fold, opened when it is wanted. Choosing Find Known Features from the menu opens its fold, so the matches are never run into a shut drawer.

- The word UNVERIFIED is gone from the screen. It was shorthand from the program's own record, shouted at you in the middle of a sentence. Every place it appeared now says what it meant in plain words: a setting is "the program's own setting, not taken from any published source", a rule is "not checked against a source", an estimate says it is not measured data. Nothing is claimed that was not claimed before, and nothing that was once marked has quietly lost its mark.

- Dark mode is black and grey. The greys had a blue cast that read as navy; red, green and blue are now within a few steps of each other, so the window is neutral and only the accent and the things that carry meaning (primers, sites, errors, features) are coloured. Every text contrast came out the same or better, and the lightest pairing improved from 3.8 to 4.4.

- Every Sequence Ontology term the program writes to a GFF3 file was compared with the ontology's own file: all sixty-one accessions exist, none is withdrawn, and every name matches. Two were written with their spelled-out names where the ontology's own name is short (oriT, iDNA) and now read as the ontology writes them. The variant pane no longer calls its terms unverified; they were checked a week ago and the label had been left behind.
- Golden Gate fidelity now says when it is standing in. An assembly with an enzyme that has no measured table of its own (SapI, PaqCI, AarI) borrows the BsaI table, which is reasonable, but the note used to read as though the counts had been measured with that enzyme. It now names the enzyme the counts came from and says to treat it as a guide.
- The pK table taken from the open sequence-analysis suite was checked against its data file a second time: every value matches, including the amino-terminus value a note had questioned.

## Version 0.9.0 (2026-11-26)

- Golden Gate fidelity now uses ligation counts measured under the protocol people actually run: a one-pot reaction with the Type IIS enzyme present, cycled between 37 and 16 degrees for 30 cycles (Pryor et al. 2020, open access under a Creative Commons licence). There is a table for each of BsaI, BsmBI, Esp3I and BbsI, and the assembly uses the one for its own enzyme, so two enzymes no longer give the same answer. This replaces the earlier figures, which were measured with ligase alone over 18 hours and could not be passed on to anyone else: the article they came from allows non-commercial use only.
- The licence record for every bundled table was checked against what the provider actually publishes, and says so with a date: the enzyme database's own terms (which ask that anything built on it stay open), the protein sequences, the feature library, the genetic codes, the scoring matrix, the atomic masses, the pK sets and the protein constants. The one table with no published terms at all, codon usage, is now recorded as such instead of being called unknown without a reason.
- The open tab in the sidebar no longer casts a drop shadow; it is marked by its panel colour and a firmer outline instead.
- The disk image has a new look: the plasmid from the app's own icon, engraved on a dark plate beside the name, with the drag-to-install line set out plainly.

## Version 0.8.2 (2026-11-25)

- The Cell Counter now starts on "Round cells on bright field (counting chamber)". It used to start on "Green protoplasts on bright field", which marks a chamber's grid lines as rows of cells and misses the cells themselves on a photograph of unstained cells. Settings kept by an earlier version that were never moved off that starting point are moved over once.

## Version 0.8.1 (2026-11-25)

- Cell Counter: a new way of counting, "Round cells on bright field (counting chamber)", for photographs of unstained cells down a microscope. Instead of asking of each pixel whether it is part of a cell, it looks for round edges and votes for the centre each one points at, so cells that touch are still counted one by one, and grid lines, uneven light and debris are left out. It works out how big a cell is in your picture by itself (you can set the size instead), and it says how many it left out as not round. It also leaves out anything whose edge is far shallower than a real cell's in the same picture, which is what the closely ruled part of a chamber throws up: lines about a cell's width apart point at each other and look like a centre.

## Version 0.8.0 (2026-11-25)

- The one-time notice about the melting-temperature correction is gone.
- The planning documents (docs/specs) are removed now that everything in them is built; the checks they carried live on in the tests.
- File menu: Save Open Sequences as One GFF3 File writes every open DNA tab, or the ones you tick, into a single GFF3 file. Anything the format cannot keep is named in the note after the save, as for a single save, and a protein is left out with a note.
- Very short sequences: a FASTA or plain-text sequence too short to tell DNA from protein now makes the program ask "DNA or protein?" before it opens, instead of only noting afterwards that it guessed. The command line never asks; it keeps the note, and a new option, --molecule dna or --molecule protein, gives the answer.
- History: steps saved beside a file can now be loaded again after the file has been saved. Before, a first Save added the identifier and date to the file, and the saved steps were then refused as not fitting. Found by a check in the real window.
- Real-window checks added for the History tab buttons, the Inventory QR label sheet (its codes are read back) and the gel image total-protein and automatic linear range, with two small made-up pictures.
- Housekeeping: the two switched-off automatic workflows (nightly and performance) and the script only they used were removed; the performance budgets can still be run by hand.
- Overlap kits: the Gibson-style preset now uses NEB's printed overlap of 15 to 25 bases for two or three pieces (it was 20 to 40; NEB gives 20 to 80 for four to six pieces). The HiFi range of 15 to 30 matches NEB's protocol. Both ranges are marked checked; the melting temperature targets stay the program's own setting because NEB's rule counts 2 and 4 degrees per pair, a different scale. In-Fusion (the maker's site blocked reading) and SLIC could not be checked.
- Gateway att sites: the one-base difference in attL1 was looked at again; the phage genome and most entry-vector records say CAACAAATTG, but no supplier text could be read, so no long att site was added.

## Version 0.7.7 (2026-11-21)

- The PreScission cleavage rule (Leu-Glu-Val-Leu-Phe-Gln, cut, Gly-Pro) is now checked against the maker's vector guide. Every enzyme rule is now checked against a source.

- The SUMO attachment pattern is now checked against the full Rodriguez 2001 paper: a large hydrophobic residue (V, I, L, M or F, as the paper's mutations show), then Lys, any residue and Glu.

## Version 0.7.6 (2026-11-21)

- The Bio-Rad Precision Plus protein standard is now checked against the maker's Dual Color manual (ten bands, 10 to 250 kD). Every ladder in the library is now checked against its maker's sheet.
- The NEB 1 kb Plus, 1 kb and 100 bp DNA ladders are now checked against NEB's own product pages (real sizes such as 10002 and 8001 bp, with their brighter reference bands). The NEB colour prestained protein standard was replaced by the current 10 to 250 kDa product (11 bands), read from its gel figure.

## Version 0.7.5 (2026-11-21)

- Tube labels: the Inventory window has a Save QR labels (SVG) button. It writes a sheet of labels, each with a QR code of the sequence's identifier (its name when it has none), the name and where it is kept. The codes are made by a new encoder written from the QR specification (byte mode, versions 1 to 10, four error-correction levels); its tests read every symbol back with a separate reader and check the published example values.
- GFF3: several records can now be written to one file (one version line, one sequence-region and region line per record, then a single FASTA section). Record names and feature IDs are kept unique across the file; a repeated name is renamed with a warning. Saving one document is unchanged.
- History: the History tab can save the operation log (the steps you can undo and redo) as a small record in the hidden folder beside the file, and load it again later, so Undo can come back after the tab is closed. One record per sequence, replaced when saved again; the sequence file is never changed, and a log that does not fit the file is refused.
- Settings, About now shows a short privacy statement. A test checks that every point in it quotes a sentence that is still in PRIVACY.md.
- Melting temperature: a G or C added at the 3' end of a 20 to 39-base primer can lower the Tm slightly. This was investigated and is not a bug: it comes from the published nearest-neighbour parameters (the A.T end penalty is replaced by the smaller G.C one and the new stack has a lower melting point than a hot primer). It only happens when the old last base is A or T. The property test keeps its note, and a new test pins the cause and checks the property when the last base is G or C. No Tm values changed.
- The Wallace-rule estimate and the BAM bin calculation, with their worked tests, were already in place and passing.
- Blots: Normalise and compare can now take the total protein from a second picture of the stain. The picture is matched lane for lane to the lanes found on the blot (scaled to its size, with shift boxes for a small misalignment), read for numbers only and never changed, and its file fingerprint goes into the table export, the report and the edit log.
- Blots: for a dilution series, give the first load and the step between lanes (or a typed list) and the program picks the straight part of the series by itself, leaving out lanes on saturated pixels and saying which, then marks bands below or above that range. The series can use a band or the whole lane on the stain picture.
- The limits that are rules of thumb of this program (15% from a straight line, 10% background spread, saturated share, 20% count interval width, 5% scatter level) now say so next to the number they affect.
- The melting temperature shown for a piece of DNA of 61 to 120 bases now uses the nearest-neighbour method, marked as a rough guide above 60 bases (it was the rough long-DNA formula above 70). Longer pieces still use the long-DNA formula.

## Version 0.7.4 (2026-11-21)

- The Glu-C (phosphate) cleavage rule is now checked against the maker's sheet, which says it cuts after both Asp and Glu in phosphate buffer.

## Version 0.7.3 (2026-11-20)

- Settings, General has a section for the previous version's data (shown only when something is left): it lists the documents that were rescued into your Documents folder, then lets you delete the old safety copy and the old browser entries after one more question. The rescued documents and your own files are never touched.

## Version 0.7.2 (2026-11-20)

- The default salt correction for melting temperatures is now Owczarzy 2004/2008 (it was SantaLucia 1998 with von Ahsen 2001). In a typical PCR buffer (50 mM salt, 1.5 mM magnesium, 0.8 mM dNTP) a 17-mer's Tm drops from 58.0 to 56.9 °C. A one-time notice says so, and the earlier correction is still a choice under Settings. The program's own reference checks use the earlier correction explicitly.
- A packaged-app smoke test starts the built app and checks it opens a bundled example (macOS tested; Windows not yet).

## Version 0.7.1 (2026-11-20)

- Golden Gate overhang fidelity now uses measured data: the ligation counts for all 256 four-base overhangs from Potapov et al. 2018 (NEB T4 DNA ligase, 18 hours at 37 C, the closest of the paper's sets to a 37 and 16 degree cycled assembly), instead of a simple pairing model. Results say they are measured and for that one condition.
- The Owczarzy salt model for the melting temperature is switched on. Checking it against the 2004 paper and an independent version of the 2008 equations found two typing slips in the magnesium part (now fixed). The sodium part is checked against the paper; the magnesium part is not checked against the 2008 paper itself, and the program says so.
- Checked against their sources on 2026-11-18, with corrections: protease cleavage rules (trypsin, Arg-C, both chymotrypsins and enterokinase were adjusted to the documented exceptions), element and proton masses (updated to the current NIST and CODATA values), eight size ladders (the GeneRuler 1 kb list lost an extra 20,000 bp band), the Eisenberg hydropathy scale, the low-complexity settings, the CK2 and cAMP-kinase patterns, the colony range (30 to 300) and the Poisson interval citation (Garwood 1936, not 1951). The DMSO and formamide shifts and the magnesium and dNTP constant are shown as lying inside their published ranges. The generic protocol cards are checked against maker guides.
- Still marked UNVERIFIED because no source could be read or none exists: the Glu-C (phosphate) and PreScission rules, the NEB and Bio-Rad ladders, the SUMO and 14-3-3 patterns, the coiled-coil and disorder window settings, and the program's own limits for off-target primer checks and gel-size flags.
- The Owczarzy magnesium-dominated equation is now checked against the authors' 2008 Nucleic Acids Research paper.
- Variant effect names now carry their checked Sequence Ontology identifiers. Two protein pK sets are checked against their sources (Grimsley, Scholtz and Pace; the iep table); two that could not be checked were removed. The disorder rule's two constants are checked; its window is still unverified.
- Cell Counter boundary rule: a cell on a line of the square counts when more than 25% of it lies inside the square.
- The Invitrogen 1 Kb Plus ladder now matches the maker's sheet: 18 bands, 100 to 15,000 bp (the old list had 900, 800, 700 and 600 where the sheet has 850 and 650).

## Version 0.7.0 (2026-11-18)

- Removed the Plate tool (and its qPCR, curve-fit and assay code and scripting calls), the Synthesis check, CRISPR guides and Recombinases cards, and the Diagnostic digest card. Simulate Gel is the one gel view.
- Mutagenesis and primer design now work from the bases selected on the map or in the sequence (ranked methods, saturation of the selected codons, product size, masked regions and variants); the matching wizards cards are gone.
- The sidebar now hides and shows with Cmd/Ctrl+S (Cmd/Ctrl+B still works). Save moved to Cmd/Ctrl+Alt+S.
- Cell Counter counts only when you press Count; several pictures can be opened, counted one by one or all together, and the mean count across pictures can be used for the concentration.

## Version 0.6.0 (2026-11-18)

### New
- qPCR analysis in the Plate tool: work out the efficiency of a gene from a dilution series, then relative expression that uses that efficiency (with 2 assumed, and said so, when none is given). Choose the calibrator and the reference genes, and rank candidate reference genes by how stable they are across your samples. A well with no Cq never becomes a number.
- Melt curves: open the text export of a melt run and see how many peaks each well has and where, with the settings shown (they are unchecked choices, marked unverified).
- Fits in the Plate tool: growth curves (logistic or Gompertz form, with the growth rate, doubling time and lag), enzyme kinetics (Michaelis-Menten with intervals) and dose-response curves (EC50 or IC50 with an interval). The intervals are approximate and say so.
- Charts for papers: a dot plot that shows every single value with the mean and an interval, and a plot of a fit that shows every point. Both save as SVG or PDF with real text.
- Numbers you type can use a decimal comma or a decimal point everywhere in the program; one check now stops any screen from reading typed numbers any other way. A message catalogue and a test language are in place for a later translation; the interface itself is not translated yet.
- Recombinases card in the Cloning wizards: Cre-lox and FLP-FRT (excision, inversion, joining a circle, swapping cassettes, with the products written out), Gateway-style site pairing and attB primers, and TOPO-style end checks. Each site sequence is marked checked or unverified. The sequences formed at Gateway junctions are not written.
- Primers tab: a check of where else the chosen primers could bind in the sequences you give, with mismatches near the 3-prime end counted most. It is not a genome search and says so.

### Better
- Plate files with a decimal comma are read when the columns are split by tabs as well as by semicolons.

### Fixed
- Nothing recorded yet for this version.

## Version 0.5.0 (2026-11-18)

### New
- Plate tool: read a plate-reader file, lay out a plate map for 96 or 384 wells, fit a standard curve (straight line, quadratic, or a four- or five-parameter S-shaped curve), read sample concentrations off it, and summarise replicates after being asked whether they are biological or technical. The ELISA, Bradford and BCA templates are generic starting points that you edit; they are marked unverified.
- Read the text export of a qPCR run. Undetermined wells stay empty instead of becoming a number, and a file the program does not recognise is refused with a list of what it expected.
- Cell Counter: trypan-blue viability with an interval, colony counting with colony-forming units per mL, the area covered by what was counted, and the sizes of what was counted (in micrometres once you give the scale). The scale can be read from the picture's own file or set from a known length.
- Gel Image Editor: a report of the measurement (the original file's fingerprint, the settings, everything done to the picture, the findings a reviewer would ask about) as text, CSV, SVG or PDF.
- Inventory of your sequence folder: filter your own files by name, feature, notes or where the tube is kept, and save the list as a CSV. Nothing is stored anywhere except in your files.
- Protocol cards in the History tab: a digest, a ligation or a template amount, with the amounts worked out from the sequence you have open, saved as a note beside the file.
- Sequencing traces: change a base call and see every change in a log you can copy and undo.
- Sanger tab: a quality summary of a read file (FASTQ) and a count of reads for each barcode of a multiplexed run.
- Open a file with many records one record at a time, or just a stretch of a very long one.
- Read GTF, BED, VCF and FASTQ files, and see what a change does to a gene (silent, amino acid change, stop gained or lost, frameshift).
- All of the standard genetic codes, and translation that follows splices and the minus strand correctly.
- Alignment: keep codons together, add sequences to an existing alignment, draw a tree, draw a logo, and compare the features of two sequences.
- Protein stretches found by simple rules (low complexity, coiled coil, modification motifs), each labelled as a rule of thumb.
- Synthesis check: length, GC, repeats and enzyme sites against limits you edit, a splitter for long pieces, a button to remove a site with silent changes, and a plain order list.
- CRISPR guides: find guides with a transparent score, count off-targets in a sequence you choose, and make the cloning oligos.
- A short "How this was worked out" under a digest and under a restriction clone.
- A documented scripting object for the command line and Node (`docs/SCRIPTING.md`).
- An accessibility statement and checklist (`docs/ACCESSIBILITY.md`), and a check of the running program against it.

### Better
- One home for the gel: the Digest tab keeps the enzymes and fragment table and a Show on gel button sends them to Simulate Gel; a Diagnostic digest row can be sent there too.
- The Primers tab points to the wizards that have more options.
- The command line has an `api` command that lists the scripting object.

### Fixed
- Protein translation of spliced and minus-strand features was wrong before; it now follows the joins.
- Eleven unnamed controls in the Gel Image Editor and two search boxes now have names for screen readers.

## Version 0.4.0 (2026-11-16)

### New
- Undo and redo for every change, named versions, and automatic copies kept before an edit that removes a lot, with a comparison of any two.
- A command line that opens, lists, digests and converts files without the window.
- Sanger reads: put traces together, check them against the sequence you expect, and plan primers for the gaps.
- Cloning design tools: overhang fidelity for Golden Gate, overlap checks, mutagenesis, mixed-base libraries and a diagnostic digest.
- Blot and gel measurements you can defend: the original picture is fingerprinted, every edit is logged, saturated bands are flagged, and the background method is a choice with its effect shown.
- Cell counter statistics: an exact interval on every count, the counting chamber's rules, and a check when squares disagree more than chance explains.
- Unit-aware calculators for dilutions, amounts and seeding.
- Save the map, the rows and the gel as SVG or PDF; copy annotations from one sequence to another.
- Notes and attached files kept beside your sequence file, and records of what a run did that can be run again.

### Better
- Files that are large or many open quickly and stay current when another program changes them.
- Colours can be chosen so nothing depends on colour alone.

### Fixed
- Sync-tool copies of a file are recognised and nothing is changed until you choose.

## Version 0.3.0 (2026-11-12)

### New
- Your own files are the library: folders are listed a page at a time, and a new document is kept as a draft so unsaved work survives a crash.
- A small identifier is added to a file the first time you save it, so notes and attachments can follow it when it is renamed or moved.
- A portable Windows mode that keeps everything beside the program.

### Better
- Files open and save faithfully: GenBank, EMBL, DDBJ and GFF3 round-trip, and what could not be kept is said when a file opens or saves.
- Saving is safe: a file is written whole or not at all, with backups.

### Fixed
- Damaged trace and alignment files give a plain message instead of an error code.

## Version 0.2.0 (2026-10-31)

### Better
- Primer tails and names no longer overlap when a primer reaches past the end of a circular sequence.

## Version 0.1.2 (2026-10-30)

### New
- Annotations, a history of changes, and gel and primer improvements.

## Version 0.1.1 (2026-10-30)

### New
- Shift-click features to select the stretch between them, and save a gel with Cmd or Ctrl and S.

## Version 0.1.0 (2026-10-27)

### New
- The first release: view sequences, virtual digests, gels, primers and alignments.
