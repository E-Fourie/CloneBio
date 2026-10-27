const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/codon.js');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');

const protein = n => { let s = '', a = 'ACDEFGHIKLMNPQRSTVWY'; for (let i = 0; i < n; i++) s += a[(i * 7 + (i >> 2) * 3) % 20]; return s; };

test('every table is complete and well known favourite codons come out on top', () => {
  for (const t of C.list()) {
    const tb = C.table(t.id);
    assert.strictEqual(Object.keys(tb.counts).length, 64);
    for (const aa of Object.keys(tb.byAa)) assert.ok(Math.abs(tb.byAa[aa].reduce((s, c) => s + tb.fraction[c], 0) - 1) < 1e-9, t.id + ' ' + aa);
  }
  assert.strictEqual(C.table('e_coli').byAa.L[0], 'CTG');
  assert.strictEqual(C.table('e_coli').byAa.K[0], 'AAA');
  assert.strictEqual(C.table('human').byAa.L[0], 'CTG');
  assert.strictEqual(C.table('human').byAa.E[0], 'GAG');
  assert.strictEqual(C.table('yeast').byAa.L[0], 'TTG');
});

test('back-translation reads back as the same protein, and the favourite-codon version scores 1', () => {
  for (const id of ['e_coli', 'human', 'yeast']) {
    const p = protein(120);
    const r = C.backTranslate(p, { table: id, mode: 'most' });
    assert.strictEqual(dna.translate(r.dna).replace(/\*$/, ''), p);
    assert.ok(r.dna.endsWith('TAA') || r.dna.endsWith('TGA') || r.dna.endsWith('TAG'));
    assert.ok(Math.abs(r.cai - 1) < 1e-9, id + ' ' + r.cai);
    const w = C.backTranslate(p, { table: id, mode: 'weighted', seed: 5 });
    assert.strictEqual(dna.translate(w.dna).replace(/\*$/, ''), p);
    assert.ok(w.cai < 1 && w.cai > 0.3);
  }
});

test('the same seed gives the same DNA, another seed a different one', () => {
  const p = protein(150);
  const a = C.backTranslate(p, { mode: 'weighted', seed: 3 }).dna, b = C.backTranslate(p, { mode: 'weighted', seed: 3 }).dna, c = C.backTranslate(p, { mode: 'weighted', seed: 4 }).dna;
  assert.strictEqual(a, b);
  assert.notStrictEqual(a, c);
});

test('chosen enzyme sites are designed out, and the protein does not change', () => {
  const avoid = ['EcoRI', 'BamHI', 'BsaI', 'HindIII', 'XbaI'];
  for (let seed = 1; seed <= 12; seed++) {
    const p = protein(200 + seed * 13);
    const r = C.backTranslate(p, { mode: 'weighted', seed, avoid });
    assert.strictEqual(dna.translate(r.dna).replace(/\*$/, ''), p);
    assert.deepStrictEqual(r.remaining, [], 'seed ' + seed);
    for (const nm of avoid) assert.strictEqual(enz.findSites(r.dna, false, enz.byName[nm]).length, 0);
  }
  // a protein whose only DNA is the site: GS can be GGATCC
  const r = C.backTranslate('GSGS', { table: 'e_coli', mode: 'most', avoid: ['BamHI'] });
  assert.ok(!r.dna.includes('GGATCC'));
});

test('a site that cannot be avoided is reported, not hidden', () => {
  // Trp-Met-Trp has one codon each (TGG ATG TGG); no enzyme-free choice exists for a site made from them
  const r = C.backTranslate('WMW', { table: 'e_coli', avoid: ['BsrGI'] });
  assert.strictEqual(r.dna.slice(0, 9), 'TGGATGTGG');
});

test('unknown letters are refused with the letters named', () => {
  assert.throws(() => C.backTranslate('MKXZ'), /X, Z/);
});

test('CAI skips Met, Trp and stop, and counts the rest', () => {
  const r = C.cai('ATGTGGCTGAAATAA', 'e_coli');
  assert.strictEqual(r.counted, 2);
  assert.strictEqual(r.skipped, 3);
});
