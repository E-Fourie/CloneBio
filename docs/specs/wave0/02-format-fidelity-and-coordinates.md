# Wave 0 / Spec 02: Format fidelity, feature locations and one coordinate module

Status: proposed. Scope: items S1 (INSDC flat-file round trip), S2 (complete feature-location syntax), S3 (one coordinate-conversion module).
Baseline: `node --test` = 264 passing. All file:line references are to the tree at the time of writing.

---

## 1. Goal and non-goals

**Goal.** A file opened in CloneBio and saved again must keep everything that the file format can express and that CloneBio did not deliberately change. Every feature location the INSDC feature table can express must be read, held, edited, copied, assembled, amplified and written without changing its meaning. Every conversion between "1-based inclusive" and "0-based half-open" is written once, in one module, with boundary tests.

**Non-goals.**
- No new file formats (no GenBank-to-XML, no binary formats). No change to the legacy binary reader beyond calling the new coordinate helpers.
- Reading the legacy binary `.dna` format is kept, read-only. No writer for that format is in scope and none is to be added (owner decision; the owner knows reading it carries a possible risk from the other format owner's terms).
- No translation, ORF or annotation logic changes; no UI redesign. Renderers get only the minimum change needed to draw a zero-length site (section 4.6).
- No following of locations on other records (`AB000001.1:10..20`). They are kept verbatim and not drawn.
- No build step: modules stay plain JS UMD, pure, in `app/js/core`.
- GFF3 stays a lossy interchange format (section 6.4); this spec does not try to make it a storage format.

---

## 2. Current state

### 2.1 Where the code is

| Concern | Location |
|---|---|
| Location text to parts | `formats.js:60-89` `parseLocation` (regex `formats.js:78`, remote-record test `formats.js:85`, `caret` flag set `formats.js:82` and then discarded at `formats.js:136`) |
| Parts to text | `formats.js:216-229` `locationText` (not exported) |
| Qualifier read | `formats.js:91-114` `parseQualifiers` (lines joined with a space, `formats.js:109`; any trimmed line starting `/` starts a new qualifier, `formats.js:102`) |
| Qualifier write / wrap | `formats.js:204-214` `wrapQualifier`; quoting `formats.js:266` |
| Feature table | `formats.js:118-154`; only one `source` kept (`formats.js:125`) |
| GenBank read / write | `formats.js:156-184`, `233-280` (LOCUS line `formats.js:241`; headers `243-246`; invented `/label` `261`; colour qualifiers `259-260`) |
| EMBL read / write | `formats.js:363-385`, `313-361` |
| GFF3 read / write | `formats.js:421-455`, `396-419` (phase `404`, zero-length `413`, part order `445`) |
| FASTA, plain | `formats.js:283-302`, `464-471`; DNA-or-protein guess `formats.js:196-202` |
| Alphabet clean-up | `dna.js:26-31` `cleanDna` (upper-cases; non-IUPAC becomes N; U becomes N) |
| Range helpers | `dna.js:88-93` (`wraps` is `from > to`), `layout.js:8` `intervals`, `layout.js:85-88` `rangeText` |
| Edit | `edit.js:19-49` `mapStart/mapEnd/mapLocation`, `edit.js:54-76` `replaceRange` |
| Copy / paste | `clip.js:13-51` (position sort `clip.js:37-39`) |
| Assembly | `assembly.js:204-248` `buildDoc` (position sort and merge `assembly.js:233-240`) |
| PCR product | `pcr.js:175-200` `productDoc` |
| Primers from features | `primerlist.js:30-45` (re-joins an origin-split pair), `formats.js:604-612` `dropUnpairedPrimers` |
| Legacy binary primer sites | `formats.js:627` (`location` is 0-based inclusive, converted ad hoc) |

### 2.2 The internal model today

A feature is `{ id, type, name, strand, locations: [{from, to, strand}], qualifiers: {key: [values]}, color }`. Positions are 0-based half-open; `from > to` means a part over the origin (`dna.js:7`); `from === to` is documented as "an empty range (a caret between two bases)" (`dna.js:6`) and is used that way for selections, but no feature code supports it (defects 2 and 3). By convention a minus-strand join stores its parts "last part first", that is, in reading order (`clip.js:36`, `assembly.js:239`, and the reversal at `formats.js:71`). Nothing enforces that convention, and three modules re-derive it by sorting on position.

### 2.3 Measured defects

Every row was reproduced with a node script against the current code (n = sequence length; "GB" = `writeGenBank` then `parseGenBank`).

| # | Defect | Minimal reproducer | Observed | Expected |
|---|---|---|---|---|
| D1 | Site between bases read as two bases | `parseLocation('5^6')` | `[{from:4,to:6,caret:true}]`, and the writer emits `5..6` | `{from:5,to:5,site:true}`, written `5^6` |
| D2 | Zero-length range written as one base | GB of part `{from:5,to:5}` | `misc_feature    6`; GFF3 line `6 6` | `5^6`; GFF3 `5 5` plus a site marker |
| D3 | Zero-length features deleted by any edit | `edit.insert(doc, 50, 'AA')` with a part `{5,5}` | feature gone (`mapLocation` returns `[]`, `edit.js:33`) | stays at 5 |
| D4 | Partial markers discarded | `parseLocation('<1..>30')` | `[{from:0,to:30}]`, rewritten `1..30` | flags kept; rewritten `<1..>30` |
| D5 | Other position forms mangled or the feature silently dropped | `1.5` ; `(5.9)..20` ; `join(1..5,AB000001.1:10..20)` ; `join(1..5,gap(10),20..30)` | `1.5` read as `1..5`; the other three return `null` and the whole feature disappears from the document with no message (`formats.js:126`) | all kept; remote and gap kept verbatim; a warning for anything not drawable |
| D6 | `order()` becomes `join()` | `parseLocation('order(1..5,8..10)')` | written `join(1..5,8..10)` | `order(...)` kept |
| D7 | Minus-strand part over the origin written with the parts in the wrong order | feature `{from:98,to:3,strand:-1}` on n=100 | `complement(join(1..3,99..100))`; this is a different molecule from the minus-strand wrap, `complement(join(99..100,1..3))` | `complement(join(99..100,1..3))` |
| D8 | Part order destroyed by sorting on position | `clip.extract(doc,{0,n})` and `assembly.buildDoc` of whole circle, feature `join(90..100,1..10)` | parts `[1..10, 90..100]`; for `complement(join(99..100,1..3))` the result is `[98..100, 0..3]`; `join(40..50,1..10)` also reorders; `join(1..10,11..20)` is merged to `1..20` (`assembly.js:237`) | parts unchanged: reading order kept, adjacent parts not merged |
| D9 | GFF3 reader keeps file order and phase of the first line | minus-strand CDS lines `10..30`, `50..90` (ascending, as other tools write them) | parts `[9..30, 49..90]` (not reading order), `codon_start` from the first line | reading order `[49..90, 9..30]`; `codon_start` from the first part in reading order |
| D10 | GFF3 writer gives every part of a CDS the same phase | CDS `join(1..10,21..30)` | phases `0` and `0` | `0` and `2` |
| D11 | GFF3 reader accepts coordinates outside the sequence; Parent, source, score, phase dropped | CDS `200..300` on a 100 bp record | stored `{from:199,to:300}` | rejected with a warning; hierarchy kept as data |
| D12 | A long unbroken word gains a space on re-read | note `a` x 100 | re-read value has a space at the wrap point (`formats.js:109`, `204-214`) | identical value |
| D13 | A wrapped chunk that starts with `/` becomes a new qualifier | note = `a` x 45 + ` /usr/bin/` + `x` x 60 | keys `note` and `usr/bin/xxx...` | one `note`, same value |
| D14 | A newline in a value is written raw; invalid keys written verbatim | note `x\n//\nLOCUS evil 4 bp DNA linear\nORIGIN\n 1 acgt`; key `k=` | re-read gives 2 records; `/k=="y"` | one record; newline run becomes one space with a warning; invalid key refused |
| D15 | Header blocks lost | GenBank with VERSION, KEYWORDS, SOURCE/ORGANISM, REFERENCE; EMBL with KW, OS, OC, RN, RA, DR | only DEFINITION, ACCESSION, COMMENT survive; EMBL: DE, AC, CC only | all kept. DEFINITION and COMMENT are written as one 212-character line (not wrapped) |
| D16 | LOCUS and ID details replaced | `LOCUS pUC_very_long_plasmid_name_over_sixteen 60 bp ds-DNA circular SYN 01-JAN-2020` | name cut to 24, `ds-DNA` becomes `DNA`, date becomes today, division forced `SYN`; EMBL molecule type/class hard-coded; an older-style EMBL `ID   PUC19  standard; circular DNA; SYN; 40 BP.` opens as 0 records | all fields preserved verbatim; older ID form read |
| D17 | Qualifier order and content changed | qualifiers `gene, note, db_xref, gene`; a feature with only one colour qualifier; a feature with no `/label` but a `/note` | re-read order `gene, gene, note, db_xref`; the second colour qualifier is invented (`formats.js:260`); `/label="site"` invented from the note (`formats.js:261`) | order kept; nothing invented |
| D18 | Several `source` features collapse | two `source` entries | only the last survives, its location lost (`formats.js:125`) | both kept with their locations |
| D19 | Case lost | FASTA `acgtNNnnacgt` ; any soft-masked record | read as `ACGTNNNNACGT`; GenBank and EMBL writers always lower-case, FASTA always upper | case runs kept |
| D20 | Sequence letters silently changed or deleted | GenBank ORIGIN `acgt-acgt..acgt` ; `acguacgu` ; `acgtxzacgt` ; FASTA `ACGUACGT` | gaps deleted (15 declared, 12 read, coordinates shift, no message); `ACGNACGN`; `ACGTNNACGT` uncounted; FASTA U/T mix becomes `ACGNACGT`; a pure-U FASTA becomes DNA silently | gaps become N; U kept as T with an RNA flag; every change counted in a warning |
| D21 | DNA/protein guess and FASTA oddities | `GAGAGAG` ; `ACGTX` ; FASTA line `;comment` ; FASTA header text | `GAGAGAG` is DNA; `ACGTX` protein; `;comment` becomes the letters `COMMENT`; description kept in `meta.definition` but `writeFasta` drops it | see 6.6 and 6.7 |
| D22 | BOM not handled by the reader | `parseGenBank('﻿' + text)` | 0 records (only `parse()` works, because the text decoder strips the BOM) | 1 record |
| D23 | Silent drops on read | primer_bind whose note letters do not pair at the 3' end; unparseable location | feature gone, no message (`formats.js:604`, `126`) | kept, or a counted warning |
| D24 | Quadratic regex and unbounded recursion | `parseLocation('join(' + 'a'.repeat(n) + ')')` | 20k: 285 ms; 40k: 1.1 s; 80k: 4.7 s (`formats.js:85`). A 20000-deep `join(` nest overflows the stack and is swallowed as `null` | linear time; depth limit with a clear warning |
| D25 | No range validation | `0..3` ; `10..3` on a linear record ; `1..2000000000` | `from:-1`; wrapped part on a linear record; accepted | rejected with a warning |
| D26 | PCR product clipping is silent | `pcr.productDoc`, feature part partly outside the amplified span | part cut at the edge, no note (`pcr.js:187-191`), unlike `clip.js:41` and `assembly.js:244` | partial flags and the same note |

Also confirmed correct today (must stay): BOM-less CRLF files parse; `/pseudo` flags survive; unknown qualifiers (`/custom_private`) survive; sequence is written lower-case; origin-spanning parts read back as two parts; minus-strand non-wrapping joins keep reading order through edit (`edit.js` maps part by part).

---

## 3. Requirements

Numbering: R-L (location), R-Q (qualifiers), R-H (headers), R-S (sequence), R-C (coordinates), R-W (warnings). MUST is a gate for "done"; SHOULD is a gate unless the owner defers it in section 11.

**Locations (S2)**
- R-L1 MUST: `parseInsdc` reads every form in the INSDC feature table location grammar: `n`, `n..m`, `<n`, `>n`, `<n..>m`, `n.m`, `(n.m)..(p.q)`, `n^m` (m = n+1), `join`, `order`, `complement`, nesting to depth 16, `gap(...)` and `AB000001.1:n..m` remote parts.
- R-L2 MUST: `formatInsdc(parseInsdc(t))` equals `t` for every `t` in the golden location corpus (case L01-L12 in section 8.1), apart from whitespace.
- R-L3 MUST: parts are held and kept in reading order. No module sorts parts by position and none merges parts (D7, D8).
- R-L4 MUST: a zero-length location (`n^n+1`) is a *site* (section 4.5); it survives edit, copy, paste, assembly and PCR clipping unchanged in meaning (D1-D3).
- R-L5 MUST: partial ends `<` `>` survive read, write and every transformation; an edit never clears them.
- R-L6 MUST: a feature that cannot be fully drawn (remote or gap part, or a part outside the sequence) is kept with the text it had, not dropped; the user is told (R-W1).
- R-L7 MUST: `edit.replaceRange`, `clip.extract/place`, `assembly.buildDoc`, `pcr.productDoc` and the three writers pass the property tests P5-P8 (section 8.2).
- R-L8 MUST: location parsing is O(length) with no unbounded regex, depth <= 16, parts <= 10 000, text <= 256 KiB (D24).
- R-L9 SHOULD: when a transformation cuts a feature, the cut ends are marked partial (`openFrom`/`openTo`) in addition to the existing `partial:` note.

**Qualifiers and lines (S1)**
- R-Q1 MUST: a qualifier value read then written then read is identical, for every string that contains no newline, including `"`, leading `/`, runs of spaces and 100-character unbroken words (D12, D13).
- R-Q2 MUST: qualifier order, duplicate keys, bare (unquoted) vs quoted form are preserved (D17).
- R-Q3 MUST: the writer never invents a qualifier. `/label` is written only if the feature had one or the user set a name (D17).
- R-Q4 MUST: a newline run inside a value is written as one space and a warning is raised; a key that is not `[A-Za-z0-9_'-]+` is refused with a warning (D14).
- R-Q5 MUST: no output line is longer than 79 characters (GenBank, DDBJ) or 80 (EMBL), except COMMENT/CC lines read from a file (R-H4).
- R-Q6 MUST: unknown qualifiers on any feature and on `source` survive all three flat-file formats.

**Headers**
- R-H1 MUST: LOCUS / ID fields are preserved: name (any length up to 255), length, molecule type word, topology word, division, date (D16). Older EMBL ID lines are read.
- R-H2 MUST: VERSION, KEYWORDS, SOURCE with ORGANISM and lineage, REFERENCE blocks, DBLINK, PROJECT and any other header block survive GenBank to GenBank and EMBL to EMBL, with all text.
- R-H3 SHOULD: the structured header fields map across GenBank and EMBL (table 7.2).
- R-H4 MUST: COMMENT / CC physical lines are kept as read (hard line breaks are significant); DEFINITION / DE is re-wrapped.
- R-H5 MUST: several `source` features are all kept (D18).

**Sequence**
- R-S1 MUST: BOM is stripped by every reader entry point (D22); CRLF and lone CR are read; writers emit LF.
- R-S2 MUST: reading never deletes a sequence letter in a nucleotide record (GenBank, EMBL): a gap or non-IUPAC character becomes N and is counted (D20).
- R-S3 MUST: `U` is read as `T` with a flag `meta.rna`; a mixed U/T record is read with each U as T and warned; writers emit U when `meta.rna` is set and the format allows RNA (D20).
- R-S4 SHOULD: soft-mask case is kept as runs (section 7.4) (D19).
- R-S5 MUST: the DNA/protein guess follows 6.6, never silently turns a short ambiguous string into a decision (D21).

**Coordinates (S3)**
- R-C1 MUST: `coords.js` (section 5) is the only place that adds or subtracts 1 to move between conventions. After rollout step 8 a repo-wide search for `+ 1` / `- 1` in `formats.js`, `feature-dialog.js`, and the legacy primer reader finds only calls to `coords`, plus arithmetic that is not a convention change.
- R-C2 MUST: boundary tests of section 8.1 (cases C01-C10) pass.

**Warnings**
- R-W1 MUST: parse returns warnings and writers accept an `opts.warnings` array (section 6.1). Nothing in sections 2.3 labelled "silently" stays silent. Warnings are capped at 200 per record plus a total count.

---

## 4. The internal location model

### 4.1 Exact JSON shape

```json
{
  "type": "CDS", "name": "x", "strand": -1, "color": "#a9d6f5",
  "locOp": "join",
  "locations": [
    { "from": 98, "to": 100, "strand": -1, "openFrom": true },
    { "from": 0,  "to": 3,   "strand": -1 }
  ],
  "remote": null,
  "qualifiers": { "gene": ["abc"], "note": ["n1"] },
  "qOrder": [["gene",0,0],["note",0,1]]
}
```

Part fields:

| Field | Type | Meaning |
|---|---|---|
| `from`, `to` | integer, 0-based half-open | as today; `0 <= from <= n`, `0 <= to <= n` |
| `strand` | `1`, `-1`, `0` | as today |
| `site` | `true` or absent | `from === to`; a position between two bases (4.5) |
| `openFrom`, `openTo` | `true` or absent | text had `<` before the lower number / `>` after the upper number. Top-strand orientation (never swapped by complement); the 5'/3' reading is derived from `strand` |
| `fromMax` | integer or absent | start is one of the bases `from .. fromMax` (0-based, inclusive): `(5.9)..20` is `from:4, fromMax:8` |
| `toMin` | integer or absent | end is one of the positions `toMin .. to` (units of `to`): `1..(5.9)` is `to:9, toMin:5` |
| `pick` | `true` or absent | `a.b` as a whole element: exactly one base somewhere in `from..to`; length counts as 1 |

Feature fields: `locOp` is `'join'` (default) or `'order'`. `remote` is `null`, or, when any part refers to another record or to a `gap(...)`, the original location text; then `locations` holds only the local parts (so every renderer stays correct) and the writer re-emits `remote` verbatim until a local part is changed by an edit, at which point `remote` is cleared and a warning is raised. `strand` equals `locations[0].strand` (unchanged rule). `qOrder` is described in 7.1.

All new fields are optional: a document built by hand with only `from`, `to`, `strand` stays valid (existing tests keep passing).

### 4.2 Invariants (checked by `location.validate(feature, n, circular)`)

- I1 Parts are in reading order of the feature: the order of the INSDC text after the outer `complement(...)` is undone. For `join(a,b)` the list is `[a,b]`. For `complement(join(a,b))` it is `[b,a]` with minus strand. For `join(a,complement(b))` it is `[a,b]` with strands `+`, `-`.
- I2 `0 <= from <= n` and `0 <= to <= n`; `from > to` only when the document is circular.
- I3 `from === to` if and only if `site === true`. The whole circle is `{from:0,to:n}`; `from === n, to === 0` is never produced (use `0..n`).
- I4 A wrapped part (`from > to`) is one part; its two physical pieces in reading order are `[from,n],[0,to]` for strand `+`/`0` and `[0,to],[from,n]` for strand `-`.
- I5 `strand` is per part; a feature with `strand === 0` has all parts `0`.
- I6 Position hints (`fromMax`, `toMin`, `pick`) are valid only while `from`/`to` are unchanged. Any edit that moves or resizes the part deletes them. `openFrom`/`openTo` are never deleted by an edit.
- I7 At most 10 000 parts; depth, sizes as section 7.5.
- I8 Parts of one feature may share no base, except sites. (This is the existing rule at `layout.js:138`.)

### 4.3 Parse rules (reading order)

1. Parse into a tree; `complement(X)` negates the strand of every part in X and reverses the order of X's parts at that level.
2. `join(...)`/`order(...)` flatten. The outermost operator found is kept in `locOp` (`order` wins if any level is `order`, with a warning if the levels differ).
3. A pair of parts that touch the origin (`join(99..100,1..3)` on a circular record) stays as **two parts**. The reader never merges them (this keeps `formats-write.test.js:25-26` valid). Features made by the UI or finders may hold one wrapped part; the writer splits it per I4.
4. `n^m` requires `m === n+1`, or `n === length && m === 1` on a circular record; anything else is a warning and the feature is kept with `remote` set to the text.

### 4.4 Write rules

- All parts `-`: `complement(join(p_k,...,p_1))`, ranges plain, reversed from the model order. One part: `complement(r)`.
- All parts `+` (or `0`): `join(p_1,...,p_k)`. One part: `r`.
- Mixed: `join(r_1 or complement(r_1), ...)` in model order.
- `locOp === 'order'`: replace `join` by `order`.
- Range text: `n` (one base), `n..m`, with `<`/`>` from the flags; `(a.b)..(c.d)` from `fromMax`/`toMin`; `a.b` for `pick`; `n^n+1` for a site; a circular site at boundary 0 is `n^1`.
- Location text that exceeds the line is broken after a comma or at the 58-character width; continuation lines are re-joined with no space (this already holds, `formats.js:124`).

Worked example (n = 100):

| Model (reading order) | Text |
|---|---|
| `[{98,3,-1}]` | `complement(join(99..100,1..3))` |
| `[{0,3,-1},{98,100,-1}]` | `complement(join(99..100,1..3))` |
| `[{98,100,+},{0,3,+}]` | `join(99..100,1..3)` |
| `[{20,30,-1},{0,10,-1}]` | `complement(join(1..10,21..30))` |
| `[{0,5,+},{7,10,-1}]` | `join(1..5,complement(8..10))` |
| `[{4,4,site}]` | `5^6` |
| `[{0,30,+,openFrom,openTo}]` | `<1..>30` |

### 4.5 How a site between bases is represented

A site is `{from:b, to:b, strand, site:true}` where `b` is the boundary index: base `b` (1-based) lies to its left and base `b+1` to its right. `b = 0` is before the first base, `b = n` after the last. On a circular record `0` and `n` are the same place and the canonical value is `0`. Text `5^6` is `b = 5`; `100^1` on a circular 100 bp record is `b = 0`. On a linear record `b = 0` and `b = n` cannot be written as `n^n+1`; the writer emits a warning and writes `1` / `n` as a one-base feature (the least harmful form), and the reader never produces them.

Why this does not break renderers and selection: they already treat `from === to` as "no extent" (`map-view.js:326`, `sequence-view.js:302`, `layout.js:85-87`); so the site is invisible until view code is told about it, which is the only view change in this spec. `from < to` assumptions are in length arithmetic (`rangeLength` = 0, correct) and in lane assignment (`layout.js:14`, `Math.abs` used, correct). Views must draw a site as a 1-pixel marker and list it as "between 5 and 6" (the existing `rangeText`).

Edit rule for a site at boundary `b` when `[from,to)` is replaced by `L` bases: `b <= from` stays `b` (text typed exactly at the site goes after the marker, matching the "typed exactly at its start or end does not join" rule at `edit.js:6`); `b >= to` becomes `b + L - (to - from)`; strictly inside the replaced range it becomes `from`. A site is never deleted by an edit. Copy keeps a site only if `a <= b <= z` of the copied range `[a,z)` (inclusive at both ends of a range, unlike a base). A reverse copy maps `b` to `total - b`.

### 4.6 How origin-spanning is stored

Unchanged on disk-in-memory: a wrapped part `{from > to}` on a circular document. Files give two parts (read) and get two parts (write). Both forms are valid and equivalent; code that wants physical pieces calls `coords.splitAtOrigin(part, n)` (which respects I4) and code that wants "the same feature, after joining" calls `coords.joinAtOrigin` only for display (primer list, `primerlist.js:33-34`), never for storing.

---

## 5. The coordinate module

New file `app/js/core/coords.js` (UMD, pure, no dependency). Naming: a *range* is `{from, to}` internal (0-based half-open). All functions validate and throw `RangeError` with a message that names the convention; callers in file readers catch it and turn it into a warning.

### 5.1 Conventions of each format

| Domain | First base | Last base | Zero-length | Notes |
|---|---|---|---|---|
| Internal | `from` (0-based) | `to - 1` | `from === to` (site) | `from > to` wraps (circular) |
| Screen / UI | `from + 1` | `to` | "between a and a+1" | 1-based inclusive; feature dialog uses `a > b` for wrap |
| INSDC text (GenBank, EMBL, DDBJ) | `start` | `end` (inclusive) | `n^n+1` | `start <= end`; wrap = two parts |
| GFF3 columns 4-5 | `start` (1) | `end` | `start === end` (spec: site to the right of that base) is ambiguous with a one-base feature | `start <= end`; wrap = two lines |
| BED | `chromStart` (0) | `chromEnd - 1` | `chromStart === chromEnd` | half-open, same as internal |
| VCF | `POS` (1) | `POS + len(REF) - 1` | an insertion is anchored on the base to its left | the anchor base is part of REF |
| SAM text `POS` | 1 (leftmost aligned base) | `POS + refLen - 1` | none | `refLen` from CIGAR |
| BAM binary `pos` | 0 | `pos + refLen - 1` | none | |
| Legacy `.dna` primer `location` (`formats.js:627`) | first (0) | last (0), inclusive | none | converted ad hoc today |
| Legacy `.dna` feature `range` (`formats.js:549`) | 1 | inclusive | none | `"a-b"` |

### 5.2 Functions

```
// 1-based inclusive pair  <->  internal range
fromOneBased(start, end)            -> {from, to}        // {from:start-1, to:end}; throws if start<1 or end<start
toOneBased(range)                   -> {start, end}      // {from+1, to}; throws on a site or a wrapped range
// INSDC / GFF3 / SAM text are all "one based": aliases fromInsdc, toInsdc, fromGff, toGff, fromSam are the same functions
fromZeroBasedHalfOpen(a, b)         -> {from:a, to:b}    // BED, BAM-derived; throws if a<0 or b<a
toZeroBasedHalfOpen(range)          -> [a, b]
fromZeroBasedInclusive(first, last) -> {from:first, to:last+1}  // legacy primer sites
toZeroBasedInclusive(range)         -> [first, last]
// sites
siteFromCaret(a, b, n, circular)    -> {from:a, to:a, site:true}  // "a^b" 1-based; b===a+1, or a===n&&b===1 (circular) -> boundary 0
siteToCaret(boundary, n, circular)  -> {a, b}            // boundary 1..n-1 -> {boundary, boundary+1}; 0 on circular -> {n, 1}; else null
siteToGff(boundary)                 -> {start, end}      // boundary>=1 -> {boundary, boundary}; boundary 0 -> {1, 1}; always paired with attribute clonebio_site=<boundary>
siteFromGff(start, end, attr)       -> boundary          // attr wins; without it start===end is a one-base feature, not a site
insertionToVcf(boundary)            -> {pos, anchor:'left'|'right'}   // boundary>=1 -> pos=boundary (anchor base is base `boundary`); boundary 0 -> pos=1, anchor 'right'
insertionFromVcf(pos, anchor)       -> boundary          // 'left': pos; 'right': pos-1
vcfRefToRange(pos, refLength)       -> {from:pos-1, to:pos-1+refLength}
samToRange(pos, refLength)          -> {from:pos-1, to:pos-1+refLength}
bamToRange(pos, refLength)          -> {from:pos, to:pos+refLength}
// origin
splitAtOrigin(range, n, strand)     -> [{from,to}, ...]  // wrapped -> two pieces in reading order of `strand` (I4); else one
joinAtOrigin(pieces, n)             -> range|null        // exactly [x..n],[0..y] (either order) -> {from:x,to:y}
normalize(range, n, circular)       -> range             // wraps positions into [0,n) when circular, clamps when linear; to===n kept (not 0) when from<to
length(range, n)                    -> integer           // same as dna.rangeLength
toUiText(range, n)                  -> "a..b" | "a..n, 1..b" | "between a and a+1"   // replaces layout.rangeText body
fromUi(a, b, n, circular)           -> range             // b<a allowed only if circular -> wrapped; a===b is one base (never a site)
```

`dna.rangeLength`, `layout.rangeText` and `layout.intervals` keep their names and delegate (no caller changes).

### 5.3 Worked examples (n = 100)

| Statement | Internal | GenBank/EMBL | GFF3 | BED |
|---|---|---|---|---|
| Base 1 | `{0,1}` | `1` | `1 1` | `0 1` |
| Last base | `{99,100}` | `100` | `100 100` | `99 100` |
| Whole record | `{0,100}` | `1..100` | `1 100` | `0 100` |
| Site before base 1 | `{0,0,site}` | circular: `100^1`; linear: not writable (warn, write `1`) | `1 1`, `clonebio_site=0` | `0 0` |
| Site between 5 and 6 | `{5,5,site}` | `5^6` | `5 5`, `clonebio_site=5` | `5 5` |
| Site after last base | `{100,100,site}` | circular: normalised to 0 on read; linear: warn | `100 100`, `clonebio_site=100` | `100 100` |
| Over the origin, bases 99,100,1,2,3 | `{98,3}` | `join(99..100,1..3)` | two lines `99 100`, `1 3` | two blocks |
| Primer site, legacy `location` "10-29" | `{10,30}` (`fromZeroBasedInclusive(10,29)`) | `11..30` | `11 30` | `10 30` |
| VCF insertion of `TT` after base 40 (`POS=40,REF=A,ALT=ATT`) | boundary 40 = `{40,40,site}` | `40^41` | `40 40` + site attr | `40 40` |
| SAM `POS=1`, 36M | `{0,36}` | `1..36` | `1 36` | `0 36` |

### 5.4 Migration of existing conversions

Replace, without behaviour change: `formats.js:82` (`a - 1`), `formats.js:222` (`p.from + 1`), `formats.js:413`, `formats.js:433`, `formats.js:549-551`, `formats.js:627` (`Number(r[2]) + 1`), `assembly.js:94` (name text), `feature-dialog.js:28,64`, `layout.js:85-88`. The `layout.partsOverlap` function stays in the 1-based inclusive frame of the dialog and gets its conversions from `fromUi`/`toUiText`.

---

## 6. Parser and writer rules per format

Each format below is declared **lossless** (re-saving after reading changes only line layout), **lossless within a profile**, or **lossy** with the exact list of what is dropped and warned about.

### 6.1 Shared: warnings

`parse*` returns documents; each document gets `meta.warnings = [{code, line, message}]` (cap 200, plus `meta.warningCount`). Codes: `LOC_DROPPED`, `LOC_REMOTE`, `LOC_RANGE`, `LOC_SITE_UNWRITABLE`, `SEQ_GAP`, `SEQ_INVALID`, `SEQ_MIXED_UT`, `SEQ_LENGTH_MISMATCH`, `QUAL_KEY`, `QUAL_NEWLINE`, `QUAL_CAP`, `HDR_DROPPED`, `FMT_UNSUPPORTED_BY_TARGET`, `GUESS_MOLECULE`. Writers take `opts.warnings` (an array they push to). The app shows a single toast with the count and a details list; core stays UI-free.

### 6.2 GenBank and DDBJ (one layout)

DDBJ files are the same flat file as GenBank with every header field filled; `writeDdbj` stays "GenBank plus `KEYWORDS    .` when empty". There is one reader.

**Declaration: LOSSLESS** for LOCUS, header blocks, features, qualifiers (text, order, bare/quoted, duplicates), `source` entries, location syntax, ORIGIN letters (IUPAC, N runs) and case runs. **Normalised:** physical line breaks inside DEFINITION and qualifier values; indentation width; CRLF and lone CR become LF; `BASE COUNT` regenerated or dropped; ORIGIN number column width. **Dropped with warning:** nothing structural; characters that are not valid in a nucleotide record become N (counted); newline in a qualifier value becomes a space.

Reader rules:
1. Strip a leading BOM from the text given to every `parse*` function.
2. LOCUS is read by tokens, not column regex: `LOCUS <name> <length> (bp|aa) [<molecule type>] [linear|circular] [<division>] [<date>]`. Name is the first token (to 255). `ss-/ds-/ms-` prefixes and RNA types are kept in `meta.locus.moleculeType` verbatim. `aa` means protein; `bp` with a length mismatch gives `SEQ_LENGTH_MISMATCH` (declared length kept in `meta.declaredLength`, as today).
3. Header blocks: a line starting in column 1 with an upper-case word starts a block; indented lines continue it (subkeywords such as `ORGANISM`, `AUTHORS` are two-space indented). Every block is stored (7.2).
4. Feature table: a feature line has its key in columns 6-20 (1 to 8 spaces of indent accepted, as `formats.js:142`), a qualifier or continuation line is indented >= 9 spaces.
5. Qualifier reading uses a small state machine with quote state: a physical line starts a new qualifier only when no quote is open and it matches `^/[A-Za-z0-9_'-]+(=|$)` (fixes D13). An open quote is one with an odd count of `"` once `""` pairs are removed.
6. Joining wrapped lines: join with one space, except (a) `translation`, `transl_except`, `anticodon`, `db_xref`, `protein_id` join with nothing, and (b) when the previous physical line holds no space in its value part and is at least 78 columns wide, it was a forced cut and the join is with nothing (fixes D12). Leading indent of exactly 21 columns is removed; further spaces are kept.
7. Value forms: `/k="text"` (quote doubling `""` is one `"`), `/k=bare` (kept bare), `/k` (flag, stored as `""`).
8. `ORIGIN`: letters only, digits and spaces ignored; case runs kept (7.4); gap characters and non-IUPAC letters become N with a count (R-S2). Lines after `//` are not part of the record. BASE COUNT and CONTIG lines are kept as header blocks.

Writer rules:
1. LOCUS: `LOCUS` + 7 spaces, name padded to 16 (a longer name is written whole, followed by one space, and the rest of the line shifts right), length right-aligned to 11, ` bp`/` aa`, molecule type word (default `DNA`; `RNA` if `meta.rna`), topology, division (default `SYN`), date. Date: `meta.locus.date` if present, otherwise today's date (the app clears it when the document is edited, so a saved copy of an unedited file keeps its date).
2. Blocks in this order: DEFINITION, ACCESSION, VERSION, DBLINK, KEYWORDS, SOURCE (+ORGANISM), REFERENCE (each), COMMENT, then unknown blocks in their original relative order, each wrapped at 79 columns with the 12-column indent; REFERENCE sub-keys use the 2-space indent. COMMENT physical lines are written as read.
3. `FEATURES` then `source` entries (as read, in position among features: they are stored with `isSource` and their order), then features. Key in column 6, padded to 16; location from column 22.
4. Qualifiers in `qOrder` order, then any not in `qOrder` (added by the program) in object order. Quote everything except keys that the INSDC table defines as literal or controlled vocabulary: `anticodon, citation, codon_start, compare, direction, estimated_length, mod_base, number, rpt_type, rpt_unit_range, tag_peptide, transl_except, transl_table`, plus any value read bare. Quote doubling for `"`.
5. Wrapping: width 58 (columns 22-79). Break only at a space that has non-space characters on both sides, and never so that a continuation line starts with `/`. If no such space exists within the width, cut exactly at the width (column 79). Space-wrapped lines are at most 78 columns, so rule 6 of the reader cannot mistake a space break for a forced cut.
6. Never write a feature key longer than 15 characters or with a space; fall back to `misc_feature` plus `/clonebio_type` (existing rule, `formats.js:40`, `263`).
7. `/clonebio_history` stays on the first `source`, as today.
8. Nothing is invented: `/label` is written only if present in `qualifiers`, or if the user named a feature that had none (`f.nameSetByUser`); the colour qualifiers are written only when `f.color` differs from the type default, and then both keys, as now; if exactly one was read, exactly that one is written back (kept in `qOrder`).
9. ORIGIN: 60 letters per line in groups of 10; case as 7.4.

### 6.3 EMBL

**Declaration: LOSSLESS** for ID fields (`SV`, topology, molecule type, data class, division, length), AC, SV, DT, DE, KW, OS, OC, OG, RN/RP/RX/RA/RT/RL, DR, CC, FH/FT features and qualifiers, sequence and case runs. **Normalised:** `XX` spacers regenerated, `SQ` base counts recomputed, 75-column wrapping of text lines. **Dropped with warning:** none; a protein record is refused (as now, `formats.js:314`).

- Reader: ID is split on `;`: new form (7 fields, `SV n`) and old form (`name standard; circular DNA; SYN; 40 BP.`) both read (D16). `FT` prefix is replaced with spaces and the GenBank feature-table reader (6.2 rules 4-7) is reused, so the two formats cannot drift apart.
- Writer: `ID   name; SV n; topology; molecule type; class; division; n BP.` from `meta.locus` (defaults `1; linear; genomic DNA; STD; SYN`). Header lines `AC DT DE KW OS OC RN... DR CC` in that order; unknown lines kept at their original relative order. FT lines as 6.2 writer rules 3-8 with `FT` + 3 spaces then key, continuation `FT` + 19 spaces; `SQ` lines 60 letters in six groups of ten then the running count right-aligned in column 80 (existing layout, `formats.js:354-358`). Text lines wrapped at 75 columns following the same break rule (5).

### 6.4 GFF3

**Declaration: LOSSY, with a defined profile.** Kept: seqid, type, start, end, strand, phase, `ID`, `Name`, `Parent`, `Note`, `Dbxref`, `Ontology_term`, all other attributes, the `source` and `score` columns, `##sequence-region`, other pragmas (stored in `meta.gffPragmas`), the embedded `##FASTA` sequence, `Is_circular`. **Not kept:** qualifier order and bare/quoted form; header blocks (LOCUS date, REFERENCE, etc.: warning `HDR_DROPPED`); `locOp` (join and order look the same); `remote` locations (warning `LOC_REMOTE`); `fromMax`/`toMin`/`pick` (written as the outer span, warning); uncertain ends other than `<` and `>`.

Reader:
1. Coordinates through `coords.fromGff`; a line with `start > end`, `start < 1` or `end > n` is dropped with `LOC_RANGE` (D11).
2. Lines sharing an `ID` and type are one feature. Parts get reading order: for `-` strand features sort descending by `start`, for `+` ascending, **unless** each line has `clonebio_part=<k>` (1-based reading index, written by CloneBio), which wins. On a circular record two parts, one ending at `n` and one starting at `1`, are ordered `[x..n],[1..y]` for `+` and `[1..y],[x..n]` for `-` (D9).
3. `codon_start` comes from the phase of the first part in reading order (`codon_start = phase + 1`) (D9).
4. `ID`, `Parent`, source and score are kept in `f.gff = {id, parent, source, score}`; `Parent` links are not interpreted. `Note` maps to `note`, `Dbxref` to `db_xref`, `Name` to `label` (existing).
5. A site is a line with `clonebio_site=<b>`; without it `start === end` is one base.

Writer:
1. Parts written in reading order with ascending coordinates inside each strand group is *not* required; the writer writes reading order and adds `clonebio_part=<k>` to every line of a multi-part feature.
2. Phase of part `i` of a CDS: `(3 - (sum of lengths of parts 0..i-1 minus (codon_start - 1)) mod 3) mod 3` (D10). Non-CDS: `.`.
3. Sites: `siteToGff`, with `clonebio_site=<b>`.
4. Wrapped parts: two lines (existing behaviour), in I4 order.

### 6.5 FASTA

**Declaration: LOSSY by definition.** Features, qualifiers and headers are dropped; a warning `FMT_UNSUPPORTED_BY_TARGET` is raised if the document has any. Kept: name (first header word), the full header text (so `>seq1 some desc circular` survives a re-save when the name is unchanged: writer emits `meta.definition` when it starts with the current name, otherwise `name` + ` ` + definition), topology word, case runs (7.4).
Reader: `;` lines inside a record are comments and skipped (D21); digits and spaces ignored; `*` ends a protein. Writer: line width 70 (unchanged), upper case unless case runs exist.

### 6.6 Molecule guess (FASTA, plain text)

1. Header hint wins: RefSeq-style accession prefixes `NP_ XP_ YP_ WP_` mean protein, `NC_ NM_ NR_ XM_ XR_ NG_` mean nucleotide.
2. Any letter outside the nucleotide codes plus `X` (that is any of `E F I J L O P Q Z`) means protein. `X` alone does not decide.
3. All letters in `ACGTUN` (>= 90% of residues) and length >= 12: DNA. Fewer than 12 residues, or `X` present, or between 70% and 90%: set `meta.guess = 'low'` and warn `GUESS_MOLECULE`; the app asks.
4. GenBank and EMBL never guess: LOCUS (`bp`/`aa`) and the ID line decide.
Examples: `GAGAGAG` -> low-confidence DNA (asks); `MKV` -> protein (M, K, V are not 90% nucleotide); `ACGTX` -> low; `ACGTACGTACGTACGTACGTACGTACGTM` -> low.

### 6.7 Sequence alphabet

- A nucleotide record is stored upper-case T-alphabet. `U` -> `T`, `meta.rna = true` if no `T` was seen; if both were seen each `U` is `T` and `SEQ_MIXED_UT` is raised, `meta.rna` unset.
- GenBank/EMBL: gap characters (`-`, `.`) and non-IUPAC letters -> `N`, counted into `SEQ_GAP` / `SEQ_INVALID` (positions preserved).
- FASTA/plain: `-` is an alignment gap and is removed with a `SEQ_GAP` count (a FASTA has no features, so no coordinate depends on it); other invalid letters -> `N` counted.
- `cleanDna` gains an options argument `{gaps: 'n' | 'drop', rna: true}` and returns `{seq, invalid, gaps, rna, mixedUT}`; the existing call sites keep working (default behaviour is unchanged for non-file input such as typing into the editor).

---

## 7. Unknown-data preservation

### 7.1 Qualifiers

`feature.qualifiers` stays `{key: [values]}`, so all current consumers work. A feature read from a file also gets `qOrder`: an array of `[key, index, flags]` in file order (flags bit 0 = bare, unquoted). Writers follow `qOrder`, skipping entries whose value no longer exists, and append qualifiers not listed (added or edited by the program) in object order. Code that edits a value in place keeps its index; code that replaces an array appends. `qOrder` is copied by clip/paste/assembly/PCR the same way `qualifiers` is (these already deep-copy `qualifiers`; they gain the `qOrder` copy).

### 7.2 Header blocks

```json
"meta": {
  "locus":   { "name": "pUC_very_long...", "moleculeType": "ds-DNA", "topology": "circular", "division": "SYN", "date": "01-JAN-2020" },
  "definition": "...", "accession": "X00001", "version": "X00001.1",
  "keywords": "test; demo.",
  "organism": { "name": "synthetic construct", "lineage": "other sequences; artificial sequences." },
  "references": [ { "n": 1, "range": "(bases 1 to 60)", "authors": "...", "title": "...", "journal": "...", "pubmed": "...", "remark": "..." } ],
  "comment": "line one\nline two",
  "extra": { "format": "genbank", "blocks": [ { "tag": "DBLINK", "lines": ["BioProject: PRJNA1"] } ] }
}
```

Known blocks are structured so GenBank and EMBL can exchange them (GenBank `VERSION` with `SV` in the EMBL `ID`; `KEYWORDS` with `KW`; `SOURCE`/`ORGANISM` with `OS`/`OC`; `REFERENCE` with `RN RP RA RT RL RX`; `DBLINK` with `DR`; `COMMENT` with `CC`). `extra.blocks` holds anything else as `{tag, lines}` (lines with their continuation indent removed), re-emitted at the end of the header in original order and only to the same family of format. When a document goes to another family the unknown blocks are dropped with `HDR_DROPPED`. `source` entries are stored as `meta.sources = [{ location, qualifiers, qOrder }]`; `meta.source` (existing, used by `pullHistory`) stays as an alias to the first, so `formats.js:25-38` is unchanged.

### 7.3 Serialisation order

LOCUS/ID, DEFINITION, ACCESSION, VERSION, DBLINK, KEYWORDS, SOURCE, REFERENCE, COMMENT, unknown blocks, FEATURES (sources and features in original relative order; features added later at the end), ORIGIN/SQ. The history record `/clonebio_history` is written on the first `source`.

### 7.4 Case runs

Only when a nucleotide record has both upper- and lower-case letters: `meta.caseRuns = [[from,to], ...]` of lower-case runs, and `meta.caseStyle = 'mixed'`. All-lower input gives `caseStyle: 'lower'`, all-upper `'upper'`, with no runs. Writers: GenBank/EMBL use `lower` unless the style is `upper` or `mixed`; FASTA uses `upper` unless the style is `lower` or `mixed`. `replaceRange` remaps runs with `mapStart/mapEnd` and gives inserted text the style of the left neighbour (unmasked in the mixed case). Cap: 100 000 runs; beyond that the style falls back to `upper` with a warning.

### 7.5 Size caps (all enforced at read, warning `QUAL_CAP`/`LOC_RANGE`, never a crash)

Location text 256 KiB; parts per feature 10 000; nesting depth 16; qualifier value 64 KiB (translation 1 MiB); qualifiers per feature 1 000; features per record 200 000; header block 256 KiB total; one physical line 1 MiB; warnings 200. A value over its cap is truncated, flagged, and the feature kept.

---

## 8. Test plan

Test files: `test/location.test.js`, `test/coords.test.js`, `test/format-golden.test.js`, `test/format-properties.test.js`, `test/format-fuzz.test.js`. Fixtures in `test/fixtures/golden/` as `NAME.gbk|embl|gff3|fa` with a sibling `NAME.expect.json` (parsed model, hand-checked). Property tests use a seeded generator (the same linear-congruential idiom as `formats-write.test.js:7`) so failures reproduce.

### 8.1 Golden corpus (30 named cases)

Locations (text in, model out, text out):
- L01 `plain-range` `1..100`; L02 `single-base` `100`; L03 `partial-both` `<1..>30`; L04 `partial-one-end-minus` `complement(<1..10)` (keeps `openFrom` on the top strand, not swapped).
- L05 `site-middle` `5^6`; L06 `site-circular-origin` `100^1` on a circular 100 bp record; L07 `site-linear-bad` `0^1` (warning, feature kept as remote text).
- L08 `uncertain-start` `(5.9)..20`; L09 `uncertain-end` `1..(5.9)`; L10 `pick-one` `5.9`.
- L11 `order-op` `order(1..5,8..10)`; L12 `join-minus-reading` `complement(join(1..10,21..30,41..50))` (model order 41.., 21.., 1..).
- L13 `join-mixed-strand` `join(1..5,complement(8..10))`.
- L14 `origin-plus` `join(99..100,1..3)`; L15 `origin-minus` `complement(join(99..100,1..3))`; L16 `origin-minus-single-part` model `{98,3,-1}` written as L15's text.
- L17 `remote-part` `join(1..5,AB000001.1:10..20)` (kept verbatim, local part drawn); L18 `gap-element` `join(1..5,gap(10),20..30)`.
- L19 `nested-complement` `complement(join(complement(1..5),8..10))`; L20 `deep-nesting-16` and L20b depth 17 (warning).

Headers and sequence:
- G21 `locus-long-name-ds-DNA-date` (D16 line verbatim); G22 `all-header-blocks` (VERSION, DBLINK, KEYWORDS, SOURCE/ORGANISM, two REFERENCE, COMMENT, unknown `PRIMARY` block); G23 `embl-old-id`; G24 `embl-all-blocks` (KW, OS, OC, RN, RA, RT, RL, DR, CC); G25 `two-source-features`.
- G26 `qualifier-order-and-dups` (`gene, note, db_xref, gene`, bare `/rpt_type=tandem`, flag `/pseudo`); G27 `qualifier-hostile-values` (embedded `""`, 100-character word, leading `/`, double spaces, value over two lines, a note containing `ORIGIN` and `//` on a continuation line); G28 `crlf-bom` (CRLF and BOM, whole record).
- G29 `sequence-nasty` (lower-case soft-mask runs, IUPAC, N runs, `-` and `.`, `u`); G30 `fasta-comments-rna-short` (`;` comment lines, RNA FASTA, one 5-residue record, header text kept).

Each golden case asserts: (a) parse equals `.expect.json`, (b) `parse(write(parse(x)))` deep-equals `parse(x)` for every format whose declaration covers the case, (c) `write(parse(write(parse(x))))` is byte-identical to `write(parse(x))` (idempotent), (d) the warning codes listed in the sidecar.

### 8.2 Property tests (exact properties)

- P1 (location round trip). For random trees of depth <= 4 over `join/order/complement` of ranges, sites, partial and fuzzy ends: `parseInsdc(formatInsdc(parseInsdc(t))).parts` deep-equals `parseInsdc(t).parts`.
- P2 (coordinates). For every `a <= b` in `0..n` (n in 1, 2, 5, 60, 61): `fromOneBased(...toOneBased(r))`, BED, BAM, zero-based-inclusive round trips are identities; `siteFromCaret(siteToCaret(b))` is identity for `b` in `0..n`; `splitAtOrigin` then `joinAtOrigin` is identity for every wrapped range.
- P3 (flat-file identity). For random valid documents (circular and linear, 0-6 features of random type, strand, parts, flags, qualifiers incl. hostile strings): `parse(write(d))` equals `d` after normalising the physical-split of wrapped parts (existing helper `split`, `formats-write.test.js:22`), for GenBank, DDBJ, EMBL.
- P4 (idempotence). `write(parse(write(d))) === write(d)` for GenBank, EMBL, GFF3.
- P5 (edit). After a random `replaceRange(doc, from, to, text)`: every part satisfies I2; features wholly outside `[from,to]` keep their reading order and length; a site not strictly inside the replaced range survives; `openFrom/openTo` flags are unchanged; `fromMax/toMin/pick` are absent exactly on parts the edit touched.
- P6 (copy). `clip.extract(doc, {0,n})` has the same locations as `doc` (identity, parts and order) for linear and circular docs; `extract` of a reverse copy applied twice is the identity.
- P7 (assembly). `assembly.buildDoc` of the single fragment `bluntFragment(doc, 0, n)` (circular) gives the same locations as `doc`, in the same order; `flip` twice is the identity.
- P8 (PCR). For `productDoc`, each feature part either lies wholly inside the product (same bases and reading order as the template) or is clipped and carries the matching `openFrom/openTo`.
- P9 (layout). No GenBank/DDBJ line exceeds 79 characters, no EMBL line exceeds 80, no line other than a COMMENT/CC line read from a file; no continuation line starts with `/` unless it opens a qualifier.
- P10 (qualifier values). For strings drawn from `{a, space, "/", '"', "x" * 1..120}` without newline: value out equals value in; with newline: newline runs become one space.
- P11 (GFF3). For features with phase from `codon_start`: `parseGff3(writeGff3(d))` keeps strand, bases, reading order and `codon_start`; phase of part i equals the formula in 6.4.

### 8.3 Fuzz plan for hostile files

Harness: take each golden file, apply 2000 seeded mutations per file (flip a byte, delete or duplicate a line, truncate at a random offset, insert CR, NUL, BOM, a 100 000-character line, a number with 30 digits, 5 000 nested `join(`), then run `parse(name, bytes)`. Pass conditions: (1) it returns `{format, docs}` or throws an error with a `message` string (never a non-Error, never a hang); (2) each doc passes `location.validate` for every feature and `0 <= from, to <= n`; (3) each case finishes within 2 s and a 1 MB file within 3 s on the CI machine; (4) `meta.warnings.length <= 200`.
Targeted cases: 80 000-character unbroken word in a location (must be < 50 ms; today 4.7 s, D24); 20 000-deep `join(` (warning, not a stack overflow); 50 000 parts (cap 10 000: warning, truncated); a qualifier of 5 MB (capped); 10^6 features (capped); `LOCUS` with a 10 000-character name (cut at 255 with warning). Regex rule enforced by review and by a unit test: every regex applied to unbounded input is anchored at a known position and has no nested quantifier; the location tokenizer is a hand-written scanner.

---

## 9. Rollout steps

Each step is a separate shippable change; run `node --test` after each; the 264 existing tests stay green at every step.

1. **coords.js** (new file) and `coords.test.js` (P2, C01-C10 boundary tests: base 1, last base, empty range at 0 and n, site middle, site at the origin on circular, wrapped ranges, legacy inclusive). No consumer changes. Verify: new tests only.
2. **location.js** (new: `parseInsdc`, `formatInsdc`, `validate`). `formats.parseLocation` becomes a wrapper returning the old array shape (extra fields allowed). Fixes D1, D4-D6, D24, D25 in the parser. Verify: P1, L01-L20. **Must not change:** `core.test.js:109-113`.
3. **Writers use `formatInsdc`**; GenBank, EMBL, GFF3 write sites, flags, `order`, correct wrap order. Fixes D2, D7. Verify: P3 location part, G-cases for locations. **Must not change:** `formats-write.test.js:20-35` (wrapped part still reads back as two parts), `formats-write.test.js` 88-95 (type survives).
4. **Transformations**: `edit.js` (`mapLocation` keeps sites, flags), `clip.js` (drop `inOrder` sort; keep reading order from the source; reverse reverses order), `assembly.buildDoc` (no sort, no merge; collect per source part in part order), `pcr.productDoc` (flags and note). Fixes D3, D8, D26. Verify: P5-P8. **Must not change:** `edit.test.js` (including the origin tests at line 59), `clip.test.js` (including the `partial` note assertion), `assembly.test.js`, `pcr.test.js`, `tracks.test.js`.
5. **Qualifier layer**: state-machine reader, forced-cut rule, wrap rule, `qOrder`, no invented `/label` or colour key, newline and key policy, size caps. Fixes D12-D14, D17. Verify: G26-G28, P9, P10. **Must not change:** `core.test.js:135` (`clonebio_direction`), history test `formats-write.test.js:79`.
6. **Headers**: `meta.locus`, structured and `extra` blocks for GenBank and EMBL, DEFINITION wrapping, multiple sources, old EMBL ID. Fixes D15, D16, D18. Verify: G21-G25, P4.
7. **Sequence layer**: BOM in every entry point, `cleanDna` options, RNA flag, gaps to N, case runs, molecule guess, FASTA comments and header text. Fixes D19-D22. Verify: G29, G30. **Must not change:** `protein.test.js`, `smoke.test.js` expectations on opening the fixtures.
8. **GFF3**: reading-order inference, phase maths, bounds, hierarchy data, `clonebio_part`, `clonebio_site`. Then migrate the remaining ad hoc `+1/-1` sites to `coords` (R-C1). Fixes D9-D11, D23 (primer drop becomes a counted warning, behaviour kept; see Q5). Verify: P11, golden GFF3 cases. **Must not change:** `formats-write.test.js:96-110` (primer tests).
9. **Warnings in the UI and the fuzz suite**: one toast, a details list; `format-fuzz.test.js` in the normal test run with a smaller iteration count (200 per file) and the full 2000 under an environment variable.

---

## 10. Risks

- **Reading-order stays a convention.** Only `validate()` and tests enforce I1; a future module that sorts parts reintroduces D8. Mitigation: P5-P8 and a comment at the top of `location.js`.
- **Stored wrapped parts vs two parts.** Two representations of the same feature complicate equality checks (existing view and primer code already handle both). Mitigation: tests compare via `splitAtOrigin`; do not canonicalise on read.
- **Sites at the origin of a linear record** have no INSDC spelling; we degrade to a one-base feature with a warning rather than lose the feature.
- **The forced-cut reader heuristic** can glue words of a foreign file whose writer filled a line to the limit with a single-token line. Mitigation: the rule applies only when the previous physical line has no space at all in its value and is >= 78 columns wide; golden G27 covers both directions.
- **`qOrder` desynchronises** from `qualifiers` after an edit. Mitigation: writers tolerate missing and extra entries; `validate` reports a mismatch only as a warning.
- **Date policy** changes what users see in saved files (older date kept). Mitigation: Q4.
- **Performance** of retaining header blocks and case runs on 100 Mbp records. Mitigation: caps in 7.5; runs are run-length encoded.
- **Wave-0 neighbours**: other specs touching `formats.js` (UI warnings, alignment) will conflict textually; land steps 1-2 first so they only add call sites.

---

## 11. Open questions for the owner (recommended answers)

1. **Keep the primer-drop on read** (a `primer_bind` whose 3' end does not pair, `formats.js:604`)? Recommend: keep the behaviour (tests depend on it) but count it as warning `LOC_DROPPED` with the feature name, and keep the dropped feature in `meta.extra.droppedFeatures` (so it is written back to GenBank). *Alternative:* keep always, mark `/note`. Decided 2026-11-21: recommended answer.
2. **Soft-mask case runs in scope for Wave 0?** Recommend yes for FASTA/GenBank read and write, no UI for them (R-S4 is SHOULD).
3. **LOCUS date policy**: keep the file's date and clear it on edit, or always today? Recommend keep-and-clear-on-edit. Decided 2026-11-21: recommended answer.
4. **Molecule guess for very short input (< 12 residues)**: ask the user, or default to DNA? Recommend ask (one-line prompt: "Is this DNA or protein?") with a remembered choice per session. Decided 2026-11-21: recommended answer. Built so far as a note after opening ("a guess because it is very short"), not a question; asking needs a forced-molecule read in the reader, not done yet.
5. **GFF3 site encoding**: custom attribute `clonebio_site` (recommended) or spec-only `start === end` with no way to tell a site from a one-base feature?
6. **Sites at boundary 0/n on linear records**: warn and write one base (recommended) or refuse to save to GenBank?
7. **Should `order` be preserved as an operator** (recommended) or normalised to `join`? It matters only to other readers.
8. **Non-IUPAC letters and gaps in GenBank/EMBL records become N**: or reject the file? Recommend N with a visible warning, since rejecting loses the user's work.
9. **Names longer than 16 characters in LOCUS**: write them whole (recommended; shifts columns) or truncate and keep the full name in a `/note` on `source`?
10. **GFF3 `Parent` hierarchy**: kept as data only (recommended) or turned into combined features (gene+mRNA+CDS) on read? Combination is a separate feature.
11. **Maximum record size** for the 7.5 caps: are 200 000 features and 1 MiB translations acceptable for the largest files users open?

---

## 12. Definition of done

- Every defect D1-D26 has a named test that failed before the change and passes after.
- All requirements marked MUST are covered by tests listed in section 8; SHOULDs are done or deferred in writing in section 11.
- `node --test` passes: the existing 264 plus the new files; the nine existing tests named in section 9 are unmodified.
- The golden corpus (30 cases) passes in all formats it applies to, with the idempotence assertion.
- The fuzz suite runs 200 mutations per golden file in CI with no failure, the 80 000-character location parses in < 50 ms.
- A repo search shows format and coordinate conversions only via `coords.js`.
- A manual round trip of three real files (a plasmid with many features, a record with references and comments, a record with an origin-spanning minus-strand CDS) through GenBank, EMBL and DDBJ gives a text diff that contains only whitespace and wrap changes.
- This document's defects table is moved to a changelog entry, with warnings visible in the UI.

---

## 13. Effort estimate

| Step | Size | Notes |
|---|---|---|
| 1 coords.js and tests | S | pure functions; the boundary table is the work |
| 2 location.js parser/formatter/validate | M | scanner, model fields, 20 golden cases |
| 3 writers on formatInsdc | S | mostly deletion of `locationText` |
| 4 edit, clip, assembly, PCR | M | four modules; property tests P5-P8 take most of the time |
| 5 qualifier layer | M | state machine, wrapping rules, `qOrder`, caps |
| 6 headers and LOCUS/ID | L | most format code; structured blocks for two formats and cross mapping |
| 7 sequence layer | M | alphabet policy, case runs, guess, FASTA fixes |
| 8 GFF3 and migration of `+1/-1` | M | order inference, phase, bounds, hierarchy data |
| 9 warnings UI and fuzz suite | M | one toast plus the harness |

Total: about 2 L-equivalents of work; steps 1-4 (the location core, S1-visible bugs D1-D8 and D26) are the first release and should land before the rest.
