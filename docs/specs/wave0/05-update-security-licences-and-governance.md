# Wave 0 / Spec 05: Update security, signing decision, licence record, dependency audit and governance

Items: G1 (project-signed update manifest, optional), G2 (code-signing decision record, resolved), G3 (SBOM and dependency/licence audit), G4 (licence record, resolved), G6 (security and privacy statement).

Status: revised after the owner's decisions. Nothing in this document changes code. Third-party policies and prices are not discussed; anything marked "to verify" must be checked against the provider's current published terms. Nothing here is legal advice.

Snapshot basis: repository at version 0.2.0 (`package.json` licence `Apache-2.0`), Electron ^44.9.2, electron-builder ^26.15.3, electron-updater ^6.8.11 (installed 6.8.11), Node 20 in the local shell, Node 22 in CI. The git history was rewritten when the licence changed, so commit ids quoted in older notes no longer exist.

## What changed since the first version

| Area | First version | Now |
|---|---|---|
| G2 code signing | Options, costs and eligibility analysis, recommendation pending | Resolved: no code signing, ever. Short decision record (section 8). All price and eligibility text removed. |
| G4 licence | Analysis of the custom non-commercial licence, 18 ambiguities, 15-question FAQ, contributor certificate design | Resolved: Apache License 2.0 plus `RESPONSIBILITIES.md`. Short record (section 10). Analysis, FAQ and certificate deleted. Contributions are covered by Apache section 5. |
| G1 manifest | Presented as the way to ship updates; hardware key and lawyer-style gates | Kept in full as an optional recommendation. The owner has not decided; it costs no money (a software key is enough). |
| G3 audit | Compared dependencies with a non-commercial licence | Compared with Apache-2.0; also covers `NOTICE.md` and `RESPONSIBILITIES.md`; one inventory file with a `kind` field, shared with spec 03. |
| G6 statement | Referred to the old licence and browser storage | References the licence, the notices page and the files-are-the-library design; every claim still tied to code; no web-build statements. |
| Scope | Web build mentioned in places | Only the Mac dmg and the Windows exe (installed and portable) are supported; the web build is a development convenience. |
| Open questions | 15 | Resolved ones dropped; renumbered (section 14). |

Owner decisions this spec relies on: no code signing, ever; no AI assistant features; no built-in 3D viewer or machine learning; not an ELN or LIMS and not hosted (exports are welcome); the library is the user's own `.gb` and `.gbk` files in folders; `.dna` files stay readable (read-only, never written; the owner knows this carries a possible risk from the other format owner's terms); the interface keeps its look.

---

## 1. Goal and non-goals

### 1.1 Goal

Record the decisions of the owner on signing and licensing, keep the dependency, notice and privacy record honest, and (optionally, owner undecided) make a CloneBio update installable only if it was authorised by the CloneBio project, not merely by someone who can write to the GitHub release. The numbered list below marks which items depend on that option.

1. (Optional, owner has not decided; costs no money) A pinned Ed25519 public key in the app verifies a signed manifest (version, files, sizes, SHA-256, minimum acceptable version, channel, expiry) before any downloaded installer is installed, on both the Mac disk-image swap path and the Windows installed path.
2. Rollback, replay, truncation, wrong-hash and wrong-channel attacks are rejected, and each rejection is tested.
3. Keys have a documented generation, backup, rotation and recovery procedure, including a "recovery release" runbook for when a key is lost or exposed. A free software key on an encrypted offline file is enough.
4. The owner's no-signing decision is recorded together with the cheap mitigations that make unsigned installs and updates usable (section 8).
5. The dependency tree, bundled data and vendored code have a recorded licence each, every shipped licence is shown to be compatible with Apache-2.0, an SBOM is produced per release, and CI fails when a dependency has no recorded licence. `NOTICE.md` stops being hand-maintained for third-party components.
6. The licence decision (Apache-2.0 plus `RESPONSIBILITIES.md`) is recorded with what remains to be done and the residual risks (section 10).
7. A one-page security and privacy statement exists whose every sentence is traceable to code.

### 1.2 Non-goals

- No code signing or notarisation, no certificates, no developer programmes, no signing services: decided, not revisited here.
- Not replacing electron-updater on Windows in the first iteration (section 6.3 wraps it).
- Not building an update server, accounts, telemetry, or staged rollouts.
- Not changing `LICENSE` or `RESPONSIBILITIES.md` (section 10 records them).
- No web build support: the browser build is a development convenience, with no tests, budgets or statements in this spec.
- Not protecting against a compromised end-user machine, or a compromised owner laptop holding the signing key at the moment of signing (risks, section 13).
- Not Linux packaging (no Linux target exists in `package.json` build config).

---

## 2. Current state

### 2.1 What the updater verifies today

There are two independent update implementations and a manual-download fallback. Neither checks anything signed by the project.

**Release discovery (`electron/updates.js`).**
- Feed: `https://api.github.com/repos/E-Fourie/CloneBio/releases?per_page=10` (`updates.js:3-5`), fetched unauthenticated with a User-Agent of `CloneBio-update-check` (`updates.js:33`).
- It takes the semver-highest non-draft release (`updates.js:40-44`), including pre-releases (every CloneBio release is created with `--prerelease`, `build.yml:67-69`).
- `html_url` is accepted only if it starts with `https://github.com/E-Fourie/CloneBio/` (`updates.js:47`); asset URLs only if they start with `.../releases/download/` (`updates.js:56`, `updates.js:66`).
- It returns `download` (first `.dmg`, or `.exe` matching portable or setup) and `sums` (an asset named `SHA256SUMS` or `SHA256SUMS.txt`) (`updates.js:49`, `55-68`).
- Trust model: TLS to `api.github.com`, then "whatever the release says". No signature of any kind.

**Mac path (`electron/macupdate.js`, called from `electron/main.js:292-301`).**
1. `installUpdate()` re-runs `updates.check` (`main.js:296`) so the page cannot choose the files.
2. `install()` requires both URLs to start with `PREFIX` (`macupdate.js:12`, `80`).
3. Downloads the `.dmg` to `mkdtemp` in the OS temp folder with no size cap and no timeout (`macupdate.js:71-75`, `83-88`).
4. Fetches `SHA256SUMS.txt` from the same release (`macupdate.js:79`, `89`), finds the line by file basename (`macupdate.js:15-21`), compares SHA-256 (`macupdate.js:91`).
5. Writes a shell helper (`macupdate.js:38-69`), spawns it detached (`macupdate.js:95`), quits the app. The helper mounts with `hdiutil attach -nobrowse -readonly -noverify` (`macupdate.js:47`), `ditto`-copies the app beside the old one, swaps it in, and strips the quarantine attribute (`macupdate.js:57`).
- Gaps: the checksum file and the dmg are both writable by whoever can write the release; there is no check of the app inside the dmg (no `codesign --verify`, no bundle-id or version check); there is no rollback floor; the helper trusts whatever `CloneBio.app` is in the mounted image.

**Windows installed path (`electron/main.js:302-311`).**
- Uses electron-updater: `autoUpdater.allowPrerelease = true`, `checkForUpdates()`, `downloadUpdate()`, `quitAndInstall(false, true)`.
- electron-updater reads the `publish` block from `package.json` (`provider: github`, owner `E-Fourie`, repo `CloneBio`) and the `latest.yml` file on the release. It checks the `sha512` in `latest.yml` after download (`node_modules/electron-updater/out/AppUpdater.js` around lines 565 and 653). `latest.yml` lives on the same release as the installer, so this proves integrity against corruption, not authenticity.
- Authenticode publisher verification is skipped when no `publisherName` is configured (`node_modules/electron-updater/out/NsisUpdater.js:84-99`: `publisherName == null` returns without calling the verifier). The Windows build is unsigned (`package.json` `win.signExecutable: false`), so there is no publisher to verify.
- It does not use `SHA256SUMS.txt` at all, and it chooses "newest" by its own logic (the GitHub release feed), not by `updates.compare`. The two code paths can disagree about what is newest.
- Not self-updatable: the portable `.exe` (`main.js:274-276`), and any non-packaged run.

**Manual path.** For the portable Windows build, and as the fallback when `update:install` returns an error, the UI calls `Host.openUpdatePage(r.download || r.url)` (`app/js/app.js:1112-1115`), which `shell.openExternal`s a GitHub URL (`main.js:285`). The browser downloads the file; nothing in CloneBio verifies it.

**Who can edit the feed, the checksum file and the installers today.** Anyone who can create or edit a release on `E-Fourie/CloneBio`: the repository owner account (and anything holding its tokens), and any workflow with `contents: write`. In `build.yml` the `release` job has `contents: write`, `id-token: write`, `attestations: write` (`build.yml:45-48`) and creates the release with `gh release create` (`build.yml:67`). Actions are referenced by tag (`actions/checkout@v4`, `upload-artifact@v4`, `download-artifact@v4`, `attest-build-provenance@v2`), not pinned to a commit. A compromise of any of these, or of the owner's GitHub session, lets an attacker replace the installer and `SHA256SUMS.txt` together. The user-facing check is then satisfied. Build provenance attestation is generated only on public repositories (`build.yml:56-57`) and the app never verifies it.

**Client-side state.** None: no highest-seen version, no last-manifest record. The only update state is the `checkUpdates` and `lastUpdateCheck` settings in `localStorage` (`app.js:1129`).

**Existing tests.** `test/updates.test.js` covers version comparison, URL-prefix filtering and asset picking. `test/macupdate.test.js` covers `hashFor`, `targetBundle`, the update check, a successful swap (macOS only, skipped elsewhere), a checksum mismatch and a file missing from the checksum list. There are no tests for signatures, rollback, expiry, truncation, channel or the Windows path.

### 2.2 Network-call table (from the code)

| # | Caller (file:line) | Destination | When | What leaves the computer | Controlled by |
|---|---|---|---|---|---|
| 1 | `updates.js:33`, via `main.js:281` | `api.github.com/repos/E-Fourie/CloneBio/releases` | At start-up after 4 s if the setting is on and more than 24 h since the last check (`app.js:1127-1130`); on "Check for Updates" | HTTPS GET, User-Agent `CloneBio-update-check`, IP address and normal TLS metadata. No file content, no identifier. | Setting `checkUpdates` (default on) |
| 2 | `macupdate.js:72` | `github.com/.../releases/download/...` (redirects to GitHub's release asset host) | Only after the person clicks "Update now" on a Mac | HTTPS GET, User-Agent `CloneBio-updater` | User action |
| 3 | `macupdate.js:79` | Same, `SHA256SUMS.txt` | Same click | Same | User action |
| 4 | `main.js:304-308`, electron-updater | `github.com/E-Fourie/CloneBio/releases.atom` and `latest.yml`, then the installer (and its `.blockmap` for a differential download) | Windows installed copy, "Update now" | HTTPS GETs, electron-updater's own User-Agent and headers (to verify exactly) | User action |
| 5 | `blast.js:7`, `16-26`, via `main.js:318-328` | `blast.ncbi.nlm.nih.gov/Blast.cgi` | When the person presses "Send to NCBI" in the BLAST tab (`blast-pane.js`) | POST of the chosen sequence (up to 500,000 bases), program, database, `tool=CloneBio`, and the contact email if the person entered one in Settings (`blast.js:20`, `main.js:323`, setting `blastEmail`); then polling GETs of the search id | User action |
| 6 | `main.js:105-106`, `119` | The person's default browser, opened with `shell.openExternal` | When a link with an `https://` address is clicked in the app (any https host) | Nothing from CloneBio beyond the browser's own request | User action |
| 7 | `main.js:285` | Default browser, only addresses beginning `https://github.com/E-Fourie/CloneBio/` | "Open page" or "Download" in the update bar | As row 6 | User action |

The renderer cannot make requests: CSP `connect-src 'none'` (`app/index.html:6`) and no `fetch`, `XMLHttpRequest` or `WebSocket` use in `app/js` outside the vendored code (grep). All network code runs in the main process.

### 2.3 Dependency and licence table (from `package-lock.json` and `node_modules`)

Counts from the lock file: 16 production packages (all reachable only through `electron-updater`), 274 dev-only packages. Every package in the lock has a `license` field; none is missing, `UNLICENSED`, GPL, LGPL or AGPL.

**Runtime npm packages bundled in the installer** (electron-builder copies the production closure into `app.asar`; verify the contents of a built asar, section 9.5):

| Package | Version | SPDX | Licence file in package? |
|---|---|---|---|
| electron-updater | 6.8.11 | MIT | yes |
| builder-util-runtime | 9.7.0 | MIT | yes |
| debug | 4.4.3 | MIT | yes |
| ms | 2.1.3 | MIT | `license.md` |
| sax | 1.6.1 | BlueOak-1.0.0 | `LICENSE.md` |
| fs-extra | 10.1.0 | MIT | yes |
| graceful-fs | 4.2.11 | ISC | yes |
| jsonfile | 6.2.1 | MIT | yes |
| universalify | 2.0.1 | MIT | yes |
| js-yaml | 4.3.2 | MIT | yes |
| argparse | 2.0.1 | Python-2.0 (PSF) | yes (PSF text) |
| lazy-val | 1.0.5 | MIT | **no licence file** (only the `package.json` field) |
| lodash.escaperegexp | 4.1.2 | MIT | yes |
| lodash.isequal | 4.5.0 | MIT | yes |
| semver | 7.7.4 | ISC | yes |
| tiny-typed-emitter | 2.1.0 | MIT | yes |

**Runtime that is not an npm production dependency but is in the installer:** Electron itself (`electron` ^44.9.2 is listed as a *dev* dependency, so a production-closure SBOM would miss it), which bundles Chromium, Node.js and their many third-party components. Electron's distribution carries a `LICENSE` and a `LICENSES.chromium.html`; whether electron-builder copies them into each installer must be verified from a built artefact (to verify). The Windows NSIS installer stub and `elevate.exe` (used by electron-updater) are electron-builder tooling shipped in the installer; their licences are to verify.

**Dev-only (not shipped), by licence:** MIT 195, ISC 33, BSD-3-Clause 9, Apache-2.0 6 (`@malept/cross-spawn-promise`, `ejs`, `exponential-backoff`, `filelist`, `jake`, `sumchecker`), BSD-2-Clause 6, BlueOak-1.0.0 7, MPL-2.0 13 (`@resvg/resvg-js` and its 12 per-platform binaries), WTFPL 1 (`truncate-utf8-bytes`), `WTFPL OR ISC` 1 (`sanitize-filename`), `WTFPL OR MIT` 1 (`utf8-byte-length`), `MIT OR CC0-1.0` 1 (`type-fest`), 0BSD 1 (`tslib`), Python-2.0 0. Nothing here is copyleft in a way that affects distribution, because none of it is shipped; `@resvg/resvg-js` (MPL-2.0, file-level copyleft) is used only by `scripts/make-icons.js` at build time and is correctly described in `NOTICE.md`.

**Compatibility with Apache-2.0:** every licence in the shipped set is permissive and compatible (section 9.1).

**Vendored third-party code:** `app/js/vendor/UTIF.js` (MIT, (c) 2017 Photopea) and `app/js/vendor/pako_inflate.min.js` (MIT, with the zlib licence for the ported core). `LICENSES.txt` reproduces the MIT and zlib texts. UTIF's JPEG decoder "appears to be derived" from the JPEG decoder in Mozilla's pdf.js (Apache-2.0), noted in `LICENSES.txt:63` and `NOTICE.md`, but the Apache-2.0 text and any upstream NOTICE content are not reproduced (gap G3-3 below).

**Bundled data:**

| Data | File | Source and terms recorded | Issue |
|---|---|---|---|
| Restriction enzyme sites, cuts, supplier codes | `app/js/data/enzymes.js` (generated by `scripts/gen-enzymes.js` from REBASE 610) | `NOTICE.md`: only commercially sold enzymes' recognition sequences and cut positions; REBASE terms for bulk redistribution "confirm before making this project public" | Open item: the terms were never confirmed. Supplier names appear in the data (nominative use). |
| "Common Lab Set" | `enzyme-sets.js` | Author's own list of enzyme names | None |
| Codon usage | `codon-usage.js` | Counts from a public codon-usage database (Nakamura et al. 2000), cited | Terms of the database not recorded (to verify) |
| Substitution matrix | `blosum62.js` | Henikoff and Henikoff 1992, a published table | Facts; cited |
| Protein constants | `protein-constants.js` | Published values and literature, cited | Cited |
| Reference proteins | `protein-features.js` | UniProt entries, CC BY 4.0 | Attribution present in `NOTICE.md`; confirm it satisfies CC BY (name, link, licence indication) |
| Feature library | `feature-library.js` | Public GenBank records, names/types/sequences only | Public records; submitter-terms caveat is generally minimal (to verify) |
| Tags and protease sites | `protein-tags.js` | Short published sequences | Facts |
| Ladder band sizes | `app/js/core/gel.js` | Manufacturers' published values; product names nominative | Disclaimer present |
| Methylation sensitivity | `methylation.js` | Manufacturers' published tables, facts only | Disclaimer present |
| Icons | `app/js/icons.js` | Drawn for the project; may coincide with MIT/ISC icon sets | Covered in `LICENSES.txt` |

### 2.4 Gaps found (summary)

- G1-a. Release assets, checksum file and `latest.yml` share one trust domain (release write access).
- G1-b. No rollback floor, no replay protection, no expiry, no channel, no state on the client.
- G1-c. Windows path uses a different "newest" rule and a different checksum than the Mac path.
- G1-d. Mac helper installs whatever app is inside a hash-matching dmg, with no bundle check.
- G1-e. No download size limit or timeout; truncation is only caught after the whole file is read.
- G3-1. `lazy-val@1.0.5` ships with no licence text file.
- G3-2. Electron/Chromium licence files not confirmed in installers; Electron missing from a production-closure SBOM.
- G3-3. The Apache-2.0 text for the pdf.js-derived decoder is not reproduced.
- G3-4. REBASE terms unconfirmed.
- G3-5. `NOTICE.md` names four components, not the shipped tree (16 production packages plus Electron); it is hand-edited and drifts, and `argparse` (PSF licence) and the other runtime packages need their notices carried in a generated third-party notices file.
- G3-6. Codon usage database terms not recorded.
- G3-7. UniProt data is CC BY 4.0: the attribution must carry the licence name and link.
- G3-8. `MPL-2.0` (resvg) is a dev-only dependency and must stay out of the installer.
- G3-9. `NOTICE.md`, `RESPONSIBILITIES.md` and `LICENSE` must stay consistent with each other.

(The G3 numbers here are the same as the ids in the table in section 9.2.)

---

## 3. Requirements

Numbering: U = update security, K = keys, S = signing record, L = licence audit, P = privacy statement. Contributions need no requirements (Apache section 5 covers them). Sections 3.1 and 3.2 apply only if the owner adopts the optional manifest (G1); the owner has not decided, and it costs no money.

### 3.1 Update security (G1, optional)

- **U1 (MUST)** The app embeds at least two Ed25519 public keys: a `release` key and a `root` key (section 5.1). The private keys are never in the repository.
- **U2 (MUST)** No file is installed, on any platform, unless a manifest was fetched, its detached signature verified against a pinned key, and every check in section 4.3 passed. A missing, unreadable or unverifiable manifest means "do not install", never "install anyway".
- **U3 (MUST)** The signed bytes are verified before they are parsed. Parsing a manifest that failed verification is forbidden.
- **U4 (MUST)** The manifest lists, per file: name, platform, arch, kind, size in bytes, SHA-256. The installer file is accepted only if its size and SHA-256 equal the signed values.
- **U5 (MUST)** The manifest `version` must be strictly greater than the running app version, and at least `minVersion`. The client persists the highest manifest `serial` and highest `minVersion` it has accepted, and rejects any manifest with a lower serial or a `minVersion` lower than the stored one.
- **U6 (MUST)** A manifest whose `channel` differs from the channel compiled into the app is rejected.
- **U7 (MUST)** A manifest whose `expiresAt` is in the past is rejected as stale (offered as "no update information", with a link to the releases page, not as an error alarm). The clock source is the local clock; a clock earlier than `issuedAt` minus 1 day is also treated as stale and logged.
- **U8 (MUST)** Downloads are capped by the signed `size` (never read more than `size + 0` bytes) and by a total timeout.
- **U9 (MUST)** The Mac helper receives the already-verified dmg path only. After mounting, it checks the mounted app's bundle identifier (`au.clonebio.app`) and `CFBundleShortVersionString` equal the manifest's `appId` and `version` before swapping; any mismatch aborts and keeps the old app.
- **U10 (MUST)** The Windows path performs the manifest verification before `downloadUpdate()` and verifies the downloaded file's SHA-256 and size against the manifest before `quitAndInstall()`.
- **U11 (MUST)** The same verification code (one module) is used by both platforms and is unit-tested without Electron.
- **U12 (MUST)** Every failure produces a user-facing message from section 4.4, writes one line to a local log, and leaves the installed app untouched.
- **U13 (SHOULD)** The release workflow publishes `update-manifest.json` and `update-manifest.json.sig` on every release, and verifies them with the same module before creating the release (a self-check).
- **U14 (SHOULD)** The manual-download fallback (portable build, errors) shows the SHA-256 of the file from the verified manifest on the update bar when one is available, so the person can compare it.
- **U15 (MUST)** Redirects on downloads are limited to `https` and to hosts on a fixed allow-list of GitHub release asset hosts (list to verify at implementation time), and `http` is never followed.

### 3.2 Keys (G1, optional)

- **K1 (MUST)** The root private key is generated on an offline machine, stored on at least two offline media in separate places, and used only for key-set statements and recovery releases.
- **K2 (MUST)** The release private key is a free software key (no hardware purchase is required), either held offline by the owner as an encrypted key file (preferred) or held as a CI secret scoped to a protected environment (section 5.2). It is never committed, never in logs, never in artefacts.
- **K3 (MUST)** A key-set statement signed by the root key can add keys, revoke key ids, and carries its own serial; the client persists the highest accepted serial.
- **K4 (MUST)** The runbooks in section 5 (rotation, compromise, recovery) are checked in as `docs/runbooks/` text and rehearsed once before the first signed release ships.

### 3.3 Signing record (G2)

- **S1 (MUST)** A decision record exists stating that CloneBio is not code-signed, what users will see, how install and update keep working, and the cheap mitigations (section 8). It contains no prices and no eligibility claims.

### 3.4 Licences and notices (G3)

- **L1 (MUST)** Every npm package in the production closure, every vendored file, and every bundled data set, matrix or model weight file has one entry in the single inventory file `licences/inventory.json` (section 9.4), with a `kind` field (`dependency`, `data`, `matrix`, `weights`), an SPDX identifier (or an explicit `LicenseRef-` id with the text stored) and the terms it is used under. Spec 03 section 14 checks the same file; there is no second registry.
- **L2 (MUST)** CI fails when a lock-file package has no licence, an `UNLICENSED` licence, or a licence not in the allow-list, unless a named exception with a reason exists.
- **L3 (MUST)** CI fails when a file is added under `app/js/vendor/` or `app/js/data/` without an inventory entry, or when a vendored file's SHA-256 no longer matches the inventory.
- **L4 (MUST)** A CycloneDX SBOM is generated for each release, includes Electron, Chromium and Node as components, and is attached to the release.
- **L5 (MUST)** `THIRD-PARTY-NOTICES.txt` is generated from the inventory and the installed packages' licence files, shipped in the installer (`build.files`), and reachable from the app's licence view. `NOTICE.md` keeps only author-written text (data provenance, methods) plus a generated component table. `LICENSE` and `RESPONSIBILITIES.md` are hand-written, never generated, and always shipped (they already are in `build.files`).
- **L6 (SHOULD)** The Apache-2.0 text and any upstream notice for the pdf.js-derived decoder are added to the vendored licence file.
- **L7 (MUST)** REBASE's terms are confirmed in writing (link plus date) and recorded in the inventory.
- **L8 (MUST)** The audit states, for every licence in the shipped set, that it is compatible with distribution inside an Apache-2.0 product (section 9.7), and fails on a licence not on that list.

### 3.5 Statement (G6)

- **P1 (MUST)** The statement in section 11 is published in the repository (`SECURITY-AND-PRIVACY.md`), in the README privacy section, and in the About window, and each claim has a test or code reference recorded in a checklist.
- **P2 (MUST)** A test fails if a new network call site is added without updating the table in section 2.2 (section 12, step 9).


---


## 4. Manifest format, verification and failure behaviour

Optional (G1): the owner has not decided; it costs no money. Sections 4 to 7 describe the design in full so the decision can be made quickly.

### 4.1 Files and where they live

Per release, the release workflow publishes two extra assets next to the installers:

- `update-manifest.json`: the manifest, UTF-8, LF line endings, no byte-order mark, keys sorted, two-space indent, one trailing newline.
- `update-manifest.json.sig`: a one-line text file (section 4.2).

The client fetches both from the **release it chose**, using the URL prefix check already in `macupdate.js:12`. It never fetches a manifest by branch or `latest`.

### 4.2 Canonicalisation and signature rules

Design choice: **sign the exact bytes of the file, verify the bytes, then parse.** This avoids every JSON canonicalisation pitfall (duplicate keys, number formats, Unicode normalisation). The generator is the only component that must produce a normal form, and the client never re-serialises.

Rules:

1. The generator emits the manifest in the normal form above, from a fixed schema, with no duplicate keys, no `null` values, integers only (no floats, no exponent), strings in ASCII where possible (anything else as `\uXXXX`).
2. The signed message is `"clonebio-update-manifest-v1\n"` (ASCII, one newline) followed by the exact manifest bytes. The prefix is a domain separator, so a signature cannot be reused for another message type (the key-set statement uses `"clonebio-keyset-v1\n"`).
3. Algorithm: Ed25519 (RFC 8032), pure variant, no pre-hash, via `crypto.verify(null, message, publicKey, signature)` in Node's built-in `node:crypto`. No new dependency.
4. The `.sig` file holds `clonebio-sig-v1 <keyId> <base64 signature>\n` (88 base64 characters for a 64-byte signature). Several lines are allowed (one per signing key); verification succeeds if any line verifies under a currently trusted, non-revoked key.
5. `keyId` is the first 8 bytes of SHA-256 of the 32-byte raw public key, lower-case hex (16 characters).
6. Public keys are pinned as 32-byte raw keys in base64 (44 characters) in a small module (e.g. `electron/trust.js`). Node builds the key object by prefixing the fixed SPKI header `302a300506032b6570032100` (verified in a scratch experiment: raw import verifies a signature made with a generated key).
7. Maximum sizes before verification: manifest 64 KiB, signature file 4 KiB. Anything larger is rejected unread.

An alternative that embeds the signature in the JSON (JWS-like) was rejected: it needs canonicalisation (RFC 8785) to be safe and adds nothing here.

### 4.3 Manifest fields

```json
{
  "schema": 1,
  "product": "CloneBio",
  "appId": "au.clonebio.app",
  "channel": "beta",
  "serial": 14,
  "version": "0.3.0",
  "minVersion": "0.2.0",
  "issuedAt": "2026-11-10T02:00:00Z",
  "expiresAt": "2027-05-09T02:00:00Z",
  "releaseTag": "v0.3.0",
  "notesUrl": "https://github.com/E-Fourie/CloneBio/releases/tag/v0.3.0",
  "files": [
    {
      "name": "CloneBio-0.3.0-mac-universal.dmg",
      "platform": "darwin",
      "arch": "universal",
      "kind": "dmg",
      "size": 197504624,
      "sha256": "<64 hex characters>"
    },
    {
      "name": "CloneBio-0.3.0-win-x64-setup.exe",
      "platform": "win32",
      "arch": "x64",
      "kind": "nsis",
      "size": 0,
      "sha256": "<64 hex characters>",
      "sha512Base64": "<must equal the sha512 in latest.yml>"
    },
    {
      "name": "CloneBio-0.3.0-win-x64-portable.exe",
      "platform": "win32",
      "arch": "x64",
      "kind": "portable",
      "size": 0,
      "sha256": "<64 hex characters>"
    }
  ],
  "sbom": { "name": "CloneBio-0.3.0.cdx.json", "sha256": "<64 hex characters>" }
}
```

Field rules:

| Field | Rule |
|---|---|
| `schema` | Integer; the client accepts only the versions it knows (1). Unknown means "update information is from a newer format: open the releases page". |
| `product`, `appId` | Must equal `CloneBio` and `au.clonebio.app` (compiled in). |
| `channel` | `"beta"` while releases are pre-releases, `"stable"` later. The app has one compiled-in channel (a constant in `electron/trust.js`, changed by the release that moves channels). Mismatch rejects (U6). A future "beta to stable" move ships as a release that is signed on both channels. |
| `serial` | Integer, strictly increasing across **all** manifests ever issued (not per version). The client stores the highest accepted. Defeats replay of an older but still validly signed manifest. |
| `version` | Semver, compared with the existing `compare` rule. Must be greater than the running version, and `>= minVersion`. |
| `minVersion` | The lowest version the project considers acceptable to *be running or to be installed*. Rule A: the manifest's own `version` must be `>= minVersion` (a sanity check). Rule B: the client stores the highest `minVersion` seen and, if the running version is below it, labels the update "required" in the UI and refuses to offer any older file. Rule C: `minVersion` never decreases across manifests, enforced by the client. This is the rollback floor: once a manifest has said "nothing below 0.2.1", even a replayed manifest that is validly signed cannot move a client below that. |
| `issuedAt`, `expiresAt` | UTC, `YYYY-MM-DDTHH:MM:SSZ`. Default lifetime 180 days (owner decision, question Q3). Expiry limits a "freeze" attack where an attacker keeps serving an old, validly signed manifest that hides a security fix. |
| `releaseTag`, `notesUrl` | `notesUrl` must start with the project page prefix; shown to the user; informational. |
| `files[].name` | Basename only, no path separators, no `..`. Must match the asset name served at `PREFIX + releaseTag + "/" + name`. |
| `files[].platform/arch/kind` | Enumerations. The client picks the single entry matching `process.platform`, `process.arch` (or `universal`) and installed/portable. Zero or more than one match rejects. |
| `files[].size` | Positive integer, bytes. Downloads stop at this many bytes (U8). |
| `files[].sha256` | Lower-case hex. |
| `files[].sha512Base64` | Windows setup only: must equal the `sha512` in `latest.yml` after electron-updater fetches it, tying both trust paths together (section 6.3). |
| `sbom` | Informational but verified: a user or auditor can fetch the SBOM and check it against this hash. |

Unknown extra fields are ignored by the client (forward compatibility) but are covered by the signature. Duplicate keys in the manifest (detectable by a strict parse in the test suite) are a generator bug, and a generator self-check rejects them.

### 4.4 Verification algorithm (client)

Run in `electron/updateverify.js` (new module, no Electron imports), given: the running version, the compiled-in channel, the pinned key set, the persisted state (`highestSerial`, `highestMinVersion`, `keysetSerial`, stored key-set statement), a clock, and a fetch function.

1. Resolve the release (from the existing `updates.check`) to a tag. Build `base = PREFIX + tag + "/"`.
2. Fetch `base + "update-manifest.json"` and `base + "update-manifest.json.sig"` as raw bytes with the size caps from 4.2 (7). HTTP status other than 200 means failure code `MANIFEST_MISSING`.
3. Load the effective key set: the built-in `release` and `root` keys, plus the highest-serial valid key-set statement from local state (re-verified against the root key on every load), minus keys that statement revokes.
4. For each line in the `.sig`: parse `keyId`, find a matching effective key, run Ed25519 verify over `"clonebio-update-manifest-v1\n" + bytes`. If none verifies, fail `BAD_SIGNATURE`. (If the only match is a revoked key, fail `KEY_REVOKED`.)
5. Only now `JSON.parse` the bytes. Fail `MANIFEST_MALFORMED` if parse fails, if the top-level value is not an object, or if schema validation fails (types, enumerations, hex lengths, basename rule, positive integers, no duplicate keys by an independent strict check, at most 20 files).
6. `schema`, `product`, `appId` checks, else `MANIFEST_MALFORMED`.
7. `channel` equals the compiled-in channel, else `WRONG_CHANNEL`.
8. `serial >= state.highestSerial`; if less, `REPLAYED_MANIFEST`. (Equal is allowed: re-fetching the same manifest.)
9. `minVersion >= state.highestMinVersion`; if less, `ROLLBACK_FLOOR_LOWERED`.
10. `expiresAt` in the future (and `issuedAt <= now + 1 day`), else `MANIFEST_EXPIRED`.
11. `compare(manifest.version, running) > 0`, else the answer is "up to date" (not an error). `compare(manifest.version, minVersion) >= 0`, else `MANIFEST_MALFORMED`.
12. Select the file entry for this platform, arch and kind. None means `NO_FILE_FOR_THIS_COMPUTER` (offer the releases page).
13. Check the asset name equals the release's actual asset URL basename and the URL starts with `base`.
14. **Persist state** only after steps 1 to 13 pass and the file is verified (step 16): `highestSerial = serial`, `highestMinVersion = minVersion`. (Persisting before the download completes would let an attacker with a valid signing key and a poisoned feed advance the floor to deny updates; persisting after prevents a failed download from moving state. Persist the serial at "manifest accepted" as well, in a separate field `lastSeenSerial`, so replay is still blocked. Implementation detail for step 12 of section 12.)
15. Download with the size cap `files[].size`, a timeout (`size / 50 KB/s` clamped between 5 and 60 minutes), to a fresh `mkdtemp` directory, `https` only, redirect hosts allow-listed (U15). The stream is counted; reaching `size` bytes stops reading, and if the server has more, fail `FILE_TOO_LARGE`; fewer, fail `FILE_TRUNCATED`.
16. Compute SHA-256 over the file; mismatch fails `FILE_HASH_MISMATCH`. On success the file may be handed to the platform installer (section 6).
17. On any failure: delete the temp directory, return `{ ok: false, code, message }`, keep the installed app.

State file: `userData/update-state.json`, written atomically (write to temp then rename). A missing or corrupt state file is treated as `highestSerial = 0, highestMinVersion = "0.0.0"`, which is the safe direction for availability; the pinned manifest in the *first signed release* has a serial large enough that this does not allow downgrade below it, because the client also compares `version > running` (step 11).

### 4.5 User-facing messages

| Code | Message shown on the update bar |
|---|---|
| `MANIFEST_MISSING` | "This release has no signed update information, so CloneBio did not install it. Open the releases page to download it yourself." |
| `BAD_SIGNATURE` | "The update's signature did not check out, so it was not installed. Do not install it. Please tell the CloneBio author." |
| `KEY_REVOKED` | "This update was signed with a key the project has withdrawn, so it was not installed." |
| `MANIFEST_MALFORMED` | "The update information could not be read, so nothing was installed." |
| `WRONG_CHANNEL` | "This release is for a different update channel (beta or stable), so it was not installed." |
| `REPLAYED_MANIFEST` | "The update information is older than information CloneBio has already seen, so it was not installed." |
| `ROLLBACK_FLOOR_LOWERED` | Same as `REPLAYED_MANIFEST`. |
| `MANIFEST_EXPIRED` | "The update information has expired. Open the releases page to see whether a newer CloneBio is available." (Informational colour, not an alarm.) |
| `NO_FILE_FOR_THIS_COMPUTER` | "There is no download for this computer in this release." |
| `FILE_TOO_LARGE`, `FILE_TRUNCATED`, `FILE_HASH_MISMATCH` | "The downloaded file is not the one the project published, so it was not installed. Nothing on your computer was changed." |
| network failure | "CloneBio could not reach GitHub. Check your internet connection." (existing wording, `updates.js:34`) |

All security failures also write a line (code, version, time, no personal data) to `userData/update.log` (rotated at 100 KB).

---

## 5. Key management

### 5.1 Key roles

| Key | Purpose | Where the private half lives | Pinned in app |
|---|---|---|---|
| `root` | Signs key-set statements (add or revoke keys) and recovery manifests. Never signs routine releases. | Offline only (two copies, section 5.3). | From the first signed release. |
| `release` (a) | Signs every routine manifest. | Offline (preferred) or protected CI environment (5.2). | From the first signed release. |
| `release` (b, spare) | Pre-generated next release key. | Offline. | Public half pinned in the first signed release, so rotation needs no app change. |

The app's effective key set is: pinned keys, plus the root-signed key-set statement with the highest serial, minus revoked ids (section 4.4, step 3).

Key-set statement format (signed with the `"clonebio-keyset-v1\n"` prefix, same detached-signature file style): `{ "schema":1, "serial": N, "issuedAt": "...", "add": [{ "keyId":"...", "publicKey":"<base64>", "role":"release" }], "revoke": ["<keyId>", ...] }`. It is published as `keyset.json` and `keyset.json.sig` on a release and referenced from the manifest (`"keyset": {"serial": N, "sha256": "..."}`) so a client that sees a higher keyset serial fetches and verifies it before the manifest check. The root key can never be added or removed by a statement; it can be replaced only by a new app build (recovery release).

### 5.2 CI signing versus offline signing

| Aspect | Sign in CI (protected environment secret) | Sign offline (owner's machine) |
|---|---|---|
| Convenience | Fully automatic on tag push | One manual step per release (about 5 minutes) |
| Exposure | Private key is available to a workflow run; a compromised workflow, action, or repository admin session can sign anything | Key never touches a networked CI; attacker needs the owner's offline media and passphrase |
| Protects against a stolen GitHub account | **No**: that attacker can run workflows or edit them | **Yes**: the account alone cannot produce a valid signature, which is the point of G1 |
| Protects against a compromised dependency in the build | No (it runs in the same job) unless signing is a separate job that signs only a hash of artefacts | Yes if the owner verifies the file hashes before signing |
| Failure mode | Key leak means revoke and rotate | Lost key means recovery release |
| Recommended for | Never the `root` key; the `release` key only as a fallback | `release` (a) |

**Recommendation.** Offline signing of the manifest with the `release` key, using an encrypted key file on an offline machine (a hardware token the owner already owns is fine, but nothing needs to be bought). The flow: CI builds, uploads the artefacts and an **unsigned** `update-manifest.json` draft (computed by CI from the built files); the owner downloads the draft, checks the hashes against the build log or the build attestation, signs it offline (`sign-manifest` script: reads the draft, writes the `.sig`), uploads the two files to the draft release, then publishes. Releases are created as **drafts** by CI and published by the owner (the `gh release create --draft` path), so no release is visible to clients before it is signed. A client rejects a release with no signed manifest (U2), so an unsigned or attacker-published release does not install.

**CI-signing fallback (if the owner prefers automation).** Store the `release` private key as an environment secret on a GitHub Environment named `release-signing` with required reviewers (the owner) and deployment restricted to tags matching `v*`. Run signing as its own job, with `permissions: contents: read`, no third-party actions, a pinned commit of any action used, and signing only a manifest produced by the earlier job. Never print the key; write it to a `tmpfs` file with mode 0600; shred it afterwards. Consequence: a stolen owner session can still trigger a release, so the manifest's protection against the "stolen GitHub account" case is lost, and section 13 must record that. The `root` key never goes to CI in either variant.

### 5.3 Generation, storage and backup

Generation (offline, air-gapped if practicable, on the owner's machine with networking disabled):
1. Generate with Node (`crypto.generateKeyPairSync('ed25519')`, as verified in the scratch experiment: SPKI DER is 44 bytes, raw key is the last 32; signatures are 64 bytes) or with any tool that outputs RFC 8032 keys.
2. Export the private key as PKCS#8 PEM, encrypt with a long passphrase (for example an age or openssl-encrypted file; tool choice is to be recorded in the runbook), and record the public key base64 and `keyId`.
3. Generate three keys: `root`, `release-a`, `release-b`.
4. Do a signing round trip with a throwaway manifest before pinning.

Storage:
- `root`: two encrypted copies on separate USB drives kept in two physically separate places; passphrase kept separately (a password manager entry the owner can recover, plus a sealed paper copy with a trusted second person: question Q6).
- `release-a`: one encrypted copy on the signing machine, one backup copy with the root backups.
- `release-b`: encrypted copy with the root backups only.
- The repository stores only public keys (in `electron/trust.js`) and a `docs/runbooks/key-registry.md` listing key ids, roles, creation dates and status.

Backup test: once a year, and at each key creation, decrypt a backup on a clean machine and sign a throwaway message that verifies against the pinned key.

### 5.4 Rotation (planned)

1. Create the next spare key (`release-c`) and add it to a root-signed key-set statement alongside the existing keys (`add`), serial N+1. Publish `keyset.json` and its signature with the next routine release.
2. Start signing manifests with `release-b`. The `.sig` may carry two lines (old and new) for one release to cover clients that have not yet fetched the statement.
3. After all supported clients are at or beyond the release that carries the statement (a measure: the minimum acceptable version has been raised to that release), issue a statement revoking `release-a`.
4. Update `key-registry.md`. A planned rotation needs no app rebuild.

Rotate every two years even without an incident (SHOULD).

### 5.5 Compromise response

Case A, `release` key exposed, `root` safe:
1. Stop publishing. Mark the incident time.
2. Sign a key-set statement with the `root` key: revoke the exposed key id, add a fresh release key. Publish it **and** a new manifest signed with the new key, with `minVersion` raised to the first fixed release if any malicious build could have been served.
3. Clients that reach GitHub fetch the statement on their next check and refuse the revoked key from then on. Because the compromised key could have signed a manifest with a high `serial` that locks clients out of legitimate ones, the root-signed statement also carries a `serialFloor` (new field in the statement, optional) that tells clients to accept manifests only with `serial >= serialFloor`, and the next legitimate manifest is issued above any serial the attacker used (the owner picks a serial jump of, say, 1000 as part of the runbook).
4. Publish an incident note on the repository releases page and in the README.

Case B, `root` key exposed or lost: clients cannot be repaired in-band, because the pinned root key is the anchor. Follow the recovery release procedure (5.6).

Case C, signing machine malware suspected: treat as Case A for every key that was on it, and Case B if `root` was ever decrypted on it.

### 5.6 Recovery release procedure (runbook)

When: root key lost or exposed, or both the release key and its backups lost, or a revoked-key situation that the key-set statement cannot fix.

Preconditions: the owner still controls the GitHub repository and the app's release assets.

1. **Declare.** Create a repository issue and README banner: "CloneBio update keys changed: please download version X manually from the releases page." No automatic update will do this for clients.
2. **Generate** a new `root` and two new `release` keys offline (5.3). Record in `key-registry.md`.
3. **Build** a recovery release: a normal release whose `electron/trust.js` pins the new public keys, with a version number higher than any previously published, and a version note stating it is a recovery release.
4. **Publish** the installers and the manifest signed with the new `release` key, on the release page, together with a plain text `RECOVERY.txt` giving the new `root` key id and the SHA-256 of each installer, **also** published somewhere the attacker cannot edit (the owner's institutional web page or a signed git tag, to be decided: question Q6).
5. **Transition for old clients.** Old clients (trusting the old keys) cannot verify the new signature. Two options, owner's choice: (a) leave them on the old version with the banner and a manual download, or (b) if the old `release` key is intact and only `root` is in doubt, sign a final bridging manifest with the old `release` key that offers the recovery release; the old client installs it because it verifies under the old trust, and the new build brings the new trust. Option (b) is only safe when the old `release` key is known to be uncompromised.
6. **Raise the floor.** In the recovery manifest, set `minVersion` to the recovery release so the new clients refuse older builds, and set `serial` to above any serial the old key issued.
7. **Retire.** Mark the old keys revoked in `key-registry.md`; destroy their backups if they were exposed.
8. **Review.** Write a short post-incident note (what happened, how many versions were affected, what changed).

Rehearsal: before the first signed release, perform steps 2 to 4 with test keys in a throwaway fork, and record the elapsed time.

---

## 6. Integration plan (named places, not edited)

Only if the manifest is adopted.

### 6.1 New modules and files

| New item | Role |
|---|---|
| `electron/trust.js` | Pinned public keys (`root`, `release-a`, `release-b`), compiled-in channel, `PRODUCT` and `APP_ID` constants. |
| `electron/updateverify.js` | The verification module (4.4): `verifyManifest(bytes, sigBytes, ctx)`, `selectFile`, `StreamCap` download helper, state read/write. No Electron imports, so it runs under `node --test`. |
| `electron/update-state.json` (not in repo) | Runtime file at `userData/update-state.json`. |
| `scripts/make-manifest.js` | CI step that computes the draft manifest from `dist/` and the SBOM. |
| `scripts/sign-manifest.js` | Offline step: signs a draft, writes `.sig`; also the key-set statement signer. |
| `scripts/verify-release.js` | The release self-check (U13): runs `updateverify` against the assets about to be published, used in CI and by the owner before publishing. |
| `test/updateverify.test.js` and `test/fixtures/update/` | Negative and positive tests (section 7) with a throwaway test key pair created in the test. |

### 6.2 Mac dmg-swap path

Changes:
1. `electron/updates.js` (function `check`, line 49): in addition to `download` and `sums`, return the release `tag` and the URLs of `update-manifest.json` and `.sig` found by a new `pickManifest(assets)` next to `pickSums` (line 65). `sums` stays for the manual page and for humans.
2. `electron/main.js:292-301` (`installUpdate`, Mac branch): after `updates.check`, call `updateverify.verifyManifest` and pass the verified file entry, not `r.download` and `r.sums`, into `macUpdate.install`. The page still never chooses files.
3. `electron/macupdate.js`:
   - `install()` (line 78) takes `{ url, name, size, sha256, version, appId }` from the verified manifest instead of `{ download, sums }`. The `fetchText` for `SHA256SUMS.txt` (line 79, 89) is removed from the install path (kept as a comparison only if the manifest is absent, which is not allowed by U2).
   - `download()` (line 71) is replaced by the capped, timed, redirect-checked download from `updateverify.js` (U8, U15).
   - After `sha256File` (line 91) also compare the size.
   - `SCRIPT` (lines 38-69): between mounting (line 47) and `ditto` (line 53), read `$SRC/Contents/Info.plist` with `/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier"` and `CFBundleShortVersionString`; if they differ from the values passed as new arguments `$5`, `$6`, detach and keep the old app (U9). Also run `codesign --verify --deep "$SRC"` (the ad-hoc signature must at least be internally valid) and abort on failure. Replace `-noverify` by removing the flag only if testing shows it is harmless; the dmg hash is already verified, so `-noverify` is acceptable and must stay documented.
   - Hash and size are verified *before* the helper starts (as today, lines 89-92). To close the time-of-check to time-of-use gap between verification and mounting, the temp directory is created with mode 0700 (already `mkdtemp`) and the helper re-hashes the dmg (`shasum -a 256`) immediately before `hdiutil attach`, comparing to a hash argument (`$7`).
4. `app/js/app.js:1112-1115`: no logic change; the error text comes from the main process (`{ error }`), now using section 4.5 messages. The "Open page" fallback remains.
5. State: `updateverify.js` reads and writes `userData/update-state.json`.

### 6.3 Windows installed path (electron-updater)

Design: wrap, do not replace. electron-updater continues to download and run the NSIS installer, but nothing is downloaded or installed unless the project-signed manifest allows it.

In `electron/main.js:302-311` (`installUpdate`, Windows branch), in order:
1. Run `updates.check` and `updateverify.verifyManifest` first (same as Mac). A failure stops here with the section 4.5 message.
2. Set `autoUpdater.autoDownload = false` and `autoInstallOnAppQuit = false` (the second is currently not set; electron-updater defaults it to true, so a downloaded update can install on quit without going through `quitAndInstall`; setting it false is required so the post-download check cannot be bypassed).
3. `await autoUpdater.checkForUpdates()` (line 306). Compare `found.updateInfo.version` with the manifest `version`, and the `latest.yml` file entry's `sha512` and `size` with the manifest's `sha512Base64` and `size`. Any mismatch fails `MANIFEST_MALFORMED` (the two metadata sources disagree) and nothing is downloaded. This also fixes the "two code paths choose different newest" gap: the manifest wins.
4. `const files = await autoUpdater.downloadUpdate()` (line 308; the declared return type is `Promise<Array<string>>`). Recompute SHA-256 and size over the downloaded installer path; mismatch deletes the file and fails `FILE_HASH_MISMATCH` or `FILE_TRUNCATED`.
5. Only then `quitAndInstall(false, true)` (line 309).
6. Persist state.

Caveats to record (verify in implementation): electron-updater may use a differential download through the `.blockmap`; the final file is assembled and checked against `latest.yml`'s sha512, and our SHA-256 check is a second, independent check on the final file. electron-updater may keep a previously downloaded installer in its `pending` cache and reuse it; the step 4 check must run on whatever file `downloadUpdate()` returns, including a cached one.

The portable build and non-packaged runs still cannot self-update. For them the update bar shows the verified file name and SHA-256 from the manifest (U14), plus the link.

The installed copy cannot verify an Authenticode publisher because the build is unsigned and will stay so (section 8). Never set `win.publisherName`, or every update would fail. The manifest, if adopted, is the project's own certificate-independent guarantee.

### 6.4 The release workflow

The draft-release and manifest steps below apply only if the manifest is adopted. The licence audit and SBOM steps apply regardless.

`.github/workflows/build.yml`:
- `release` job (lines 41-69): run `scripts/make-manifest.js` after the "Checksums" step (line 54-55) to produce the draft manifest and SBOM, run `scripts/licence-audit.js` (section 9.7) earlier, and create the release as a **draft** (`gh release create --draft`) instead of publishing it immediately (line 67).
- Add a manual `publish` workflow (or a documented local command) that verifies and publishes: it downloads the draft's assets, runs `scripts/verify-release.js` with the repository's pinned keys, and only then runs `gh release edit --draft=false`.
- Pin third-party actions to commit hashes (SHOULD), and remove `id-token`/`attestations` permissions from jobs that do not need them.
- `SHA256SUMS.txt` stays (human convenience; also listed in the README).

### 6.5 What does not change

`updates.compare`, `pickAsset`, the URL prefix rules, the daily-check logic in `app.js:1127-1130`, the setting `checkUpdates`, the Settings text, and the CSP.

---

## 7. Negative and positive test list

All tests live in `test/updateverify.test.js`, run under `node --test` without Electron, using a throwaway key pair generated inside the test and an in-memory fetch. Mac helper tests extend `test/macupdate.test.js` (macOS-only, as today).

| # | Scenario | Setup | Expected |
|---|---|---|---|
| T1 | Valid manifest and file | Properly signed, file matches | Verified file returned; state updated after file check |
| T2 | Bad signature (bit flipped) | Flip one bit of the `.sig` | `BAD_SIGNATURE`; no download attempted (assert fetch of the installer not called) |
| T3 | Manifest altered after signing | Change one byte of the manifest | `BAD_SIGNATURE` |
| T4 | Signed by an unknown key | Sign with a different key | `BAD_SIGNATURE` |
| T5 | Signed by a revoked key | Key-set statement revokes the key | `KEY_REVOKED` |
| T6 | Signature for a different message type | Sign the manifest with the key-set prefix | `BAD_SIGNATURE` (domain separation) |
| T7 | Replay of an older manifest | State has `highestSerial` 14; present serial 13 (validly signed) | `REPLAYED_MANIFEST` |
| T8 | Rollback floor lowered | State `highestMinVersion` 0.3.0; present `minVersion` 0.2.0 | `ROLLBACK_FLOOR_LOWERED` |
| T9 | Downgrade offered | Manifest version below running version | "Up to date", nothing downloaded |
| T10 | Manifest `version` below its own `minVersion` | Malformed | `MANIFEST_MALFORMED` |
| T11 | Expired manifest | `expiresAt` in the past | `MANIFEST_EXPIRED`, informational message |
| T12 | Clock far behind `issuedAt` | `issuedAt` two days ahead of now | Stale, logged |
| T13 | Different channel | Manifest channel `stable` while app is `beta` | `WRONG_CHANNEL` |
| T14 | Truncated file | Server sends fewer bytes than `size` | `FILE_TRUNCATED`, temp dir removed, app untouched |
| T15 | Oversized file | Server sends more bytes than `size` | `FILE_TOO_LARGE`; reading stops at the cap |
| T16 | Wrong hash, right size | Correct size, flipped content | `FILE_HASH_MISMATCH` |
| T17 | File name not in manifest | Asset name differs | `NO_FILE_FOR_THIS_COMPUTER` |
| T18 | Two entries match | Duplicate platform/kind | `MANIFEST_MALFORMED` |
| T19 | Path traversal in name | `name` = `../x` | `MANIFEST_MALFORMED` |
| T20 | Manifest missing or HTTP error | 404 on manifest | `MANIFEST_MISSING`; no install |
| T21 | Manifest larger than 64 KiB | Padded | Rejected unread |
| T22 | Duplicate JSON keys | Two `version` keys | `MANIFEST_MALFORMED` (strict parse) |
| T23 | Redirect to a non-allowed host or to `http` | Fetch stub returns such a redirect | Download refused |
| T24 | Unknown schema | `schema: 2` | "newer format" message; no install |
| T25 | Corrupt state file | Garbage in `update-state.json` | Treated as empty state; `version > running` still required |
| T26 | Key-set statement rotation | Root-signed statement adds a key, then manifest signed by it | Verifies; a statement with lower serial is ignored |
| T27 | Key-set statement not signed by root | Signed by a release key | Ignored |
| T28 | Mac helper: wrong bundle id | Test dmg whose app has a different `CFBundleIdentifier` | Helper aborts; old app kept (macOS test) |
| T29 | Mac helper: dmg changed between check and mount | Modify file after verification | Helper re-hash fails; old app kept (macOS test) |
| T30 | Windows wrapper: `latest.yml` sha512 differs from manifest | Stub `autoUpdater` | Nothing downloaded |
| T31 | Windows wrapper: downloaded file differs | Stub `downloadUpdate` returning a bad file | File deleted; `quitAndInstall` not called |
| T32 | Windows wrapper: `autoInstallOnAppQuit` | Assert it is false | Pass |
| T33 | Generator/CI | `verify-release.js` on a good and a deliberately broken draft | Exit 0 and non-zero |
| T34 | Existing behaviour | Existing `updates.test.js` and `macupdate.test.js` cases | Still pass (modified only where the install signature changes) |

---

## 8. Code-signing decision record (G2): RESOLVED, no signing

**Decision (owner).** CloneBio will not be code-signed or notarised, now or later. The project will never earn money, so there will be no paid certificate, no developer programme, no signing service and no store distribution. This record is reopened only by an explicit new owner decision.

### 8.1 What the owner (and users) will see

| Platform | What happens | Where it is already handled |
|---|---|---|
| Mac first run | Gatekeeper says it "could not verify CloneBio is free of malware"; the person uses Privacy & Security, Open Anyway (once per installed copy) | README line 11 and the release notes (`build.yml:69`) give the steps and the `xattr` fallback |
| Windows first run (setup and portable) | SmartScreen shows "Windows protected your PC"; More info, Run anyway | README line 13 and the release notes |
| Downloads in browsers and security software | Unsigned installers can be flagged or blocked more often, and no reputation attaches to a publisher | Not fixable without signing; README tells people how to check the SHA-256 |
| Managed or locked-down computers | A policy that only allows signed software will block CloneBio | Say so in the README: the person needs their IT office to allow it |

### 8.2 How the unsigned install and update flows keep working

- **Mac build.** `mac.identity` is `null` and `hardenedRuntime` is `false` in `package.json`; `afterSign` runs `scripts/adhoc-sign.js`, which gives the app an ad-hoc signature so it launches. Keep this exactly as is.
- **Mac update.** The standard in-place updater needs a signed app, which is why `electron/macupdate.js` swaps the app from a verified disk image and strips the quarantine attribute from the new copy (`macupdate.js:57`). It keeps working unsigned. A person who updates through the app should not see the first-run warning again (to confirm in a release test, because the OS decides).
- **Windows installed update.** `win.signExecutable` is `false` and no `publisherName` is set, so electron-updater skips the publisher check (`NsisUpdater.js:84-99`). Updates keep working. **Do not set `publisherName`**: with no certificate every update would then fail.
- **Windows portable.** Cannot self-update; it opens the release page (`main.js:274-285`).

### 8.3 Cheap mitigations (all free)

1. Clear first-run instructions in the README and in every release's notes, kept in step with the operating systems' wording (screenshots are optional). They exist today; add the line about managed computers (8.1).
2. SHA-256 checksums: `SHA256SUMS.txt` is published with every release (`build.yml:54-55`) and the README and notes say how to check it (`shasum -a 256` on Mac, `Get-FileHash` on Windows). Keep this.
3. **Optional, owner has not decided; costs no money:** the project-signed update manifest (sections 3 to 7). It proves an update came from the project key, independent of any operating-system trust. It does not remove the first-run warnings.
4. The build provenance attestation (`build.yml:56-57`, public repositories only) lets a technical user check which workflow built a file (`gh attestation verify`). Mention it in the release notes if the repository is public.

### 8.4 What this does not do

The warnings stay. Some users will give up at them; the README is the support channel for that. Signing would not be reconsidered for cost reasons alone.

---

## 9. Dependency and licence audit, SBOM and notices (G3)

### 9.1 Results

Section 2.3 is the audit table. In summary:
- No copyleft, no missing licence field, no `UNLICENSED` package anywhere in the lock file.
- Every shipped npm package is permissive (MIT, ISC, BlueOak-1.0.0, Python-2.0/PSF). BlueOak-1.0.0 and PSF are permissive but unusual: the allow-list must name them.
- **Compatibility with Apache-2.0:** each shipped licence (MIT, ISC, BSD-2-Clause, BSD-3-Clause, 0BSD, BlueOak-1.0.0, Python-2.0, zlib, CC0-1.0, and Apache-2.0 itself for the pdf.js-derived decoder) permits redistribution inside an Apache-2.0 product, provided its own notice and licence text travel with the installer. None imposes a condition that conflicts with Apache-2.0 terms. MPL-2.0 (resvg, build-time only) and WTFPL are not shipped and are dev-only. Electron and Chromium carry their own bundled licences (permissive and some others); the inventory and SBOM must list them and the licence files must ship (G3-2). This is a technical reading, not legal advice.
- CloneBio's own `LICENSE` is the unmodified Apache-2.0 text. `RESPONSIBILITIES.md` is explicitly not part of the licence and cannot conflict with third-party terms; its item 6 states that components keep their own licences.
- **Apache-2.0 obligations CloneBio itself must meet when it ships Apache-licensed code** (the pdf.js-derived decoder): include the licence text, keep copyright and attribution notices, state changes. `NOTICE.md` is the project's notices file in the Apache sense and is shipped (`build.files`).

### 9.2 Gaps and required fixes

| ID | Gap | Fix |
|---|---|---|
| G3-1 | `lazy-val@1.0.5` has no licence file; only the `package.json` says MIT | Record an exception in the inventory with the package's repository URL, and include the SPDX MIT text with the package name in the generated notices. |
| G3-2 | Electron and Chromium notices not confirmed in installers; Electron is a dev dependency so production SBOMs omit it | Inspect a built dmg and exe for `LICENSE` and `LICENSES.chromium.html`; add Electron, Chromium and Node as explicit SBOM components; ship the Chromium licence page |
| G3-3 | pdf.js-derived JPEG decoder inside UTIF.js: Apache-2.0 text and upstream notice not reproduced | Add the Apache-2.0 text and the upstream copyright line to `app/js/vendor/LICENSES.txt`; confirm by diffing the decoder block against the upstream source (to verify) |
| G3-4 | REBASE terms unconfirmed (`NOTICE.md` says so) | Obtain the current terms from the database's site and record URL and date; if redistribution of the extracted data needs permission, ask in writing |
| G3-5 | `NOTICE.md` names four components, not the shipped tree | Generated component table (9.6) |
| G3-6 | Codon usage database terms not recorded | Record the current terms and date (to verify) |
| G3-7 | UniProt CC BY 4.0 | Ensure attribution includes the licence name and link; confirm the data shipped is unchanged apart from format (to verify) |
| G3-8 | `MPL-2.0` (resvg) is dev only | Keep it out of the installer; the check in 9.5 asserts it is not in the built asar |
| G3-9 | `NOTICE.md` and `RESPONSIBILITIES.md` must stay consistent with each other and with `LICENSE` | The audit checks that all three exist, are listed in `build.files`, and that `gen-license.js` output contains the current `RESPONSIBILITIES.md` and `LICENSE` text (it is generated from them) |

### 9.3 SBOM design

- **Format:** CycloneDX 1.6 JSON, one file per release, named `CloneBio-<version>.cdx.json`. SPDX 2.3 JSON is a conversion target if a recipient asks. CycloneDX represents `library`, `framework`, `application` and `data` components, licence expressions, hashes and dependency relationships in one file and has a published JSON schema usable in CI.
- **Contents:**
  - The application component (`CloneBio`, version, licence `Apache-2.0`).
  - Platform components: Electron (exact version from the lock file), Chromium and Node (versions read from `process.versions` in a build script), the installer helpers (NSIS stub, `elevate.exe`) once their licences are confirmed.
  - Every npm package in the production closure with `purl` (`pkg:npm/...@version`), SPDX licence, and SHA-512 integrity from the lock file.
  - Vendored files as `library` components with the SHA-256 of the file.
  - Data sets, matrices and weights as `data` components with source, version, terms text and retrieval date.
  - Dev-only packages in a second file (`CloneBio-<version>.dev.cdx.json`) or marked `scope: excluded`, so the release SBOM states what ships.
- **Generation:** a small repository script reads `package-lock.json`, the production closure (`npm ls --omit=dev --all --json`) and `licences/inventory.json`. Writing it in-house avoids a new dependency; an off-the-shelf CycloneDX generator is acceptable (its own licence to verify first).
- **Hash of the SBOM** goes into the signed manifest (`sbom` field, 4.3) if the manifest is adopted.

### 9.4 Inventory file (one file for specs 03 and 05)

`licences/inventory.json` (new, in the repository, not shipped; the generated `THIRD-PARTY-NOTICES.txt` is what ships). It replaces the separate registry proposed in spec 03 section 14: spec 03 describes the tests that read it. Every item has a `kind`:

| `kind` | Meaning |
|---|---|
| `dependency` | npm package exception, vendored library (`vendored: true`, with `sha256`), or a tool used only as a test oracle (`role: "test-oracle"`, `bundled: false`) |
| `data` | a bundled data set (enzymes, codon usage, reference proteins, feature library, ladders, methylation, tags) |
| `matrix` | a substitution or parameter matrix (for example BLOSUM62, nearest-neighbour parameters) |
| `weights` | any future model weight file (none exist; the machine-learning non-goal means the list stays empty, and the test still fails on a stray weight file) |

```json
{
  "schema": 1,
  "policy": {
    "allow": ["MIT","ISC","BSD-2-Clause","BSD-3-Clause","Apache-2.0","0BSD","BlueOak-1.0.0","Python-2.0","CC0-1.0","Zlib"],
    "devAllow": ["MPL-2.0","WTFPL"]
  },
  "items": [
    { "id": "lazy-val", "kind": "dependency", "package": "lazy-val@1.0.5", "licence": "MIT",
      "reason": "package.json declares MIT; no licence file shipped", "evidence": "<repo URL>", "bundled": true },
    { "id": "utif", "kind": "dependency", "vendored": true, "files": ["app/js/vendor/UTIF.js"], "sha256": "...",
      "licence": "MIT", "source": "https://github.com/photopea/UTIF.js", "version": "...", "bundled": true },
    { "id": "enzymes", "kind": "data", "files": ["app/js/data/enzymes.js"], "source": "REBASE 610",
      "licence": "see terms", "terms": "permissive-attribution", "termsText": "...", "termsUrl": "...",
      "checked": "YYYY-MM-DD", "checkedBy": "EF", "attribution": "NOTICE.md#data", "bundled": true },
    { "id": "blosum62", "kind": "matrix", "files": ["app/js/data/blosum62.js"], "source": "Henikoff and Henikoff 1992",
      "terms": "public-domain", "checked": "YYYY-MM-DD", "attribution": "NOTICE.md#methods", "bundled": true }
  ]
}
```

The terms vocabulary and the required fields are defined once, in spec 03 section 14 (`public-domain`, `permissive-attribution`, `author-own`, `restricted`, `unknown`).

### 9.5 CI check (fails on a missing licence)

New `scripts/licence-audit.js`, run in `npm test` and in the build workflow before packaging:
1. Read `package-lock.json`. For every package: take `license`; if absent, fall back to the installed `node_modules/<pkg>/package.json`; if still absent, fail. `UNLICENSED`, `SEE LICENSE IN ...` and unknown ids fail unless an inventory item names the exact `name@version`.
2. Split the lock into production closure (`dev` flag false) and dev. Production licences must satisfy `policy.allow` (an `OR` expression passes if any alternative is allowed). Dev packages may use the allow-list plus `devAllow`.
3. Fail if any production package has no licence **text** file in `node_modules` and no inventory item that supplies text (catches the `lazy-val` case).
4. Fail if a file exists under `app/js/vendor/` or `app/js/data/` that is not in some item's `files`, or if a vendored file's SHA-256 differs.
5. Fail if a package from the dev-only set appears in the built `app.asar` listing (run after `electron-builder`; closes G3-8).
6. Validate the generated SBOM against the CycloneDX JSON schema.
7. Regenerate `THIRD-PARTY-NOTICES.txt` and the component table of `NOTICE.md` into a temporary location and fail if they differ from the committed copies. Check that `LICENSE`, `RESPONSIBILITIES.md`, `NOTICE.md` and `THIRD-PARTY-NOTICES.txt` are in `build.files` and that `package.json` `license` is `Apache-2.0` (G3-9).
8. Output a table to the job summary.

Run on every pull request and on tags. A lock-file change with a new, unlisted licence fails the build until someone records it.

### 9.6 Generated notices

- `THIRD-PARTY-NOTICES.txt` (generated): header, then for each shipped component: name, version, SPDX id, copyright line extracted from its licence file, and the full licence text (deduplicated where the copyright line is identical). Includes the Apache-2.0 block and the Chromium licence references.
- `NOTICE.md` (generated): assembled from `licences/notice-source.md` (the author-written text: header, "Data", "Methods", "Cell Counter", "Gel Image Editor", "Ladders" sections, including the true sentence that a reference tool was used only during development and none of its code is included), plus a generated "Software components" table. Third-party component rows are never typed by hand.
- `RESPONSIBILITIES.md` is hand-written and stays separate; the in-app dialog already shows it before `LICENSE` (`scripts/gen-license.js`).
- `build.files` in `package.json` gains `THIRD-PARTY-NOTICES.txt` (it already lists `LICENSE`, `RESPONSIBILITIES.md`, `NOTICE.md`).
- The in-app licence view (`app/js/data/license.js`, generated by `scripts/gen-license.js`) gets a "Third-party notices" section built the same way.

### 9.7 Compatibility conclusions

Permissive dependencies combine with Apache-2.0 without conflict. The binding obligations are notice-carrying (all) and licence-text inclusion (Apache-2.0). The data sets are the real exposure: REBASE terms, the codon database terms, and CC BY attribution. The generated notices state per data set which terms apply.

---


## 10. Licence record (G4): RESOLVED, Apache-2.0

### 10.1 Decision

CloneBio is under the **Apache License, Version 2.0** (`LICENSE`, the standard text, unmodified), with a separate **notices page** (`RESPONSIBILITIES.md`, eight plain items: research and teaching only, check results, your files and your right to open them, law and biosecurity, included data may be wrong, third-party components keep their licences, names, no promises). The notices page says it is not part of the licence and that the licence governs. The whole git history was rewritten so every commit is under Apache-2.0; the earlier custom "non-commercial freeware" licence no longer exists in the tree or the history.

The owner's only aim is risk and legal reduction; the source will always be distributed free. Contributions are covered by Apache section 5, so no contributor certificate or sign-off check is needed (dropped from this spec).

### 10.2 What was changed (in the repository)

- `LICENSE`: the standard Apache-2.0 text.
- `RESPONSIBILITIES.md`: new notices page.
- `NOTICE.md`: header now points to both; still holds data provenance, methods and component credits.
- `README.md`: licence paragraph rewritten (free software, you own your files, no warranty, research and teaching, points to `RESPONSIBILITIES.md`).
- `package.json`: `"license": "Apache-2.0"`; `build.files` ships `LICENSE`, `RESPONSIBILITIES.md`, `NOTICE.md`. `CITATION.cff` already says Apache-2.0.
- `scripts/gen-license.js`: the in-app licence dialog is generated from `RESPONSIBILITIES.md` followed by `LICENSE`.

### 10.3 Why Apache-2.0

A standard, widely tested and widely recognised text, so no custom drafting to get wrong or to explain to institutions; an explicit patent grant; a clear warranty disclaimer and limitation of liability; and the same text is accepted by package managers and by university policies.

### 10.4 What it cannot do

- **No user indemnity.** Nothing in it makes a user compensate the author. The protection is the disclaimer of warranty and limit of liability, whose force varies by jurisdiction and consumer law.
- **No restrictions on use.** Anyone, including companies, may use CloneBio for any purpose. `RESPONSIBILITIES.md` states the intended use (research and teaching) and the user's duties, but it is evidence of what the author said, not binding terms.
- **It cannot stop others selling copies** or hosting it. Apache permits both, with the licence and notices attached.
- **It does not grant the name.** Apache section 6 excludes trademark rights; `RESPONSIBILITIES.md` item 7 says the name and logo of CloneBio may be used only to say where the software came from.

### 10.5 What remains to be done

| # | Task | Where |
|---|---|---|
| 1 | The installer images still say "Free for academic and personal use". The text is in the source `build/dmg-background.svg` and baked into the rasters `build/background.png`, `build/background@2x.png`, `build/background.tiff` (and check `build/installer-sidebar.svg` and `.bmp`). Edit the SVG text, then regenerate the images with `node scripts/make-icons.js` (the script uses `@resvg/resvg-js`; `tiffutil` is needed for the TIFF on a Mac) and commit them | `build/` |
| 2 | Search and update remaining wording about non-commercial use in docs, the built-in user guide (`app/js/data/help.js`), plan pages and release notes templates | `docs/`, `app/js/data/help.js`, `.github/workflows/build.yml` |
| 3 | README promise "free": keep it to what is true (free of charge, source available under Apache-2.0). `RESPONSIBILITIES.md` item 8 promises no support or updates, so avoid "free forever" or similar | `README.md` line 3 |
| 4 | Trademark note: one sentence in the README and `NOTICE.md` that Apache-2.0 does not grant the CloneBio name or logo, and that a modified copy should not present itself as CloneBio | `README.md`, `NOTICE.md` |
| 5 | Check the About window and Settings text for the old licence name | `app/js/` |
| 6 | Third-party notices, inventory and SBOM (section 9) | G3 steps |

### 10.6 Residual risks (not removed by the licence)

| Risk | Status |
|---|---|
| **Reading `.dna` files.** Another format owner's terms might be read to restrict reading their files in other software. The owner has been told and chose to keep it. | Keep reading read-only; no writer for that format is in scope (spec 02). Keep the reader in one place so it can be removed quickly if ever needed. `RESPONSIBILITIES.md` item 3 states that the user must have the right to open any file. |
| **Enzyme data terms.** The recognition-site and supplier data come from a public database whose terms for bulk redistribution were never confirmed (`NOTICE.md` says so). | G3-4 and L7: confirm in writing and record in the inventory. Keep `scripts/gen-enzymes.js` so the data can be regenerated or replaced. |
| **Other data terms.** Codon usage database terms unrecorded; UniProt CC BY attribution; ladder, methylation and enzyme-supplier data use product and company names factually. | G3-6, G3-7; the existing disclaimers in `NOTICE.md` stay. |
| **Third-party notices.** Shipped components need their licence texts to travel with the installer; Electron and Chromium files are unconfirmed; the pdf.js-derived decoder needs the Apache text. | G3-1 to G3-3, section 9. |
| **Reference-tool disclosure.** `NOTICE.md` contains a true sentence that a reference tool was used only during development and none of its code is included. | Keep. Spec 03 section 13.3 allows it under a neutral `licence-notice` entry. |
| **Biosecurity and misuse.** `RESPONSIBILITIES.md` item 4 asks users to follow the law; it cannot prevent misuse. | Accept; keep the statement. |

A lawyer's review of this record is optional and the owner's call.

---


## 11. Security and privacy statement (G6): final wording

Published as `PRIVACY.md` in the repository root (implemented, checked against the code; the text there is the current version and differs from the draft below where the code differed: backups folder, no signed manifest yet, the BLAST confirmation window and the https allow-list are now in the code). Paste as `SECURITY-AND-PRIVACY.md`, and paste the short version (the "In one paragraph" block) into the README privacy section and the About window. Each claim has a code cross-reference in the table that follows; the table is for maintainers and is not part of the pasted text. Only the desktop app (Mac dmg, Windows setup and portable exe) is described; the development-only browser build is not mentioned. Bracketed alternatives depend on whether the files-as-library storage spec (spec 01) and the optional manifest have shipped.

### 11.1 Text to publish

> # CloneBio: security and privacy
>
> **In one paragraph.** CloneBio has no accounts and sends no usage data, crash reports or analytics. It talks to the internet in only three situations: it can ask GitHub whether a newer version exists (about once a day, and you can switch this off in Settings); if you press "Update now" it downloads the new version from CloneBio's GitHub release; and if you press "Send to NCBI" in the BLAST tab it sends the sequence you chose to NCBI. Your files stay on your computer unless you send them somewhere yourself.
>
> **Your files are your library.** CloneBio keeps your sequences as ordinary GenBank files (`.gb`, `.gbk`) in folders you choose, and your spaces are folders. It does not hide them in a database. CloneBio reads some formats made by other software only so you can view files you already have, and it saves in open formats, by default GenBank. [Valid once spec 01 ships; until then say: "CloneBio keeps its library in its own application folder."]
>
> **What else is stored on your computer.** In its own application folder CloneBio keeps your settings (for example the theme, enzyme lists, PCR conditions, the optional contact email for BLAST), a list of the last ten files you opened (their file paths), and the tabs you had open so they can be restored the next time you start (this includes the sequences in those tabs, up to a size limit, but not gel or cell-counter pictures), and copies of your own files made just before CloneBio first overwrote them (a `backups` folder: up to 10 copies per file, up to 90 days, 1 GB in all; added by the safe-saving step, `electron/savefile.js`). If you want these removed, quit CloneBio and delete its application data folder (on macOS `~/Library/Application Support/CloneBio`, on Windows `%APPDATA%\CloneBio`; confirm the exact names for your version). CloneBio also adds opened files to your operating system's "recent documents" list. Nothing in this folder is sent anywhere by CloneBio.
>
> **Licence and your responsibilities.** CloneBio is free software under the Apache License 2.0 (the file `LICENSE`). A separate notices page, `RESPONSIBILITIES.md`, says plainly that CloneBio is for research and teaching, that you must check results, that you are responsible for having the right to open any file you use and for following the laws that apply to your work, and that included data may be wrong. It is not part of the licence. The app shows the notices page and then the licence in its licence window. Libraries and data from other people keep their own licences, listed in `NOTICE.md`.
>
> **When CloneBio contacts the internet.**
> 1. *Update check.* A web request to GitHub's public releases list, with a User-Agent of "CloneBio-update-check". GitHub sees your IP address, as any website does. No file, sequence, name or identifier is sent. Turn it off: Settings, "check for updates". You can also use Help, "Check for Updates…" whenever you like.
> 2. *Installing an update (only when you click it).* The installer and a small signed information file are downloaded from CloneBio's releases on GitHub. CloneBio installs the update only if the information file's signature and the installer's size and SHA-256 match what the CloneBio project published. [Include this wording only if the manifest is adopted; otherwise say: "The download is compared with the checksum published with the release."]
> 3. *BLAST (only when you press Send to NCBI).* The sequence you chose, the program and database you selected, the name "CloneBio" as the tool, and your contact email only if you entered one in Settings, are sent directly from your computer to NCBI's public BLAST service. NCBI handles them under its own terms and privacy policy, and CloneBio's author never receives them. Do not send confidential or restricted sequences.
> 4. *Links.* If you click a web link inside CloneBio, it opens in your normal web browser; CloneBio does not load web pages itself.
>
> CloneBio does not send anything to its author, does not run in the background when you quit it, and has no remote control or remote configuration.
>
> **How the app is built to limit harm.** The window that shows CloneBio's screens cannot use the network and has no direct access to your files: it runs with Electron's sandbox and context isolation on, with Node integration off, and with a content policy that allows only the app's own scripts and forbids all outgoing connections from the page. File access goes through a small set of requests handled by the main program. CloneBio reads a file only after you choose it (File, Open, drag and drop, "open with", or a folder you chose), and writes only to a place you chose in a Save window, or back to a file you opened in this session in a format CloneBio writes. Sequences, your files and the contents of tabs are never executed as code.
>
> **How updates are protected.** [Only if the optional manifest (G1) is adopted and shipped] Each release carries a signed information file. CloneBio checks it against a public key built into the app, and refuses downloads whose size or checksum differ, releases for a different channel, older information than it has already seen, and expired information. [Without the manifest, use: "Each release is published with a checksum file, which CloneBio checks before installing on a Mac; on Windows, electron-updater checks the installer against the release's own metadata. These checks detect a damaged download but do not prove the release came from the project."]
>
> **What is not protected.** CloneBio is not code-signed and will not be: the Windows build is unsigned and the Mac app carries only an ad-hoc signature, so your system will warn you the first time you open it (see the README for the steps). The warning is expected. Compare your download's SHA-256 with `SHA256SUMS.txt` on the release page. CloneBio cannot protect a computer that is already compromised, and it does not encrypt your saved files.
>
> **Reporting a problem.** Please report security issues privately to [contact address, owner to supply] rather than in a public issue. You will get an acknowledgement within [N] days (owner decision).

### 11.2 Claim-to-code cross-reference (maintainers' checklist)

| Claim | True because | Verify by |
|---|---|---|
| No accounts, no analytics | No such code; network table 2.2 lists all calls | Grep for network use stays empty (section 12, step 9) |
| Update check about daily, switchable off | `app.js:1127-1130` (24 h, `checkUpdates` default true); manual check via the Help menu item (`main.js:262`) | Unit test of the setting gate |
| Update check sends no files | `updates.js:33` sends headers only | `test/updates.test.js` stub inspects the request |
| Update download only on click | `app.js:1113-1114` (button) -> `update:install` (`main.js:287`) | Reading the UI code |
| Install check (today) | Mac: `macupdate.js:89-91` SHA-256 against `SHA256SUMS.txt`; Windows: electron-updater sha512 against `latest.yml` | Existing macupdate tests |
| Install check (if the manifest is adopted) | `updateverify.js` | Section 7 tests |
| BLAST sends sequence only on button press, directly to NCBI | `blast.js:7,16-26`, `main.js:318`, `blast-pane.js` button text and confirmation | `test/blast.test.js` |
| BLAST sends email only if entered | `blast.js:20` (`email` param only when non-empty); `main.js:323` takes it from the request | Add a test asserting the body without an email setting |
| Links open in the browser | `main.js:105-106`, `119`: only `https://` URLs; `will-navigate` prevented `main.js:116` | Manual |
| Page cannot use the network | CSP `connect-src 'none'`, `default-src 'self'` (`app/index.html:6`); no fetch in `app/js` | Grep test, section 12 step 9 |
| Sandbox, context isolation, no Node in the page | `main.js:93-99`; pop-ups `main.js:112` | Static test on the `webPreferences` object |
| Files read only after a user choice | `file:open` dialog `main.js:407`; `folder:read` limited to chosen folder roots `main.js:394-405`; `bam:*` limited to a chosen or dropped `.bam` | Review of every handler (table 11.3) |
| Files written only where chosen or back to an opened file | `file:save` `main.js:427-454`; `image:write` `main.js:476-482`; `file:save-binary` `main.js:486-493` | Tests of the guard sets |
| Stored items | `device-state.json`, `settings.json`, `roots.json`, `recent.json`, `theme.json` and `migrations.json` in userData (`electron/main.js`, `electron/legacy-import.js`); the old `localStorage` keys `clonebio.*` are read once by the one-time import and then left alone; recovery drafts under `recovery/` and the visible `Documents/CloneBio/Drafts` folder (`electron/drafts-host.js`) | Inspect a profile after a run |
| Library is the user's own `.gb`/`.gbk` files in folders (after spec 01) | The `store` layer (pure, spec 03) over host-layer file access (Node `fs` only in `electron/`); no sequence database | Spec 01 tests; layer test (spec 03 R2) |
| Licence and notices shown in the app | `scripts/gen-license.js` builds `app/js/data/license.js` from `RESPONSIBILITIES.md` then `LICENSE` | Run the generator and compare |
| Other formats are read, never written | `app/js/core/formats.js` header: reads GenBank, EMBL, GFF3, FASTA, plain text and the legacy binary `.dna`; writes only open formats | `formats` tests |
| Gel and cell pictures not in the session | `app.js:307-309` | Reading the code |
| No data to the author | Absence of any request to a project-operated host | Network table |
| Not signed (Windows), ad-hoc signature only (Mac) | `package.json` `win.signExecutable:false`, `mac.identity:null`; `scripts/adhoc-sign.js` | Build config |

### 11.3 IPC surface (for the statement's accuracy and for review)

All handlers live in `electron/main.js` and are exposed through `electron/preload.js` as `window.cloneBioHost` (the only bridge; `contextIsolation: true`).

| Channel | Preload name | What it can touch | Guard |
|---|---|---|---|
| `file:open` | `openFiles` | Reads files chosen in a native Open dialog (up to 200 MB each) | Dialog; size cap `main.js:10` |
| `folder:choose`, `folder:refresh`, `folder:read` | `chooseFolder`, `refreshFolder`, `readFromFolder` | Lists sequence files under a chosen folder (depth 4, 5,000 entries); reads a file only if its real path is inside a chosen folder | `folderRoots` and `realpath` check `main.js:394-405` |
| `file:save` | `saveText` | Writes text to a Save-dialog path, or to a path opened/approved this session when the format is one CloneBio writes | `approvedSavePaths`, `openedPaths` `main.js:425-452` |
| `image:choose`, `image:write` | `chooseImage`, `writeImage` | Writes image bytes to a Save-dialog path or an image file opened this session | `approvedImagePaths`, `openedPaths` |
| `file:save-binary` | `saveBinary` | Writes bytes to a Save-dialog path, extension from a fixed list | Dialog; ext allow-list `main.js:485` |
| `bam:choose`, `bam:open`, `bam:analyze` | `bamChoose`, `bamOpen`, `bamAnalyze` | Reads a `.bam` file in a worker thread. `bam:open` accepts a path from the page (a dropped file) if it ends in `.bam` and is a regular file, without a dialog | Extension and `isFile` check `main.js:355-358`; this is the one handler where a compromised page could read an arbitrary `.bam` file path (low impact; record) |
| `blast:run`, `blast:cancel`, `blast:progress` | `blastRun`, `blastCancel`, `onBlastProgress` | Network request to NCBI (table row 5) | Fixed host, program and database allow-lists, pacing `blast.js` |
| `update:check`, `update:install`, `update:open` | `checkForUpdates`, `installUpdate`, `openUpdatePage` | Network to GitHub; on install, writes to the temp folder and replaces the app | URL prefix checks; installs fetch their own data, not from the page |
| `app:info`, `theme:set`, `app:ready` | `info`, `setTheme`, `ready` | Version and platform; writes `theme.json`; startup handshake | Validated enumeration for theme |
| `menu`, `files:opened` | `onMenu`, `onFilesOpened` | Main to page messages | none needed |
| (Electron API) `shell.openExternal` | via window-open handler | Opens `https://` URLs in the browser | `main.js:106`, `119` |

Items to fix or record as follow-ups from this review (not blocking the statement): restrict `shell.openExternal` from the window-open handler to an allow-list of hosts (today any `https` address); consider requiring a dialog for `bam:open` or verifying the path was produced by a drop event; check `will-navigate` also covers pop-up windows created via `did-create-window` (it does, `main.js:120`).

---

## 12. Rollout: small shippable steps

Each step is independently mergeable, has its own tests, and leaves the app working. Steps 1 to 8 are the optional manifest (G1); the owner has not decided, and it costs no money. Steps 9 to 14 do not depend on it.

1. **Write the runbooks and key registry** (documents only): key roles, generation, rotation, compromise, recovery (sections 5.3-5.6), plus the statement checklist. No code.
2. **Verification module and tests** (`electron/updateverify.js`, `electron/trust.js` with *test* keys only, `test/updateverify.test.js`): the pure functions and tests T1-T27, not wired into the app.
3. **Manifest tooling** (`scripts/make-manifest.js`, `scripts/sign-manifest.js`, `scripts/verify-release.js`): generate and sign a manifest from `dist/` in a local dry run; run `verify-release` on it.
4. **Generate real keys offline and rehearse the recovery release** (section 5.6 with test keys); replace the test keys in `trust.js` with the real public keys; record them in the registry. (Owner action.)
5. **CI: publish drafts with a draft manifest and an SBOM placeholder**, owner signs offline, owner publishes. Releases from this point carry `update-manifest.json` and `.sig`. Old clients ignore the extra files.
6. **Mac path wiring** (section 6.2) and tests T28-T29; ship as the first release whose Mac updater requires the manifest. Keep the previous behaviour reachable as the "Open page" fallback.
7. **Windows path wiring** (section 6.3) and tests T30-T32.
8. **Raise the floor policy**: the next release's manifest sets `minVersion` to the first release that verifies manifests (so a client that has verified one never accepts an unverified path).
9. **Network-surface test and CSP/webPreferences tests**: static tests that fail if a new `fetch(`, `https.request`, `net.request` or `electron-updater` call site, or a weakened `webPreferences` or CSP, appears without updating the table in section 2.2 (a source-scan test with an allow-list of the known files and lines).
10. **Licence inventory and audit script** (`licences/inventory.json` with a `kind` field, `scripts/licence-audit.js`), wired into `npm test` and the build, fixing G3-1 to G3-4 (documents plus the vendored licence file). Spec 03 step 7 uses the same file.
11. **Generated notices** (`THIRD-PARTY-NOTICES.txt`, generated `NOTICE.md`, in-app tab) and **SBOM** attached to releases, hash added to the manifest.
12. **Publish `SECURITY-AND-PRIVACY.md`**, update the README privacy section and About window to the pasted text (with the manifest wording once steps 6 and 7 have shipped, if the manifest is adopted).
13. **Licence follow-ups** (section 10.5): regenerate the installer images, update docs, plan pages and the user guide, check the README "free" wording, add the trademark note.
14. **First-run help**: keep README and release-notes first-run steps and the SHA-256 instructions current; add the managed-computer line (section 8).

Steps 1-3 and 10 can run in parallel (steps 1-3 only if G1 is adopted). The statement (12) can ship earlier in its "before G1" wording, which is accurate today.

---

## 13. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Owner loses the `root` key | Cannot rotate in-band; recovery release needed | Two backups, annual restore test, runbook 5.6 |
| Signing key held on a networked laptop that is compromised | Attacker can sign | Keep keys as encrypted files on an offline machine; keep `root` air-gapped |
| CI signing chosen for convenience | G1 does not defend against a stolen account | Record the trade-off; protected environment with required reviewer |
| A bug in the verifier blocks all updates | Users stuck on an old version | Staged rollout: first release ships the verifier but keeps manual fallback; always show the releases page link; test on a throwaway fork |
| Over-aggressive `minVersion` or `serial` jump (including a compromised-key lockout in 5.5) | Clients refuse legitimate manifests | `serialFloor` in the key-set statement, runbook, never set `minVersion` above a published, verified release |
| Expiry reached because no release for 180 days | Update bar says "expired" for a healthy project | Owner re-signs the manifest on a schedule (a re-issue with a new `issuedAt` and serial for an unchanged release; scripted); choose a lifetime that matches release cadence |
| Local clock wrong | False "expired" or "stale" | Friendly informational message; do not treat as an attack |
| electron-updater behaviour changes between versions (for example `autoInstallOnAppQuit`, cache reuse) | Windows wrapper silently loses a check | Tests T30-T32 and a pinned dependency version; re-run on every electron-updater upgrade |
| GitHub rate limiting or API change | Update check fails | Messages exist; the manifest fetch uses `releases/download` URLs, not the API |
| REBASE terms prohibit redistribution of the extracted data | Must remove or replace the enzyme data | Confirm now (L7); keep the generator script and the option to fetch data at build time on the user's side |
| Gatekeeper and SmartScreen warnings stay (no signing) | Some users give up; locked-down computers block the app | Clear README and release-note steps, checksums, section 8 |
| `.dna` reading draws an objection from the other format owner | Pressure to remove the reader | Read-only, isolated reader; can be removed quickly (section 10.6) |
| Notices page read as binding terms | Over-reliance | It says the licence governs; section 10.4 |
| Statement drifts from the code | Overclaim | Step 9 source-scan test and the claim table 11.2, reviewed at every release |
| Manifest forbids installs for users who build from source or run unpackaged | None: canInstall already requires a packaged app (`main.js:276`, `279`) | n/a |

---

## 14. Open questions for the owner (recommended answers)

Resolved and removed: the code-signing decision (no signing), the licence (Apache-2.0), the contributor certificate, the lawyer review of the old licence, the commercial licence route, signing programmes, the hardware token, and the question of past contributors (history rewritten).

| # | Question | Recommended answer |
|---|---|---|
| Q1 | Adopt the free project-signed update manifest (G1) at all? Not decided; costs no money, but adds a release routine and a key to look after. | Yes if releases will be frequent or the project gains many users; otherwise keep SHA-256 checksums only. |
| Q2 | If adopted: offline signing or CI signing of the manifest? | Offline signing by the owner, with draft releases from CI (section 5.2). |
| Q3 | How long is a manifest valid? | 180 days, and a scripted re-issue when no release has happened for 120 days. |
| Q4 | Channel names? | `beta` now (all releases are pre-releases), `stable` from 1.0, with a transition release signed for both. |
| Q5 | Pin a spare release key and a root key from the first signed release? | Yes; both (free software keys). |
| Q6 | Who holds the sealed copy of the root passphrase, and where is the out-of-band public record of key ids and installer hashes published for recovery (an institutional page or a signed git tag)? | A trusted second person for the passphrase; both the repository and an institutional web page for the record. |
| Q7 | Should the Windows manual fallback show the SHA-256 on the update bar (U14)? | Yes. |
| Q8 | Contact address and response time for security reports | A dedicated address (not personal); acknowledgement within 7 days. |
| Q9 | Should `shell.openExternal` of arbitrary https links be restricted to an allow-list? | Yes, to `github.com`, `ncbi.nlm.nih.gov`, and the project's documentation hosts; a prompt for anything else. |
| Q10 | Should the BLAST confirmation dialog be made explicit (a separate confirm step) rather than the button text only? | Yes; the statement then points at the dialog. |
| Q11 | Add a one-sentence trademark note about the CloneBio name (section 10.5)? | Yes; do not register the name for now. |

## 15. Definition of done

1. (Only if the manifest is adopted.) A release created by the workflow carries `update-manifest.json` and `update-manifest.json.sig`, signed offline, and `scripts/verify-release.js` passes on it in CI.
2. (Only if the manifest is adopted.) With a real signed release, a Mac copy and an installed Windows copy each update successfully through the app; each refuses (with the section 4.5 message) every case T2-T24 in a manual run on throwaway test builds.
3. `npm test` includes all tests in section 7 and passes on macOS and Windows runners (Mac helper tests macOS only); the existing update tests still pass.
4. (Only if the manifest is adopted.) `autoInstallOnAppQuit` is false on Windows and the downloaded installer is hashed before `quitAndInstall`.
5. (Only if the manifest is adopted.) Key roles, backups and the recovery runbook exist and the recovery rehearsal was completed and timed.
6. `licences/inventory.json` (with `kind`), `scripts/licence-audit.js`, `THIRD-PARTY-NOTICES.txt`, generated `NOTICE.md` and a CycloneDX SBOM exist; every shipped licence is recorded as Apache-2.0 compatible; CI fails on a package with no recorded licence (demonstrated by a deliberately failing test branch); the shipped installers contain the notices (verified by listing a built dmg and exe).
7. G3-1 to G3-4 are closed or have a dated owner decision; the Apache-2.0 text for the decoder is in `app/js/vendor/LICENSES.txt`.
8. The licence follow-ups in section 10.5 are done: the installer images no longer say "Free for academic and personal use" (checked by viewing the regenerated images), docs and the user guide have no non-commercial wording, and the trademark note is in place.
9. `SECURITY-AND-PRIVACY.md`, the README privacy paragraph and the About window contain the section 11 text, with the wording for the chosen update protection, and every row of 11.2 has been ticked against the code at release time; the source-scan test (step 9) passes.
10. The first-run instructions and SHA-256 steps in the README and release notes match the current operating-system wording.

---

## 16. Effort estimate

S: under one day. M: one to three days. L: more than three days. (Owner-action items in italics.)

| Step | Description | Size |
|---|---|---|
| 1 | Runbooks, key registry, statement checklist | S |
| 2 | Verification module, pinned-key module, tests T1-T27 | M |
| 3 | Manifest, signer and release-verifier scripts | M |
| 4 | *Generate keys offline, rehearse recovery* | S |
| 5 | CI draft releases, draft manifest, publish workflow | M |
| 6 | Mac wiring and helper changes, tests T28-T29 | M |
| 7 | Windows wiring and wrapper tests T30-T32 | M |
| 8 | Raise the floor policy | S |
| 9 | Network-surface and webPreferences/CSP scan tests | S |
| 10 | Licence inventory and audit script (fixing G3-1 to G3-4) | M |
| 11 | Generated notices, in-app tab, SBOM generator and release attachment | M |
| 12 | Statement, README and About text | S |
| 13 | Licence follow-ups (images, docs, README wording, trademark note) | S |
| 14 | First-run help and checksum instructions kept current | S |

Total for the optional update-security core (steps 2-8): roughly L overall (about a week of focused work); the audit, notices, statement and licence follow-ups (steps 9-14): roughly M.