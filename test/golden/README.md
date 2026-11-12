# Golden corpus

Small, known inputs with pinned outputs (Wave 0 spec 03, section 7). Everything here was made for the project and is declared CC0; nothing is downloaded from a third party.

```
generate.js     makes every file in seq/ from a seed or a hand-written template (and is what the test compares against)
entries.js      what each entry is for, which writer it round-trips through, which digests are pinned
summary.js      the stable summaries that expected/ holds
manifest.json   one entry per file: path, SHA-256, size, kind, properties, origin, licence, checked date, expected files and their SHA-256
seq/            the input files
expected/       <id>.parse.json and <id>.digest-<name>.json
```

## Add an entry

1. Add the file to `generate.js` (a seeded generator or a literal template; use the generator's own small writers, not the code under test) and its metadata to `entries.js`.
2. `UPDATE_GOLDEN=1 node scripts/golden-update.js <id>` writes the file, the expected outputs and the manifest entry.
3. Read the expected files. They are what the reader produces now: if something in them is wrong, say so under `pendingFix` in `entries.js` instead of accepting it silently.
4. Run `node --test test/golden`.

## Change an expected file on purpose

Run the update script, and describe in the pull request: why the output changed, which published source or hand calculation agrees, and which user-visible behaviour changes. The test fails when an expected file was edited by hand, because the manifest holds its SHA-256.

## Rules

- Total corpus at most 6 MB and any file at most 1 MB. Large inputs (a 10 Mb record, a big BAM) are generated at test time from a seed, never committed. No Git LFS.
- Allowed sources: files generated here, records dedicated to the public domain, and INSDC records under the database's own no-restrictions policy (with the accession and the date checked in `origin`). No vendor files, no files with unclear terms.
- Not yet in the corpus (spec section 7.6): trace files (18, 19), gel images (20, 21), BAM (22) and the legacy `.dna` reader input (17). They need test-only writers; the BAM writer in `test/helpers/` is the starting point.
