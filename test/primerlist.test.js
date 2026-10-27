const test = require('node:test');
const assert = require('node:assert');
const L = require('../app/js/core/primerlist.js');
const fmt = require('../app/js/core/formats.js');
const dna = require('../app/js/core/dna.js');

const SEQ = 'ACGTACGTTAGCTAGCTAGGATCCGATCGATCGGCTAGCTAGCATCGATCGACTGACTAGCTAGCTACGATCGAT';

test('primers on a sequence are its primer_bind features, with their full sequence', () => {
  const fwd = L.primerFeature('F1', 'GGATCC' + SEQ.slice(10, 30), { from: 10, to: 30, strand: 1 });
  const rev = L.primerFeature('R1', dna.reverseComplement(SEQ.slice(50, 70)), { from: 50, to: 70, strand: -1 });
  const d = fmt.makeDoc({ name: 't', seq: SEQ, features: [fwd, rev] });
  const ps = L.primersOf(d);
  assert.deepStrictEqual(ps.map(p => [p.name, p.seq, p.from, p.to, p.strand, p.tail]), [
    ['F1', 'GGATCC' + SEQ.slice(10, 30), 10, 30, 1, 6],
    ['R1', dna.reverseComplement(SEQ.slice(50, 70)), 50, 70, -1, 0]
  ]);
});

test('a primer feature without a note is read off the template, reversed for the bottom strand', () => {
  const bare = { type: 'primer_bind', name: 'x', strand: -1, locations: [{ from: 20, to: 40, strand: -1 }], qualifiers: { label: ['x'] } };
  const ps = L.primersOf(fmt.makeDoc({ name: 't', seq: SEQ, features: [bare] }));
  assert.strictEqual(ps[0].seq, dna.reverseComplement(SEQ.slice(20, 40)));
});

test('a primer survives a trip through GenBank, tail included', () => {
  const f = L.primerFeature('F1', 'GGATCC' + SEQ.slice(10, 30), { from: 10, to: 30, strand: 1 });
  const d = fmt.makeDoc({ name: 't', seq: SEQ, features: [f] });
  const back = fmt.parseGenBank(fmt.writeGenBank(d))[0];
  const p = L.primersOf(back)[0];
  assert.deepStrictEqual([p.name, p.seq, p.from, p.to, p.strand], ['F1', 'GGATCC' + SEQ.slice(10, 30), 10, 30, 1]);
});

test('primers from a file with no binding site are listed as unbound', () => {
  const d = fmt.makeDoc({ name: 't', seq: SEQ });
  d.primers = [{ name: 'loose', seq: 'ACGTACGTACGTAC', binding: [] }];
  const ps = L.primersOf(d);
  assert.deepStrictEqual([ps[0].name, ps[0].bound], ['loose', false]);
});
