// Why a 3-prime G or C can lower a primer Tm: the cause is the model, not a bug (see the TODO of property P14).
// Tm = total enthalpy / (total entropy + concentration term). Extending a primer adds a stack and swaps the end term.
// When the old last base is A or T the swap is from the terminal A.T penalty to the smaller G.C one. If the ratio of the added
// enthalpy to the added entropy is below the primer's Tm, the Tm goes down. This pins that arithmetic and the cases where it cannot happen.
const test = require('node:test');
const assert = require('node:assert');
const primers = require('../app/js/core/primers.js');
const P = require('./lib/prng.js');

const NN = primers.NN;
const INIT_GC = [0.1, -2.8], INIT_AT = [2.3, 4.1];

test('a G or C added after a last base of G or C never lowers the Tm (20000 random 12 to 40-mers)', () => {
  const r = P.mulberry32(14);
  for (let i = 0; i < 20000; i++) {
    const s = P.dnaString(r, 11, 39) + P.pick(r, ['G', 'C']);
    const tail = P.pick(r, ['G', 'C']);
    assert.ok(primers.tm(s + tail) >= primers.tm(s) - 1e-9, s + tail);
  }
});

test('a known 3-prime A case: the added piece has a lower enthalpy/entropy ratio than the primer, and the Tm falls', () => {
  // find the first random 36-mer ending in A that drops when G is added, then check the explanation numerically
  const r = P.mulberry32(99);
  let found = null;
  for (let i = 0; i < 20000 && !found; i++) {
    const s = P.dnaString(r, 36, 36);
    if (s.endsWith('A') && primers.tm(s + 'G') < primers.tm(s) - 1e-9) found = s;
  }
  assert.ok(found, 'a drop exists');
  const before = primers.tm(found), after = primers.tm(found + 'G');
  const stack = NN['AG'];
  const dH = stack[0] + INIT_GC[0] - INIT_AT[0];
  const dS = stack[1] + INIT_GC[1] - INIT_AT[1];
  // the salt term adds 0.368 ln[Na] to the entropy of each new stack; at the default conditions that is about -0.8 cal/K/mol
  const ratioK = (dH * 1000) / (dS - 0.9);
  assert.ok(ratioK - 273.15 < before, 'the added piece melts below the primer: ' + (ratioK - 273.15).toFixed(1) + ' vs ' + before.toFixed(1));
  assert.ok(after < before);
  assert.ok(before - after < 1.5, 'the drop is small, ' + (before - after).toFixed(2));
});
