# End-to-end checks of the real desktop app

These start the real app (`electron/main.js`) in Electron on this computer, drive its page, and look at the files it writes. They are
not part of the default `node --test` (the files here do nothing when `node --test` walks this folder).

    node test/e2e/run.js                 # every scenario
    node test/e2e/run.js drafts-recovery # one scenario

(An `"e2e": "node test/e2e/run.js"` line in `package.json` scripts would make this `npm run e2e`.)

Each scenario in `scenarios/` has phases; each phase is one launch of the app on the same temporary app-data and Documents folders, so a
restart can be tested. The native dialogs are stubbed (`ctx.dialogs`), and the system trash is replaced by deleting. Nothing outside the
temporary folders is touched. `CLONEBIO_E2E_KEEP=1` keeps the folders for a look.

| Scenario | What it checks |
|---|---|
| `state-restart` | folder benches and settings come back after a restart; a restored tab is read from its file again |
| `folder-live` | paged listing, files added or renamed by another program shown without a refresh, clean tab reloaded, nothing created in the folder |
| `drafts-recovery` | a new document becomes a draft file, edits to an existing file become a recovery copy, the quit question, restore at start, Save removes both, a changed file asks |
| `ids-save` | opening changes no byte; the first Save adds one identifier line (Windows line ends kept); a second Save and a Save of a file that has one write nothing; FASTA stays plain; a copy is marked, asked about and given its own identifier with `clonebio_parent`; a renamed open file is followed with its pin; a file moved to another folder while the app is closed is found again by its identifier |
| `sidecar` | viewing and the report with nothing there make no hidden folder; attaching asks to add an identifier, saves, and makes the folder; notes and attachments show in the History tab; a plain FASTA file is tied to its contents and left untouched; a note added by another machine appears; deleting the folder loses only the notes | 
| `portable` | with a `CloneBio.portable` marker (and `PORTABLE_EXECUTABLE_DIR`, which the Windows portable exe sets) everything is kept beside the exe, with paths relative to it; nothing else is made next to the exe; the stick renamed (the stand-in for a new drive letter) is found again, folder and tab |
| `figures-geometry` | the map has one titled shape per annotation at the angle of its bases; the keyboard moves between annotations and the table follows; Bases per line changes the rows; saved map and rows (SVG, PDF) and gel (SVG) hold real text; the gel and trace draw a sensible amount; the example bench carries annotations across with the results its guide states |
| `provenance` | a quiet run record is skipped without a hidden folder and an identifier, made with them, valid and without sequence letters; History describes it and "Run again and compare" says the result is the same |
| `digest-gel-home` | the Digest tab has no ladder, gel percentage, picture or save; Show on gel opens Simulate Gel with one lane for the digest, sending again does not add another, and a Diagnostic digest row puts its lanes on the gel |
| `wave2-slice-c` | the inventory of a folder (location read from the file, filter, CSV, nothing written in the folder), a protocol card in the History tab, trace editing with its change log, a FASTQ file and barcodes in the Sanger tab, the cell counter's viability and colony sections |
| `wave3-slice-d` | the specificity section of the Primers tab (one perfect site, a statement that it is not a genome-wide check) |
| `history-steps` | in the History tab, "Save the steps beside the file" refuses with no steps, then writes a record in the hidden folder and changes no byte of the file; after a restart "Load the saved steps" brings the steps back and Undo works on them (this found that steps saved before a Save could not load afterwards) |
| `inventory-qr` | "Save QR labels (SVG)" in the Inventory window writes a well-formed SVG sheet, and each label's code reads back (by `test/lib/qrread.js`) as the file's name; no hidden folder, no file changed |
| `blot-total-protein` | two small synthetic pictures: the whole-lane (total protein) normalise modes, with the stain from a second picture, and the automatic linear range of a dilution series (saturated lanes left out and marked, a step of 1 refused) |
| `short-input-gff3` | a very short FASTA is not opened until the person answers "DNA or protein?" and the answer is used; File > Save Open Sequences as One GFF3 File writes only the ticked tabs, and Cancel writes nothing |
| `cell-counter-round` | a made-up photograph of a counting chamber (round cells with a darker rim, a touching pair, bright grid lines, light that falls off, specks of debris): the Round cells way of counting finds every cell and nothing else, the settings it does not use are hidden, and a cell size can be given instead of worked out |
| `a11y-audit` | every tool is opened and checked by the rules of `docs/ACCESSIBILITY.md` (names, roles, dialogs, ids, tables); a finding that is not on the reviewed list fails, and a fixed one must be removed from it |
| `upgrade` | the previous release (git revision 3e68c55) is run first and leaves its session in the browser's storage; this version then rescues it into `Documents/CloneBio/Recovered`, keeps the old keys, and a second start changes nothing; the cleanup then describes the old copy, deletes only it (and the unused old browser entries), and leaves the recovered files alone |

A scenario can add environment variables for each phase with `env({ base, phase })` (the portable scenario uses it).

Not covered here (needs a real Windows machine, and listed as unverified until then): the portable exe itself (that the marker is found, that
setting the data paths before ready really redirects the browser profile and the single-instance lock, what is left in `%TEMP%` and
`%APPDATA%`, a read-only or long exe folder, a real drive-letter change); the hidden attribute on `.clonebio` (`attrib +h`); the `\\?\` long-path
form for the app's own writes and whether the installer's manifest allows long paths; reserved names and trailing dots on a real NTFS volume;
locked files; antivirus and OneDrive behaviour; alternate data streams kept by the save. The rules themselves are tested for both systems in
`test/portable.test.js` with the platform as a parameter.

## Packaged-app smoke test

    node test/e2e/smoke.js --platform macOS --dist dist    # after npm run dist:mac

Starts the built app itself (not the source), with a temporary profile and a 180 second limit; the app (when `CLONEBIO_SMOKE_OUT` is set, see
`electron/smoke.js`) waits for its first screen, opens the bundled example plasmid, writes a small report and quits. Passing means the report
says ok, the app says it is packaged, and the process exits with code 0. The build workflow runs it after `npm run dist`.
