// WORKED EXAMPLE W15: IUPAC nucleotide ambiguity codes and their complements.
// Source: Nomenclature Committee of the International Union of Biochemistry (NC-IUB) (1985) "Nomenclature for incompletely specified bases in
//   nucleic acid sequences", Nucleic Acids Res 13:3021-3030 (Cornish-Bowden A).
// Derivation: R is A or G, so its complement is T or C, which is Y. B is C, G or T, so its complement is G, C or A, which is V. N is any
//   base and its complement is N. S (G or C) and W (A or T) are their own complements. Complementing twice returns the code. A base matches a
//   code when it is one of the bases the code stands for: A matches R, C does not.
// Checked: 2026-11-11 by the test author. Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const dna = require('../../app/js/core/dna.js');

test('W15 complements of the ambiguity codes, and complementing twice returns the code', () => {
  assert.strictEqual(dna.complement('R'), 'Y');
  assert.strictEqual(dna.complement('B'), 'V');
  assert.strictEqual(dna.complement('N'), 'N');
  assert.strictEqual(dna.complement('S'), 'S');
  assert.strictEqual(dna.complement('W'), 'W');
  for (const c of 'ACGTRYSWKMBDHVN') assert.strictEqual(dna.complement(dna.complement(c)), c, c);
});
test('W15 a base matches a code when it is one of the bases the code stands for', () => {
  assert.strictEqual(dna.matchesCode('A', 'R'), true);
  assert.strictEqual(dna.matchesCode('G', 'R'), true);
  assert.strictEqual(dna.matchesCode('C', 'R'), false);
  assert.strictEqual(dna.matchesCode('T', 'N'), true);
  for (const [code, bases] of Object.entries(dna.IUPAC)) for (const b of 'ACGT') assert.strictEqual(dna.matchesCode(b, code), bases.includes(b), code + b);
});
