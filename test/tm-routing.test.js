// Every Tm goes through the single implementation in thermo.js (spec 04, R1 and 9.4).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const thermo = require('../app/js/core/thermo.js');
const P = require('../app/js/core/primers.js');
const pcr = require('../app/js/core/pcr.js');
const C = require('../app/js/core/cloning.js');
const { randomSeq, doc } = require('./helpers/tm-pins.js');

function spy(fn) {
  const real = thermo.tm; let calls = 0;
  thermo.tm = function () { calls++; return real.apply(this, arguments); };
  try { fn(); } finally { thermo.tm = real; }
  return calls;
}

test('every route to a Tm calls thermo.tm', () => {
  const t = randomSeq(900, 5), d = doc('t', t, true);
  const f = t.slice(100, 122);
  assert.ok(spy(() => P.tm(f)) > 0, 'primers.tm');
  assert.ok(spy(() => P.describe(f)) > 0, 'describe');
  assert.ok(spy(() => P.dnaFacts(f)) > 0, 'dnaFacts (short)');
  assert.ok(spy(() => pcr.bindingSites(d, f)) > 0, 'bindingSites');
  assert.ok(spy(() => pcr.designPair(doc('u', randomSeq(2000, 13), false), { from: 500, to: 900 })) > 0, 'designPair');
  assert.ok(spy(() => pcr.designMutagenesis(d, { from: 300, to: 303, replacement: 'GGG' }, { mode: 'back-to-back' })) > 0, 'mutagenesis back-to-back');
  assert.ok(spy(() => pcr.designMutagenesis(d, { from: 300, to: 303, replacement: 'GGG' }, { mode: 'overlap' })) > 0, 'mutagenesis overlap');
  const vec = doc('vec', randomSeq(1500, 110), true), ins = doc('ins', randomSeq(800, 111), true);
  assert.ok(spy(() => C.designOverlapPrimers([
    { doc: vec, from: 300, to: 1400, flip: false, mode: 'fixed', name: 'vector' },
    { doc: ins, from: 100, to: 500, flip: false, mode: 'pcr', name: 'insert' }], { overlap: 30 })) > 0, 'designOverlapPrimers');
  assert.ok(spy(() => thermo.tmPrimer('GGATCC' + f, { annealedLength: f.length })) >= 2, 'tmPrimer');
  assert.ok(spy(() => thermo.tmOverlap(f)) > 0, 'tmOverlap');
});

test('no nearest-neighbour table or Tm equation exists outside thermo.js', () => {
  const dirs = ['core', 'views', 'data'].map(x => path.join(__dirname, '..', 'app', 'js', x));
  const files = [path.join(__dirname, '..', 'app', 'js', 'app.js'), path.join(__dirname, '..', 'app', 'js', 'library-store.js')];
  for (const dir of dirs) for (const f of fs.readdirSync(dir)) if (f.endsWith('.js')) files.push(path.join(dir, f));
  for (const f of files) {
    if (!fs.existsSync(f) || path.basename(f) === 'thermo.js') continue;
    const src = fs.readFileSync(f, 'utf8');
    assert.ok(!/\bINIT_GC\b|\bSYMMETRY_DS\b|\bNN\s*\[|\bAA:\s*\[-7\.9|dH\s*\*\s*1000|0\.368/.test(src), path.basename(f) + ' contains a copy of the Tm model');
  }
});
