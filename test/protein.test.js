const test = require('node:test');
const assert = require('node:assert');
const P = require('../app/js/core/protein.js');
const cases = require('./fixtures/protein-biopython.json');   // from Biopython's ProtParam, 120 random proteins

const close = (a, b, tol, what) => assert.ok(Math.abs(a - b) <= tol, what + ': ' + a + ' vs ' + b);

test('mass, pI, charge, extinction, GRAVY, instability and aromatic content match Biopython', () => {
  for (const c of cases) {
    const p = P.properties(c.seq);
    close(p.mass, c.mw, 1e-6, 'mass');
    close(p.pI, c.pi, 0.01, 'pI');
    close(P.charge(p.seq, 7), c.q7, 1e-9, 'charge at 7');
    close(P.charge(p.seq, 4), c.q4, 1e-9, 'charge at 4');
    close(p.gravy, c.gravy, 1e-9, 'gravy');
    close(p.instability, c.instab, 1e-6, 'instability');
    assert.strictEqual(p.extinctionReduced, c.ext[0]);
    assert.strictEqual(p.extinctionOxidised, c.ext[1]);
    close((p.composition.filter(x => 'FWY'.includes(x.aa)).reduce((s, x) => s + x.count, 0)) / p.length, c.arom, 1e-9, 'aromaticity');
  }
});

test('letters that are not amino acids are left out and reported', () => {
  const p = P.properties('MKT*XX-AB');
  assert.strictEqual(p.seq, 'MKTAB'.replace('B', ''));
  assert.deepStrictEqual(p.unknown, ['*', 'B', 'X ×2']);
});

test('the charge is about zero at the isoelectric point', () => {
  const p = P.properties('MKWVTFISLLFLFSSAYSRGVFRRDTHKSEIAHRFKDLGEEHFKGLVLIAFSQYLQQCPFDEHVKLVNELTEFAKTCVADESHAGCEKSLHTLFGDELCKVASLRETYGDMADCCEKQEPERNECFLSHKDDSPDLPKLKPDPNTLCDEFKADEKKFWGKYLYEIARRHPYFYAPELLYYANKYNGVFQECCQAEDKGACLLPKIETMREKVLASSARQRLRCASIQKFGERALKAWSVARLSQKFPKAEFVEVTKLVTDLTKVHKECCHGDLLECADDRADLAKYICDNQDTISSKLKECCDKPLLEKSHCIAEVEKDAIPENLPPLTADFAEDKDVCKNYQEAKDAFLGSFLYEYSRRHPEYAVSVLLRLAKEYEATLEECCAKDDPHACYSTVFDKLKHLVDEPQNLIKQNCDQFEKLGEYGFQNALIVRYTRKVPQVSTPTLVEVSRSLGKVGTRCCTKPESERMPCTEDYLSLILNRLCVLHEKTPVSEKVTKCCTESLVNRRPCFSALTPDETYVPKAFDEKLFTFHADICTLPDTEKQIKKQTALVELLKHKPKATEEQLKTVMENFVAFVDKCCAADDKEACFAVEGPKLVVSTQTALA');
  assert.ok(Math.abs(P.charge(p.seq, p.pI)) < 1e-6);
});

test('hydropathy is averaged over a window and is empty near the ends', () => {
  const h = P.hydropathy('AAAAILAAAA', 5);
  assert.strictEqual(h[0], null); assert.strictEqual(h[1], null);
  assert.ok(Math.abs(h[2] - (1.8 * 4 + 4.5) / 5) < 1e-9);
  assert.strictEqual(h.length, 10);
  assert.deepStrictEqual(P.hydropathy('AAA', 9), [null, null, null]);
});

test('aliphatic index of a known composition', () => {
  // 1 A, 1 V, 1 I, 1 L out of 4: 100 * (0.25 + 2.9 * 0.25 + 3.9 * 0.5)
  assert.ok(Math.abs(P.aliphatic('AVIL') - 100 * (0.25 + 2.9 * 0.25 + 3.9 * 0.5)) < 1e-9);
});
