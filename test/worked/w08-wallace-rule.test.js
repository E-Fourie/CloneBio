// WORKED EXAMPLE W08: the Wallace rule for the melting temperature of a short oligonucleotide.
// Source: Wallace RB, Shaffer J, Murphy RF, Bonner J, Hirose T, Itakura K (1979) "Hybridization of synthetic oligodeoxyribonucleotides to
//   phi chi 174 DNA: the effect of single base pair mismatch", Nucleic Acids Res 6:3543-3557.
// Derivation: Tm = 2 (A + T) + 4 (G + C) in degrees C. ATGCATGC has four A or T and four G or C: 2 x 4 + 4 x 4 = 24 C.
// Checked: 2026-11-11 by the test author. primers.wallace implements it for quick estimates (primers.tm still uses nearest-neighbour). Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');

const wallace = s => { let at = 0, gc = 0; for (const c of s) { if (c === 'A' || c === 'T') at++; else if (c === 'G' || c === 'C') gc++; } return 2 * at + 4 * gc; };

test('W08 the rule gives 24 C for ATGCATGC', () => {
  assert.strictEqual(wallace('ATGCATGC'), 24);
});
test('W08 the app reports a Wallace-rule temperature that matches the hand calculation', () => {
  const primers = require('../../app/js/core/primers.js');
  assert.strictEqual(primers.wallace('ATGCATGC'), 24);
  assert.strictEqual(primers.wallace('atgcatgc'), 24);
  assert.strictEqual(primers.wallace('AAAA'), 8);       // 2 x 4
  assert.strictEqual(primers.wallace('GGCC'), 16);      // 4 x 4
  assert.strictEqual(primers.wallace('ATNGC'), 2 * 2 + 4 * 2);   // an ambiguity code is not counted
  for (const s of ['ACGTACGTAC', 'GGGGAAAATT']) assert.strictEqual(primers.wallace(s), wallace(s));
});
