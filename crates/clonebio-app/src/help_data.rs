//! The user guide (Help > User Guide), generated from `main:app/js/data/help.js`: plain text, `## ` starts a heading, `- ` a bullet.
pub const TOPICS: &[(&str, &str, &str)] = &[
    (r####"start"####, r####"Getting started"####, r####"CloneBio opens each sequence as an item in the sidebar and shows it as a plasmid map and an editable sequence side by side, with a dock of tools below (cuts, digest, primers, aligned reads, features, protein). Nothing needs to be installed beside it.

## Opening files

- Drag files onto the window, or choose File > Open, or double-click a file in your folder.

- It reads GenBank (.gbk, .gb), EMBL (.embl), DDBJ (.ddbj), GFF3 with its sequence (.gff3), FASTA (several records open as several tabs), plain text (.txt), protein files, .dna files, .ab1 Sanger traces and, in the desktop app, BAM files.

- File > Open Recent reopens one of the last ten files you opened (the desktop app).

- File > Open Folder lists every sequence file in a folder in a side pane; click one to open it.

- The + button starts a new blank sequence.

## Saving

- Save writes GenBank (.gbk), or the format you last chose for that sequence. Save As lets you pick the file type: GenBank, EMBL, DDBJ, GFF3 (annotations with the sequence), FASTA or plain text (the last two keep only the sequence). EMBL, DDBJ and GFF3 are for DNA; a protein saves as GenBank, FASTA or plain text. File > Save Open Sequences as One GFF3 File writes every open DNA tab, or the ones you tick, into a single GFF3 file. CloneBio never writes .dna files and never changes the file you opened unless you save over it.

- Closing an item with unsaved changes asks first.

## The sidebar and benches

Everything you have open is listed in the sidebar. Click an item to show it, drag to reorder, and right-click for Close, Close Others, Close Saved and Pin to the top (pinned items become tiles at the top). The dots at the bottom are benches, groups of items like projects: click a dot to switch bench (or swipe sideways with two fingers over the sidebar), + to make one, right-click a dot to rename, recolour or delete it, and drag an item onto a dot to move it there. Click the bench's name to rename it. Cmd/Ctrl + B hides the sidebar, and Cmd/Ctrl + K opens the command box: type a name to jump to an item, or a command, or a base number to go to.

Press Cmd/Ctrl + / for the full list of keyboard shortcuts."####),
    (r####"install"####, r####"Installing and first launch"####, r####"CloneBio is free and needs nothing else installed: no Python, no Node, no internet (only the optional BLAST search uses the internet). It is not signed with a paid developer certificate, so your computer shows a one-time warning the first time you open it. This is expected.

## Mac

- Open the .dmg and drag CloneBio into Applications.

- Open CloneBio. macOS says it could not verify that CloneBio is free of malware. This is because the app is not notarised by Apple. Click Done (not Move to Bin).

- Apple menu > System Settings > Privacy & Security, scroll down to Security, click Open Anyway next to CloneBio, enter your password and click Open.

- On older versions of macOS you can instead right-click CloneBio and choose Open.

After that it opens by double-click like any other app. If Open Anyway never appears, run this once in Terminal: xattr -dr com.apple.quarantine /Applications/CloneBio.app

## Windows

- Double-click the installer (.exe). If a blue Windows protected your PC box appears, click More info, then Run anyway.

- Follow the installer. CloneBio appears in the Start menu. It installs for your user and needs no admin rights.

## Checking your download and updating

Each release has a SHA256SUMS.txt. On a Mac run shasum -a 256 CloneBio-*.dmg in Terminal; on Windows run Get-FileHash CloneBio-*-setup.exe in PowerShell. The value must match the one in the file.

CloneBio looks for a newer release about once a day (switch it off in Settings). On an installed Windows copy, Update now installs it. On a Mac, Download fetches the new installer and you install it as before.

## Choosing CloneBio for your files

CloneBio offers itself for .gbk, .gb, .embl, .ddbj, .gff3, .fa, .fasta, .dna and .ab1 files. If another program already owns a type, your computer may ask which program to use the first time: choose CloneBio and tick "Always". To change it later, right-click a file, choose Get Info (Mac) or Properties (Windows) and set Open with. CloneBio never changes these settings by itself."####),
    (r####"map"####, r####"The map and the sequence"####, r####"A DNA item shows the map and the sequence together; the buttons above choose Map, Map and sequence or Sequence, and the bar between them can be dragged. The Display button holds the choices for what is drawn. The tools sit in the dock along the bottom: click a name (Cuts, Digest, Primers, Align, Features, Protein) to open it, and click it again to close it. Details of a selected feature, primer or enzyme float over the stage.

## Overview

- Circular and linear sequences are drawn the same way: a thin backbone, thick bars for features with their names inside, enzyme sites labelled outside.

- The name and size of a circular sequence sit in the middle. The Zoom slider (under Display) enlarges the map; it stays centred.

- Click a feature to select it; double-click it to edit it. Drag along the map to select a stretch of sequence.

- With many enzymes, the map shows the 50 rarest cutters and says so; the Sequence view shows all of them.

- Linear or Circular is a choice under Display, which also has Save map as PNG.

## Sequence view

- Both strands are shown. Click to place the cursor, drag or Shift-click to select. Type to add bases; Backspace and Delete remove them. Only the DNA letters (A C G T and the codes B D H K M N R S V W Y) are accepted.

- Amino acids are shown under coding features. Click one to select its three bases; Shift-click another to select everything between.

- Enzyme names sit above the sequence with a thin line to the cut. Hover over a name to see its site highlighted.

- Primers appear as arrows: forward primers above the top strand, reverse primers below, with any non-binding tail dashed.

- The bar at the bottom shows where the selection is, its length, GC content and melting temperature. If the selection is next to a coding sequence, it also shows the selection read in that gene's frame, so you can check an added tag or linker stays in frame."####),
    (r####"edit"####, r####"Editing"####, r####"- Typing, deleting, cut, copy and paste work in the Sequence view, with undo and redo (Cmd/Ctrl + Z, and Cmd/Ctrl + Shift + Z or Ctrl + Y). Features move with the edit.

- Before an edit is applied, a small window describes what will change (the bases added or removed, their GC, melting temperature and what happens to features) so you can check it.

- Copy puts plain DNA letters on the clipboard. Features come along when you paste into CloneBio; copy a feature on one map and paste it on another, or select a feature on the second map first to replace it.

- Right-click on the map or the sequence for actions that fit what you clicked.

- Double-click a feature or primer to edit its name, type, direction, colour, positions and notes, or delete it.

- Find (Cmd/Ctrl + F) searches both strands and can allow mismatches to find similar sequences."####),
    (r####"enzymes"####, r####"Enzymes and digests"####, r####"## Which enzymes are shown

The Which enzymes choice under Display picks a list: unique cutters, unique and dual cutters, the Common Lab Set, Golden Gate enzymes, NEB enzymes, or a list of your own. In Settings > Enzymes you can hide lists you never use and make your own (type enzyme names separated by commas or spaces).

The Cuts tab in the dock lists every site; type in its box to find an enzyme, tick enzymes to show them on the map and the sequence.

## Methylation

Many enzymes will not cut where the DNA is methylated. In Settings > Enzymes say whether your DNA carries Dam and Dcm methylation; sites that would be blocked are marked with an asterisk and can be treated as not cut in digests and gels.

## Digest

Pick one or several enzymes to see every fragment with its size, position and ends, and any methylation that blocks a cut. Type enzyme names and press Enter to add them as chips (each shows how many times it cuts; click × to remove one). Partial digests are available. The gel itself is drawn in one place, Simulate Gel: Show on gel opens it with this digest in a lane (and, if you tick the box, each enzyme alone in a lane of its own), and the ladder, gel percentage, stain and Save picture are all set there. The digest list in the Cloning wizards' Diagnostic digest has the same Show on gel button for each set of enzymes."####),
    (r####"gel"####, r####"Simulate Gel"####, r####"Tools > Simulate Gel opens a gel simulator. The first lane holds the ladder; the other lanes can hold digests from any open sequence, PCR products or sizes you type. A gel always shows at least six lanes; Clear lanes leaves the ladder and empty lanes.

- Agarose from 0.5% to 3%, several ladders and stains; set your favourites in Settings > Simulate Gel.

- Band positions and brightness are a guide, not a measurement. Save the picture as PNG; gels are not saved with a project."####),
    (r####"gelimages"####, r####"Gel Image Editor"####, r####"Open a gel photograph (.tif, .png, .jpg, .webp or .bmp) from File > Open, or drag it into CloneBio, and it opens in the Gel Image Editor. Each picture is a tab of its own, like a sequence. Tools > Gel Image Editor opens an empty one.

- Image: levels (black point, white point, gamma, Auto), invert, a clipping warning, rotate, straighten, crop, and what the picture is saved as.

- Lanes & bands: Detect lanes finds the wells and lanes (type the real number of lanes for the best fit), Detect bands marks the bands in each lane, and you can drag the boxes to correct them. Bands are (in the bar over the picture) says whether the bands are dark on light or light on dark. Leave it on Auto-detect and CloneBio works it out from the picture and tells you what it chose, for example Auto: dark bands on light; if it ever says not sure, or is wrong, choose it yourself.

- Markup: text, arrows, lines, boxes and ellipses, lane labels, and size labels along the ladder.

- Saving: File > Save (Cmd/Ctrl + S) and Save As write TIFF, PNG or JPEG. The first save always asks where and suggests name_edited, so your original photograph is never written over; after that Save writes to the same file. An edited picture shows the unsaved dot in the sidebar. Export bands (CSV) saves the band table, and Copy image puts the picture, with its markup, on the clipboard.

- Protein gels and Western blots: under Size standard choose Protein / Western (kDa), the marker you ran (PageRuler, Precision Plus, NEB, Novex, or your own sizes) and the lane it is in. Once bands are detected every band gets a size in kDa from where it ran between the marker bands; a size marked with a wave (≈) is outside the marker and only a rough guide. The same works for DNA in bp. The sizes are in the band table and the CSV, and Add marker labels starts from the marker you chose. Bright bands on dark (chemiluminescence) and dark bands on light (Coomassie, Ponceau) are both read automatically.

- Settings > Gel images sets what a new picture starts with: the band direction, detection sensitivity, label angle, and how it is saved.

Lane and band finding is automatic but not magic: check the boxes before you rely on the numbers, and fix them by hand where they are off."####),
    (r####"cells"####, r####"Cell Counter"####, r####"Open Cell Counter from the Tools list (or Tools > Cell Counter). Choose Open pictures… or drop one or many pictures on it (TIFF, PNG, JPEG, BMP, WebP, GIF). Nothing is uploaded.

Pick what is in the pictures: nuclei or any bright cells on a dark field (choose the colour channel), live protoplasts stained with FDA, live and dead (FDA with propidium iodide: green is live, red is dead), green protoplasts on a bright field, clear protoplasts on a bright field (found by their edge), or dark or stained cells such as trypan blue. Press Count to count; moving a slider never counts by itself, it only marks the count as out of date.

- Sensitivity moves the threshold: right counts more cells, left fewer. Smallest and largest cell leave out specks and clumps by their diameter in pixels. Background takes away uneven light (a larger number removes broader patches). Split touching cells sets the least distance between the centres of cells that touch; 0 leaves them joined.

- Broken or odd-shaped cells sets how hard the counter is on what is not a whole cell: debris, fibres, fragments, cells with a bite or a notch, stretched shapes, and (for clear cells) a gap in the membrane. Count everything leaves nothing out; Leave out the worst drops fibres and fragments; Leave out broken and odd ones (the usual choice for protoplasts) also drops notched and lopsided cells; Whole, round cells only is strictest. What was left out is shown in dashed orange and listed under the count with a reason (fragments, fibres, odd shapes, broken, debris, faint). Click one to count it after all. Cells that touch are split first, so a clump is judged cell by cell.

- Click the picture to add a cell that was missed, or click a marked cell to take it away (Undo edit reverses it). With live and dead cells, Shift-click adds a dead one.

- A blurred picture is counted as well as a sharp one. A dirty prep with dust and debris counts best when you raise Smallest cell to just under a real cell and choose a stricter shape setting.

- Brightness has a black point, a white point and a gamma, as in a picture editor. The picture on screen and the count both follow them, so a dim or hazy picture can be brought up before counting. Auto sets the points from the darkest and brightest parts.

- For green protoplasts, cells are counted by their colour first, then a second look adds round, cell-sized, faint outlines that have lost their colour (out of focus, or in a tinted part of the field). These are marked in purple. Turn it off with Also look for pale cells under More settings if your prep is dusty.

- Draw counting area counts only inside a rectangle, for one square of a counting chamber so the grid lines are left out.

- Concentration turns the count into cells per mL from the chamber, the number of squares counted, and the dilution (2 if mixed 1:1 with trypan blue), and gives the total in your volume of suspension (5 mL to start with). A Neubauer large square is 1 mm × 1 mm × 0.1 mm; a small one is 0.25 mm × 0.25 mm × 0.1 mm, so 16 of them make a large one. For photographs taken down an eyepiece, the dark ring round the field is left out.

- With several pictures, Count all counts each one after another. The side panel lists every count with the mean, standard deviation and n, and cells per mL can be worked out from the mean count of the pictures counted (a picture not counted yet is left out and named) or from this picture alone. Tick These settings for this picture only to give one picture its own settings. Table (CSV) saves a row for each picture and the mean. Save picture writes the picture with the cells marked."####),
    (r####"primers"####, r####"Primers and PCR"####, r####"## Primers on a sequence

A primer is stored on the sequence as a primer feature (this is how GenBank files carry them). The Primers tab lists them with melting temperature, GC, warnings and where each binds. Select some DNA and press Cmd/Ctrl + R (or right-click > New primer) to make a primer from the selection; choose forward or reverse, and a picture shows where it binds on the DNA, including any tail that does not bind.

## PCR

Choose primers and see every product with its size and position, including products over the origin of a plasmid. Open a product as a new sequence or send it to a gel. A primer binds where at least 12 bases at its 3’ end match exactly.

## Design and mutagenesis

- Design: primer pairs for the selected region, ranked, with optional 5’ tails such as restriction sites.

- Mutagenesis: primers for a substitution, insertion or deletion, back to back or overlapping, and the changed sequence opened as a copy.

## Melting temperature

- Every melting temperature (Tm) comes from one nearest-neighbour calculation (SantaLucia 1998, with the Owczarzy 2004/2008 salt correction, which counts magnesium after the dNTPs have bound their share; the earlier von Ahsen correction is a choice under Settings). A note under each table gives the model, the conditions and which part of the oligo was used; the small (i) beside it lists the assumptions, equations and numbers.

- For a primer with a 5’ tail, the Tm is of the part that pairs with the template, not the tail. A primer that pairs imperfectly shows up to a Tm: the figure is for a perfect duplex of those bases, so the real value is lower. A sequence with letters other than A, C, G, T (such as N) gets no Tm.

- Reaction conditions (salt, dNTPs, primer concentration, additives) and the preset are in Settings > Primers and apply everywhere, including Cloning. The presets are generic approximations; follow your polymerase's own instructions.

- The annealing suggestion is advice from a general rule for the chosen preset, based on the lower primer Tm. It is a starting point; optimise with a gradient. Other calculators use other models and can differ by several degrees; compare your own primers with one model."####),
    (r####"cloning"####, r####"Cloning"####, r####"Tools > Cloning Wizards opens a window with the wizards. A step bar at the top and a Vector + Fragment = Product picture along the bottom show which part you are working on. Pick a method, choose sequences (anything open, or press Add files… or drop files in), and run it. Each product opens as a new sequence, shown with a picture of the pieces it is made of.

Restriction cloning from the map: shift-click two enzyme sites on one map to select and copy between them, then on another map shift-click two sites and paste: the wizard opens with that stretch as the insert and the two sites as the cut sites, and shows the products.

- Restriction cloning: click up to two enzyme sites on each map (or type enzymes), then see the cut pieces and the products.

- Golden Gate: each sequence is cut with one Type IIS enzyme; the pieces join through their matching overhangs. The first sequence is the destination vector.

- Overlap assembly: list the pieces in order. Assemble joins pieces that already share a matching end; Design primers adds the overlapping tails needed.

- TA / blunt: open the vector at one place and put the insert in.

- Ligation calculator: how much insert to add for the molar ratio you want.

You can also use a protein tab as a source: it is turned into DNA with the codons of the host chosen in the window (default in Settings > Codons and proteins), avoiding the enzyme sites you list."####),
    (r####"align"####, r####"Alignment"####, r####"## Reads under your sequence

Open the Align tool in the dock under a sequence and press Import reads or sequences…: a FASTA or multi-FASTA file is lined up with the sequence and each read is drawn as a line under it, with dots where it agrees, its own base where it differs and a dash where it is missing. Hide, reorder or remove reads in the list. Reads are removed if you edit the sequence.

## The Alignment tool

For two sequences with no reference, proteins, or a closer look at the differences, use Tools > Alignment. Tick the sequences to compare (open tabs, a file, or a pasted sequence) and press Align. If you opened it from a sequence, that sequence is the one the others are compared with; with more than one ticked you can pick a different one under the list. The other ways of lining up are under More options.

- Reads against a reference: reads are turned round if they fit the other strand; differences are listed. Show under puts them under the sequence itself.

- Whole sequences: global alignment of two, or a progressive alignment of several.

- Best matching part: local alignment of two sequences.

- Traces you have open can be aligned too, using their called bases.

- BAM file: shows the reads of a BAM file against the reference (see BAM reads)."####),
    (r####"traces"####, r####"Sanger traces"####, r####"An .ab1 file (or an .scf or .ztr file from other sequencing software) opens in a trace viewer: the four colour traces with the base calls above their peaks and a quality bar per base.

- Zoom, switch channels off, show the reverse complement and set the quality (Q) that counts as reliable; the unreliable ends are shaded.

- Compare with a reference chosen from your open sequences: every difference is marked on the read and listed with its quality. A difference at low quality is more likely a miscall than a real change.

- Buttons open all the called bases, or just the reliable part, as a new sequence."####),
    (r####"bam"####, r####"BAM reads"####, r####"BAM reads are part of the Alignment tool. Open the sequence your reads were aligned to, choose Tools > Alignment (or Sequence > Align Reads from a BAM File), pick BAM file at the top, choose the reference sequence and then the BAM file (desktop app only).

- The top track is read depth; below it, variants called from the reads, the reference letters (when zoomed in) and the reads stacked, with differences coloured.

- Click a row in the variants table to jump there. Ctrl/Cmd + mouse wheel zooms.

- Duplicate, secondary and supplementary reads are left out. Differences only count for bases at or above the quality you set. At most 6,000 reads are drawn, but depth and variant calls use every read.

- It is made for plasmid-sized references (up to 2 Mbp)."####),
    (r####"features"####, r####"Features and proteins"####, r####"## Detecting features

Sequence > Find Known Features looks for common features (promoters, origins, resistance genes, tags and more) on both strands, peptide tags and protease sites in any reading frame, and coding sequences by their protein whatever codons they use: Cas9 (named dead or nickase from its active-site changes), Cas12a, GFP, Cre and others. Tick what you want and add it. You can also list open reading frames of a size you choose.

## Proteins

The Protein tab gives mass, charge, pI, extinction coefficient and more for a protein or a coding feature, a hydropathy plot, how well the codons suit a host, the protein as a new tab, and DNA re-coded for another host. Codon tables for 26 organisms are built in."####),
    (r####"examples"####, r####"Worked examples"####, r####"Two example benches use a small made-up plasmid (2,657 bp) that comes with CloneBio. Open them from Help > Open Example. Nothing is saved until you save it.

## Cut and run a gel

- Open the Digest tab under the map.

- Type EcoRI and HindIII in the enzyme box. Each enzyme cuts the plasmid once, 51 bases apart.

- The digest makes two fragments: 51 bp (the multiple cloning site) and 2,606 bp (the rest of the circle). The two sizes add up to the 2,657 bases of the plasmid.

- Press Show on gel. Simulate Gel opens with the digest in a lane. The 2,606 bp band runs a little below the 3,000 bp ladder band; the 51 bp band runs near the front, below the smallest ladder band.

## Carry annotations across

- Open plasmid-variant and its Features tab. It has no annotations. It is the plasmid with 40 bases removed at the start of the origin and one codon of the resistance gene changed.

- Below the list of annotations, open Carry annotations from another sequence, choose example-plasmid and press Compare.

- The multiple cloning site arrives whole. The resistance gene arrives changed: one base differs, and the protein has one different amino acid. The origin arrives cut short: 40 bases are missing at its 5’ end. Each result is written in words as well as marked with a sign.

- Tick the ones you want and press Add. The new annotations carry a note saying where they came from.

## Keeping a record of a run

In the PCR table and under every cloning result, Record run keeps the inputs, the settings, the CloneBio version and the results with the sequence (in its hidden folder, for a saved sequence). In the History tab, Run again and compare runs it again on the sequences you have open and says whether it comes out the same. Sequences are never stored in a record, only a fingerprint of each.

## Using the keyboard

Click the map, then use the arrow keys to move from one annotation to the next; the sequence and the Features table follow, and the annotation is read out in words. In the Features table, the up and down arrows, Home, End and Page Up and Down move between rows. Display has a colour-blind-safe set of colours, a setting for bases per line in the sequence view, and print and save commands for the rows. File saves the map, the rows and the gel as SVG or PDF with real text."####),
    (r####"blast"####, r####"BLAST"####, r####"Tools > BLAST This Sequence sends the sequence (or your selection) to NCBI's online BLAST when you press the search button, and shows the matches. It needs an internet connection and only works in the desktop app. Nothing is sent until you press the button. A contact email is optional (Settings > BLAST); it is only sent with a search."####),
    (r####"settings"####, r####"Settings and updates"####, r####"Settings (the cog in the top bar, or Cmd/Ctrl + ,) has a page for each area: General (theme, update check), Enzymes, Simulate Gel, Gel images, Primers, Cloning, Codons and proteins, Alignment and BLAST. Every choice there is the default used when a tool opens. Revert Settings on a page puts that page's choices back to the original ones.

Settings are stored only on this computer. CloneBio looks for a newer version about once a day (switch it off in General); that asks GitHub for the latest release and sends nothing about you or your files. Help > Check for Updates checks now. The version number and licence are under Settings > About."####),
    (r####"trouble"####, r####"Troubleshooting"####, r####"- The computer warns about an unknown developer: expected the first time; see Installing and first launch.

- A file will not open: CloneBio reads GenBank, EMBL, DDBJ, GFF3, FASTA, plain text, protein, .dna and .ab1. A text file with another layout can usually be opened by pasting into a new sequence.

- I cannot save as .dna: CloneBio only reads that format. Save GenBank, which most programs can open.

- Upper and lower case changed: sequences are stored in capitals.

- Enzyme labels crowd on the map: use a shorter enzyme list or the Zoom slider.

- BLAST says it cannot connect: it needs the internet and NCBI to be reachable; searches can queue for a few minutes.

- Check every result: CloneBio is provided as is. Verify primers, digests and assemblies before relying on them at the bench."####),
    (r####"privacy"####, r####"Privacy and citing"####, r####"CloneBio has no accounts and sends no usage data. The only network uses are the optional update check and the BLAST search you start yourself.

If you use CloneBio in work you publish or present, please cite it (Settings > About has the citation with a Copy button). It is free software under the Apache License 2.0 (shown there); you own your files and everything you make with it."####),
];
