// Wave 1 spec 04, C6: Golden Gate overhang fidelity. Formula: Potapov et al. 2018, ACS Synth Biol 7:2665 (see fidelity.js).
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/fidelity.js');
const dna = require('../app/js/core/dna.js');
const DATA = require('../app/js/data/ligation-data.js');

const close = (a, b, eps = 1e-9) => assert.ok(Math.abs(a - b) < eps, a + ' vs ' + b);
// the hand-check weights of the spec: Watson-Crick 1, G with T 0.5, any other mismatch 0.1 (not the shipped placeholder)
const HAND = { meta: { verified: false }, model: { wc: 1, wobble: 0.5, mismatch: 0.1 }, counts: null };

test('DATA GUARD: marking the ligation data verified needs a checked source and all 256 rows; unverified data must say so', () => {
  const m = DATA.meta;
  if (m.verified === true) {
    assert.ok(m.source && m.source.citation, 'verified data needs a citation');
    assert.ok(m.source.checkedAgainst, 'verified data needs source.checkedAgainst (the table or file it was compared with)');
    assert.ok(m.source.checkedBy, 'verified data needs source.checkedBy (who compared it)');
    assert.ok(DATA.counts && Object.keys(DATA.counts).length === 256, 'verified data needs measured counts for all 256 overhangs');
    for (const x of F.ALL) {
      assert.ok(DATA.counts[x], 'missing row ' + x);
      assert.strictEqual(Object.keys(DATA.counts[x]).length, 256, 'row ' + x + ' has 256 columns');
    }
  } else {
    assert.strictEqual(m.kind, 'structural-placeholder');
    assert.match(m.note, /UNVERIFIED/);
    assert.strictEqual(DATA.counts, null, 'no counts are entered until they are checked');
  }
});

test('the shipped measured counts are whole numbers, and in every row the largest count is with the reverse complement (Potapov 2018, File S04)', () => {
  assert.strictEqual(DATA.meta.verified, true);
  assert.match(DATA.meta.condition, /T4 DNA ligase.*18 hours at 37 C/);
  for (const x of F.ALL) {
    let best = null;
    for (const y of F.ALL) {
      const v = DATA.counts[x][y];
      assert.ok(Number.isInteger(v) && v >= 0, x + '/' + y);
      if (best === null || v > DATA.counts[x][best]) best = y;
    }
    assert.strictEqual(best, dna.reverseComplement(x), 'row ' + x);
  }
  // spot values read from the file: AATG meets its partner CATT 3346 times, and never itself or AGTG
  assert.strictEqual(DATA.counts.AATG.CATT, 3346);
  assert.strictEqual(DATA.counts.AATG.AATG, 0);
  assert.strictEqual(DATA.counts.AATG.AGTG, 0);
  assert.strictEqual(DATA.counts.TTTT.AAAA, 830);
  assert.strictEqual(DATA.counts.GTTT.AAAC, 3690);
});

test('DATA GUARD: every result carries its basis; measured counts say measured and an estimate says UNVERIFIED', () => {
  const r = F.setFidelity(['AATG', 'ACCT']);
  assert.strictEqual(r.basis, F.basisOf(DATA));
  assert.strictEqual(r.basis, 'measured');
  assert.match(r.basisText, /measured ligation counts/);
  const est = F.setFidelity(['AATG', 'ACCT'], { data: HAND });
  assert.strictEqual(est.basis, 'placeholder');
  assert.match(est.basisText, /estimate/);
  assert.match(est.basisText, /UNVERIFIED/);
  assert.ok(Object.prototype.hasOwnProperty.call(F.designSet(3).result, 'basis'));
});

test('verified-looking data without counts is still treated as placeholder (the guard cannot be passed by a flag alone)', () => {
  assert.strictEqual(F.basisOf({ meta: { verified: true }, counts: null }), 'placeholder');
});

test('worked example: {AATG, ACCT} with the hand weights gives 1/1.016 for AATG', () => {
  // AATG against AATG: A-G mm, A-T wc, T-A wc, G-A mm = 0.1 * 1 * 1 * 0.1 = 0.01
  // against ACCT:      A-T wc, A-C mm, T-C mm, G-A mm = 0.001
  // against AGGT:      A-T wc, A-G mm, T-G wobble, G-A mm = 0.1 * 0.5 * 0.1 = 0.005
  const x = F.affinity('AATG', 'AATG', HAND), y = F.affinity('AATG', 'ACCT', HAND), z = F.affinity('AATG', 'AGGT', HAND);
  close(x, 0.01); close(y, 0.001); close(z, 0.005);
  close(F.affinity('AATG', 'CATT', HAND), 1);
  const r = F.setFidelity(['AATG', 'ACCT'], { data: HAND });
  close(r.junctions[0].fidelity, 1 / 1.016);
  close(r.junctions[0].wrong, 0.016);
});

test('set fidelity is the product of the junction fidelities', () => {
  const r = F.setFidelity(['AATG', 'ACCT', 'GCTA'], { data: HAND });
  close(r.fidelity, r.junctions.reduce((p, j) => p * j.fidelity, 1));
  assert.ok(r.fidelity > 0 && r.fidelity < 1);
});

test('more separate overhangs give a higher fidelity than similar ones', () => {
  const similar = F.setFidelity(['AATG', 'AATC', 'AAGC'], { data: HAND }).fidelity;
  const apart = F.setFidelity(['AATG', 'CCGT', 'GTCA'], { data: HAND }).fidelity;
  assert.ok(apart > similar, apart + ' > ' + similar);
});

test('problems: palindromes, repeats, reverse complements and bad input give fidelity 0 and a reason', () => {
  assert.strictEqual(F.setFidelity(['GATC', 'AATG']).fidelity, 0);
  assert.strictEqual(F.setFidelity(['GATC', 'AATG']).problems[0].code, 'palindrome');
  assert.strictEqual(F.setFidelity(['AATG', 'AATG']).problems[0].code, 'repeated');
  assert.strictEqual(F.setFidelity(['AATG', 'CATT']).problems[0].code, 'reverse-complement');
  assert.strictEqual(F.setFidelity(['AAT', 'ACCT']).problems[0].code, 'not-four-bases');
  assert.strictEqual(F.setFidelity(['AAT', 'ACCT']).fidelity, 0);
});

test('lower case is accepted', () => { close(F.setFidelity(['aatg', 'acct'], { data: HAND }).fidelity, F.setFidelity(['AATG', 'ACCT'], { data: HAND }).fidelity); });

test('measured counts, when supplied and verified, are used by the same formula', () => {
  const counts = { AATG: { CATT: 90, AATG: 6, ACCT: 1, AGGT: 3, AGGT_: 0 }, ACCT: { AGGT: 100 } };
  const d = { meta: { verified: true }, counts };
  assert.strictEqual(F.basisOf(d), 'measured');
  const r = F.setFidelity(['AATG', 'ACCT'], { data: d });
  // AATG: correct 90; wrong: AATG 6, ACCT 1, AGGT 3 (CATT is its partner)... ends are AATG CATT ACCT AGGT
  close(r.junctions[0].fidelity, 90 / 100);
  close(r.junctions[1].fidelity, 1);   // ACCT only pairs with AGGT, nothing else is counted
});

test('designSet: n usable overhangs, no palindromes, no reverse-complement pairs, honours fixed and exclude, and is repeatable', () => {
  const a = F.designSet(5, { fixed: ['CCCT'], exclude: ['AATG'] }), b = F.designSet(5, { fixed: ['CCCT'], exclude: ['AATG'] });
  assert.deepStrictEqual(a.set, b.set);
  assert.strictEqual(a.set.length, 5);
  assert.strictEqual(a.set[0], 'CCCT');
  assert.ok(!a.set.includes('AATG') && !a.set.includes('CATT'));
  assert.deepStrictEqual(F.check(a.set).problems, []);
  assert.ok(a.fidelity > 0 && a.fidelity <= 1);
  // the designed set is at least as good as an arbitrary similar one
  assert.ok(a.fidelity >= F.setFidelity(['CCCT', 'AAAC', 'AAAG', 'AACA', 'AACC']).fidelity);
});

test('designJunctions reads overhangs from the sequence, inside the window, in order, with no repeats', () => {
  const seq = 'ATGAGTAAAGGAGAAGAACTTTTCACTGGAGTTGTCCCAATTCTTGTTGAATTAGATGGTGATGTTAATGGGCACAAATTTTCTGTCAGTGGAGAGGGTGAAGGTGATGCAACATACGGAAAACTTACC';
  const r = F.designJunctions(seq, [30, 60, 90], { window: 6 });
  assert.ok(!r.error, r.error);
  assert.strictEqual(r.choices.length, 3);
  r.choices.forEach(c => {
    assert.strictEqual(seq.slice(c.position, c.position + 4), c.overhang);
    assert.ok(Math.abs(c.position - c.target) <= 6);
    assert.ok(F.usable(c.overhang));
  });
  assert.ok(r.choices[0].position < r.choices[1].position && r.choices[1].position < r.choices[2].position);
  assert.strictEqual(new Set(r.choices.map(c => c.overhang)).size, 3);
  assert.deepStrictEqual(F.designJunctions(seq, [30, 60, 90], { window: 6 }), r);
  assert.ok(F.designJunctions('ATATATATATATATATATAT', [8], { window: 3 }).error);
});

test('risk bands follow the limits', () => {
  assert.strictEqual(F.risk(0.95), 'low'); assert.strictEqual(F.risk(0.85), 'medium'); assert.strictEqual(F.risk(0.5), 'high');
});

test('rc helper agrees with dna.js (sanity for the pair convention)', () => {
  assert.strictEqual(dna.reverseComplement('AATG'), 'CATT');
});
