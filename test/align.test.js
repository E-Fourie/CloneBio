const test = require('node:test');
const assert = require('node:assert');
const A = require('../app/js/core/align.js');
const blosum = require('../app/js/data/blosum62.js');

const cases = require('./fixtures/align-biopython.json');   // scores from Biopython's PairwiseAligner (open 10, extend 0.5)

// the score of a gapped pair, worked out independently of the aligner
function rescore(r, o) {
  const score = o.molecule === 'protein' ? (x, y) => blosum[x][y] : (x, y) => (x === y ? 5 : -4);
  let s = 0, gapA = false, gapB = false;
  let from = 0, to = r.a.length;
  if (o.mode === 'overlap') {
    // end gaps are free
    while (to > from && (r.a[to - 1] === '-' || r.b[to - 1] === '-')) to--;
    while (from < to && (r.a[from] === '-' || r.b[from] === '-')) from++;
  }
  for (let k = from; k < to; k++) {
    const x = r.a[k], y = r.b[k];
    if (x === '-') { s -= gapA ? 0.5 : 10; gapA = true; gapB = false; }
    else if (y === '-') { s -= gapB ? 0.5 : 10; gapB = true; gapA = false; }
    else { s += score(x, y); gapA = gapB = false; }
  }
  return s;
}

test('scores match Biopython for global, local and overlap alignments of DNA and protein', () => {
  for (const c of cases) {
    const o = { mode: c.mode, molecule: c.mol };
    const r = A.pairwise(c.a, c.b, o);
    assert.ok(Math.abs(r.score - c.score) < 1e-9, c.mol + ' ' + c.mode + ': ' + r.score + ' vs ' + c.score);
  }
});

test('every alignment keeps both sequences intact and its own score adds up', () => {
  for (const c of cases) {
    const o = { mode: c.mode, molecule: c.mol };
    const r = A.pairwise(c.a, c.b, o);
    assert.strictEqual(r.a.length, r.b.length);
    if (c.mode !== 'local') {
      assert.strictEqual(r.a.replace(/-/g, ''), c.a);
      assert.strictEqual(r.b.replace(/-/g, ''), c.b);
      assert.ok(Math.abs(rescore(r, o) - r.score) < 1e-9, c.mode + ' rescore ' + rescore(r, o) + ' vs ' + r.score);
    } else {
      assert.strictEqual(r.a.replace(/-/g, ''), c.a.slice(r.aFrom, r.aTo));
      assert.strictEqual(r.b.replace(/-/g, ''), c.b.slice(r.bFrom, r.bTo));
      assert.ok(Math.abs(rescore(r, { mode: 'global', molecule: c.mol }) - r.score) < 1e-9, 'local rescore');
    }
  }
});

test('a read in the wrong orientation is turned round', () => {
  const ref = 'ATGCTAGCTAGGCTATCGATCGGATCGATTAGCTAGGATCCGATCGATCGTAGCTAGCTAGGATC';
  const read = ref.slice(10, 50);
  const rc = require('../app/js/core/dna.js').reverseComplement(read);
  const r = A.readAgainstReference(ref, rc);
  assert.strictEqual(r.reversed, true);
  assert.strictEqual(r.identity, 1);
  assert.strictEqual(A.readAgainstReference(ref, read).reversed, false);
});

test('variants are read from the alignment; uncovered ends are not differences', () => {
  const R = 'ATGGCCAAGTTCGGATCCAAGCTTGGCGCCTAGCTAGGATCAAGTCCGATTACGGCATTGCAACGTTAGCCTAGGATCCAAGT';
  const alt = R[25] === 'A' ? 'C' : 'A';
  const read = R.slice(5, 25) + alt + R.slice(26, 35) + 'GG' + R.slice(35, 45) + R.slice(48, 60);
  const r = A.pairwise(R, read, { mode: 'overlap' });
  const v = A.variants(r.a, r.b);
  assert.deepStrictEqual(v.map(x => [x.type, x.refPos]), [['substitution', 26], ['insertion', 35], ['deletion', 46]]);
  assert.strictEqual(v[0].ref, R[25]); assert.strictEqual(v[0].alt, alt);
  assert.strictEqual(v[1].alt, 'GG');
  assert.strictEqual(v[2].ref, R.slice(45, 48));
});

test('a star alignment keeps every sequence intact and lines a shared change up', () => {
  const ref = 'ATGGCCAAGTTCGGATCCAAGCTTGGCGCCTAATGA';
  const a = ref.slice(0, 20) + ref.slice(22);          // 2-base deletion
  const b = ref.slice(0, 10) + 'T' + ref.slice(11);     // substitution
  const c = ref;
  const m = A.multiple([ref, a, b, c], { center: 0, mode: 'global' });
  m.rows.forEach((row, i) => assert.strictEqual(row.replace(/-/g, ''), [ref, a, b, c][i]));
  assert.ok(m.rows.every(r => r.length === m.rows[0].length));
  const cons = A.consensus(m.rows);
  assert.strictEqual(cons.consensus.replace(/-/g, ''), ref);
});

test('too-large alignments are refused with a message', () => {
  assert.throws(() => A.pairwise('A'.repeat(9000), 'A'.repeat(9000)), /too long/);
});

test('progressive alignment keeps every sequence, lines up the shared parts and beats nothing it should not', () => {
  const A = require('../app/js/core/align.js');
  const base = 'ATGGCTAGCTAGGATCCGATCGATTACGGCATCGATCGGGCTAAGCTTACGATCGGATCGATCAGCT';
  const seqs = [base, base.slice(0, 20) + base.slice(24), base.slice(0, 40) + 'TT' + base.slice(40), base.replace('GGATCC', 'GGTTCC'), base.slice(5)];
  const m = A.progressive(seqs, {});
  assert.strictEqual(m.rows.length, seqs.length);
  const len = m.rows[0].length;
  m.rows.forEach((r, i) => { assert.strictEqual(r.length, len); assert.strictEqual(r.replace(/-/g, ''), seqs[i]); });
  // identical sequences align without a gap
  const same = A.progressive([base, base, base], {});
  same.rows.forEach(r => assert.strictEqual(r, base));
  // the order of the input is kept, and a single deletion shows as one gap run
  assert.match(m.rows[1], /-{4}/);
  // protein
  const p = A.progressive(['MKVLAAGIVGLLLA', 'MKVLAGIVGLLLA', 'MKVIAAGIVGLLA'], { molecule: 'protein' });
  p.rows.forEach(r => assert.strictEqual(r.length, p.rows[0].length));
  assert.throws(() => A.progressive(['ACGT'], {}));
});

// ── the fast (banded) path against the exact one ──
function rng(seed) { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; }
function randomDna(n, r) { let o = ''; for (let i = 0; i < n; i++) o += 'ACGT'[Math.floor(r() * 4)]; return o; }
function mutate(x, r, rate, bigDeletion) {
  let o = '';
  for (let i = 0; i < x.length; i++) {
    if (bigDeletion && i >= bigDeletion[0] && i < bigDeletion[1]) continue;
    const u = r();
    if (u < rate / 3) o += 'ACGT'[Math.floor(r() * 4)];
    else if (u < 2 * rate / 3) continue;
    else if (u < rate) o += x[i] + 'ACGT'[Math.floor(r() * 4)];
    else o += x[i];
  }
  return o;
}

test('the plain reference version and the typed-array version give the same alignment', () => {
  const r = rng(11);
  for (let t = 0; t < 12; t++) {
    const a = randomDna(60 + Math.floor(r() * 140), r), b = mutate(a, r, 0.15);
    for (const mode of ['global', 'local', 'overlap']) {
      const x = A.pairwise(a, b, { mode }), y = A.pairwiseReference(a, b, { mode });
      assert.strictEqual(x.score, y.score); assert.strictEqual(x.a, y.a); assert.strictEqual(x.b, y.b);
    }
  }
  const p = 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQAPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVV', q = 'MKTAYIAKQRQISFVRSHFSRQLEERLGLIEVQPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVV';
  for (const mode of ['global', 'local', 'overlap']) {
    const x = A.pairwise(p, q, { mode, molecule: 'protein' }), y = A.pairwiseReference(p, q, { mode, molecule: 'protein' });
    assert.strictEqual(x.score, y.score); assert.strictEqual(x.a, y.a); assert.strictEqual(x.b, y.b);
  }
});

test('the banded path finds the same best alignment as the exact one for mutated sequences with indels', () => {
  const r = rng(5);
  let same = 0, total = 0;
  for (let t = 0; t < 6; t++) {
    const a = randomDna(2500, r), b = mutate(a, r, 0.04, t % 2 ? [900, 960] : null);
    for (const mode of ['global', 'overlap', 'local']) {
      const fast = A.pairwise(a, b, { mode, exactCells: 0 }), exact = A.pairwise(a, b, { mode, band: false });
      assert.ok(fast.banded, 'the band was used');
      total++;
      // it can never beat the exact optimum, and here it should reach it
      assert.ok(fast.score <= exact.score + 1e-9);
      if (Math.abs(fast.score - exact.score) < 1e-9 && fast.a === exact.a && fast.b === exact.b) same++;
      assert.ok(Math.abs(fast.identity - exact.identity) < 0.01, mode + ' identity ' + fast.identity + ' vs ' + exact.identity);
      assert.strictEqual(fast.a.replace(/-/g, '').length, mode === 'local' ? fast.a.replace(/-/g, '').length : a.length);
    }
  }
  assert.strictEqual(same, total, same + ' of ' + total + ' alignments were identical to the exact ones');
});

test('a read against a long reference, on either strand, is found quickly by the banded path', () => {
  const r = rng(21);
  const ref = randomDna(12000, r), read = mutate(ref.slice(4000, 4900), r, 0.03);
  const dna = require('../app/js/core/dna.js');
  const t0 = Date.now();
  const f = A.readAgainstReference(ref, read), v = A.readAgainstReference(ref, dna.reverseComplement(read));
  assert.ok(Date.now() - t0 < 3000, 'took ' + (Date.now() - t0) + ' ms');
  assert.strictEqual(f.reversed, false); assert.strictEqual(v.reversed, true);
  assert.ok(f.identity > 0.9 && v.identity > 0.9);
  const exact = A.pairwise(ref, read, { mode: 'overlap', band: false });
  assert.strictEqual(f.score, exact.score);
});

test('whole plasmid-sized sequences align end to end in about a second', () => {
  const r = rng(33);
  const a = randomDna(12000, r), b = mutate(a, r, 0.01, [5000, 5050]);
  const t0 = Date.now();
  const x = A.pairwise(a, b, { mode: 'global' });
  assert.ok(Date.now() - t0 < 4000, 'took ' + (Date.now() - t0) + ' ms');
  assert.ok(x.banded && x.identity > 0.97);
  assert.strictEqual(x.a.replace(/-/g, ''), a); assert.strictEqual(x.b.replace(/-/g, ''), b);
  // several long sequences are aligned as a star around the most central one, and keep every letter
  const c = mutate(a, r, 0.01), seqs = [a, b, c];
  const t1 = Date.now(), p = A.progressive(seqs);
  assert.ok(Date.now() - t1 < 8000, 'took ' + (Date.now() - t1) + ' ms');
  assert.ok(p.star);
  p.rows.forEach((row, i) => assert.strictEqual(row.replace(/-/g, ''), seqs[i]));
});
