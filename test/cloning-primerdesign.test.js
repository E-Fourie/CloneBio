// Wave 1 spec 04, C3: template-masked primer design.
const test = require('node:test');
const assert = require('node:assert');
const PD = require('../app/js/core/primerdesign.js');
const dna = require('../app/js/core/dna.js');
const thermo = require('../app/js/core/thermo.js');
const rc = dna.reverseComplement;

function rnd(n, seed) { let a = seed, s = ''; for (let i = 0; i < n; i++) { a = (a * 1103515245 + 12345) & 0x7fffffff; s += 'ACGT'[Math.floor((a / 0x7fffffff) * 4)]; } return s; }
const TEMPLATE = rnd(1500, 7);
const BASE = { target: { from: 600, to: 700 }, product: { min: 200, max: 400 } };

test('pairs obey every hard limit: target inside the product, product size, length, Tm, GC, clamp, and report the real numbers', () => {
  const r = PD.designPrimers(TEMPLATE, BASE);
  assert.ok(r.pairs.length > 0, r.notes.join(' '));
  for (const p of r.pairs) {
    assert.ok(p.fwd.from <= 600 && p.rev.to >= 700, 'target contained');
    assert.strictEqual(p.size, p.rev.to - p.fwd.from);
    assert.ok(p.size >= 200 && p.size <= 400);
    assert.strictEqual(p.fwd.seq, TEMPLATE.slice(p.fwd.from, p.fwd.to));
    assert.strictEqual(p.rev.seq, rc(TEMPLATE.slice(p.rev.from, p.rev.to)));
    for (const x of [p.fwd, p.rev]) {
      assert.ok(x.seq.length >= 18 && x.seq.length <= 30);
      assert.ok(x.tm >= 57 && x.tm <= 63);
      assert.strictEqual(x.tm, thermo.tm(x.seq, null, { role: 'binding' }).tm);
      assert.ok(x.gc >= 40 && x.gc <= 60);
      const clamp = (x.seq.slice(-5).match(/[GC]/g) || []).length;
      assert.ok(clamp >= 1 && clamp <= 3 && clamp === x.clamp);
      assert.strictEqual(typeof x.threePrime, 'number'); assert.strictEqual(typeof x.hairpin, 'number'); assert.strictEqual(typeof x.selfDimer, 'number');
      assert.ok(x.sites >= 1);
    }
    assert.ok(p.tmDiff <= 3);
  }
  for (let i = 1; i < r.pairs.length; i++) assert.ok(r.pairs[i].penalty >= r.pairs[i - 1].penalty);
});

test('a masked region is never touched by any primer, and the same call twice gives the same answer', () => {
  const free = PD.designPrimers(TEMPLATE, BASE);
  const best = free.pairs[0];
  const mask = { from: best.fwd.from + 3, to: best.fwd.from + 6 };      // sits inside the best forward primer
  const r = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { masks: [mask] }));
  assert.ok(r.pairs.length > 0);
  for (const p of r.pairs) { assert.ok(!(p.fwd.from < mask.to && mask.from < p.fwd.to)); assert.ok(!(p.rev.from < mask.to && mask.from < p.rev.to)); }
  assert.ok(r.rejected.fwd.masked > 0);
  assert.deepStrictEqual(PD.designPrimers(TEMPLATE, BASE), free);
});

test('a variant may not sit in the last 5 bases of a primer, but may sit further in; "anywhere" forbids both', () => {
  const best = PD.designPrimers(TEMPLATE, BASE).pairs[0];
  const at3 = best.fwd.to - 2;                                // inside the forward primer's 3' end
  const r = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { variants: [at3] }));
  for (const p of r.pairs) assert.ok(!(p.fwd.from <= at3 && at3 < p.fwd.to && at3 >= p.fwd.to - 5), 'no forward primer has the variant at its 3 prime end');
  const at5 = best.fwd.from + 1;
  const keep = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { variants: [at5] }));
  assert.ok(keep.pairs.some(p => p.fwd.from <= at5 && at5 < p.fwd.to && at5 < p.fwd.to - 5), 'a variant near the 5 prime end is allowed');
  const any = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { variants: [at5], variantAvoid: 'anywhere' }));
  for (const p of any.pairs) assert.ok(!(p.fwd.from <= at5 && at5 < p.fwd.to));
  // reverse primers keep the variant out of their low-coordinate (3') end
  const bestRev = best.rev, v3 = bestRev.from + 1;
  const rv = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { variants: [v3] }));
  for (const p of rv.pairs) assert.ok(!(p.rev.from <= v3 && v3 < p.rev.from + 5));
});

test('lower-case bases are a mask when softMask is on, and ignored when it is off', () => {
  const free = PD.designPrimers(TEMPLATE, BASE).pairs[0];
  const soft = TEMPLATE.slice(0, free.fwd.from + 2) + TEMPLATE.slice(free.fwd.from + 2, free.fwd.from + 5).toLowerCase() + TEMPLATE.slice(free.fwd.from + 5);
  const on = PD.designPrimers(soft, Object.assign({}, BASE, { softMask: true }));
  for (const p of on.pairs) assert.ok(!(p.fwd.from < free.fwd.from + 5 && free.fwd.from + 2 < p.fwd.to));
  assert.deepStrictEqual(PD.designPrimers(soft, BASE).pairs.map(p => p.fwd.seq), PD.designPrimers(TEMPLATE, BASE).pairs.map(p => p.fwd.seq));
});

test('clamp limits: demanding no G or C in the last five bases leaves only primers that end in A/T', () => {
  const r = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { clamp: { min: 0, max: 0 } }));
  for (const p of r.pairs) { assert.ok(!/[GC]/.test(p.fwd.seq.slice(-5))); assert.ok(!/[GC]/.test(p.rev.seq.slice(-5))); }
});

test('when nothing passes, the result counts what each rule removed and says what to relax', () => {
  const r = PD.designPrimers(TEMPLATE, Object.assign({}, BASE, { tm: { min: 90, opt: 91, max: 92 } }));
  assert.strictEqual(r.pairs.length, 0);
  assert.ok(r.rejected.fwd.tm > 0 && r.rejected.rev.tm > 0);
  assert.match(r.notes.join(' '), /No pair passes every limit.*by tm/);
});

test('a product size range that cannot be met is explained, and bad targets throw', () => {
  const r = PD.designPrimers(TEMPLATE, { target: { from: 600, to: 700 }, product: { min: 50, max: 90 } });
  assert.strictEqual(r.pairs.length, 0);
  assert.match(r.notes[0], /shorter than the target/);
  assert.throws(() => PD.designPrimers(TEMPLATE, {}), /target range/);
  assert.throws(() => PD.designPrimers(TEMPLATE, { target: { from: 600, to: 5000 } }), /target range/);
});

test('primers are not placed on N (ambiguous) bases', () => {
  const t = TEMPLATE.slice(0, 610) + 'NNNNN' + TEMPLATE.slice(615);
  const r = PD.designPrimers(t, BASE);
  for (const p of r.pairs) { assert.ok(!/N/.test(p.fwd.seq) && !/N/.test(p.rev.seq)); }
  assert.ok(r.rejected.fwd.ambiguous > 0);
});
