// WORKED EXAMPLE W06: translation of a short reading frame with the standard code.
// Source: NCBI translation table 1 (Elzanowski A, Ostell J, The Genetic Codes, NCBI Taxonomy); one-letter amino-acid codes from IUPAC-IUB
//   Commission on Biochemical Nomenclature (1968) Eur J Biochem 5:151-153.
// Derivation: ATG GCC ATT GTA ATG GGC CGC TGA reads Met Ala Ile Val Met Gly Arg and then the stop codon TGA, so M A I V M G R followed by *.
// Checked: 2026-11-11 by the test author. Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const dna = require('../../app/js/core/dna.js');

test('W06 ATGGCCATTGTAATGGGCCGCTGA translates to MAIVMGR and a stop', () => {
  assert.strictEqual(dna.translate('ATGGCCATTGTAATGGGCCGCTGA'), 'MAIVMGR*');
  assert.strictEqual(dna.translate('ATGGCCATTGTAATGGGCCGCTGA', 3), 'AIVMGR*');      // starting at the 4th base skips the first codon
});
