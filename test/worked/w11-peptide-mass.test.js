// WORKED EXAMPLE W11: average mass of a short peptide from residue masses.
// Source: IUPAC Commission on Isotopic Abundances and Atomic Weights, standard atomic weights (H 1.008, C 12.011, N 14.007, O 15.999;
//   Pure Appl Chem 2013, 85:1047-1078, rounded); average residue masses as tabulated in Gasteiger E et al. (2005) "Protein identification and
//   analysis tools on the ExPASy server", in The Proteomics Protocols Handbook, Humana Press, pp 571-607.
// Derivation: glycine residue C2H3NO = 2 x 12.011 + 3 x 1.008 + 14.007 + 15.999 = 57.052; water H2O = 18.015. A peptide of n residues has the
//   residue masses summed plus one water: GG = 2 x 57.0519 + 18.0153 = 132.1191. The app's table stores the mass of the free amino acid
//   (glycine 75.0666) and removes one water per peptide bond, which is the same thing: 75.0666 - 18.0153 = 57.0513, and GG = 2 x 75.0666 - 18.0153
//   = 132.1179, within the 0.01 tolerance of 132.118.
// Checked: 2026-11-11 by the test author. VERIFY the residue table against the cited source. Tolerance: 0.01.
const test = require('node:test');
const assert = require('node:assert');
const protein = require('../../app/js/core/protein.js');
const D = require('../../app/js/data/protein-constants.js');

test('W11 glycine residue is about 57.052, water 18.0153, and GG weighs 132.118 within 0.01', () => {
  assert.ok(Math.abs(D.average.G - D.water - 57.0519) < 1e-3, 'residue mass of glycine');
  assert.ok(Math.abs(D.water - 18.0153) < 1e-4);
  assert.ok(Math.abs(protein.molecularWeight('GG') - 132.118) < 0.01);
});
