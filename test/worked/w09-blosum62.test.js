// WORKED EXAMPLE W09: BLOSUM62 self-scores and an ungapped score.
// Source: Henikoff S, Henikoff JG (1992) "Amino acid substitution matrices from protein blocks", Proc Natl Acad Sci USA 89:10915-10919
//   (the BLOSUM62 matrix as printed in the paper, diagonal entries).
// Derivation: the diagonal of BLOSUM62 is A 4, R 5, N 6, D 6, C 9, Q 5, E 5, G 6, H 8, I 4, L 4, K 5, M 5, F 6, P 7, S 4, T 5, W 11, Y 7, V 4.
//   The ungapped score of ACDW against itself is 4 + 9 + 6 + 11 = 30.
// Checked: 2026-11-11 by the test author. VERIFY the diagonal against the paper's printed matrix. Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const m = require('../../app/js/data/blosum62.js');

const DIAG = { A: 4, R: 5, N: 6, D: 6, C: 9, Q: 5, E: 5, G: 6, H: 8, I: 4, L: 4, K: 5, M: 5, F: 6, P: 7, S: 4, T: 5, W: 11, Y: 7, V: 4 };

test('W09 BLOSUM62 diagonal values, and ACDW scores 30 against itself', () => {
  for (const [aa, v] of Object.entries(DIAG)) assert.strictEqual(m[aa][aa], v, aa);
  assert.strictEqual([...'ACDW'].reduce((t, a) => t + m[a][a], 0), 30);
});
test('W09 the matrix is symmetric', () => {
  for (const a of Object.keys(DIAG)) for (const b of Object.keys(DIAG)) assert.strictEqual(m[a][b], m[b][a], a + b);
});
