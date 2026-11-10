// WORKED EXAMPLE W04: the four-base overhang a Type IIS enzyme leaves, as used in Golden Gate assembly.
// Source: Engler C, Kandzia R, Marillonnet S (2008) "A one pot, one step, precision cloning method with high throughput capability", PLoS ONE
//   3:e3647; Engler C, Gruetzner R, Kandzia R, Marillonnet S (2009) "Golden Gate shuffling", PLoS ONE 4:e5553 (BsaI, recognition GGTCTC).
// Derivation: BsaI recognises GGTCTC and cuts the top strand 1 base after the site and the bottom strand 5 bases after it (GGTCTC N^NNNN_).
//   For the top strand ...GGTCTC A | AATG..., the top strand is cut after the A, the bottom strand 4 bases further on, so the 5' overhang
//   is the four bases AATG.
// Checked: 2026-11-11 by the test author. Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const enz = require('../../app/js/core/enzymes.js');

test('W04 BsaI leaves a 4-base 5-prime overhang, which for GGTCTCAAATG is AATG', () => {
  const bsa = enz.byName.BsaI;
  assert.strictEqual(bsa.site, 'GGTCTC');
  assert.ok(enz.isTypeIIS(bsa));
  assert.strictEqual(enz.overhangOf(bsa), 4);
  assert.strictEqual(enz.overhangKind(bsa), "5'");
  const seq = 'TTTTGGTCTCAAATGCCCCCC';
  const sites = enz.findSites(seq, false, bsa);
  assert.strictEqual(sites.length, 1);
  assert.strictEqual(sites[0].cutTop, 11);                    // after TTTTGGTCTCA
  assert.strictEqual(enz.overhangSequence(seq, sites[0]), 'AATG');
});
