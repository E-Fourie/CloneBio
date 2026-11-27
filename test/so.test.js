// Sequence Ontology table (Wave 1 spec 03, R-O1 to R-O3).
const test = require('node:test');
const assert = require('node:assert');
const so = require('../app/js/core/so.js');
const F = require('../app/js/core/formats.js');

test('R-O3: the table is small, has valid accessions and no duplicate key, and no accession maps to two terms', () => {
  assert.ok(so.ROWS.length > 20 && so.ROWS.length < 70);
  const keys = new Set(), accTerm = new Map();
  for (const [key, term, acc] of so.ROWS) {
    assert.match(acc, /^SO:\d{7}$/, key);
    assert.ok(!keys.has(key), 'duplicate key ' + key); keys.add(key);
    assert.ok(!accTerm.has(acc) || accTerm.get(acc) === term, 'accession ' + acc + ' has two terms');
    accTerm.set(acc, term);
  }
});

test('R-O3: pinned rows for the types the app draws most', () => {
  const pin = { CDS: 'SO:0000316', gene: 'SO:0000704', mRNA: 'SO:0000234', promoter: 'SO:0000167', terminator: 'SO:0000141', rep_origin: 'SO:0000296', primer_bind: 'SO:0005850', misc_feature: 'SO:0000001', exon: 'SO:0000147' };
  for (const k of Object.keys(pin)) assert.strictEqual(so.accessionForKey(k), pin[k], k);
  assert.strictEqual(so.termForKey('rep_origin'), 'origin_of_replication');
  assert.strictEqual(so.termForKey('misc_feature'), 'region');
});

test('R-O1: the reader takes a term, an accession and an INSDC key; unknown types pass through', () => {
  assert.strictEqual(so.keyForTerm('origin_of_replication'), 'rep_origin');
  assert.strictEqual(so.keyForTerm('SO:0000316'), 'CDS');
  assert.strictEqual(so.keyForTerm('CDS'), 'CDS');
  assert.strictEqual(so.keyForTerm('something_new'), 'something_new');
  assert.strictEqual(so.keyForTerm('five_prime_UTR'), "5'UTR");
});

const SEQ = 'ACGT'.repeat(25);
const gff = rows => ['##gff-version 3', '##sequence-region s 1 100'].concat(rows.map(r => r.join('\t'))).concat(['##FASTA', '>s', SEQ, '']).join('\n');

test('R-O1: a GFF3 file typed by accession reads back as the INSDC keys, and writes terms', () => {
  const d = F.parseGff3(gff([['s', '.', 'SO:0000167', 1, 10, '.', '+', '.', 'ID=p'], ['s', '.', 'SO:0000296', 20, 40, '.', '+', '.', 'ID=o']]))[0];
  assert.deepStrictEqual(d.features.map(f => f.type), ['promoter', 'rep_origin']);
  const text = F.writeGff3(d);
  assert.match(text, /\tpromoter\t/);
  assert.match(text, /\torigin_of_replication\t/);
});

test('R-O2: an unmapped key is written as it is, with one warning per distinct key', () => {
  const mk = t => ({ type: t, name: t, strand: 1, locations: [{ from: 0, to: 5, strand: 1 }], qualifiers: {} });
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [mk('weird_thing'), mk('weird_thing'), mk('CDS')] });
  const w = [], text = F.writeGff3(d, { warnings: w });
  assert.strictEqual(w.filter(x => x.code === 'SO_UNMAPPED').length, 1);
  assert.match(text, /\tweird_thing\t/);
});

test('R-O1: every row survives a write and read of GFF3', () => {
  const feats = so.ROWS.map(([key], i) => ({ type: key, name: 'n' + i, strand: 1, locations: [{ from: i, to: i + 3, strand: 1 }], qualifiers: { label: ['n' + i] } }));
  const d = F.makeDoc({ name: 's', seq: SEQ, features: feats });
  const back = F.parseGff3(F.writeGff3(d))[0];
  // keys that share a term (prim_transcript and precursor_RNA) read back as the first key
  const canon = k => so.keyForTerm(so.termForKey(k));
  assert.deepStrictEqual(back.features.map(f => f.type), so.ROWS.map(([k]) => canon(k)));
});

// Every accession and term name was compared with the ontology's own so.obo on 2026-11-27 (data-version 2026-08-07): all 52 rows
// matched, none was obsolete, and two rows were corrected to the ontology's primary names (oriT, iDNA) from spelled-out synonyms.
// This test holds that record honest: the claim has to carry a date and a source, and the two corrected rows stay corrected.
test('R-O3: the table says when it was checked against the ontology, and against what', () => {
  const s = so.STATUS;
  assert.ok(s, 'so.js exports a STATUS record');
  assert.strictEqual(s.status, 'verified');
  assert.match(s.checkedOn, /^\d{4}-\d{2}-\d{2}$/, 'a check date');
  assert.match(s.source, /so\.obo/, 'the ontology file is named');
  assert.match(s.source, /data-version \d{4}-\d{2}-\d{2}/, 'the ontology release is named');
});

test('R-O3: the two rows whose ontology name is a short form read as the ontology writes them', () => {
  assert.strictEqual(so.termForKey('oriT'), 'oriT');
  assert.strictEqual(so.termForKey('iDNA'), 'iDNA');
  assert.strictEqual(so.keyForTerm('SO:0000724'), 'oriT');
  assert.strictEqual(so.keyForTerm('SO:0000723'), 'iDNA');
});
