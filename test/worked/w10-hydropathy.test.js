// WORKED EXAMPLE W10: Kyte-Doolittle hydropathy over a sliding window.
// Source: Kyte J, Doolittle RF (1982) "A simple method for displaying the hydropathic character of a protein", J Mol Biol 157:105-132
//   (hydropathy values: Ile 4.5, Val 4.2, Leu 3.8, Phe 2.8, Cys 2.5, Met 1.9, Ala 1.8, Gly -0.4, Thr -0.7, Ser -0.8, Trp -0.9, Tyr -1.3,
//   Pro -1.6, His -3.2, Glu/Gln/Asp/Asn -3.5, Lys -3.9, Arg -4.5).
// Derivation: the score at a position is the mean value over the window centred there. Nine Ile: 9 x 4.5 / 9 = 4.5. Nine Arg: -4.5.
//   IRIRIRIRI has five Ile and four Arg: (5 x 4.5 + 4 x -4.5) / 9 = (22.5 - 18) / 9 = 0.5.
// Checked: 2026-11-11 by the test author. VERIFY the two values used against the paper's table. Tolerance: 1e-9.
const test = require('node:test');
const assert = require('node:assert');
const protein = require('../../app/js/core/protein.js');
const D = require('../../app/js/data/protein-constants.js');

test('W10 the table holds Ile 4.5 and Arg -4.5, and the windows average as worked', () => {
  assert.strictEqual(D.kd.I, 4.5);
  assert.strictEqual(D.kd.R, -4.5);
  const at = s => protein.hydropathy(s, 9)[4];
  assert.ok(Math.abs(at('IIIIIIIII') - 4.5) < 1e-9);
  assert.ok(Math.abs(at('RRRRRRRRR') + 4.5) < 1e-9);
  assert.ok(Math.abs(at('IRIRIRIRI') - 0.5) < 1e-9);
});
test('W10 positions with no full window have no score', () => {
  const out = protein.hydropathy('IIIIIIIIII', 9);
  assert.deepStrictEqual(out.map(v => v === null), [true, true, true, true, false, false, true, true, true, true]);
});
