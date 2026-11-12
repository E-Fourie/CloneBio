// WORKED EXAMPLE W07: unified nearest-neighbour thermodynamics of a short self-complementary duplex.
// Source: SantaLucia J Jr (1998) "A unified view of polymer, dumbbell, and oligonucleotide DNA nearest-neighbor thermodynamics",
//   Proc Natl Acad Sci USA 95:1460-1465, Table 1 and Eq. 3 (initiation with terminal G-C pair, symmetry correction, Tm for a self-complementary
//   duplex uses total strand concentration CT, for a non-self-complementary duplex CT/4).
// Derivation: 5'-GCGC-3' has three stacks, GC/CG, CG/GC, GC/CG: dH = -9.8 - 10.6 - 9.8 = -30.2 kcal/mol, dS = -24.4 - 27.2 - 24.4 = -76.0 cal/K/mol.
//   Initiation with a terminal G-C pair at each of the two ends adds 2 x (+0.1) kcal/mol and 2 x (-2.8) cal/K/mol, giving dH = -30.0 and
//   dS = -81.6. A self-complementary duplex adds the symmetry term -1.4 cal/K/mol, so dS = -83.0. At 1 M Na+ there is no salt term. Then
//   Tm = dH / (dS + R ln CT) - 273.15 with R = 1.987 cal/K/mol and CT = 0.5 uM total strand concentration.
//   (The Wave 0 specification wrote CT/4 for this case; that is the term for a non-self-complementary duplex, so it was corrected here.)
// Checked: 2026-11-11 by the test author, from Table 1 as transcribed above. VERIFY every table value against the paper. Tolerance: dH and dS
//   exact, Tm 0.1 C.
const test = require('node:test');
const assert = require('node:assert');
const primers = require('../../app/js/core/primers.js');

const NN = { 'GC/CG': [-9.8, -24.4], 'CG/GC': [-10.6, -27.2] };
const INIT_GC = [0.1, -2.8], SYMMETRY_DS = -1.4, R = 1.987, CT = 0.5e-6;

test('W07 GCGC sums to dH -30.0 kcal/mol and dS -83.0 cal/K/mol, and Tm follows from them', () => {
  let dH = NN['GC/CG'][0] + NN['CG/GC'][0] + NN['GC/CG'][0], dS = NN['GC/CG'][1] + NN['CG/GC'][1] + NN['GC/CG'][1];
  assert.ok(Math.abs(dH - -30.2) < 1e-9 && Math.abs(dS - -76.0) < 1e-9);
  dH += 2 * INIT_GC[0]; dS += 2 * INIT_GC[1] + SYMMETRY_DS;
  assert.ok(Math.abs(dH - -30.0) < 1e-9, 'dH ' + dH);
  assert.ok(Math.abs(dS - -83.0) < 1e-9, 'dS ' + dS);
  const tm = (dH * 1000) / (dS + R * Math.log(CT)) - 273.15;
  assert.ok(Number.isFinite(tm));
  // the app's own calculation under the same conditions (1 M sodium, no magnesium, 500 nM strands) must agree within 0.1 C
  const app = primers.tm('GCGC', { mono: 1000, mg: 0, dntp: 0, conc: 500 });
  assert.ok(Math.abs(app - tm) < 0.1, 'app ' + app.toFixed(2) + ' vs worked ' + tm.toFixed(2));
});
