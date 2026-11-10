# Wave 0 / Spec 05: Update security, signing decision, licence audit and governance

Items: G1 (project-signed update manifest), G2 (code-signing decision record), G3 (SBOM and licence audit), G4 (licence clarification and contributor sign-off), G6 (security and privacy statement).

Status: draft for the owner. Nothing in this document changes code. Every price, eligibility rule and third-party policy is marked "to verify" and must be checked against the provider's current published terms before any decision relies on it. Nothing here is legal advice; sections 10 and 14 are written so the owner can hand them to a lawyer.

Snapshot basis: repository at version 0.2.0, Electron ^44.9.2, electron-builder ^26.15.3, electron-updater ^6.8.11 (installed 6.8.11), Node 20 in the local shell, Node 22 in CI.

---

## 1. Goal and non-goals

### 1.1 Goal

Make a CloneBio update installable only if it was authorised by the CloneBio project, not merely by "someone who can write to the GitHub release". Concretely:

1. A pinned Ed25519 public key in the app verifies a signed manifest (version, files, sizes, SHA-256, minimum acceptable version, channel, expiry) before any downloaded installer is installed, on both the Mac disk-image swap path and the Windows installed path.
2. Rollback, replay, truncation, wrong-hash and wrong-channel attacks are rejected, and each rejection is tested.
3. Keys have a documented generation, backup, rotation and recovery procedure, including a "recovery release" runbook for when a key is lost or exposed.
4. The owner has a written code-signing decision record that does not depend on the unverified facts it lists.
5. The dependency tree, bundled data and vendored code have a recorded licence each, an SBOM is produced per release, and CI fails when a dependency has no recorded licence. `NOTICE.md` stops being hand-maintained for third-party components.
6. The licence's ambiguities are listed, a plain-English FAQ draft exists for a lawyer, and a per-commit contributor certificate is designed.
7. A one-page security and privacy statement exists whose every sentence is traceable to code.

### 1.2 Non-goals

- Not buying certificates or enrolling in any programme (that is the owner's decision, section 8).
- Not replacing electron-updater on Windows in the first iteration (section 6.3 wraps it).
- Not building an update server, accounts, telemetry, or staged rollouts.
- Not changing the licence text (section 10 only analyses it).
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
- G3-5. `argparse` (PSF licence) and the other 15 runtime packages need their notices carried in a generated third-party notices file; today `NOTICE.md` lists only names and SPDX ids for four components.
- G3-6. `NOTICE.md` is hand-edited and drifts (it lists four "software components"; the shipped tree has 16 production packages plus Electron).

---

## 3. Requirements

Numbering: U = update security, K = keys, S = signing record, L = licence audit, C = contributions, P = privacy statement.

### 3.1 Update security (G1)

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

### 3.2 Keys (G1)

- **K1 (MUST)** The root private key is generated on an offline machine, stored on at least two offline media in separate places, and used only for key-set statements and recovery releases.
- **K2 (MUST)** The release private key is either held offline by the owner (preferred) or held as a CI secret scoped to a protected environment (section 5.2). It is never committed, never in logs, never in artefacts.
- **K3 (MUST)** A key-set statement signed by the root key can add keys, revoke key ids, and carries its own serial; the client persists the highest accepted serial.
- **K4 (MUST)** The runbooks in section 5 (rotation, compromise, recovery) are checked in as `docs/runbooks/` text and rehearsed once before the first signed release ships.

### 3.3 Signing record (G2)

- **S1 (MUST)** A decision record exists with options, criteria, a recommendation and a list of facts to verify first (section 8), with no prices or eligibility stated as fact.

### 3.4 Licences (G3)

- **L1 (MUST)** Every npm package in the production closure, every vendored file, and every bundled data set has a recorded SPDX identifier (or an explicit `LicenseRef-` id with the text stored) in a machine-readable inventory.
- **L2 (MUST)** CI fails when a lock-file package has no licence, an `UNLICENSED` licence, or a licence not in the allow-list, unless a named exception with a reason exists.
- **L3 (MUST)** CI fails when a file is added under `app/js/vendor/` or `app/js/data/` without an inventory entry, or when a vendored file's SHA-256 no longer matches the inventory.
- **L4 (MUST)** A CycloneDX SBOM is generated for each release, includes Electron, Chromium and Node as components, and is attached to the release.
- **L5 (MUST)** `THIRD-PARTY-NOTICES.txt` is generated from the inventory and the installed packages' licence files, shipped in the installer (`build.files`), and reachable from the app's licence view. `NOTICE.md` keeps only author-written text (data provenance, methods) and is assembled from a source file.
- **L6 (SHOULD)** The Apache-2.0 text and any upstream notice for the pdf.js-derived decoder are added to the vendored licence file.
- **L7 (MUST)** REBASE's terms are confirmed in writing (link plus date) and recorded in the inventory before the repository or the data is published beyond the current audience.

### 3.5 Contributions (G4)

- **C1 (MUST)** A contributor certificate exists, is short, and is agreed per commit by a `Signed-off-by:` line.
- **C2 (MUST)** The certificate grants the Author a perpetual, irrevocable, non-exclusive licence (including to relicense), and does not transfer ownership.
- **C3 (SHOULD)** CI checks every commit in a pull request for a sign-off line.

### 3.6 Statement (G6)

- **P1 (MUST)** The statement in section 11 is published in the repository (`SECURITY-AND-PRIVACY.md`), in the README privacy section, and in the About window, and each claim has a test or code reference recorded in a checklist.
- **P2 (MUST)** A test fails if a new network call site is added without updating the table in section 2.2 (section 12, step 9).

---

## 4. Manifest format, verification and failure behaviour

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
| `issuedAt`, `expiresAt` | UTC, `YYYY-MM-DDTHH:MM:SSZ`. Default lifetime 180 days (owner decision, question Q6). Expiry limits a "freeze" attack where an attacker keeps serving an old, validly signed manifest that hides a security fix. |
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

**Recommendation.** Offline signing of the manifest with the `release` key, using a hardware token or an encrypted key file on an offline machine. The flow: CI builds, uploads the artefacts and an **unsigned** `update-manifest.json` draft (computed by CI from the built files); the owner downloads the draft, checks the hashes against the build log or the build attestation, signs it offline (`sign-manifest` script: reads the draft, writes the `.sig`), uploads the two files to the draft release, then publishes. Releases are created as **drafts** by CI and published by the owner (the `gh release create --draft` path), so no release is visible to clients before it is signed. A client rejects a release with no signed manifest (U2), so an unsigned or attacker-published release does not install.

**CI-signing fallback (if the owner prefers automation).** Store the `release` private key as an environment secret on a GitHub Environment named `release-signing` with required reviewers (the owner) and deployment restricted to tags matching `v*`. Run signing as its own job, with `permissions: contents: read`, no third-party actions, a pinned commit of any action used, and signing only a manifest produced by the earlier job. Never print the key; write it to a `tmpfs` file with mode 0600; shred it afterwards. Consequence: a stolen owner session can still trigger a release, so the manifest's protection against the "stolen GitHub account" case is lost, and section 13 must record that. The `root` key never goes to CI in either variant.

### 5.3 Generation, storage and backup

Generation (offline, air-gapped if practicable, on the owner's machine with networking disabled):
1. Generate with Node (`crypto.generateKeyPairSync('ed25519')`, as verified in the scratch experiment: SPKI DER is 44 bytes, raw key is the last 32; signatures are 64 bytes) or with any tool that outputs RFC 8032 keys.
2. Export the private key as PKCS#8 PEM, encrypt with a long passphrase (for example an age or openssl-encrypted file; tool choice is to be recorded in the runbook), and record the public key base64 and `keyId`.
3. Generate three keys: `root`, `release-a`, `release-b`.
4. Do a signing round trip with a throwaway manifest before pinning.

Storage:
- `root`: two encrypted copies on separate USB drives kept in two physically separate places; passphrase kept separately (a password manager entry the owner can recover, plus a sealed paper copy with a trusted second person or lawyer: question Q7).
- `release-a`: one encrypted copy on the signing machine or token, one backup copy with the root backups.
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
4. **Publish** the installers and the manifest signed with the new `release` key, on the release page, together with a plain text `RECOVERY.txt` giving the new `root` key id and the SHA-256 of each installer, **also** published somewhere the attacker cannot edit (the owner's institutional web page or a signed git tag, to be decided: question Q7).
5. **Transition for old clients.** Old clients (trusting the old keys) cannot verify the new signature. Two options, owner's choice: (a) leave them on the old version with the banner and a manual download, or (b) if the old `release` key is intact and only `root` is in doubt, sign a final bridging manifest with the old `release` key that offers the recovery release; the old client installs it because it verifies under the old trust, and the new build brings the new trust. Option (b) is only safe when the old `release` key is known to be uncompromised.
6. **Raise the floor.** In the recovery manifest, set `minVersion` to the recovery release so the new clients refuse older builds, and set `serial` to above any serial the old key issued.
7. **Retire.** Mark the old keys revoked in `key-registry.md`; destroy their backups if they were exposed.
8. **Review.** Write a short post-incident note (what happened, how many versions were affected, what changed).

Rehearsal: before the first signed release, perform steps 2 to 4 with test keys in a throwaway fork, and record the elapsed time.

---

## 6. Integration plan (named places, not edited)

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

The installed copy cannot verify an Authenticode publisher while the build is unsigned. If the owner later signs Windows builds (section 8), `win.publisherName` is set in `package.json` and electron-updater will check it in addition to the manifest; the manifest remains the project's own, certificate-independent guarantee.

### 6.4 The release workflow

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

## 8. Signing decision record (G2)

Status: decision pending the owner; recommendation below. Authoritative figures, eligibility and policy for every row must be taken from the provider's current published pages. No claim here is a statement of current fact unless it is a property of the code.

### 8.1 What signing would change

| Aspect | Today (unsigned Windows, ad-hoc Mac) | Effect of platform code signing |
|---|---|---|
| Mac first run | "could not verify ... free of malware", the person uses Open Anyway (README line 11) | With a Developer ID certificate and notarisation (to verify current requirements) the warning is normally absent |
| Windows first run | Reputation-based warning, "More info, Run anyway" (`build.yml:69`) | A valid certificate identifies the publisher; the reputation warning can persist for a time with some certificate types (to verify) |
| Mac silent update | Not possible with the standard framework (needs a signed app); CloneBio's own dmg-swap exists because of this | With signing, the standard in-place updater (electron-updater's Mac updater) becomes possible, but it expects a zip target and a signed app (to verify); the dmg-swap can remain |
| Windows silent update | Works unsigned (installed copies), with no publisher check | A publisher check can be enabled (`win.publisherName`) |
| Tamper evidence for users | SHA-256 file and (in future) the project manifest | Adds OS-level trust, independent of the project key |

Signing does **not** replace the manifest (G1): the manifest protects the update channel with a key the project fully controls; platform signing proves the identity of the publisher to the operating system. They address different failures.

### 8.2 Options

| ID | Option | Platform | What is needed | Cost (all "to verify") | Effect | Main drawback |
|---|---|---|---|---|---|---|
| M0 | Stay ad-hoc signed | Mac | Nothing | None | Status quo, README steps | Warning stays; no standard silent updater |
| M1 | Apple Developer Program, Developer ID certificate, hardened runtime, notarisation | Mac | Programme enrolment (individual or organisation), certificate, `hardenedRuntime: true` and entitlements in the build, a notarisation step (currently `package.json` has `hardenedRuntime: false`, `identity: null`; `scripts/adhoc-sign.js` is the ad-hoc step), CI secrets or local signing | Annual programme fee: to verify (range to confirm) | Removes the standard warning; enables standard updater; notarisation needs an Apple account credential or key in CI | Cost; Apple account bound to a person or an entity; hardened runtime may need entitlements for Electron |
| W0 | Stay unsigned | Windows | Nothing | None | Status quo | Warning stays; the reputation never attaches to a publisher |
| W1 | Standard code-signing certificate from a commercial authority (individual or organisation validation) | Windows | Identity validation, hardware-backed private key (industry rules require key protection on hardware or a cloud HSM; to verify), signing in CI via a cloud signing service or a token on the owner's machine | Annual cost: to verify (range to confirm, varies by validation type and authority) | Publisher identity shown; reputation builds with use; "extended validation" types may get more favourable reputation (to verify) | Recurring cost, hardware or cloud service; individual validation availability depends on the authority and country (to verify) |
| W2 | Platform vendor's managed signing service | Windows | Account with the vendor; identity validation | Monthly fee: to verify | Short-lived certificates, no token to manage, CI-friendly | Eligibility by country and by organisation versus individual: to verify for Australia; service terms to verify |
| W3 | Free signing programme for open-source projects | Windows | Project meets the programme's conditions | Free, but conditions to verify | Would remove cost | These programmes commonly require an OSI-approved open-source licence and a public repository (to verify). CloneBio's licence forbids commercial use, so it is **not** open source under the OSI definition, and it very likely does not qualify. Applying would require either a licence change or an explicit exception (to verify with the programme). |
| W4 | Store distribution (Microsoft Store, Mac App Store) | Both | Developer accounts, packaging (MSIX, sandboxed Mac build), review | Fees: to verify | Store signs and updates; no warnings | Large engineering change; sandbox limits (file access, helper scripts); review rules; out of scope for Wave 0 |

Individual-developer eligibility by country: the owner is in Australia (app id `au.clonebio.app`, licence governed by Western Australia). For each of M1, W1, W2, W3 the following are all "to verify": whether an individual (sole trader) may enrol or be validated, whether an ABN or business registration is required, whether validation documents from Australia are accepted, and whether the programme is open to Australian residents.

### 8.3 Criteria

1. Reduces user friction for scientists (first-run warnings, silent update).
2. Total cost over three years for an unfunded free project.
3. Eligibility for an individual in Australia.
4. Compatibility with the non-commercial licence.
5. Operational burden (hardware tokens, CI secrets, annual renewals).
6. Security (key custody; does not weaken G1).
7. Reversibility.

### 8.4 Recommendation

1. **Ship G1 first, independent of any certificate.** It delivers update authenticity at no recurring cost.
2. **Mac:** apply for the Apple Developer Program only if the owner is willing to pay the annual fee; it is the single change that most reduces Mac first-run friction, and an individual enrolment is normally possible (to verify for Australia). Until then, M0 plus the README steps.
3. **Windows:** do not pursue W3 unless the programme explicitly accepts a non-OSI licence (get it in writing). Evaluate W2 first (no hardware to manage; eligibility for Australia to verify), then W1 with a cloud signing service. Defer W4.
4. **Decision gate:** revisit when there are, say, 500 active users or a recurring support burden from first-run warnings (a threshold the owner sets).

### 8.5 What to verify first (in this order)

1. Each programme's current licence condition (does a "non-commercial" source-available licence qualify?).
2. Whether an Australian individual can enrol or be validated, and what documents or business registration they need.
3. Current annual or monthly costs and renewal terms.
4. The vendor's requirements for storing signing keys (hardware or cloud) and whether they work from GitHub-hosted runners.
5. Whether the cheapest option removes the *first-run warning* or only shows a publisher name.
6. Whether Apple's notarisation tooling currently accepts the electron-builder output without a custom entitlements file.

---

## 9. Dependency and licence audit, SBOM and notices (G3)

### 9.1 Results

Section 2.3 is the audit table. In summary:
- No copyleft, no missing licence field, no `UNLICENSED` package anywhere in the lock file.
- Every shipped npm package is permissive (MIT, ISC, BlueOak-1.0.0, Python-2.0/PSF). BlueOak-1.0.0 and PSF are permissive but unusual: a licence allow-list must name them.
- Nothing incompatible with the CloneBio licence was found. The licences of the third-party components are permissive and allow redistribution inside a non-commercial product, provided their notices travel with the installer (MIT, ISC, BSD, PSF, zlib require it; Apache-2.0 additionally requires the licence text and a statement of changes).
- The CloneBio licence's clause 2.3 and 3.1 restrict only CloneBio's own code; its clause 9.2 correctly leaves third-party licences untouched, but nothing yet ships their texts (gap G3-5).

### 9.2 Gaps and required fixes

| ID | Gap | Fix |
|---|---|---|
| G3-1 | `lazy-val@1.0.5` has no licence file; only the `package.json` says MIT | Record an exception in the inventory with the package's repository URL, and include the SPDX MIT text with the package name in the generated notices. (The author's declared licence in `package.json` is the evidence.) |
| G3-2 | Electron and Chromium notices not confirmed in installers; Electron is a dev dependency so production SBOMs omit it | Inspect a built dmg and exe for `LICENSE` and `LICENSES.chromium.html`; add Electron, Chromium and Node as explicit SBOM components; ship the Chromium licence page (copy it into `THIRD-PARTY-NOTICES` or keep the file) |
| G3-3 | pdf.js-derived JPEG decoder inside UTIF.js: Apache-2.0 text and upstream notice not reproduced | Add the Apache-2.0 text and the upstream copyright line to `app/js/vendor/LICENSES.txt`; confirm by diffing the decoder block against the upstream source (to verify) |
| G3-4 | REBASE terms unconfirmed | Obtain the current terms from the database's site and record URL and date; if redistribution of the extracted data requires permission, ask for it in writing |
| G3-5 | `NOTICE.md` names four components, not the shipped tree | Generated notices (9.6) |
| G3-6 | Codon usage database terms not recorded | Record the current terms and date (to verify) |
| G3-7 | UniProt CC BY 4.0 | Ensure attribution includes the licence name and link; confirm the data shipped is unchanged apart from format (to verify) |
| G3-8 | `MPL-2.0` (resvg) is dev only | Keep it out of the installer; the check in 9.5 asserts it is not in the built asar |

### 9.3 SBOM design

- **Format:** CycloneDX 1.6 JSON (an OWASP/Ecma standard), one file per release, named `CloneBio-<version>.cdx.json`. SPDX 2.3 JSON is a conversion target if a recipient asks. CycloneDX is chosen because it represents `library`, `framework`, `application` and `data` components, licence expressions, hashes and dependency relationships in one file, and has a published JSON schema usable in CI.
- **Contents:** 
  - The application component (`CloneBio`, version, licence `LicenseRef-CloneBio-Non-Commercial` with the text attached).
  - Platform components: Electron (exact version from the lock file), Chromium and Node (versions from the Electron release; to be read from `process.versions` in a build script), the installer helpers (NSIS stub, `elevate.exe`) once their licences are confirmed.
  - Every npm package in the production closure with `purl` (`pkg:npm/...@version`), SPDX licence, and SHA-512 integrity from the lock file.
  - Vendored files as `library` components with the SHA-256 of the file.
  - Data sets as `data` components with source URL, version (for example REBASE 610), terms text and retrieval date.
  - Dev-only packages in a second SBOM file (`CloneBio-<version>.dev.cdx.json`) or marked with `scope: excluded`, so the release SBOM states what ships.
- **Generation:** a small repository script reads `package-lock.json`, the production closure (`npm ls --omit=dev --all --json`), and `licences/inventory.json`; it writes the SBOM. Writing it in-house avoids a new dependency in the supply chain; an off-the-shelf CycloneDX generator is an acceptable alternative (its own licence to verify before adoption).
- **Hash of the SBOM** goes into the signed manifest (`sbom` field, 4.3).

### 9.4 Inventory file

`licences/inventory.json` (new), hand-curated for non-npm items and exceptions, machine-checked:

```json
{
  "policy": { "allow": ["MIT","ISC","BSD-2-Clause","BSD-3-Clause","Apache-2.0","0BSD","BlueOak-1.0.0","Python-2.0","CC0-1.0","MPL-2.0 (dev only)"] },
  "exceptions": [
    { "package": "lazy-val@1.0.5", "licence": "MIT", "reason": "package.json declares MIT; no licence file shipped", "evidence": "<repo URL>" }
  ],
  "vendored": [
    { "path": "app/js/vendor/UTIF.js", "sha256": "...", "licence": "MIT", "origin": "https://github.com/photopea/UTIF.js", "version": "..." }
  ],
  "data": [
    { "path": "app/js/data/enzymes.js", "source": "REBASE 610", "terms": "...", "termsUrl": "...", "termsChecked": "YYYY-MM-DD" }
  ]
}
```

### 9.5 CI check (fails on a missing licence)

New `scripts/licence-audit.js`, run in `npm test` and in the build workflow before packaging:
1. Read `package-lock.json`. For every package: take `license`; if absent, fall back to the installed `node_modules/<pkg>/package.json`; if still absent, fail. `UNLICENSED`, `SEE LICENSE IN ...` and unknown ids fail unless an `exceptions` entry names the exact `name@version`.
2. Split the lock into production closure (`dev` flag false) and dev. The licence must satisfy `policy.allow` for production packages (an `OR` expression passes if any alternative is allowed). Dev packages may use the allow-list plus an explicit `devAllow` list (for example MPL-2.0, WTFPL).
3. Fail if any production package has no licence **text** file in `node_modules` and no exception that supplies text (catches the `lazy-val` case; the exception route is the documented fix).
4. Fail if a file exists under `app/js/vendor/` or `app/js/data/` that is not in `inventory.json`, or if a vendored file's SHA-256 differs.
5. Fail if a package from the dev-only set appears in the built `app.asar` listing (run after `electron-builder`, using the asar list; closes G3-8).
6. Validate the generated SBOM against the CycloneDX JSON schema.
7. Regenerate `THIRD-PARTY-NOTICES.txt` and `NOTICE.md` into a temporary location and fail if they differ from the committed copies (so the committed files are always current). The same pattern as `scripts/gen-license.js`.
8. Output a table to the job summary.

Run on every pull request and on tags. A lock-file change with a new, unlisted licence therefore fails the build until someone records it.

### 9.6 Generated notices

- `THIRD-PARTY-NOTICES.txt` (generated): header, then for each shipped component: name, version, SPDX id, copyright line extracted from its licence file, and the full licence text (deduplicated: a licence text is printed once with the list of components that use it, where the copyright line is identical; texts with differing copyright lines are printed separately). Includes the Apache-2.0 block and the Chromium licence references.
- `NOTICE.md` (generated): assembled from `licences/notice-source.md` (author-written provenance and methods text, the current "Data", "Methods", "Cell Counter", "Gel Image Editor", "Ladders" sections), plus a generated "Software components" table. The author-written source is the only hand-edited file; third-party component rows are never typed by hand.
- `build.files` in `package.json` gains `THIRD-PARTY-NOTICES.txt` and `licences/**` (the file list already includes `LICENSE` and `NOTICE.md`).
- The in-app licence view (`app/js/data/license.js`, generated by `scripts/gen-license.js`) gets a "Third-party notices" tab built the same way, so the notices are visible without opening files.

### 9.7 Compatibility conclusions

Permissive dependencies combine with a proprietary, non-commercial licence without conflict. The binding obligations are notice-carrying (all) and licence-text inclusion (Apache-2.0). The data sets are the real exposure: REBASE terms, the codon database terms, and CC BY attribution. The licence's own definition of "Software" includes data files (LICENSE 1.1), while clause 9.2 and `NOTICE.md` say third-party data keeps its own terms; the generated notices should state per data set which regime applies.

---

## 10. Licence analysis (G4)

### 10.1 What the licence says (LICENSE version 1.6, README, CITATION.cff)

- Grant (2.1): free, non-exclusive, non-transferable, revocable, worldwide, for the person's "own lawful NON-COMMERCIAL scientific, educational, personal and research purposes only". Commercial licences by written request.
- Commercial Use (1.6): "primarily intended for, or directed toward, commercial advantage or monetary compensation", including (a) use "by or for a for-profit company or in the course of a commercial service", (b) selling, renting, licensing, hosting or charging for the Software, access to it, or services performed with it, (c) distributing it with a product or service that is sold, (d) using it "to develop, test or support a product or service that is sold". Academic, educational, personal and not-for-profit research use is stated not to be Commercial Use.
- Sharing (2.2) and forks: allowed free of charge for non-commercial use with the licence attached and every recipient bound. Modified Versions (3.2) must be labelled and must not imply the Author's endorsement.
- 2.4: any doubt is to be treated as commercial.
- 3.1(g): the Software or "any Result" must not be used for Commercial Use.
- 5.4: not for clinical, patient-care, regulatory, biosafety or biosecurity use.
- 9.1: users own their files and results. 9.3: citation required when publishing. 9.4: feedback gets a perpetual, irrevocable, royalty-free licence to the Author (feedback, not code contributions).
- 10: privacy text; two network exceptions (update check, BLAST).
- 12: revocable at any time; terminates on breach. 13.6: terms may change; continued use is acceptance. 13.1: Western Australian law. 1.2: "You" is an individual or a single organisation on whose behalf an individual accepts.
- Acceptance is by use, with no click: "no signature or click is required".
- README line 5 summarises it as free for non-commercial use, fork under the same terms, you own your files.
- `package.json` has `"license": "SEE LICENSE IN LICENSE"`; `CITATION.cff` has `license: "LicenseRef-CloneBio-Non-Commercial"`. The two identifiers are consistent in intent but are not an SPDX-listed licence.

### 10.2 Ambiguities (for the lawyer)

| # | Question | Where it arises | Why it is unclear |
|---|---|---|---|
| A1 | A university lab whose project is sponsored or co-funded by a company | 1.6 first limb ("by or for a for-profit company") versus the academic carve-out | "Primarily" in the opening phrase and the flat "by or for" wording point in different directions; no rule for industry-sponsored academic work |
| A2 | A core facility that charges internal or external users a fee | 1.6 "charging for ... services performed with it" | Cost recovery by a non-profit may or may not be "monetary compensation"; internal versus external users |
| A3 | A consultant or freelancer | 1.6 "in the course of a commercial service" | Clearly commercial for paid work; unclear for pro bono or for a consultant working for a university |
| A4 | A clinical or diagnostic laboratory (public, hospital-based, non-profit) | 5.4 excludes clinical use; 1.6 is silent on non-profit clinical | 5.4 separately forbids, but a research lab inside a hospital is a grey area |
| A5 | Teaching: a paid course, a commercial training provider, a university continuing-education course with fees | 1.6 "educational ... use is not Commercial Use" | Does a fee-charging provider count; is the education carve-out limited to non-profit bodies |
| A6 | Government agencies and publicly funded research institutes that license inventions | 1.6 "not-for-profit research" | Commercialisation of outputs; technology transfer offices |
| A7 | Results used later in a commercial product (a plasmid design that a company later uses; a published design reused by industry) | 3.1(g) "any Result" | Restricts downstream use of outputs while 9.1 says the user owns Results; the two sit in tension, and enforceability over outputs is doubtful |
| A8 | Start-ups, pre-revenue companies, student spin-outs | 1.6 first limb | "Use by a for-profit company" applies regardless of revenue |
| A9 | A researcher who is also a company employee or director, using the software at home on academic work | 1.2, 1.6 | Which "You" and which purpose governs |
| A10 | Open-source projects or other software that would include or link CloneBio code | 2.2, 2.3 "must not bundle with a product or service that is sold", licence compatibility with OSI licences | An OSI-approved project cannot include code under a field-of-use restriction; the licence itself is incompatible with most open licences |
| A11 | Contract formation by use ("browsewrap") and enforceability of the indemnity (7.1) and release (6.4) against consumers | Preamble, 6, 7, 8 | Formation, unfair-terms rules and the Australian Consumer Law interaction (8.1, 8.2) |
| A12 | The right to change terms by continued use (13.6) | 13.6 | Possible unfairness; version pinning for people who rely on an earlier version |
| A13 | Revocability at will (2.1, 12.1) versus a research project's reliance interest | 2.1, 12.1 | Practical effect on users; may deter institutional adoption |
| A14 | Who "You" is when a lab uses it: lab head, institution, each student | 1.2 | "Single organisation" with an individual accepting; institutional policy (13.8) |
| A15 | Data sets: 1.1 treats data as part of the Software; 9.2 and NOTICE say third-party terms govern | 1.1, 4.5, 9.2 | Which terms govern each data set when they conflict |
| A16 | Trademark: "CloneBio" name and logo (9.1, 3.2) | 3.2 | Whether registered; forks' use of the name |
| A17 | Circumventing "licence-acceptance mechanism" (3.1(f)) | 3.1(f) | The Software has no acceptance mechanism; the clause may be meaningless or unclear |
| A18 | Export of the Software outside Australia, sanctions (13.7) | 13.7 | Informational |

### 10.3 Draft plain-English FAQ (for the owner to give to a lawyer; not legal advice)

Each answer is the owner's *intended* reading, to be confirmed or corrected by the lawyer, then reconciled with the licence text.

1. **Can I use CloneBio in my university lab?** Yes for research and teaching in a university or other not-for-profit institution.
2. **My lab has an industry partner or industry funding. Can I still use it?** Intended: yes if the work is academic research whose purpose is knowledge, not product development for the partner; no if you use it to design, test or support something the company sells. If unsure, ask for permission (the licence says to treat doubt as commercial).
3. **Can a company use it, even for a quick check?** No, not without written permission. Contact the author.
4. **Can a university core facility use it?** Intended: yes for facility staff doing non-profit work; ask first if the facility charges outside companies.
5. **Can I use it for paid consulting?** No without written permission.
6. **Can a hospital or diagnostic lab use it?** Not for diagnosis, patient care or regulatory work (clause 5.4). A research lab in a hospital may use it for research.
7. **Can I teach a course with it?** Yes in a school, university or not-for-profit course. A course sold by a commercial trainer is commercial.
8. **Do I own my sequences and results?** Yes (clause 9.1), subject to third-party rights in the files you open.
9. **Can I publish figures made with it?** Yes, and please cite it (CITATION.cff).
10. **Can I fork it?** Yes, free of charge, non-commercially, with the licence attached, labelled as changed, and without implying the author endorsed it.
11. **Can I send a fix?** Yes, with a sign-off line (section 10.4). You keep your copyright and give the author a licence to include it.
12. **Does it send my data anywhere?** See the privacy statement (section 11).
13. **Can I put it on a lab server for others?** Only for your own non-commercial group; not as a service to others for a fee.
14. **Why isn't it "open source"?** Open-source licences, by definition, do not restrict who may use the software or for what. This licence restricts commercial use, so it is "source-available, free for non-commercial use".
15. **Can I get a commercial licence?** Ask the author in writing (clause 2.1).

### 10.4 Contributor sign-off design

Goal: a lightweight per-commit certificate that records that the contributor has the right to submit the change and agrees to the project's licence, without transferring ownership.

Mechanism:
- A `CONTRIBUTING.md` and a short **CloneBio Contribution Certificate** (version 1), modelled on the structure of a widely used developer certificate of origin but rewritten, because the common text assumes the project is open source ("appropriate open source license" language) and this project is not.
- A contributor agrees by adding `Signed-off-by: Name <email>` to every commit (`git commit -s`).
- CI check: a workflow step runs over the commits of a pull request and fails if any lacks a well-formed `Signed-off-by` matching the commit author; the contributor amends with `git rebase --signoff`.

Draft certificate text (for the lawyer):

> By adding a Signed-off-by line to a commit, I certify that:
> (a) the contribution is entirely my own work, or I have the right to submit it under the terms below;
> (b) if my employer or institution has rights in it, they have allowed me to submit it;
> (c) I keep my copyright in the contribution;
> (d) I grant the CloneBio author a perpetual, worldwide, irrevocable, non-exclusive, royalty-free licence to use, copy, modify, distribute and sublicense the contribution as part of CloneBio, under the CloneBio licence or any later version of it or any other licence the author chooses, including a commercial licence;
> (e) it does not include code or data from others unless I have said so in the pull request and it comes with a licence that permits this use;
> (f) I understand the contribution and the record of my sign-off are public and kept with the project.

This is a licence (non-exclusive), not a copyright assignment, which is the point: the owner can keep a single non-commercial licence now and relicense later, and the contributor retains rights. Consequences to confirm: (d) lets the author offer a commercial licence that includes contributions; some contributors will not want that, so state it up front.

### 10.5 Consequences of the current licence

**For signing programmes (G2):** free open-source signing programmes generally require an OSI-approved licence (to verify each); the current licence is not one. Paid signing options do not examine the licence. Store distribution may require the licence to be acceptable to the store or an end-user licence agreement shown at install (to verify).

**For packaging:** language and OS package managers (Homebrew casks, winget, Chocolatey, Flathub, a Linux distribution) differ on whether non-open freeware is accepted, whether the licence must be shown, and whether redistribution of binaries is allowed (all to verify). The licence permits redistribution only non-commercially with the licence attached (2.2), which a package repository generally satisfies but which an organisation mirroring it might not. A Linux distribution policy requiring free-software licences would exclude it.

**For contributions:** only "feedback" is licensed to the author (9.4). Source contributions have no inbound licence today, so the author may not have the right to include them in a relicensed or commercial edition. The design in 10.4 fixes this going forward; past contributions (if any beyond the owner's own commits; the `git log` shows 36 commits, authorship to confirm) need confirmation.

**For research use:** institutions may require legal review of licences with indemnity (clause 7) and release (clause 6.4) terms; some will refuse. This is an adoption risk, not a legal one, and a reason for the FAQ.

**For dependencies:** no conflict (section 9.7).

---

## 11. Security and privacy statement (G6): final wording

Paste as `SECURITY-AND-PRIVACY.md`, and paste the short version (the "In one paragraph" block) into the README privacy section and the About window. Each claim has a code cross-reference in the table that follows; the table is for maintainers and is not part of the pasted text.

### 11.1 Text to publish

> # CloneBio: security and privacy
>
> **In one paragraph.** CloneBio has no accounts and sends no usage data, crash reports or analytics. It talks to the internet in only three situations: it can ask GitHub whether a newer version exists (about once a day, and you can switch this off in Settings); if you press "Update now" it downloads the new version from CloneBio's GitHub release; and if you press "Send to NCBI" in the BLAST tab it sends the sequence you chose to NCBI. Your files stay on your computer unless you send them somewhere yourself.
>
> **What is stored on your computer.** CloneBio keeps, in its own application folder on your computer: your settings (for example the theme, enzyme lists, PCR conditions, the optional contact email for BLAST), a list of the last ten files you opened (their file paths), and a copy of the tabs you had open so they can be restored the next time you start (this includes the sequences in those tabs, up to a size limit, but not gel or cell-counter pictures). If you want these removed, quit CloneBio and delete its application data folder (on macOS `~/Library/Application Support/CloneBio`, on Windows `%APPDATA%\CloneBio`; confirm the exact names for your version). CloneBio also adds opened files to your operating system's "recent documents" list. Nothing in this folder is sent anywhere by CloneBio.
>
> **When CloneBio contacts the internet.**
> 1. *Update check.* A web request to GitHub's public releases list, with a User-Agent of "CloneBio-update-check". GitHub sees your IP address, as any website does. No file, sequence, name or identifier is sent. Turn it off: Settings, "check for updates". You can also use Help, "Check for Updates…" whenever you like.
> 2. *Installing an update (only when you click it).* The installer and a small signed information file are downloaded from CloneBio's releases on GitHub. CloneBio installs the update only if the information file's signature and the installer's size and SHA-256 match what the CloneBio project published. [Include this sentence only once the manifest is shipped; until then say: "The download is compared with the checksum published with the release."]
> 3. *BLAST (only when you press Send to NCBI).* The sequence you chose, the program and database you selected, the name "CloneBio" as the tool, and your contact email only if you entered one in Settings, are sent directly from your computer to NCBI's public BLAST service. NCBI handles them under its own terms and privacy policy, and CloneBio's author never receives them. Do not send confidential or restricted sequences.
> 4. *Links.* If you click a web link inside CloneBio, it opens in your normal web browser; CloneBio does not load web pages itself.
>
> CloneBio does not send anything to its author, does not run in the background when you quit it, and has no remote control or remote configuration.
>
> **How the app is built to limit harm.** The window that shows CloneBio's screens cannot use the network and has no direct access to your files: it runs with Electron's sandbox and context isolation on, with Node integration off, and with a content policy that allows only the app's own scripts and forbids all outgoing connections from the page. File access goes through a small set of requests handled by the main program. CloneBio reads a file only after you choose it (File, Open, drag and drop, "open with", or a folder you chose), and writes only to a place you chose in a Save window, or back to a file you opened in this session in a format CloneBio writes. Sequences, your files and the contents of tabs are never executed as code.
>
> **How updates are protected.** [After G1 ships] Each release carries a signed information file. CloneBio checks it against a public key built into the app, and refuses downloads whose size or checksum differ, releases for a different channel, older information than it has already seen, and expired information. [Before G1 ships, replace with: "Each release is published with a checksum file, which CloneBio checks before installing on a Mac; on Windows, electron-updater checks the installer against the release's own metadata. These checks detect a damaged download but do not prove the release came from the project."]
>
> **What is not protected.** CloneBio for Windows is not signed with a code-signing certificate, and the Mac app carries only an ad-hoc signature, so your system will warn you the first time you open it (see the README). The warning is expected; compare your download's SHA-256 with the value on the release page. CloneBio cannot protect a computer that is already compromised, and it does not encrypt your saved files.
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
| Install check (after G1) | `updateverify.js` | Section 7 tests |
| BLAST sends sequence only on button press, directly to NCBI | `blast.js:7,16-26`, `main.js:318`, `blast-pane.js` button text and confirmation | `test/blast.test.js` |
| BLAST sends email only if entered | `blast.js:20` (`email` param only when non-empty); `main.js:323` takes it from the request | Add a test asserting the body without an email setting |
| Links open in the browser | `main.js:105-106`, `119`: only `https://` URLs; `will-navigate` prevented `main.js:116` | Manual |
| Page cannot use the network | CSP `connect-src 'none'`, `default-src 'self'` (`app/index.html:6`); no fetch in `app/js` | Grep test, section 12 step 9 |
| Sandbox, context isolation, no Node in the page | `main.js:93-99`; pop-ups `main.js:112` | Static test on the `webPreferences` object |
| Files read only after a user choice | `file:open` dialog `main.js:407`; `folder:read` limited to chosen folder roots `main.js:394-405`; `bam:*` limited to a chosen or dropped `.bam` | Review of every handler (table 11.3) |
| Files written only where chosen or back to an opened file | `file:save` `main.js:427-454`; `image:write` `main.js:476-482`; `file:save-binary` `main.js:486-493` | Tests of the guard sets |
| Stored items | `recent.json` and `theme.json` in userData (`main.js:35`, `499`); `localStorage` keys `clonebio.*` (`library-store.js`, `app.js:12,60,66,312`); session size cap 4 MB (`app.js:312`) | Inspect a profile after a run |
| Gel and cell pictures not in the session | `app.js:307-309` | Reading the code |
| No data to the author | Absence of any request to a project-operated host | Network table |
| Not signed on Windows, ad-hoc on Mac | `package.json` `win.signExecutable:false`, `mac.identity:null`; `scripts/adhoc-sign.js` | Build config |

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

Each step is independently mergeable, has its own tests, and leaves the app working.

1. **Write the runbooks and key registry** (documents only): key roles, generation, rotation, compromise, recovery (sections 5.3-5.6), plus the statement checklist. No code.
2. **Verification module and tests** (`electron/updateverify.js`, `electron/trust.js` with *test* keys only, `test/updateverify.test.js`): the pure functions and tests T1-T27, not wired into the app.
3. **Manifest tooling** (`scripts/make-manifest.js`, `scripts/sign-manifest.js`, `scripts/verify-release.js`): generate and sign a manifest from `dist/` in a local dry run; run `verify-release` on it.
4. **Generate real keys offline and rehearse the recovery release** (section 5.6 with test keys); replace the test keys in `trust.js` with the real public keys; record them in the registry. (Owner action.)
5. **CI: publish drafts with a draft manifest and an SBOM placeholder**, owner signs offline, owner publishes. Releases from this point carry `update-manifest.json` and `.sig`. Old clients ignore the extra files.
6. **Mac path wiring** (section 6.2) and tests T28-T29; ship as the first release whose Mac updater requires the manifest. Keep the previous behaviour reachable as the "Open page" fallback.
7. **Windows path wiring** (section 6.3) and tests T30-T32.
8. **Raise the floor policy**: the next release's manifest sets `minVersion` to the first release that verifies manifests (so a client that has verified one never accepts an unverified path).
9. **Network-surface test and CSP/webPreferences tests**: static tests that fail if a new `fetch(`, `https.request`, `net.request` or `electron-updater` call site, or a weakened `webPreferences` or CSP, appears without updating the table in section 2.2 (a source-scan test with an allow-list of the known files and lines).
10. **Licence inventory and audit script** (`licences/inventory.json`, `scripts/licence-audit.js`), wired into `npm test` and the build, fixing G3-1 to G3-4 (documents plus the vendored licence file).
11. **Generated notices** (`THIRD-PARTY-NOTICES.txt`, generated `NOTICE.md`, in-app tab) and **SBOM** attached to releases, hash added to the manifest.
12. **Publish `SECURITY-AND-PRIVACY.md`**, update the README privacy section and About window to the pasted text (with the "after G1" sentences once step 7 has shipped).
13. **Contribution certificate** (`CONTRIBUTING.md`, sign-off check) and **licence FAQ** after the lawyer's review.
14. **Signing decision**: owner reviews section 8 with the "to verify" items resolved; implement M1 or W2 as separate specs if chosen.

Steps 1-3 and 10 can run in parallel. The statement (12) can ship earlier in its "before G1" wording, which is accurate today.

---

## 13. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Owner loses the `root` key | Cannot rotate in-band; recovery release needed | Two backups, annual restore test, runbook 5.6 |
| Signing key held on a networked laptop that is compromised | Attacker can sign | Prefer a hardware token or an offline machine; keep `root` air-gapped |
| CI signing chosen for convenience | G1 does not defend against a stolen account | Record the trade-off; protected environment with required reviewer |
| A bug in the verifier blocks all updates | Users stuck on an old version | Staged rollout: first release ships the verifier but keeps manual fallback; always show the releases page link; test on a throwaway fork |
| Over-aggressive `minVersion` or `serial` jump (including a compromised-key lockout in 5.5) | Clients refuse legitimate manifests | `serialFloor` in the key-set statement, runbook, never set `minVersion` above a published, verified release |
| Expiry reached because no release for 180 days | Update bar says "expired" for a healthy project | Owner re-signs the manifest on a schedule (a re-issue with a new `issuedAt` and serial for an unchanged release; scripted); choose a lifetime that matches release cadence |
| Local clock wrong | False "expired" or "stale" | Friendly informational message; do not treat as an attack |
| electron-updater behaviour changes between versions (for example `autoInstallOnAppQuit`, cache reuse) | Windows wrapper silently loses a check | Tests T30-T32 and a pinned dependency version; re-run on every electron-updater upgrade |
| GitHub rate limiting or API change | Update check fails | Messages exist; the manifest fetch uses `releases/download` URLs, not the API |
| Windows remains unsigned for a long time | Warnings remain; no OS-level publisher identity | Section 8; manifest still protects the channel |
| Licence cannot qualify for free signing | Higher cost to remove warnings | Section 8 recommendation; consider a separate permissive licence for a subset only after legal advice |
| Contribution certificate does not fit the legal system | Unenforceable grant | Lawyer review (question Q8) |
| REBASE terms prohibit redistribution of the extracted data | Must remove or replace the enzyme data | Confirm now (L7); keep the generator script and the option to fetch data at build time on the user's side |
| Statement drifts from the code | Overclaim | Step 9 source-scan test and the claim table 11.2, reviewed at every release |
| Manifest forbids installs for users who build from source or run unpackaged | None: canInstall already requires a packaged app (`main.js:276`, `279`) | n/a |

---

## 14. Open questions for the owner (recommended answers)

| # | Question | Recommended answer |
|---|---|---|
| Q1 | Offline signing or CI signing of the manifest? | Offline signing by the owner, with draft releases from CI (section 5.2). |
| Q2 | How long is a manifest valid? | 180 days, and a scripted re-issue when no release has happened for 120 days. |
| Q3 | Channel names? | `beta` now (all releases are pre-releases), `stable` from 1.0, with a transition release signed for both. |
| Q4 | Pin a spare release key and a root key from the first signed release? | Yes; both. |
| Q5 | Keep the Mac dmg-swap if the owner later pays for an Apple certificate? | Yes in the first year; evaluate the standard updater later (needs a zip target). |
| Q6 | Is a hardware token acceptable (cost, availability)? | Yes, one token for `release-a`; the root key on encrypted media only. |
| Q7 | Who holds the sealed copy of the root passphrase, and where is the out-of-band public record of key ids and installer hashes published for recovery (an institutional page or a signed git tag)? | A trusted second person for the passphrase; both the repository and an institutional web page for the record. |
| Q8 | Will the owner pay for a lawyer review of sections 10.2-10.4? | Yes, before announcing the project widely; the FAQ and the certificate are drafted for that review. |
| Q9 | Should a commercial licence route be advertised in the README (contact address)? | Yes, one line with a contact address. |
| Q10 | Should the Windows manual fallback show the SHA-256 on the update bar (U14)? | Yes. |
| Q11 | Contact address and response time for security reports | A dedicated address (not personal); acknowledgement within 7 days. |
| Q12 | Should `shell.openExternal` of arbitrary https links be restricted to an allow-list? | Yes, to `github.com`, `ncbi.nlm.nih.gov`, and the project's documentation hosts; a prompt for anything else. |
| Q13 | Should the BLAST confirmation dialog be made explicit (a separate confirm step) rather than the button text only? | Yes; the statement then points at the dialog. |
| Q14 | Past commits and outside contributors: are all 36 commits the owner's own work? | Confirm; if any contributor exists, ask them for a retrospective sign-off under the certificate. |
| Q15 | Pursue open-source signing programmes by changing the licence? | No; the non-commercial intent is incompatible; pay for signing if the friction justifies it (section 8.4). |

---

## 15. Definition of done

1. A release created by the workflow carries `update-manifest.json` and `update-manifest.json.sig`, signed offline, and `scripts/verify-release.js` passes on it in CI.
2. With a real signed release, a Mac copy and an installed Windows copy each update successfully through the app; each refuses (with the section 4.5 message) every case T2-T24 in a manual run on throwaway test builds.
3. `npm test` includes all tests in section 7 and passes on macOS and Windows runners (Mac helper tests macOS only); the existing update tests still pass.
4. `autoInstallOnAppQuit` is false on Windows and the downloaded installer is hashed before `quitAndInstall`.
5. Key roles, backups and the recovery runbook exist and the recovery rehearsal was completed and timed.
6. `licences/inventory.json`, `scripts/licence-audit.js`, `THIRD-PARTY-NOTICES.txt`, generated `NOTICE.md` and a CycloneDX SBOM exist; CI fails on a package with no recorded licence (demonstrated by a deliberately failing test branch); the shipped installers contain the notices (verified by listing a built dmg and exe).
7. G3-1 to G3-4 are closed or have a dated owner decision; the Apache-2.0 text for the decoder is in `app/js/vendor/LICENSES.txt`.
8. The licence FAQ and the contribution certificate are in the repository after the lawyer's review; the sign-off check runs on pull requests.
9. `SECURITY-AND-PRIVACY.md`, the README privacy paragraph and the About window contain the section 11 text, with the "after G1" wording, and every row of 11.2 has been ticked against the code at release time; the source-scan test (step 9) passes.
10. The signing decision record has every "to verify" item resolved or marked with the date it was last checked, and the owner's decision is written at its head.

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
| 13 | Contribution certificate, sign-off check, FAQ (excluding lawyer time) | S |
| 14 | *Signing decision research (items in 8.5)* and, if chosen, implementation | M to L (implementation is a separate spec) |

Total for the update-security core (steps 2-8): roughly L overall (about a week of focused work); the licence and statement work (steps 9-13): roughly M to L.
