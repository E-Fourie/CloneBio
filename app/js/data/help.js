// The user guide shown in Help > User Guide. Each topic is { id, title, html }. Plain HTML, written for people who do not code.
// "Cmd" is the Mac key, "Ctrl" the Windows one.
(function (root) {
  const topics = [
    { id: 'start', title: 'Getting started', html: `
      <p>CloneBio opens each sequence as an item in the sidebar and shows it as a plasmid map and an editable sequence side by side, with a dock of tools below (cuts, digest, primers, aligned reads, features, protein). Nothing needs to be installed beside it.</p>
      <h3>Opening files</h3>
      <ul>
        <li>Drag files onto the window, or choose <b>File &gt; Open</b>, or double-click a file in your folder.</li>
        <li>It reads GenBank (<code>.gbk</code>, <code>.gb</code>), EMBL (<code>.embl</code>), DDBJ (<code>.ddbj</code>), GFF3 with its sequence (<code>.gff3</code>), FASTA (several records open as several tabs), plain text (<code>.txt</code>), protein files, <code>.dna</code> files, <code>.ab1</code> Sanger traces and, in the desktop app, BAM files.</li>
        <li><b>File &gt; Open Recent</b> reopens one of the last ten files you opened (the desktop app).</li>
        <li><b>File &gt; Open Folder</b> lists every sequence file in a folder in a side pane; click one to open it.</li>
        <li>The <b>+</b> button starts a new blank sequence.</li>
      </ul>
      <h3>Saving</h3>
      <ul>
        <li>Save writes GenBank (<code>.gbk</code>), or the format you last chose for that sequence. <b>Save As</b> lets you pick the file type: GenBank, EMBL, DDBJ, GFF3 (annotations with the sequence), FASTA or plain text (the last two keep only the sequence). EMBL, DDBJ and GFF3 are for DNA; a protein saves as GenBank, FASTA or plain text. CloneBio never writes <code>.dna</code> files and never changes the file you opened unless you save over it.</li>
        <li>Closing an item with unsaved changes asks first.</li>
      </ul>
      <h3>The sidebar and benches</h3>
      <p>Everything you have open is listed in the sidebar. Click an item to show it, drag to reorder, and right-click for <i>Close</i>, <i>Close Others</i>, <i>Close Saved</i> and <i>Pin to the top</i> (pinned items become tiles at the top). The dots at the bottom are <b>benches</b>, groups of items like projects: click a dot to switch bench (or swipe sideways with two fingers over the sidebar), <b>+</b> to make one, right-click a dot to rename, recolour or delete it, and drag an item onto a dot to move it there. Click the bench's name to rename it. <kbd>Cmd/Ctrl</kbd> + <kbd>B</kbd> hides the sidebar, and <kbd>Cmd/Ctrl</kbd> + <kbd>K</kbd> opens the command box: type a name to jump to an item, or a command, or a base number to go to.</p>
      <p>Press <kbd>Cmd/Ctrl</kbd> + <kbd>/</kbd> for the full list of keyboard shortcuts.</p>` },

    { id: 'install', title: 'Installing and first launch', html: `
      <p>CloneBio is free and needs nothing else installed: no Python, no Node, no internet (only the optional BLAST search uses the internet). It is not signed with a paid developer certificate, so your computer shows a one-time warning the first time you open it. This is expected.</p>
      <h3>Mac</h3>
      <ol>
        <li>Open the <code>.dmg</code> and drag <b>CloneBio</b> into <b>Applications</b>.</li>
        <li>Open CloneBio. macOS says it could not verify that CloneBio is free of malware. This is because the app is not notarised by Apple. Click <b>Done</b> (not Move to Bin).</li>
        <li>Apple menu &gt; System Settings &gt; Privacy &amp; Security, scroll down to Security, click <b>Open Anyway</b> next to CloneBio, enter your password and click <b>Open</b>.</li>
        <li>On older versions of macOS you can instead right-click CloneBio and choose <b>Open</b>.</li>
      </ol>
      <p>After that it opens by double-click like any other app. If Open Anyway never appears, run this once in Terminal: <code>xattr -dr com.apple.quarantine /Applications/CloneBio.app</code></p>
      <h3>Windows</h3>
      <ol>
        <li>Double-click the installer (<code>.exe</code>). If a blue <b>Windows protected your PC</b> box appears, click <b>More info</b>, then <b>Run anyway</b>.</li>
        <li>Follow the installer. CloneBio appears in the Start menu. It installs for your user and needs no admin rights.</li>
      </ol>
      <h3>Checking your download and updating</h3>
      <p>Each release has a <code>SHA256SUMS.txt</code>. On a Mac run <code>shasum -a 256 CloneBio-*.dmg</code> in Terminal; on Windows run <code>Get-FileHash CloneBio-*-setup.exe</code> in PowerShell. The value must match the one in the file.</p>
      <p>CloneBio looks for a newer release about once a day (switch it off in Settings). On an installed Windows copy, <b>Update now</b> installs it. On a Mac, <b>Download</b> fetches the new installer and you install it as before.</p>
      <h3>Choosing CloneBio for your files</h3>
      <p>CloneBio offers itself for <code>.gbk</code>, <code>.gb</code>, <code>.embl</code>, <code>.ddbj</code>, <code>.gff3</code>, <code>.fa</code>, <code>.fasta</code>, <code>.dna</code> and <code>.ab1</code> files. If another program already owns a type, your computer may ask which program to use the first time: choose CloneBio and tick "Always". To change it later, right-click a file, choose <b>Get Info</b> (Mac) or <b>Properties</b> (Windows) and set <b>Open with</b>. CloneBio never changes these settings by itself.</p>` },

    { id: 'map', title: 'The map and the sequence', html: `
      <p>A DNA item shows the map and the sequence together; the buttons above choose <b>Map</b>, <b>Map and sequence</b> or <b>Sequence</b>, and the bar between them can be dragged. The <b>Display</b> button holds the choices for what is drawn. The tools sit in the dock along the bottom: click a name (Cuts, Digest, Primers, Align, Features, Protein) to open it, and click it again to close it. Details of a selected feature, primer or enzyme float over the stage.</p>
      <h3>Overview</h3>
      <ul>
        <li>Circular and linear sequences are drawn the same way: a thin backbone, thick bars for features with their names inside, enzyme sites labelled outside.</li>
        <li>The name and size of a circular sequence sit in the middle. The <b>Zoom</b> slider (under Display) enlarges the map; it stays centred.</li>
        <li>Click a feature to select it; double-click it to edit it. Drag along the map to select a stretch of sequence.</li>
        <li>With many enzymes, the map shows the 50 rarest cutters and says so; the Sequence view shows all of them.</li>
        <li>Linear or Circular is a choice under Display, which also has <b>Save map as PNG</b>.</li>
      </ul>
      <h3>Sequence view</h3>
      <ul>
        <li>Both strands are shown. Click to place the cursor, drag or Shift-click to select. Type to add bases; Backspace and Delete remove them. Only the DNA letters (A C G T and the codes B D H K M N R S V W Y) are accepted.</li>
        <li>Amino acids are shown under coding features. Click one to select its three bases; Shift-click another to select everything between.</li>
        <li>Enzyme names sit above the sequence with a thin line to the cut. Hover over a name to see its site highlighted.</li>
        <li>Primers appear as arrows: forward primers above the top strand, reverse primers below, with any non-binding tail dashed.</li>
        <li>The bar at the bottom shows where the selection is, its length, GC content and melting temperature. If the selection is next to a coding sequence, it also shows the selection read in that gene's frame, so you can check an added tag or linker stays in frame.</li>
      </ul>` },

    { id: 'edit', title: 'Editing', html: `
      <ul>
        <li><b>Typing, deleting, cut, copy and paste</b> work in the Sequence view, with undo and redo (<kbd>Cmd/Ctrl</kbd> + <kbd>Z</kbd>, and <kbd>Cmd/Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd> or <kbd>Ctrl</kbd> + <kbd>Y</kbd>). Features move with the edit.</li>
        <li>Before an edit is applied, a small window describes what will change (the bases added or removed, their GC, melting temperature and what happens to features) so you can check it.</li>
        <li><b>Copy</b> puts plain DNA letters on the clipboard. Features come along when you paste into CloneBio; copy a feature on one map and paste it on another, or select a feature on the second map first to replace it.</li>
        <li><b>Right-click</b> on the map or the sequence for actions that fit what you clicked.</li>
        <li><b>Double-click a feature or primer</b> to edit its name, type, direction, colour, positions and notes, or delete it.</li>
        <li><b>Find</b> (<kbd>Cmd/Ctrl</kbd> + <kbd>F</kbd>) searches both strands and can allow mismatches to find similar sequences.</li>
      </ul>` },

    { id: 'enzymes', title: 'Enzymes and digests', html: `
      <h3>Which enzymes are shown</h3>
      <p>The <b>Which enzymes</b> choice under Display picks a list: unique cutters, unique and dual cutters, the Common Lab Set, Golden Gate enzymes, NEB enzymes, or a list of your own. In <b>Settings &gt; Enzymes</b> you can hide lists you never use and make your own (type enzyme names separated by commas or spaces).</p>
      <p>The Cuts tab in the dock lists every site; type in its box to find an enzyme, tick enzymes to show them on the map and the sequence.</p>
      <h3>Methylation</h3>
      <p>Many enzymes will not cut where the DNA is methylated. In <b>Settings &gt; Enzymes</b> say whether your DNA carries Dam and Dcm methylation; sites that would be blocked are marked with an asterisk and can be treated as not cut in digests and gels.</p>
      <h3>Digest</h3>
      <p>Pick one or several enzymes to see every fragment with its size, position and ends, and any methylation that blocks a cut. Type enzyme names and press Enter to add them as chips (each shows how many times it cuts; click × to remove one). Partial digests are available. The gel itself is drawn in one place, <b>Simulate Gel</b>: <b>Show on gel</b> opens it with this digest in a lane (and, if you tick the box, each enzyme alone in a lane of its own), and the ladder, gel percentage, stain and <b>Save picture</b> are all set there. The digest list in the Cloning wizards' <b>Diagnostic digest</b> has the same <b>Show on gel</b> button for each set of enzymes.</p>` },

    { id: 'gel', title: 'Simulate Gel', html: `
      <p><b>Tools &gt; Simulate Gel</b> opens a gel simulator. The first lane holds the ladder; the other lanes can hold digests from any open sequence, PCR products or sizes you type. A gel always shows at least six lanes; <b>Clear lanes</b> leaves the ladder and empty lanes.</p>
      <ul>
        <li>Agarose from 0.5% to 3%, several ladders and stains; set your favourites in <b>Settings &gt; Simulate Gel</b>.</li>
        <li>Band positions and brightness are a guide, not a measurement. Save the picture as PNG; gels are not saved with a project.</li>
      </ul>` },

    { id: 'gelimages', title: 'Gel Image Editor', html: `
      <p>Open a gel photograph (<code>.tif</code>, <code>.png</code>, <code>.jpg</code>, <code>.webp</code> or <code>.bmp</code>) from <b>File &gt; Open</b>, or drag it into CloneBio, and it opens in the <b>Gel Image Editor</b>. Each picture is a tab of its own, like a sequence. <b>Tools &gt; Gel Image Editor</b> opens an empty one.</p>
      <ul>
        <li><b>Image</b>: levels (black point, white point, gamma, Auto), invert, a clipping warning, rotate, straighten, crop, and what the picture is saved as.</li>
        <li><b>Lanes &amp; bands</b>: <b>Detect lanes</b> finds the wells and lanes (type the real number of lanes for the best fit), <b>Detect bands</b> marks the bands in each lane, and you can drag the boxes to correct them. <b>Bands are</b> (in the bar over the picture) says whether the bands are dark on light or light on dark. Leave it on <b>Auto-detect</b> and CloneBio works it out from the picture and tells you what it chose, for example <i>Auto: dark bands on light</i>; if it ever says <i>not sure</i>, or is wrong, choose it yourself.</li>
        <li><b>Markup</b>: text, arrows, lines, boxes and ellipses, lane labels, and size labels along the ladder.</li>
        <li><b>Saving</b>: <b>File &gt; Save</b> (<kbd>Cmd/Ctrl</kbd> + <kbd>S</kbd>) and <b>Save As</b> write TIFF, PNG or JPEG. The first save always asks where and suggests <code>name_edited</code>, so your original photograph is never written over; after that Save writes to the same file. An edited picture shows the unsaved dot in the sidebar. <b>Export bands (CSV)</b> saves the band table, and <b>Copy image</b> puts the picture, with its markup, on the clipboard.</li>
        <li><b>Protein gels and Western blots:</b> under <b>Size standard</b> choose <b>Protein / Western (kDa)</b>, the marker you ran (PageRuler, Precision Plus, NEB, Novex, or your own sizes) and the lane it is in. Once bands are detected every band gets a size in kDa from where it ran between the marker bands; a size marked with a wave (≈) is outside the marker and only a rough guide. The same works for DNA in bp. The sizes are in the band table and the CSV, and <b>Add marker labels</b> starts from the marker you chose. Bright bands on dark (chemiluminescence) and dark bands on light (Coomassie, Ponceau) are both read automatically.</li>
        <li><b>Settings &gt; Gel images</b> sets what a new picture starts with: the band direction, detection sensitivity, label angle, and how it is saved.</li>
      </ul>
      <p>Lane and band finding is automatic but not magic: check the boxes before you rely on the numbers, and fix them by hand where they are off.</p>` },

    { id: 'cells', title: 'Cell Counter', html: `
      <p>Open <b>Cell Counter</b> from the Tools list (or Tools &gt; Cell Counter). Choose <b>Open pictures…</b> or drop one or many pictures on it (TIFF, PNG, JPEG, BMP, WebP, GIF). Nothing is uploaded.</p>
      <p>Pick what is in the pictures: <b>nuclei</b> or any <b>bright cells on a dark field</b> (choose the colour channel), <b>live protoplasts stained with FDA</b>, <b>live and dead</b> (FDA with propidium iodide: green is live, red is dead), <b>green protoplasts on a bright field</b>, <b>clear protoplasts on a bright field</b> (found by their edge), or <b>dark or stained cells</b> such as trypan blue. Press <b>Count</b> to count; moving a slider never counts by itself, it only marks the count as out of date.</p>
      <ul>
        <li><b>Sensitivity</b> moves the threshold: right counts more cells, left fewer. <b>Smallest</b> and <b>largest cell</b> leave out specks and clumps by their diameter in pixels. <b>Background</b> takes away uneven light (a larger number removes broader patches). <b>Split touching cells</b> sets the least distance between the centres of cells that touch; 0 leaves them joined.</li>
        <li><b>Broken or odd-shaped cells</b> sets how hard the counter is on what is not a whole cell: debris, fibres, fragments, cells with a bite or a notch, stretched shapes, and (for clear cells) a gap in the membrane. <i>Count everything</i> leaves nothing out; <i>Leave out the worst</i> drops fibres and fragments; <i>Leave out broken and odd ones</i> (the usual choice for protoplasts) also drops notched and lopsided cells; <i>Whole, round cells only</i> is strictest. What was left out is shown in dashed orange and listed under the count with a reason (fragments, fibres, odd shapes, broken, debris, faint). Click one to count it after all. Cells that touch are split first, so a clump is judged cell by cell.</li>
        <li><b>Click</b> the picture to add a cell that was missed, or click a marked cell to take it away (Undo edit reverses it). With live and dead cells, Shift-click adds a dead one.</li>
        <li>A <b>blurred picture</b> is counted as well as a sharp one. A <b>dirty prep</b> with dust and debris counts best when you raise <b>Smallest cell</b> to just under a real cell and choose a stricter shape setting.</li>
        <li><b>Brightness</b> has a black point, a white point and a gamma, as in a picture editor. The picture on screen and the count both follow them, so a dim or hazy picture can be brought up before counting. <b>Auto</b> sets the points from the darkest and brightest parts.</li>
        <li>For green protoplasts, cells are counted by their colour first, then a second look adds round, cell-sized, faint outlines that have lost their colour (out of focus, or in a tinted part of the field). These are marked in purple. Turn it off with <b>Also look for pale cells</b> under More settings if your prep is dusty.</li>
        <li><b>Draw counting area</b> counts only inside a rectangle, for one square of a counting chamber so the grid lines are left out.</li>
        <li><b>Concentration</b> turns the count into cells per mL from the chamber, the number of squares counted, and the dilution (2 if mixed 1:1 with trypan blue), and gives the total in your volume of suspension (5 mL to start with). A Neubauer large square is 1 mm × 1 mm × 0.1 mm; a small one is 0.25 mm × 0.25 mm × 0.1 mm, so 16 of them make a large one. For photographs taken down an eyepiece, the dark ring round the field is left out.</li>
        <li>With several pictures, <b>Count all</b> counts each one after another. The side panel lists every count with the mean, standard deviation and n, and cells per mL can be worked out from the mean count of the pictures counted (a picture not counted yet is left out and named) or from this picture alone. Tick <b>These settings for this picture only</b> to give one picture its own settings. <b>Table (CSV)</b> saves a row for each picture and the mean. <b>Save picture</b> writes the picture with the cells marked.</li>
      </ul>` },
    { id: 'primers', title: 'Primers and PCR', html: `
      <h3>Primers on a sequence</h3>
      <p>A primer is stored on the sequence as a primer feature (this is how GenBank files carry them). The <b>Primers</b> tab lists them with melting temperature, GC, warnings and where each binds. Select some DNA and press <kbd>Cmd/Ctrl</kbd> + <kbd>R</kbd> (or right-click &gt; New primer) to make a primer from the selection; choose forward or reverse, and a picture shows where it binds on the DNA, including any tail that does not bind.</p>
      <h3>PCR</h3>
      <p>Choose primers and see every product with its size and position, including products over the origin of a plasmid. Open a product as a new sequence or send it to a gel. A primer binds where at least 12 bases at its 3′ end match exactly.</p>
      <h3>Design and mutagenesis</h3>
      <ul>
        <li><b>Design:</b> primer pairs for the selected region, ranked, with optional 5′ tails such as restriction sites.</li>
        <li><b>Mutagenesis:</b> primers for a substitution, insertion or deletion, back to back or overlapping, and the changed sequence opened as a copy.</li>
      </ul>
      <h3>Melting temperature</h3>
      <ul>
        <li>Every melting temperature (Tm) comes from one nearest-neighbour calculation (SantaLucia 1998, with a salt correction that counts magnesium after the dNTPs have bound their share). A note under each table gives the model, the conditions and which part of the oligo was used; the small <b>ⓘ</b> beside it lists the assumptions, equations and numbers.</li>
        <li>For a primer with a 5′ tail, the Tm is of the part that pairs with the template, not the tail. A primer that pairs imperfectly shows <b>up to</b> a Tm: the figure is for a perfect duplex of those bases, so the real value is lower. A sequence with letters other than A, C, G, T (such as N) gets no Tm.</li>
        <li>Reaction conditions (salt, dNTPs, primer concentration, additives) and the preset are in <b>Settings &gt; Primers</b> and apply everywhere, including Cloning. The presets are generic approximations; follow your polymerase's own instructions.</li>
        <li>The annealing suggestion is advice from a general rule for the chosen preset, based on the lower primer Tm. It is a starting point; optimise with a gradient. Other calculators use other models and can differ by several degrees; compare your own primers with one model.</li>
      </ul>` },

    { id: 'cloning', title: 'Cloning', html: `
      <p><b>Tools &gt; Cloning Wizards</b> opens a window with the wizards. A step bar at the top and a Vector + Fragment = Product picture along the bottom show which part you are working on. Pick a method, choose sequences (anything open, or press <b>Add files…</b> or drop files in), and run it. Each product opens as a new sequence, shown with a picture of the pieces it is made of.</p>
      <p><b>Restriction cloning from the map:</b> shift-click two enzyme sites on one map to select and copy between them, then on another map shift-click two sites and paste: the wizard opens with that stretch as the insert and the two sites as the cut sites, and shows the products.</p>
      <ul>
        <li><b>Restriction cloning:</b> click up to two enzyme sites on each map (or type enzymes), then see the cut pieces and the products.</li>
        <li><b>Golden Gate:</b> each sequence is cut with one Type IIS enzyme; the pieces join through their matching overhangs. The first sequence is the destination vector.</li>
        <li><b>Overlap assembly:</b> list the pieces in order. <i>Assemble</i> joins pieces that already share a matching end; <i>Design primers</i> adds the overlapping tails needed.</li>
        <li><b>TA / blunt:</b> open the vector at one place and put the insert in.</li>
        <li><b>Ligation calculator:</b> how much insert to add for the molar ratio you want.</li>
        <li><b>Synthesis check:</b> checks a sequence against length, GC, repeat and run limits and splits a long one into overlapping fragments. Every limit is a generic starting value marked UNVERIFIED: no supplier is named and none was checked, so edit the numbers to your supplier's current limits. Order lists are saved as plain CSV.</li>
        <li><b>CRISPR guides:</b> finds guides next to a PAM (the table of nucleases is marked unverified), ranks them with a plain rule-based heuristic (not a measured or published model), counts near matches only in the sequence you choose (it is not a genome search), and makes the oligos that clone a guide. CloneBio does not screen sequences: before you order, screen what you order with an open screening service (the links ask before they open).</li>
      </ul>
      <p>You can also use a protein tab as a source: it is turned into DNA with the codons of the host chosen in the window (default in <b>Settings &gt; Codons and proteins</b>), avoiding the enzyme sites you list.</p>` },

    { id: 'align', title: 'Alignment', html: `
      <h3>Reads under your sequence</h3>
      <p>Open the <b>Align</b> tool in the dock under a sequence and press <b>Import reads or sequences…</b>: a FASTA or multi-FASTA file is lined up with the sequence and each read is drawn as a line under it, with dots where it agrees, its own base where it differs and a dash where it is missing. Hide, reorder or remove reads in the list. Reads are removed if you edit the sequence.</p>
      <h3>The Alignment tool</h3>
      <p>For two sequences with no reference, proteins, or a closer look at the differences, use <b>Tools &gt; Alignment</b>. Tick the sequences to compare (open tabs, a file, or a pasted sequence) and press <b>Align</b>. If you opened it from a sequence, that sequence is the one the others are compared with; with more than one ticked you can pick a different one under the list. The other ways of lining up are under <b>More options</b>.</p>
      <ul>
        <li><b>Reads against a reference:</b> reads are turned round if they fit the other strand; differences are listed. <b>Show under</b> puts them under the sequence itself.</li>
        <li><b>Whole sequences:</b> global alignment of two, or a progressive alignment of several.</li>
        <li><b>Best matching part:</b> local alignment of two sequences.</li>
        <li>Traces you have open can be aligned too, using their called bases.</li>
        <li><b>BAM file:</b> shows the reads of a BAM file against the reference (see BAM reads).</li>
      </ul>` },

    { id: 'traces', title: 'Sanger traces', html: `
      <p>An <code>.ab1</code> file opens in a trace viewer: the four colour traces with the base calls above their peaks and a quality bar per base.</p>
      <ul>
        <li>Zoom, switch channels off, show the reverse complement and set the quality (Q) that counts as reliable; the unreliable ends are shaded.</li>
        <li><b>Compare with</b> a reference chosen from your open sequences: every difference is marked on the read and listed with its quality. A difference at low quality is more likely a miscall than a real change.</li>
        <li>Buttons open all the called bases, or just the reliable part, as a new sequence.</li>
      </ul>` },

    { id: 'bam', title: 'BAM reads', html: `
      <p>BAM reads are part of the Alignment tool. Open the sequence your reads were aligned to, choose <b>Tools &gt; Alignment</b> (or <b>Sequence &gt; Align Reads from a BAM File</b>), pick <b>BAM file</b> at the top, choose the reference sequence and then the BAM file (desktop app only).</p>
      <ul>
        <li>The top track is read depth; below it, variants called from the reads, the reference letters (when zoomed in) and the reads stacked, with differences coloured.</li>
        <li>Click a row in the variants table to jump there. Ctrl/Cmd + mouse wheel zooms.</li>
        <li>Duplicate, secondary and supplementary reads are left out. Differences only count for bases at or above the quality you set. At most 6,000 reads are drawn, but depth and variant calls use every read.</li>
        <li>It is made for plasmid-sized references (up to 2 Mbp).</li>
      </ul>` },

    { id: 'features', title: 'Features and proteins', html: `
      <h3>Detecting features</h3>
      <p><b>Sequence &gt; Find Known Features</b> looks for common features (promoters, origins, resistance genes, tags and more) on both strands, peptide tags and protease sites in any reading frame, and coding sequences by their protein whatever codons they use: Cas9 (named dead or nickase from its active-site changes), Cas12a, GFP, Cre and others. Tick what you want and add it. You can also list open reading frames of a size you choose.</p>
      <h3>Proteins</h3>
      <p>The <b>Protein</b> tab gives mass, charge, pI, extinction coefficient and more for a protein or a coding feature, a hydropathy plot, how well the codons suit a host, the protein as a new tab, and DNA re-coded for another host. Codon tables for 26 organisms are built in.</p>` },

    { id: 'examples', title: 'Worked examples', html: `
      <p>Two example benches use a small made-up plasmid (2,657 bp) that comes with CloneBio. Open them from <b>Help &gt; Open Example</b>. Nothing is saved until you save it.</p>
      <h3>Cut and run a gel</h3>
      <ol>
        <li>Open the <b>Digest</b> tab under the map.</li>
        <li>Type <b>EcoRI</b> and <b>HindIII</b> in the enzyme box. Each enzyme cuts the plasmid once, 51 bases apart.</li>
        <li>The digest makes two fragments: <b>51 bp</b> (the multiple cloning site) and <b>2,606 bp</b> (the rest of the circle). The two sizes add up to the 2,657 bases of the plasmid.</li>
        <li>Press <b>Show on gel</b>. Simulate Gel opens with the digest in a lane. The 2,606 bp band runs a little below the 3,000 bp ladder band; the 51 bp band runs near the front, below the smallest ladder band.</li>
      </ol>
      <h3>Carry annotations across</h3>
      <ol>
        <li>Open <b>plasmid-variant</b> and its <b>Features</b> tab. It has no annotations. It is the plasmid with 40 bases removed at the start of the origin and one codon of the resistance gene changed.</li>
        <li>Under <b>Carry annotations from another sequence</b> choose <b>example-plasmid</b> and press <b>Compare</b>.</li>
        <li>The multiple cloning site arrives <b>whole</b>. The resistance gene arrives <b>changed</b>: one base differs, and the protein has one different amino acid. The origin arrives <b>cut short</b>: 40 bases are missing at its 5&prime; end. Each result is written in words as well as marked with a sign.</li>
        <li>Tick the ones you want and press <b>Add</b>. The new annotations carry a note saying where they came from.</li>
      </ol>
      <h3>Keeping a record of a run</h3>
      <p>In the PCR table and under every cloning result, <b>Record run</b> keeps the inputs, the settings, the CloneBio version and the results with the sequence (in its hidden folder, for a saved sequence). In the History tab, <b>Run again and compare</b> runs it again on the sequences you have open and says whether it comes out the same. Sequences are never stored in a record, only a fingerprint of each.</p>
      <h3>Using the keyboard</h3>
      <p>Click the map, then use the arrow keys to move from one annotation to the next; the sequence and the Features table follow, and the annotation is read out in words. In the Features table, the up and down arrows, Home, End and Page Up and Down move between rows. <b>Display</b> has a colour-blind-safe set of colours, a setting for bases per line in the sequence view, and print and save commands for the rows. <b>File</b> saves the map, the rows and the gel as SVG or PDF with real text.</p>` },

    { id: 'blast', title: 'BLAST', html: `
      <p><b>Tools &gt; BLAST This Sequence</b> sends the sequence (or your selection) to NCBI's online BLAST when you press the search button, and shows the matches. It needs an internet connection and only works in the desktop app. Nothing is sent until you press the button. A contact email is optional (<b>Settings &gt; BLAST</b>); it is only sent with a search.</p>` },

    { id: 'settings', title: 'Settings and updates', html: `
      <p><b>Settings</b> (the cog in the top bar, or <kbd>Cmd/Ctrl</kbd> + <kbd>,</kbd>) has a page for each area: General (theme, update check), Enzymes, Simulate Gel, Gel images, Primers, Cloning, Codons and proteins, Alignment and BLAST. Every choice there is the default used when a tool opens. <b>Revert Settings</b> on a page puts that page's choices back to the original ones.</p>
      <p>Settings are stored only on this computer. CloneBio looks for a newer version about once a day (switch it off in General); that asks GitHub for the latest release and sends nothing about you or your files. <b>Help &gt; Check for Updates</b> checks now. The version number and licence are under <b>Settings &gt; About</b>.</p>` },

    { id: 'trouble', title: 'Troubleshooting', html: `
      <ul>
        <li><b>The computer warns about an unknown developer:</b> expected the first time; see Installing and first launch.</li>
        <li><b>A file will not open:</b> CloneBio reads GenBank, EMBL, DDBJ, GFF3, FASTA, plain text, protein, <code>.dna</code> and <code>.ab1</code>. A text file with another layout can usually be opened by pasting into a new sequence.</li>
        <li><b>I cannot save as .dna:</b> CloneBio only reads that format. Save GenBank, which most programs can open.</li>
        <li><b>Upper and lower case changed:</b> sequences are stored in capitals.</li>
        <li><b>Enzyme labels crowd on the map:</b> use a shorter enzyme list or the Zoom slider.</li>
        <li><b>BLAST says it cannot connect:</b> it needs the internet and NCBI to be reachable; searches can queue for a few minutes.</li>
        <li><b>Check every result:</b> CloneBio is provided as is. Verify primers, digests and assemblies before relying on them at the bench.</li>
      </ul>` },

    { id: 'privacy', title: 'Privacy and citing', html: `
      <p>CloneBio has no accounts and sends no usage data. The only network uses are the optional update check and the BLAST search you start yourself.</p>
      <p>If you use CloneBio in work you publish or present, please cite it (<b>Settings &gt; About</b> has the citation with a Copy button). It is free software under the Apache License 2.0 (shown there); you own your files and everything you make with it.</p>` }
  ];
  if (typeof module === 'object' && module.exports) module.exports = topics;
  else (root.CloneBioData = root.CloneBioData || {}).help = topics;
})(typeof self !== 'undefined' ? self : this);
