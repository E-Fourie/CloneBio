// Header fidelity: defects D15, D16, D18 (and D22 for the byte-order mark).
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

const SEQ = 'acgtacgtac'.repeat(6);
const GB = [
  'LOCUS       pUC_very_long_plasmid_name_over_sixteen 60 bp ds-DNA circular SYN 01-JAN-2020',
  'DEFINITION  A synthetic test plasmid with a definition that is long enough to need',
  '            wrapping over more than one line.',
  'ACCESSION   X00001',
  'VERSION     X00001.1',
  'DBLINK      BioProject: PRJNA1',
  'KEYWORDS    test; demo.',
  'SOURCE      synthetic construct',
  '  ORGANISM  synthetic construct',
  '            other sequences; artificial sequences.',
  'REFERENCE   1  (bases 1 to 60)',
  '  AUTHORS   Smith,J. and Jones,K.',
  '  TITLE     A study of plasmids',
  '  JOURNAL   Nature 1 (1), 1-2 (2020)',
  '   PUBMED   12345',
  'REFERENCE   2  (bases 10 to 20)',
  '  AUTHORS   Doe,J.',
  '  TITLE     Another',
  '  JOURNAL   Unpublished',
  'COMMENT     line one',
  '            line two',
  'PRIMARY     REFSEQ_SPAN         PRIMARY_IDENTIFIER PRIMARY_SPAN        COMP',
  '            1-60                X00001.1            1-60',
  'FEATURES             Location/Qualifiers',
  '     source          1..60',
  '                     /organism="synthetic construct"',
  '     source          10..20',
  '                     /note="second source"',
  '     misc_feature    5..9',
  '                     /label="x"',
  'ORIGIN',
  '        1 ' + SEQ.slice(0, 10) + ' ' + SEQ.slice(10, 20) + ' ' + SEQ.slice(20, 30) + ' ' + SEQ.slice(30, 40) + ' ' + SEQ.slice(40, 50) + ' ' + SEQ.slice(50, 60),
  '//', ''
].join('\n');

test('D15 and D16: every header block and the LOCUS fields survive GenBank to GenBank', () => {
  const d = F.parseGenBank(GB)[0];
  assert.strictEqual(d.name, 'pUC_very_long_plasmid_name_over_sixteen');
  assert.deepStrictEqual(d.meta.locus, { name: d.name, moleculeType: 'ds-DNA', topology: 'circular', division: 'SYN', date: '01-JAN-2020' });
  assert.strictEqual(d.meta.version, 'X00001.1');
  assert.strictEqual(d.meta.keywords, 'test; demo.');
  assert.strictEqual(d.meta.organism.lineage, 'other sequences; artificial sequences.');
  assert.strictEqual(d.meta.references.length, 2);
  assert.strictEqual(d.meta.references[0].pubmed, '12345');
  assert.deepStrictEqual(d.meta.dblink, ['BioProject: PRJNA1']);
  assert.strictEqual(d.meta.comment, 'line one\nline two');
  assert.strictEqual(d.meta.extra.blocks[0].tag, 'PRIMARY');
  const out = F.writeGenBank(d);
  assert.match(out, /^LOCUS {7}pUC_very_long_plasmid_name_over_sixteen {1,}60 bp {4}ds-DNA {2}circular SYN 01-JAN-2020$/m);
  for (const tag of ['VERSION     X00001.1', 'DBLINK      BioProject: PRJNA1', 'KEYWORDS    test; demo.', '  ORGANISM  synthetic construct', 'REFERENCE   1  (bases 1 to 60)', '  AUTHORS   Smith,J. and Jones,K.', '   PUBMED', 'REFERENCE   2  (bases 10 to 20)', 'PRIMARY     REFSEQ_SPAN']) assert.ok(out.includes(tag.replace('   PUBMED', '  PUBMED')), tag);
  const again = F.parseGenBank(out)[0];
  assert.deepStrictEqual(again.meta.references, d.meta.references);
  assert.deepStrictEqual(again.meta.extra, d.meta.extra);
  assert.strictEqual(F.writeGenBank(again), out);
  assert.ok(out.split('\n').every(l => l.length <= 79 || /^LOCUS/.test(l)));
});

test('D15: a long DEFINITION is wrapped, and a saved copy keeps the date of an unedited file', () => {
  const d = F.makeDoc({ name: 'x', seq: SEQ, meta: { definition: 'word '.repeat(60).trim() } });
  const out = F.writeGenBank(d);
  assert.ok(out.split('\n').every(l => l.length <= 79));
  assert.strictEqual(F.parseGenBank(out)[0].meta.definition, d.meta.definition);
  assert.match(F.writeGenBank(F.parseGenBank(GB)[0]), /01-JAN-2020/);
});

const EMBL = [
  'ID   TEST1; SV 3; circular; genomic DNA; STD; SYN; 60 BP.',
  'XX', 'AC   X00002;', 'XX',
  'DT   01-JAN-2020 (Rel. 1, Created)', 'XX',
  'DE   Test record', 'XX', 'KW   test; demo.', 'XX',
  'OS   synthetic construct', 'OC   other sequences; artificial sequences.', 'XX',
  'RN   [1]', 'RP   1-60', 'RX   PUBMED; 12345.', 'RA   Smith J., Jones K.;', 'RT   "A study";', 'RL   Nature 1:1-2(2020).', 'XX',
  'DR   BioProject; PRJNA1.', 'XX',
  'CC   line one', 'CC   line two', 'XX',
  'FH   Key             Location/Qualifiers', 'FH',
  'FT   source          1..60', 'FT                   /organism="synthetic construct"',
  'FT   misc_feature    5..9', 'FT                   /label="x"',
  'XX', 'SQ   Sequence 60 BP; 15 A; 15 C; 15 G; 15 T; 0 other;',
  '     ' + SEQ.slice(0, 10) + ' ' + SEQ.slice(10, 20) + ' ' + SEQ.slice(20, 30) + ' ' + SEQ.slice(30, 40) + ' ' + SEQ.slice(40, 50) + ' ' + SEQ.slice(50, 60) + '        60',
  '//', ''
].join('\n');

test('D15 and D16: EMBL header lines survive EMBL to EMBL, and the structured fields map to GenBank', () => {
  const d = F.parseEmbl(EMBL)[0];
  assert.deepStrictEqual(d.meta.locus, { name: 'TEST1', moleculeType: 'genomic DNA', topology: 'circular', division: 'SYN', dataClass: 'STD', sv: '3' });
  assert.strictEqual(d.circular, true);
  assert.strictEqual(d.meta.keywords, 'test; demo.');
  assert.strictEqual(d.meta.references[0].pubmed, '12345');
  const out = F.writeEmbl(d);
  for (const l of ['ID   TEST1; SV 3; circular; genomic DNA; STD; SYN; 60 BP.', 'DT   01-JAN-2020 (Rel. 1, Created)', 'KW   test; demo.', 'OS   synthetic construct', 'RN   [1]', 'RP   1-60', 'RX   PUBMED; 12345.', 'RA   Smith J., Jones K.;', 'RT   "A study";', 'RL   Nature 1:1-2(2020).', 'DR   BioProject; PRJNA1.', 'CC   line one', 'CC   line two']) assert.ok(out.split('\n').includes(l), l);
  assert.strictEqual(F.writeEmbl(F.parseEmbl(out)[0]), out);
  const gb = F.writeGenBank(d);
  assert.match(gb, /KEYWORDS {4}test; demo\./);
  assert.match(gb, /VERSION {5}X00002\.3/);
  assert.match(gb, /REFERENCE {3}1 {2}\(bases 1 to 60\)/);
  assert.match(gb, /DBLINK {6}BioProject: PRJNA1/);
  assert.strictEqual(F.parseGenBank(gb)[0].meta.references[0].authors, 'Smith J., Jones K.');
});

test('D16: an older-style EMBL ID line is read', () => {
  const old = EMBL.replace('ID   TEST1; SV 3; circular; genomic DNA; STD; SYN; 60 BP.', 'ID   PUC19  standard; circular DNA; SYN; 60 BP.');
  const docs = F.parseEmbl(old);
  assert.strictEqual(docs.length, 1);
  assert.strictEqual(docs[0].name, 'PUC19');
  assert.strictEqual(docs[0].circular, true);
  assert.strictEqual(docs[0].meta.locus.division, 'SYN');
  assert.strictEqual(F.parse('a.embl', new TextEncoder().encode(old)).format, 'embl');
});

test('D18: several source features are all kept, with their locations', () => {
  const d = F.parseGenBank(GB)[0];
  assert.strictEqual(d.meta.sources.length, 2);
  const out = F.writeGenBank(d);
  assert.match(out, /source {10}1\.\.60/);
  assert.match(out, /source {10}10\.\.20/);
  assert.match(out, /\/note="second source"/);
  assert.strictEqual(F.parseGenBank(out)[0].meta.sources.length, 2);
  assert.strictEqual(F.parseEmbl(F.writeEmbl(d))[0].meta.sources.length, 2);
});

test('D22: a byte-order mark does not stop a record from being read by any reader', () => {
  assert.strictEqual(F.parseGenBank('﻿' + GB).length, 1);
  assert.strictEqual(F.parseEmbl('﻿' + EMBL).length, 1);
  assert.strictEqual(F.parseFasta('﻿>a\nACGTACGTACGTACGT\n').length, 1);
  assert.strictEqual(F.parse('x.gb', new Uint8Array([0xEF, 0xBB, 0xBF, ...new TextEncoder().encode(GB)])).docs.length, 1);
});

test('blocks of another format family are dropped with a warning', () => {
  const d = F.parseGenBank(GB)[0], w = [];
  F.writeEmbl(d, { warnings: w });
  assert.ok(w.some(x => x.code === 'HDR_DROPPED'));
});
