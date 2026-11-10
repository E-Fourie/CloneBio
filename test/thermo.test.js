// Behaviour of the single Tm module (spec 04): result shape, honest failures, imperfect sites, mutagenesis.
const test = require('node:test');
const assert = require('node:assert');
const thermo = require('../app/js/core/thermo.js');
const P = require('../app/js/core/primers.js');
const pcr = require('../app/js/core/pcr.js');
const { randomSeq, doc } = require('./helpers/tm-pins.js');

test('a result carries the model, assumptions, warnings, parts and conditions', () => {
  const r = thermo.tm('GTAAAACGACGGCCAGT');
  assert.ok(Math.abs(r.tm - 58.00) < 0.01);
  assert.strictEqual(r.model, 'sl98+vonahsen');
  assert.ok(r.assumptions.length >= 3 && r.assumptions.some(a => /SantaLucia 1998/.test(a)) && r.assumptions.some(a => /dangling/.test(a)));
  assert.deepStrictEqual(r.warnings, []);
  assert.deepStrictEqual([r.parts.role, r.parts.seq, r.upperBound, r.additiveShift], ['full', 'GTAAAACGACGGCCAGT', false, null]);
  assert.strictEqual(r.conditions.mono_mM, 50);
  assert.strictEqual(r.conditions.schema, 2);
});

test('tail-aware and overlap variants give the role and the part', () => {
  const f = 'GTAAAACGACGGCCAGT', t = thermo.tmPrimer('GGATCC' + f, { annealedLength: f.length });
  assert.strictEqual(t.usedFor, 'binding');
  assert.strictEqual(t.tail, 'GGATCC');
  assert.strictEqual(t.binding.parts.role, 'binding');
  assert.strictEqual(t.binding.parts.seq, f);
  assert.ok(Math.abs(t.binding.tm - P.tm(f)) < 1e-12);
  assert.strictEqual(t.full.parts.role, 'full');
  assert.ok(t.full.tm !== t.binding.tm);
  assert.strictEqual(thermo.tmPrimer('GGATCC' + f, { tail: 6 }).binding.parts.seq, f);
  assert.strictEqual(thermo.tmOverlap(f).parts.role, 'overlap');
});

test('letters other than A, C, G, T are not silently deleted', () => {
  const r = thermo.tm('ACGTNACGTACGTAGCT');
  assert.ok(Number.isNaN(r.tm));
  assert.ok(r.warnings.some(w => /other than A, C, G and T/.test(w)));
  assert.ok(Number.isNaN(P.tm('ACGUACGUACGU')));
  assert.ok(Number.isNaN(P.tm('ACGTNACGTACGTAGCT')));
  assert.strictEqual(thermo.tm(' acgt acgtacgtagct\n').tm, thermo.tm('ACGTACGTACGTAGCT').tm);
  const d = P.describe('ACGTNACGTACGTAGCT');
  assert.ok(Number.isNaN(d.tm));
  assert.ok(d.warnings.some(w => /left out/.test(w)));
});

test('zero or negative salt or concentration, and too-short input, give NaN and a warning, never -273.15', () => {
  const g = 'GTAAAACGACGGCCAGT';
  for (const cond of [{ mono: 0, mg: 0, dntp: 0 }, { mono: 0, mg: 1, dntp: 1 }, { mono: 50, conc: 0 }, { conc: -5 }, { mono: -10 }, { mg: -1 }, { dntp: -1 }, { mono: NaN }, { conc: 'x' }]) {
    const r = thermo.tm(g, cond);
    assert.ok(Number.isNaN(r.tm), JSON.stringify(cond));
    assert.ok(r.warnings.length >= 1, JSON.stringify(cond));
  }
  assert.ok(Number.isNaN(thermo.tm('A').tm) && thermo.tm('A').warnings.length);
  assert.ok(Number.isNaN(thermo.tm('').tm));
  // mono 0 is fine when free Mg supplies the salt
  assert.ok(Number.isFinite(thermo.tm(g, { mono: 0, mg: 3, dntp: 1 }).tm));
});

test('values outside the fitted ranges still calculate but carry a rough-guide warning', () => {
  const g = 'GTAAAACGACGGCCAGT';
  assert.ok(thermo.tm(g, { mono: 10, mg: 0, dntp: 0 }).warnings.some(w => /rough guide/.test(w)));
  assert.ok(thermo.tm('ACGTAC', {}).warnings.some(w => /length of 6/.test(w)));
  assert.ok(thermo.tm(g, { conc: 5 }).warnings.some(w => /concentration/.test(w)));
  assert.ok(thermo.tm(g, { mono: 50, mg: 1.5, dntp: 0.8 }).warnings.length === 0);
  assert.ok(Number.isFinite(thermo.tm(g, { mono: 10, mg: 0, dntp: 0 }).tm));
});

test('a gapped or mismatched site is marked as an upper bound; a clean site with a tail is not', () => {
  const t = randomSeq(900, 5), d = doc('t', t, true), f = t.slice(100, 122);
  const clean = pcr.bindingSites(d, 'GGATCC' + f)[0];
  assert.strictEqual(clean.upperBound, undefined);
  assert.strictEqual(clean.tmInfo.upperBound, false);
  assert.strictEqual(clean.tmInfo.parts.role, 'binding');
  const mm = f.slice(0, 10) + (f[10] === 'A' ? 'C' : 'A') + f.slice(11);
  const site = pcr.bindingSites(d, mm, { gapped: true })[0];
  assert.strictEqual(site.upperBound, true);
  assert.strictEqual(site.tmInfo.upperBound, true);
  assert.ok(site.tmInfo.warnings.some(w => /upper bound/.test(w)));
  assert.ok(site.tm < clean.tm + 5);     // the number is still the perfect-duplex figure of the bases
});

test('mutagenesis in overlap mode gives a Tm for each primer, the whole primer and each flank', () => {
  const t = randomSeq(900, 5), d = doc('t', t, true);
  const m = pcr.designMutagenesis(d, { from: 300, to: 303, replacement: 'GGG' }, { mode: 'overlap' });
  for (const p of m.primers) {
    assert.ok(Number.isFinite(p.tm) && Number.isFinite(p.tmLeft) && Number.isFinite(p.tmRight));
    assert.match(p.tmPart, /whole primer/);
    assert.ok(Math.abs(p.tm - P.tm(p.seq)) < 1e-9);
  }
  assert.ok(m.primers[0].tm > m.primers[0].tmLeft && m.primers[0].tm > m.primers[0].tmRight);
  const b = pcr.designMutagenesis(d, { from: 300, to: 303, replacement: 'GGG' }, { mode: 'back-to-back' });
  assert.ok(b.primers.every(p => Number.isFinite(p.tm) && p.tmPart === 'pairing part'));
});
