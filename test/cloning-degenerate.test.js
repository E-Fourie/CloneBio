// Wave 1 spec 04, C12: degenerate-codon library design. Coverage formula: Bosley and Ostermeier 2005 (see degenerate.js).
const test = require('node:test');
const assert = require('node:assert');
const D = require('../app/js/core/degenerate.js');

const close = (a, b, eps = 1e-9) => assert.ok(Math.abs(a - b) < eps, a + ' vs ' + b);

test('NNK: 32 codons, 20 amino acids, one stop; L, R, S have 3 codons, A, G, P, T, V have 2, twelve have 1', () => {
  const a = D.analyse('NNK');
  assert.strictEqual(a.codons, 32); assert.strictEqual(a.nAA, 20); assert.strictEqual(a.stops, 1);
  for (const aa of 'LRS') assert.strictEqual(a.perAa[aa], 3);
  for (const aa of 'AGPTV') assert.strictEqual(a.perAa[aa], 2);
  for (const aa of 'CDEFHIKMNQWY') assert.strictEqual(a.perAa[aa], 1);
  close(a.pStop, 1 / 32);
  close(a.freq.L, 3 / 32); close(a.minFreq, 1 / 32); close(a.maxFreq, 3 / 32);
  assert.strictEqual(D.analyse('NNS').codons, 32);
});

test('NNN: 64 codons and 3 stops; NDT: 12 codons, 12 amino acids, no stop; DBK: 18 codons, 12 amino acids', () => {
  const n = D.analyse('NNN'); assert.strictEqual(n.codons, 64); assert.strictEqual(n.stops, 3); close(n.pStop, 3 / 64);
  const t = D.analyse('NDT'); assert.strictEqual(t.codons, 12); assert.strictEqual(t.nAA, 12); assert.strictEqual(t.stops, 0);
  assert.strictEqual(t.aas.join(''), 'CDFGHILNRSVY');
  const b = D.analyse('DBK'); assert.strictEqual(b.codons, 18); assert.strictEqual(b.nAA, 12); assert.strictEqual(b.stops, 0);
});

test('mixtures: the 22c-trick covers all 20 amino acids with no stop, small-intelligent too, each codon once', () => {
  const c = D.analyse('22c');
  assert.strictEqual(c.nAA, 20); assert.strictEqual(c.stops, 0); assert.strictEqual(c.codons, 22);
  close(c.freq.W, 1 / 22); close(c.freq.L, 2 / 22);
  const s = D.analyse('small-intelligent');
  assert.strictEqual(s.nAA, 20); assert.strictEqual(s.stops, 0); assert.strictEqual(s.codons, 20);
});

test('a single explicit codon works: ATG is methionine only', () => {
  const a = D.analyse('ATG'); assert.deepStrictEqual(a.aas, ['M']); assert.strictEqual(a.codons, 1);
  assert.throws(() => D.analyse('AT'), /three letters/);
  assert.throws(() => D.analyse('AXG'), /three letters/);
});

test('coverage formula: 32 variants at 95% need ln(0.05)/ln(31/32) = 94.35, so 95 clones', () => {
  close(Math.log(0.05) / Math.log(31 / 32), 94.35, 0.01);
  assert.strictEqual(D.clonesForCoverage(32, 0.95), 95);
  assert.strictEqual(D.clonesForCoverage(1, 0.95), 1);
  assert.strictEqual(D.clonesForCoverage(2, 0.5), 1);          // ln 0.5 / ln 0.5 = 1 exactly
  assert.ok(Number.isNaN(D.clonesForCoverage(32, 1)));
  assert.strictEqual(D.clonesForCoverage(64, 0.95), 191);       // 2.9957 / 0.015748 = 190.2
});

test('three NNK sites: 32768 variants, about 98,000 clones for 95%', () => {
  const m = D.multiSite(['NNK', 'NNK', 'NNK']);
  assert.strictEqual(m.variantsDna, 32768); assert.strictEqual(m.variantsProtein, 8000);
  assert.ok(Math.abs(m.clonesDna - 98163) <= 2, String(m.clonesDna));
  close(m.pStop, 1 - Math.pow(31 / 32, 3));
  assert.match(m.note, /Bosley/);
});

test('expected coverage: uniform N=4, T=4 gives 1 - (3/4)^4 = 0.68359375; unequal frequencies are averaged', () => {
  close(D.expectedCoverage([0.25, 0.25, 0.25, 0.25], 4), 1 - Math.pow(0.75, 4));
  close(D.expectedCoverage([0.5, 0.5], 1), 0.5);
  close(D.expectedCoverage([0.75, 0.25], 2), ((1 - 0.0625) + (1 - 0.5625)) / 2);
});

test('clonesForAll: the smallest T whose product of presence probabilities reaches P', () => {
  const freqs = [0.5, 0.5];
  // T = 5: (1 - 0.5^5)^2 = 0.9385, T = 6: (1 - 0.5^6)^2 = 0.9690, T = 4: 0.8789; P = 0.95 needs 6
  assert.strictEqual(D.clonesForAll(freqs, 0.95), 6);
  assert.strictEqual(D.clonesForAll(freqs, 0.9), 5);
  const nnk = D.analyse('NNK'), f = Object.entries(nnk.freq).filter(([a]) => a !== '*').map(([, p]) => p);
  const T = D.clonesForAll(f, 0.95);
  assert.ok(T > D.clonesForCoverage(20, 0.95), 'the rarest amino acids (1/32) set the number');
});

test('clonesForVariant for the rarest NNK codon (1/32) equals the uniform answer', () => {
  assert.strictEqual(D.clonesForVariant(1 / 32, 0.95), 95);
});

test('findCodon: the codon for A, D, E and G is GVK with no extras; wanting something impossible without a stop gives none', () => {
  const r = D.findCodon({ want: 'ADEG' });
  assert.strictEqual(r.extra, 0); assert.strictEqual(r.stops, 0);
  assert.deepStrictEqual(r.aas, ['A', 'D', 'E', 'G']);
  assert.strictEqual(D.findCodon({ want: 'M' }).codon, 'ATG');
  assert.strictEqual(D.findCodon({ want: 'W' }).codon, 'TGG');
  assert.strictEqual(D.findCodon({ want: '' }), null);
  // a repeatable answer
  assert.deepStrictEqual(D.findCodon({ want: 'FLIV' }), D.findCodon({ want: 'FLIV' }));
  // maxExtra limits the choice
  assert.strictEqual(D.findCodon({ want: 'FLIVMYCWH', maxExtra: 1 }), null);
});

test('expandPrimer lists every real primer and refuses a runaway library', () => {
  assert.deepStrictEqual(D.expandPrimer('ACNK').length, 8);
  assert.deepStrictEqual(D.expandPrimer('AR'), ['AA', 'AG']);
  assert.throws(() => D.expandPrimer('NNNNNNNNNNNNNN'), /more than/);
  assert.throws(() => D.expandPrimer('AXA'), /not a base/);
});
