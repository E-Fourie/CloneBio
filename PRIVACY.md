# CloneBio: security and privacy

This page describes the desktop app (the Mac disk image and the Windows installer and portable exe). Every statement below was checked against the program code for version 0.7.3. If something here ever differs from what the app does, that is a mistake in this page: please tell the author.

**In one paragraph.** CloneBio has no accounts and sends no usage data, crash reports or analytics. Its own code contacts the internet in only three situations: it can ask GitHub whether a newer version exists (about once a day, and you can switch this off in Settings); if you press "Update now" it downloads the new version from CloneBio's GitHub release; and if you press "Send to NCBI and search" in the BLAST tab and then confirm, it sends the sequence you chose to NCBI. Your files stay on your computer unless you send them somewhere yourself.

## Your files

CloneBio opens and saves ordinary sequence files (GenBank by default; EMBL, DDBJ, GFF3, FASTA and plain text from Save As). It reads some formats made by other software (for example `.dna` and `.ab1` files) only so you can view files you already have, and never writes `.dna`. It reads a file only after you choose it: File, Open, a folder you chose, drag and drop, or "Open with". It writes only to a place you chose in a Save window, or back to a file you opened or saved earlier in the same session, in a format CloneBio writes.

Before CloneBio first replaces one of your files it keeps a copy of the old version (see "What is stored" below), and it refuses to overwrite a file that another program changed in the meantime without asking you.

Today the open sequences, spaces and tabs you have not saved live in CloneBio's own application folder (the saved session, below). Save what matters to a file. A later version will make folders of your own `.gb` files the library; this page will be updated when that ships.

## What is stored on your computer

CloneBio keeps these in its own application folder (on macOS `~/Library/Application Support/CloneBio`, on Windows `%APPDATA%\CloneBio`; the portable Windows file may differ: to verify for each release):

- your settings (for example the theme, enzyme lists, PCR conditions, the cell-counter settings, and the optional contact email for BLAST), your spaces and pinned items;
- a list of the last ten files you opened (their file paths) and the theme choice, each in a small file;
- the tabs you had open, so they can be restored the next time you start. This includes the sequences in those tabs, up to a size limit, but not gel pictures or cell-counter pictures;
- copies of your own files made just before CloneBio first overwrote them (a `backups` folder, up to 10 copies per file for up to 90 days, at most 1 GB in all, files over 64 MB are not copied);
- crash reports (a `CrashReports` folder): if CloneBio hits an unexpected error it writes a short plain-text file there with the time, the program and system versions and the error message and stack. Sequence letters and file paths are removed from the text before it is written, and the file holds no document. CloneBio never sends it anywhere; Help, "Crash Reports..." shows it in its folder, and you can attach it to a message yourself if you want help. At most 20 are kept;
- attachments you open from a sequence's side panel are first copied to a temporary `open-tmp` folder so your viewer can read them, and are removed after a day.

CloneBio also adds opened files to your operating system's "recent documents" list. To remove all of this, quit CloneBio and delete its application folder. Nothing in it is sent anywhere by CloneBio.

## When CloneBio contacts the internet

1. **Update check.** A web request to GitHub's public releases list for CloneBio, with a User-Agent of "CloneBio-update-check". GitHub sees your IP address, as any website does. No file, sequence, name or identifier is sent. It runs when CloneBio starts if the setting is on and more than a day has passed since the last check. Switch it off in Settings, Updates; Help, "Check for Updates..." checks only when you ask.
2. **Installing an update (only when you click "Update now" or "Download").** The installer is downloaded from CloneBio's releases on GitHub (for "Download", your web browser fetches it). On a Mac CloneBio compares the download with the checksum file published with the release before installing. On an installed Windows copy the update library compares the download with the release's own metadata file. The portable Windows file cannot update itself: the button opens the release page in your browser.
3. **BLAST (only when you press "Send to NCBI and search" and confirm).** A confirmation window first tells you what will be sent. The sequence you chose, the program and database you selected, the name "CloneBio" as the tool, and your contact email only if you entered one in Settings, are then sent directly from your computer to NCBI's public BLAST service, followed by requests asking for the result. NCBI handles them under its own terms and privacy policy, and CloneBio's author never receives them. Do not send confidential or restricted sequences.
4. **Links.** A web link clicked inside CloneBio opens in your normal web browser; CloneBio does not load web pages itself. Links to github.com and ncbi.nlm.nih.gov open at once; any other address first asks you to confirm.

CloneBio does not send anything to its author, has no remote control or remote configuration, and does not keep running after you quit it. (On a Mac, closing the last window leaves the app running until you quit it, as most Mac programs do.) CloneBio does not switch on any reporting feature of the Electron and Chromium software it is built on; this page describes CloneBio's own code and cannot promise what that underlying software does.

## How the app is built to limit harm

The window that shows CloneBio's screens cannot use the network and has no direct access to your files. It runs with Electron's sandbox and context isolation on and Node integration off, and its content policy allows only the app's own scripts and forbids all outgoing connections from the page. Files and the network are reached only through a small list of requests handled by the main program, which checks each one. Sequences, your files and the contents of tabs are shown as data and never run as code.

One known limit: the BAM reader accepts the path of a `.bam` file dropped on the window without a separate file window, so a compromised page could ask it to read a `.bam` file path. The impact is low and it is recorded as a follow-up.

## How updates are protected

Each release is published with a checksum file (`SHA256SUMS.txt`), and CloneBio checks the download against it before installing on a Mac. On Windows the update library checks the installer against the release's own metadata. These checks detect a damaged download. They do not prove the release came from the CloneBio project, because the checksum is published in the same place as the installer: someone who could change one could change the other. You can compare your download's SHA-256 with `SHA256SUMS.txt` yourself, and release files carry a GitHub build attestation (`gh attestation verify <file> --repo E-Fourie/CloneBio`) where GitHub makes it available. Each release also carries a software bill of materials (a `.cdx.json` file) listing what is inside.

## What is not protected

CloneBio is not code-signed and will not be: the Windows build is unsigned and the Mac app carries only an ad-hoc signature, so your system warns you the first time you open it (see the README for the steps). The warning is expected. A computer that only allows signed software will block CloneBio unless your IT office allows it. CloneBio cannot protect a computer that is already compromised, and it does not encrypt your saved files or its application folder.

## Licence and your responsibilities

CloneBio is free software under the Apache License 2.0 (the file `LICENSE`). A separate notices page, `RESPONSIBILITIES.md`, says plainly that CloneBio is for research and teaching, that you must check results, that you are responsible for having the right to open any file you use and for following the laws that apply to your work, and that included data may be wrong. It is not part of the licence. The app shows the notices page and then the licence in its licence window. Software and data from other people keep their own licences, listed in `THIRD-PARTY-NOTICES.txt` and `NOTICE.md`.

## Reporting a problem

Please report security problems privately rather than in a public issue. The contact address and the time to acknowledge a report are still to be decided by the owner; until they are added here, use the contact details on the author's GitHub profile (https://github.com/E-Fourie).
