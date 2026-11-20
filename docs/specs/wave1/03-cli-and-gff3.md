# Wave 1 / Spec 03: Headless command line, GFF3 correctness, Sequence Ontology typing, opaque colour qualifiers

Status: built in the same change as this document (see section 9). Scope: items F8 (command line), S4 (GFF3), S6 (Sequence Ontology map), S7 (private colour qualifiers).
Baseline: Wave 0 specs 01 to 05 built (see `docs/specs/wave0/README.md`). Desktop only; the interface is not touched. Clean-room: every table below cites a published standard, and no other program is named anywhere.

---

## 1. Goal and non-goals

**Goal.**
1. F8: a command line that runs the same `app/js/core` code as the window, needs no Electron and no network, and prints one JSON document per run, so a script can read a file, digest it, melt a primer, translate, or convert, and see every warning the app would have shown.
2. S4: GFF3 files that follow the specification (escaping, directives, embedded FASTA, Parent/ID, phase) and that give back the same features when written and read again.
3. S6: feature types written to GFF3 as Sequence Ontology terms from one small, cited table, and read back from either the term name or its accession.
4. S7: colour qualifiers that other tools put into GenBank files are kept as they are, never invented, never dropped, never rewritten unless the person changed the feature's colour in CloneBio.

**Non-goals.** No GFF2/GTF. No remote or compressed input. No gene-model editing. No new interface. No network lookups of the ontology (the table is static). No mention of other programs.

---

## 2. Current state (file references are to the tree before this change)

| Concern | Where | State |
|---|---|---|
| GFF3 writer | `formats.js` `writeGff3` (about line 795) | Writes `##gff-version`, `##sequence-region`, a region line, features with per-part phase (`gffPhase`), `clonebio_part`, `clonebio_site`, `clonebio_open`, then `##FASTA`. Sequence id: every character outside the spec set replaced by `_` (the true name is lost). |
| GFF3 reader | `formats.js` `parseGff3` | Reads `##FASTA`, groups lines by `ID`+type, orders parts, takes `codon_start` from the first phase, keeps `source`, `score`, `ID`, first `Parent`. Ignores `##sequence-region`. A second parent is dropped; a parent that does not exist is not noticed. |
| Escaping | `gffEsc`, `gffUnesc` | Escapes `% ; = & , TAB LF CR`; other control characters are not escaped. A malformed `%` sequence keeps the whole value raw. |
| Attribute names | `writeGff3` | `note` and `db_xref` are written lower case, which the specification reserves for user-defined tags (the defined tags are `Note` and `Dbxref`). |
| IDs | `writeGff3` | `ID=feature<N>` unless the feature carries `gff.id`; a copied feature carries the same `gff.id` twice, and the two features would be one feature when read again. |
| Hierarchy | `parseGff3` | `gff.parent` kept as data only. A GenBank file's gene/CDS pairs are written with no `Parent`. |
| SO map | `formats.js` `SO_OF` | 9 entries, no accession, no source. Reader accepts only the term names. |
| Colour qualifiers | `formats.js` `withColour`, line 155 | One pair of private names is hard-wired. Any other private pair is kept in the qualifier list (it is opaque) but is not used for the feature's colour, and GFF3 export deletes the hard-wired pair. |
| Command line | none | The app can only be driven through the window. |

---

## 3. Requirements

MUST requirements are gates for "done". Each has a test (section 7).

**F8 command line**
- R-F1 `bin/clonebio.js` runs under plain Node with no Electron and no network, and requires only `app/js/core` and `app/js/data` modules (the same files the window loads). `npm run cli -- <command> ...` runs it.
- R-F2 Standard output is exactly one JSON document followed by a newline: `{ "ok": true, "command": c, "result": {...}, "warnings": [{code, message}] }`, or on failure `{ "ok": false, "command": c, "error": {code, message}, "warnings": [] }`. Nothing else is written to standard output. Key order is fixed, so output can be compared as text.
- R-F3 Exit codes: 0 success, 1 the command ran but the input is unusable (unreadable file, unknown enzyme only, sequence too short), 2 usage error (unknown command or option, missing argument).
- R-F4 Commands: `info <file>`, `features <file>`, `digest <file> --enzymes A,B [--partial]`, `tm <seq> [--preset id] [--primer-nm n] [--mono-mm n] [--mg-mm n] [--dntp-mm n]`, `translate <seq-or-file> [--frame 0|1|2] [--strand + | -]`, `convert <in> <out> [--format id]`, `formats`, `help`, `version`. A sequence argument can be a file path (when it exists) or letters.
- R-F5 `info` reports name, molecule, topology, length, GC fraction, record count, feature count by type, header summary (definition, accession, version) and the warnings the reader raised. For a multi-record file `info` reports every record.
- R-F6 `features` lists each feature as `{type, name, strand, location (flat-file text), start, end (1-based inclusive over the outer span), length, soTerm, soAccession, qualifiers}`.
- R-F7 `digest` reports fragments (1-based `start`, `end`, `length`, ends), cut positions (1-based) and unknown enzyme names; enzyme names are resolved by the app's own list parser.
- R-F8 `convert` writes the output file with the same writer the app uses, picks the format from `--format` or the output extension, never overwrites the input file, writes through a temporary file then renames, and reports every warning the writer raised (for example lossy conversions). Refuses an unknown format.
- R-F9 No command reads or writes anything except the paths it is given. No command writes to the data folder or any app settings. No clock or random value appears in the output, so it is reproducible.
- R-F10 `tm` uses `thermo.js` with the app's defaults and prints the model id and the assumptions text next to the number.

**S4 GFF3**
- R-G1 Escaping per specification 1.26: column 9 values and tag names escape tab, newline, carriage return, `%`, `;`, `=`, `&`, `,` and every control character (0x00 to 0x1F, 0x7F) as `%XX`; seqid (column 1) escapes everything outside `[a-zA-Z0-9.:^*$@!+_?\-|]`; the reader decodes `%XX` byte-wise as UTF-8 and keeps a malformed escape as literal text for that escape only (not the whole value). Round trip is exact for any string, including `;=&,%`, tabs and non-ASCII letters.
- R-G2 The sequence name survives: a name such as `my plasmid #1` is written as an escaped seqid, and read back unchanged (taken from the region line's `Name`).
- R-G3 `##sequence-region <id> 1 <length>` is written for every record and read: a line that disagrees with the embedded sequence length raises the warning `GFF_REGION`; a feature outside the declared region raises `LOC_RANGE` (already true for the sequence length).
- R-G4 Embedded `##FASTA`: written with 70 letters per line; read for any number of records; features are assigned to the record whose id equals the line's seqid after decoding. A `###` line and any `#` comment are ignored. A feature line after `##FASTA` is ignored with a warning.
- R-G5 Hierarchy: `ID`, `Parent` (one or several, comma-separated) are kept. Writing never creates two features with the same `ID` (the second gets a numeric suffix). A `Parent` naming an `ID` that is not in the file raises `GFF_PARENT`; a parent loop raises `GFF_PARENT_LOOP`. When a feature that came from GenBank has no parent, an `exon`, `mRNA`, `CDS`, `tRNA`, `rRNA` or `ncRNA` whose `locus_tag` (else `gene`) equals a `gene` feature's and whose span lies inside it is written with `Parent=<that gene's ID>`.
- R-G6 Phase: for a CDS the phase of each part is the number of bases to skip so that its first complete codon starts on a codon boundary, counted in reading order (the 5' part of a minus-strand CDS is its highest part). The reader checks the stated phases against the part lengths and raises `GFF_PHASE` when they disagree; the first part's phase sets `/codon_start`.
- R-G7 Joined CDS: any `join`, `complement(join())`, a join over the origin of a circular record and a join with a zero-length or partial part write and read back with the same parts in the same reading order (golden files and a property test).
- R-G8 The defined tags `Name`, `Note`, `Dbxref`, `Is_circular`, `Target`, `Gap`, `Alias`, `Derives_from`, `Ontology_term` keep their capitalisation. CloneBio's `/note` is written as `Note` and `/db_xref` as `Dbxref`, and read back to the flat-file names. Every other qualifier is written as a lower-case user-defined tag.

**S6 Sequence Ontology**
- R-O1 One table (`app/js/core/so.js`) maps INSDC feature keys to SO term and accession, each row with a source comment. Writers use the term as the type column; readers accept the term, its accession (`SO:0000316`), and the INSDC key itself.
- R-O2 A key with no row is written as it is (the specification allows any SO term or accession; an unmapped key is a note, not an error) and the writer says so once in a `SO_UNMAPPED` warning per distinct key.
- R-O3 The table is small (under 70 rows), has no duplicate key or term, every accession is `SO:` plus seven digits, and a test pins it so a change is a reviewed change.

**S7 Opaque colour qualifiers**
- R-C1 A qualifier whose name ends `_fwdcolor`, `_revcolor` (or the British spelling), in any case, is a private colour qualifier. It is read, held and written exactly as any other qualifier (order, quoting, duplicates, value text) in GenBank, DDBJ and EMBL, and written to GFF3 as an ordinary attribute, so a GenBank to GFF3 to GenBank round trip keeps it.
- R-C2 The feature colour shown in CloneBio comes from the first such pair in the file (reverse for a minus-strand feature, forward otherwise). It is a view of the file's value, not a replacement.
- R-C3 If the colour was not changed in CloneBio, no private colour qualifier is added, removed or rewritten. If it was changed, the values of the pairs already present are set to the new colour, in place (position kept); if none is present, one pair is added.
- R-C4 No identifier or comment in the code or tests names the program that writes these qualifiers.

---

## 4. Design

### 4.1 Command line (`bin/clonebio.js`)
One file of about 300 lines, no dependencies. `main(argv, io)` returns `{ code, out }` and is exported, so tests run commands in process; the file runs `main` when it is the entry script. Arguments are parsed by a small hand parser (`--key value`, `--flag`, `--key=value`). Files are read as bytes and passed to `formats.parse(name, bytes)`, exactly the call the window makes. Warnings come from `doc.meta.warnings` and from the `warnings` option of the writers.

JSON key order is fixed by building objects in a fixed order. Positions in output are 1-based inclusive, labelled `start`/`end`, because that is what people read in the file; internal 0-based half-open values are never printed. A conversion goes through `coords.toGff`, the single coordinate module.

`npm run cli` is added; `package.json` gets a `bin` entry. The file is not in the packaged app (`build.files` does not list it); it is a developer and scripting tool, shipped in the repository.

### 4.2 GFF3
- `gffEsc` becomes a function over UTF-8 bytes of the characters listed in R-G1; `gffUnesc` decodes each run of `%XX` with a lenient decoder (invalid bytes stay literal).
- `gffSeqid(name)` escapes by the seqid set. The FASTA header uses the same escaped id; the reader decodes the id for the record name unless the region line has `Name`.
- Writer: `usedIds` set for unique IDs; `parentOf(feature, features)` for R-G5; `Note`/`Dbxref` renaming through a two-row table.
- Reader: `##sequence-region` parsed into a map; parent graph checked after all lines are read; phase check after parts are ordered.
- Warning codes added: `GFF_REGION`, `GFF_PARENT`, `GFF_PARENT_LOOP`, `GFF_PHASE`, `GFF_AFTER_FASTA`, `SO_UNMAPPED`.

### 4.3 Sequence Ontology table
`so.js` holds `ROWS = [[insdcKey, soTerm, soAccession], ...]`. Source of every row: the Sequence Ontology (release 3.1 era, `so.obo`, the term's `id` and `name`), and the INSDC feature table definition (the feature keys). Where the INSDC key and SO name are the same string the row is still listed so the accession is known. Exports: `termForKey`, `keyForTerm` (accepts name or accession), `accessionForKey`.
Note: the accession numbers were written from the published ontology without a network lookup in this environment. Section 10 lists them as to be verified against the current `so.obo` before release.

### 4.4 Colour qualifiers
`colourKeys(q)` finds keys by the pattern `/_(fwd|rev)colou?r$/i`. `colourOf(q, strand)` picks the value. `withColour(q, f)` leaves the list alone unless `f.color` differs from the value read, then sets values in place, or appends the default pair. The default pair's two names live in one constant, with a comment that they are interchange qualifier names. The GFF3 writer no longer removes them.

---

## 5. Test plan

| Test file | Covers |
|---|---|
| `test/so.test.js` | R-O1 to R-O3 (table integrity, accession pattern, no duplicates, reader accepts term, accession, key; unmapped warning) |
| `test/gff3-correctness.test.js` | R-G1 (escape property over random strings including multibyte), R-G2, R-G3, R-G4 (two records, `###`, line after FASTA), R-G5 (unique IDs, multi-parent, dangling parent, loop, inferred parent), R-G6 (phases, mismatch warning, minus strand), R-G7 (joined CDS shapes, property test over random joins and both topologies), R-G8 |
| `test/colour-qualifiers.test.js` | R-C1 to R-C3 over GenBank, EMBL, DDBJ and GFF3 round trips; unchanged colour leaves text identical; a changed colour is set in place |
| `test/cli.test.js` | R-F1 to R-F10 in process and one spawned process (exit codes, one JSON document, nothing else on stdout); golden comparison for each command |
| `test/cli-golden/*.json` | Pinned output of `info`, `features`, `digest`, `tm`, `translate`, `convert` on corpus files (rewritten on purpose with `UPDATE_CLI_GOLDEN=1 node --test test/cli.test.js`; the diff is reviewed in the commit) |
| `test/golden/*` | The `gff3-fasta` entry's expected files are regenerated where the writer changed (Note and Dbxref capitalisation); reviewed change |

---

## 6. Rollout

1. `so.js` and its test. 2. Colour qualifiers and test. 3. GFF3 reader and writer changes with tests. 4. CLI with tests and goldens. 5. This document's status line and the Wave 0 README's pointer to Wave 1.

## 7. Risks

- GFF3 written by older CloneBio versions has lower-case `note` and `db_xref`; the reader keeps accepting them (lower-case tags are user-defined and map to the same qualifier).
- Names with spaces now round-trip through `%20` seqids; other tools see the escaped seqid, as the specification requires.
- The accession numbers may contain an error (section 10).

## 8. Definition of done

`node --test test/`, `npm run typecheck`, `npm run check:names`, `node scripts/licence-audit.js` all pass; every R-number above has a test; the status in section 9 is accurate.

## 9. Status

Built: all MUST requirements above. Built later: a GFF3 multi-record writer (`writeGff3Records`, `test/gff3-multi.test.js`; the app still saves one tab at a time). Not built: reading GFF3 without an embedded FASTA (still an explicit message), gene-model editing.

## 10. Open owner decisions and checks

1. Verify every accession in `so.js` against the current `so.obo` (no network was available while writing). Recommended: one reviewer pass, then pin.
2. Whether to ship the command line inside the packaged app (recommended: no; keep it in the repository).
3. Whether a GFF3 written with an escaped seqid for names containing spaces is acceptable to the owner's other tools (recommended: yes, it is what the specification says).
