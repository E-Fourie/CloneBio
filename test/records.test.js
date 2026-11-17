// Wave 2 slice A, S14: multi-record files (open one record at a time) and window views of long sequences.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const Rc = require('../app/js/core/records.js');
const formats = require('../app/js/core/formats.js');

const gold = f => fs.readFileSync(path.join(__dirname, 'golden', 'seq', f), 'utf8');

test('scan lists the records of a multi-record GenBank file by name and stated length, without parsing features', () => {
  const t = gold('multirecord.gb');
  const s = Rc.scan(t);
  assert.strictEqual(s.format, 'genbank');
  assert.deepStrictEqual(s.records.map(r => [r.name, r.length]), [['synMultiA', 300], ['synMultiB', 200], ['synMultiC', 150]]);
  // the records tile the file exactly
  assert.strictEqual(s.records[0].start, 0); assert.strictEqual(s.records[2].end, t.length);
  assert.strictEqual(s.records[0].end, s.records[1].start);
});

test('read opens exactly one record, and it equals the same record from a full parse', () => {
  const t = gold('multirecord.gb');
  const all = formats.parse('x.gb', new TextEncoder().encode(t)).docs;
  const s = Rc.scan(t);
  for (let i = 0; i < 3; i++) {
    const d = Rc.read(t, s.records[i], 'x.gb');
    assert.strictEqual(d.name, all[i].name); assert.strictEqual(d.seq, all[i].seq); assert.strictEqual(d.features.length, all[i].features.length);
    assert.strictEqual(d.seq.length, s.records[i].length, 'the length LOCUS states is the length read');
  }
});

test('FASTA: record names and lengths are counted from the lines; a record with no sequence has length 0; text before the first > is ignored', () => {
  const t = '>a first\nACGT\nAC\n>b\n\n>c\nGG GG\n';
  const s = Rc.scan(t);
  assert.deepStrictEqual(s.records.map(r => [r.name, r.length]), [['a', 6], ['b', 0], ['c', 4]]);
  assert.strictEqual(Rc.read(t, s.records[0], 'x.fa').seq, 'ACGTAC');
  assert.deepStrictEqual(Rc.scan('hello').records, []);
  assert.strictEqual(Rc.scan('').format, null);
});

test('EMBL records are listed by name and length', () => {
  const t = 'ID   one; SV 1; linear; genomic DNA; STD; SYN; 8 BP.\nSQ   Sequence 8 BP;\n     acgtacgt        8\n//\nID   two; SV 1; linear; genomic DNA; STD; SYN; 4 BP.\nSQ   Sequence 4 BP;\n     acgt        4\n//\n';
  const s = Rc.scan(t);
  assert.deepStrictEqual(s.records.map(r => [r.name, r.length]), [['one', 8], ['two', 4]]);
  assert.strictEqual(Rc.read(t, s.records[1], 'x.embl').seq, 'ACGT');
});

test('a huge FASTA file is scanned in one pass: 20,000 records in a single call', () => {
  const t = Array.from({ length: 20000 }, (_, i) => '>r' + i + '\nACGT\n').join('');
  const s = Rc.scan(t);
  assert.strictEqual(s.records.length, 20000); assert.strictEqual(s.records[19999].name, 'r19999'); assert.strictEqual(s.truncated, false);
});

// Window: a 20-base record, features at 0-based half-open: A 2..6, B (minus) 8..16, C join(1..4, 12..18).
const doc = { name: 'w', molecule: 'DNA', seq: 'ACGTACGTACGTACGTACGT', circular: true, primers: [{ name: 'p', from: 10, to: 15 }, { name: 'q', from: 0, to: 5 }],
  features: [
    { id: 1, type: 'gene', name: 'A', strand: 1, locations: [{ from: 2, to: 6, strand: 1 }], qualifiers: {}, color: null },
    { id: 2, type: 'gene', name: 'B', strand: -1, locations: [{ from: 8, to: 16, strand: -1 }], qualifiers: {}, color: null },
    { id: 3, type: 'CDS', name: 'C', strand: 1, locations: [{ from: 1, to: 4, strand: 1 }, { from: 12, to: 18, strand: 1 }], qualifiers: { note: ['n'] }, color: null }
  ] };

test('windowOf cuts the sequence, shifts features, marks cut ends and keeps what is whole', () => {
  const w = Rc.windowOf(doc, 4, 14);                  // bases 4..13 (10 bases)
  assert.strictEqual(w.seq, doc.seq.slice(4, 14)); assert.strictEqual(w.name, 'w [5..14]'); assert.strictEqual(w.circular, false);
  const by = n => w.features.find(f => f.name === n);
  // A 2..6 is cut at the left: it keeps 4..6 -> 0..2
  assert.deepStrictEqual(by('A').locations.map(l => [l.from, l.to, !!l.openFrom, !!l.openTo]), [[0, 2, true, false]]);
  // B (minus) 8..16 is cut at the right (the top-strand end): keeps 8..14 -> 4..10
  assert.deepStrictEqual(by('B').locations.map(l => [l.from, l.to, !!l.openTo]), [[4, 10, true]]);
  // C: part 1..4 lies before the window and is dropped; part 12..18 keeps 12..14 -> 8..10
  assert.deepStrictEqual(by('C').locations.map(l => [l.from, l.to]), [[8, 10]]);
  assert.ok(by('A').qualifiers.note[0].includes('starts before the window'));
  assert.ok(by('C').qualifiers.note.length === 2);
  assert.deepStrictEqual(w.primers.map(p => [p.name, p.from, p.to]), [], 'a primer cut by the window is dropped');
  assert.deepStrictEqual(w.meta.window, { source: 'w', from: 4, to: 14, length: 20 });
  // the original is untouched
  assert.deepStrictEqual(doc.features[0].locations, [{ from: 2, to: 6, strand: 1 }]);
  assert.strictEqual(Rc.windowOf(doc, 0, 20).features.length, 3);
  assert.deepStrictEqual(Rc.windowOf(doc, 10, 16).primers.map(p => [p.from, p.to]), [[0, 5]], 'primer 10..15 lies inside 10..16, so it stays, shifted');
});

test('windowOf refuses a window that is empty or outside, and windowList covers a sequence', () => {
  assert.throws(() => Rc.windowOf(doc, 5, 5), /inside the sequence/);
  assert.throws(() => Rc.windowOf(doc, -1, 5), /inside the sequence/);
  assert.throws(() => Rc.windowOf(doc, 0, 21), /inside the sequence/);
  assert.deepStrictEqual(Rc.windowList(25, 10), [{ from: 0, to: 10 }, { from: 10, to: 20 }, { from: 20, to: 25 }]);
  assert.deepStrictEqual(Rc.windowList(0, 10), []);
  assert.throws(() => Rc.windowList(10, 0), /whole number/);
});
