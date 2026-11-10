// WORKED EXAMPLE W12: fragment size is log-linear in distance migrated (semilog gel calibration).
// Source: Helling RB, Goodman HM, Boyer HW (1974) "Analysis of endonuclease R.EcoRI fragments of DNA from lambdoid bacteriophages and other
//   viruses by agarose-gel electrophoresis", J Virol 14:1235-1244 (distance migrated is linear in the logarithm of size over a gel's range).
// Derivation: a band whose mobility is midway between a 1,000 bp and a 100 bp band is sized by log-linear interpolation at
//   10^((log10 1000 + log10 100) / 2) = sqrt(1000 x 100) = 316.2 bp. The app draws gels from size to distance (gel.migration), so the check
//   is the same relation the other way: 316.2 bp runs exactly midway between the 1,000 bp and 100 bp positions, on a gel whose range holds both.
// Checked: 2026-11-11 by the test author. Tolerance: 0.5 bp (equivalently 1e-6 of the run length).
const test = require('node:test');
const assert = require('node:assert');
const gel = require('../../app/js/core/gel.js');

test('W12 sqrt(1000 x 100) = 316.2 bp runs midway between 1,000 bp and 100 bp on a 2% gel', () => {
  const size = Math.sqrt(1000 * 100);
  assert.ok(Math.abs(size - 316.2) < 0.05);
  const a = gel.migration(1000, 2), b = gel.migration(100, 2), m = gel.migration(size, 2);
  assert.ok(a < m && m < b, 'bigger runs less far');
  assert.ok(Math.abs(m - (a + b) / 2) < 1e-6, 'midway: ' + m + ' vs ' + (a + b) / 2);
  // and inverting the straight line gives the size back within 0.5 bp
  const sizeBack = Math.pow(10, Math.log10(1000) + (m - a) / (b - a) * (Math.log10(100) - Math.log10(1000)));
  assert.ok(Math.abs(sizeBack - size) < 0.5);
});
