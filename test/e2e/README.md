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
| `upgrade` | the previous release (git revision 3e68c55) is run first and leaves its session in the browser's storage; this version then rescues it into `Documents/CloneBio/Recovered`, keeps the old keys, and a second start changes nothing |

Not covered here (needs a real Windows machine): the portable exe, locked files, long paths, OneDrive placeholders.
