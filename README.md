# CloneBio

Free desktop software for sequence work at the bench: plasmid maps, sequence editing, restriction digests and gels, primers and PCR, cloning wizards, alignments, Sanger traces and BAM reads. It is a native program written in Rust (no web view, no JavaScript, nothing else to install). It runs on Mac and Windows, and sends nothing anywhere unless you press a button for it. The user guide is built into the app (Help > User Guide, or F1).

![The CloneBio workspace: a bench in the sidebar, a plasmid map and its sequence side by side, and the tool dock along the bottom](docs/screenshots/workspace.png)

> **Licence.** CloneBio is free software under the [Apache License 2.0](LICENSE). Anyone may use, change and share it, and you own your files and everything you make with it. It is provided as is, with no warranty: you are responsible for checking every result. It is for research and teaching, not for diagnosis or safety decisions. Please read [RESPONSIBILITIES.md](RESPONSIBILITIES.md), which the app also shows next to the licence. The licences of the software and data inside CloneBio are in [THIRD-PARTY-NOTICES-RUST.txt](THIRD-PARTY-NOTICES-RUST.txt) and [NOTICE.md](NOTICE.md). The licence does not grant the name or logo of CloneBio: a modified copy should not present itself as CloneBio.

## Install

Download the file for your computer from the [Releases page](../../releases/latest): `CloneBio-<version>-mac-universal.dmg` for a Mac (Apple silicon and Intel), `CloneBio-<version>-win-x64-setup.exe` for Windows. CloneBio is not signed with a paid developer certificate, so your computer shows a one-time warning the first time you open it. This is expected.

**Mac:** open the `.dmg` and drag CloneBio into Applications, then open it. macOS says it "could not verify CloneBio is free of malware": click **Done**, then go to Apple menu > System Settings > Privacy & Security, scroll down to Security, click **Open Anyway** next to CloneBio, enter your password and click **Open**. You only do this once. (On older macOS, right-click the app and choose Open instead.) If Open Anyway does not appear, run `xattr -dr com.apple.quarantine /Applications/CloneBio.app` in Terminal once.

**Windows:** double-click the installer. If a blue "Windows protected your PC" box appears, click **More info**, then **Run anyway**. It installs for your user and needs no admin rights. An earlier Electron-based CloneBio (version 1) on the same account is removed by the installer; your files and settings are kept. There is also `CloneBio-<version>-win-x64-portable.exe` (the program on its own: put an empty file called `CloneBio.portable` beside it to keep all its data in a `CloneBioData` folder beside it) and a `.zip` with the program and the command line.

**Check your download (optional).** Each release has a `SHA256SUMS.txt`. Compare it with your file: on Mac run `shasum -a 256 CloneBio-*.dmg` in Terminal, on Windows run `Get-FileHash CloneBio-*-setup.exe` in PowerShell. The two values must match.

**Managed or locked-down computers.** CloneBio is not signed, and a computer set up to run only signed software will block it. If that is your situation, ask your IT office to allow it.

**Updates.** CloneBio checks for a newer release about once a day (switch off in Settings). On a Mac and on an installed Windows copy, **Update now** downloads the new version from the release and installs it, after checking it against the release's checksum file `SHA256SUMS.txt` (this detects a damaged download; it does not prove who published it, see [PRIVACY.md](PRIVACY.md)). On the portable Windows file the button opens the release page and you download the new file yourself.

CloneBio offers itself as the program for its sequence and trace file types (`.gbk`, `.gb`, `.embl`, `.ddbj`, `.gff3`, `.fa`, `.fasta`, `.dna`, `.ab1` and more). If another program already owns a type, your computer may ask which to use the first time: choose CloneBio and tick "Always". It never changes these settings by itself.

## What it does

- **Workspace:** a sidebar of benches (projects) and open items, a stage that shows the map and the sequence together, a dock of tools along the bottom, a command box (Cmd/Ctrl K), and cloning wizards in a window.
- **Sequences:** GenBank, EMBL, DDBJ, GFF3, FASTA, plain text, protein, SnapGene `.dna`, `.rna` and `.prot` (read and written) and `.ab1`. Circular and linear maps, an editable sequence view with amino acids, annotations, undo and redo. Saves GenBank by default, and EMBL, DDBJ, GFF3, FASTA, plain text or SnapGene `.dna`, `.rna` and `.prot` from Save As. A `.dna` file opened and saved without edits comes back byte for byte; edited, the parts CloneBio does not understand (history, enzyme sets, display settings) are kept as they were.
- **Cell Counter:** count cells, nuclei or protoplasts in pictures (fluorescence, FDA live/dead, green or clear cells on a bright field), draw a counting area for a counting chamber, and get cells per mL; several pictures can be counted and exported as one table.
- **Enzymes, digests and gels:** a virtual digest with several enzymes (Dam and Dcm blocking optional) and a gel simulator (Simulate Gel), plus a Gel Image Editor for real gel photographs: levels, crop, automatic lane and band finding, and markup.
- **Primers and PCR:** primer checks, PCR products, pair design with tails, mutagenesis primers.
- **Cloning:** restriction cloning, Golden Gate, overlap assembly, TA/blunt, and a ligation calculator.
- **Alignment:** pairwise, several sequences at once, and reads lined up as lines under the sequence they were aligned to.
- **Traces and reads:** Sanger traces with quality and a comparison with a reference; BAM reads shown as coverage, variants and a stacked pileup.
- **Features and proteins:** detects common elements, peptide tags and coding sequences by their protein (Cas9 and whether it is dead, Cas12a, GFP and others); protein properties and codon tables for 26 organisms.
- **BLAST:** an optional online search at NCBI, only when you press its button.

Three of those, from the worked example in Help > Open Example: Cut and Run a Gel (a 2,657 bp plasmid cut with EcoRI and HindIII):

| | |
|---|---|
| ![The Digest tab: EcoRI and HindIII as chips with their site counts, and a table of the two fragments with their ends](docs/screenshots/digest.png) | ![Simulate Gel: the digest in one lane beside an Invitrogen 1 Kb Plus ladder](docs/screenshots/gel.png) |
| **Digest.** Every fragment with its size, position and the ends it carries. | **Simulate Gel.** The same digest in a lane next to a ladder, saveable as a picture, SVG or PDF. |
| ![The Cloning wizards tab: cards for restriction cloning, Golden Gate, overlap assembly, TA/blunt, the ligation calculator and a degenerate library, with a three-step vector-insert-product flow](docs/screenshots/cloning.png) | |
| **Cloning wizards.** Pick the sequences, choose how to join them, and see the pieces and the result. | |

## Command line

The same code that draws the window can be run from a terminal, for scripting, pipelines and reproducible records. The `clonebio` program is a separate small executable: on a Mac it is inside the app (`/Applications/CloneBio.app/Contents/Resources/clonebio`, and `dist/clonebio` when you build it yourself), on Windows `bin\clonebio.exe` in the install folder or the `.zip`. Put it on your `PATH` or call it by its full path.

```bash
clonebio --help
clonebio info plasmid.gb
clonebio digest plasmid.gb --enzymes EcoRI,HindIII
clonebio tm ACGTAGCTAGCTAGCTAGCA
```

| Command | What it gives you |
|---|---|
| `info <file>` | name, topology, length, GC, feature counts and header summary, for every record in the file |
| `features <file>` | every annotation with its type, location, 1-based span, Sequence Ontology term and qualifiers |
| `digest <file> --enzymes A,B [--partial]` | cut positions and fragments of a virtual digest, with the ends each fragment carries |
| `tm <seq> [--preset id] [--primer-nm n] [--mono-mm n] [--mg-mm n] [--dntp-mm n]` | melting temperature, with the model, the conditions and the assumptions it rests on |
| `translate <seq-or-file> [--frame 0\|1\|2] [--strand + \| -]` | the protein sequence |
| `convert <in> <out> [--format id]` | the file written in another format; warnings say what could not be carried over |
| `formats` | the formats `convert` can write |
| `api` | the names and arities of the scripting object ([docs/SCRIPTING.md](docs/SCRIPTING.md)) |
| `version` | the version |
| `mcp` | the agent server, below |

Every command prints one JSON document and nothing else, so the output goes straight into `jq` or a script:

```bash
clonebio digest plasmid.gb --enzymes EcoRI,HindIII | jq '.result.fragments[].length'
```

Exit codes are **0** done, **1** the input could not be used, **2** the command was wrong. A result carries its own caveats: `tm`, for instance, returns the nearest-neighbour model it used, the salt and primer concentrations, and a list of what it assumed, so a number can be reported with the conditions it was calculated under. Anything the program could not keep or could not check comes back under `warnings` rather than being dropped quietly.

For a sequence too short for its own file to settle whether it is DNA or protein, pass `--molecule dna` or `--molecule protein`. The command line never stops to ask a question.

## Agent server

`clonebio mcp` lets an AI assistant such as Claude Desktop or Claude Code run the same analyses on your files, locally, and read-only unless you allow writes. Nothing is sent anywhere by CloneBio. Set-up and the list of tools are in [docs/AGENT.md](docs/AGENT.md).

## Privacy

No accounts and no usage data. The only network uses are the update check (about once a day, switchable off in Settings), installing an update when you click for it, and a BLAST search you start yourself and confirm. Links outside github.com and ncbi.nlm.nih.gov ask before they open. Everything CloneBio stores on your computer, and how updates are checked, is in [PRIVACY.md](PRIVACY.md).

## Citing

If you use CloneBio in work you publish or present, please cite it (see [CITATION.cff](CITATION.cff), or Settings > About in the app, which has a Copy button):

> Fourie E (2026). CloneBio (version 2.0.1) [Computer software]. https://github.com/E-Fourie/CloneBio

Please also cite the sources behind what you used: REBASE for enzymes, SantaLucia (1998) for melting temperatures, and NCBI BLAST if you used it. Full references and credits are in [NOTICE.md](NOTICE.md).

## What is new in version 2

CloneBio 2 replaces the Electron-based version 1 with a native program: one small executable in Rust (egui), no web view and no JavaScript. It looks and behaves like version 1, reads and writes the same files and keeps its data in the same place, so an update from version 1 should keep your benches, drafts and settings. Beyond version 1 it adds:

- **Files:** SnapGene (`.dna`, `.rna`, `.prot`, with edit history), ApE, Geneious, `.xdna`, SBOL 2 and 3, Clustal, Stockholm, PHYLIP, GCG, FASTQ, GTF and feature CSV.
- **Design tools:** Cas9, Cas13, prime-editing and Sanger/NGS (ICE and amplicon) analysis, qPCR and LAMP primer design, RNA folding, Gateway (BP and LR) cloning, a codon optimiser, silent domestication and a synthesis check.
- **Structure Viewer** for PDB and mmCIF files.
- **An agent server** (`clonebio mcp`, above).

What is verified, and against which tools, is in [docs/rust-rewrite/VERIFICATION.md](docs/rust-rewrite/VERIFICATION.md); the history and status are in [docs/rust-rewrite/PLAN.md](docs/rust-rewrite/PLAN.md). The Electron version lives on in the git history of the `main` branch.

## Develop

Needs a current stable Rust (and, to package, a Mac or a Windows computer; the `.dmg` is built on a Mac, the installer on Windows).

```bash
cargo run -p clonebio-app --release     # the app
cargo build --workspace                 # everything, including the clonebio command line
cargo test --workspace                  # the tests
cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/scan_names.py           # the name guard (owner policy, see CONTRIBUTING.md)
python3 scripts/gen-rust-notices.py --check   # THIRD-PARTY-NOTICES-RUST.txt matches Cargo.lock
```

Packaging (unsigned, nothing uploaded; output in `dist/`):

```bash
bash scripts/package-native.sh                 # a Mac .app and .dmg for this Mac's chip, with SHA256SUMS.txt
UNIVERSAL=1 bash scripts/package-native.sh     # the Intel + Apple silicon .dmg a release ships
powershell -File scripts\package-windows.ps1   # Windows: setup .exe, portable .exe, .zip (needs NSIS; never run yet)
```

Pushing a tag `v<version>` runs `.github/workflows/release.yml`, which builds both and makes a draft release. Details, and what has not been verified, are in [docs/rust-rewrite/PACKAGING.md](docs/rust-rewrite/PACKAGING.md).

```
crates/clonebio-core/    the science: file formats, digests, primers, cloning, alignment, design tools (no windows, no network)
crates/clonebio-store/   what is kept: documents, benches, drafts, settings
crates/clonebio-host/    the computer: files, folders, atomic saves, backups, crash reports
crates/clonebio-net/     the network: update check, BLAST, protein and structure fetch
crates/clonebio-app/     the window (egui) and the clonebio-app executable
crates/clonebio-cli/     the clonebio command line and agent server
scripts/                 packaging, the name guard, checks against independent tools
build/                   icon sources
docs/                    guides and the rewrite's plan and test notes
```
