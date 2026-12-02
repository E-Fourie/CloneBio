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

test('the shipped measured counts are whole numbers, and in nearly every row the largest count is with the reverse complement (Pryor 2020, tables S1 to S4)', () => {
  assert.strictEqual(DATA.meta.verified, true);
  assert.match(DATA.meta.condition, /cycled between 37 C and 16 C/);
  assert.strictEqual(DATA.meta.enzyme, 'BsaI-HFv2');
  assert.match(DATA.meta.source.citation, /doi:10\.1371\/journal\.pone\.0238592/);
  assert.match(DATA.meta.source.citation, /CC BY 4\.0/);
  assert.deepStrictEqual(Object.keys(DATA.sets), ['bsai', 'bsmbi', 'esp3i', 'bbsi']);
  for (const [id, set] of Object.entries(DATA.sets)) {
    let peaks = 0;
    for (const x of F.ALL) {
      let best = null;
      for (const y of F.ALL) {
        const v = set.counts[x][y];
        assert.ok(Number.isInteger(v) && v >= 0, id + ' ' + x + '/' + y);
        if (best === null || v > set.counts[x][best]) best = y;
      }
      if (best === dna.reverseComplement(x)) peaks++;
    }
    assert.strictEqual(peaks, 256, id + ': every row should peak at its own reverse complement');
    assert.ok(set.meta.verified && set.meta.enzyme && set.meta.condition, id);
  }
  // spot values read from the published tables: AATG meets its partner CATT, and (with BsaI) never itself
  assert.strictEqual(DATA.counts.AATG.CATT, 625);
  assert.strictEqual(DATA.counts.AATG.AATG, 0);
  assert.strictEqual(DATA.counts.TTTT.AAAA, 635);
  assert.strictEqual(DATA.counts.GTTT.AAAC, 476);
  assert.strictEqual(DATA.sets.bbsi.counts.AATG.CATT, 487);
  assert.strictEqual(DATA.sets.esp3i.counts.TTTT.AAAA, 763);
});

test('the counts measured with the assembly\'s own enzyme are the ones used', () => {
  assert.strictEqual(F.dataFor({ enzyme: 'BsmBI' }).meta.enzyme, 'BsmBI-v2');
  assert.strictEqual(F.dataFor({ enzyme: 'BsaI-HFv2' }).meta.enzyme, 'BsaI-HFv2');
  assert.strictEqual(F.dataFor({ enzyme: 'BbsI' }).meta.enzyme, 'BbsI-HF');
  assert.strictEqual(F.dataFor({ enzyme: 'Esp3I' }).meta.enzyme, 'Esp3I');
  // an enzyme with no table of its own falls back to the usual one, and the result says which table it used
  assert.strictEqual(F.dataFor({ enzyme: 'EcoRI' }).meta.enzyme, 'BsaI-HFv2');
  const r = F.setFidelity(['AATG', 'GGAG', 'TCCC', 'TACT'], { enzyme: 'BbsI' });
  assert.strictEqual(r.enzyme, 'BbsI-HF');
  assert.match(r.condition, /BbsI-HF/);
  assert.match(r.basisText, /BbsI-HF/);
  // the same set is not scored identically by two different enzymes' measurements
  const a = F.setFidelity(['AATG', 'GGAG', 'TCCC', 'TACT'], { enzyme: 'BbsI' }).fidelity;
  const b = F.setFidelity(['AATG', 'GGAG', 'TCCC', 'TACT'], { enzyme: 'Esp3I' }).fidelity;
  assert.notStrictEqual(a, b);
});

test('DATA GUARD: every result carries its basis; measured counts say measured and an estimate says it is not measured', () => {
  const r = F.setFidelity(['AATG', 'ACCT']);
  assert.strictEqual(r.basis, F.basisOf(DATA));
  assert.strictEqual(r.basis, 'measured');
  assert.match(r.basisText, /measured ligation counts/);
  const est = F.setFidelity(['AATG', 'ACCT'], { data: HAND });
  assert.strictEqual(est.basis, 'placeholder');
  assert.match(est.basisText, /estimate/);
  assert.match(est.basisText, /not measured data/);
  assert.match(est.basisText, /no measured table has been entered/);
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

// An enzyme with no measured table of its own gets the BsaI table, which is reasonable but is NOT a measurement of that enzyme.
// Before this was added, the basis line claimed "measured ligation counts for BsaI-HFv2" on a SapI assembly without saying it
// was standing in. Silent substitution is exactly what the UNVERIFIED rule exists to prevent, so the text has to own up to it.
test('an enzyme with no table of its own is told that another enzyme\'s table is standing in', () => {
  const set = ['AATG', 'TTCT', 'GGCA', 'ACCT'];
  for (const enzyme of ['SapI', 'PaqCI', 'AarI']) {
    const r = F.setFidelity(set, { enzyme });
    assert.strictEqual(r.substituted, true, enzyme + ' is a stand-in');
    assert.strictEqual(r.askedEnzyme, enzyme);
    assert.strictEqual(r.enzyme, 'BsaI-HFv2', 'the table that actually stood in is named');
    assert.match(r.basisText, new RegExp('No counts have been measured for ' + enzyme), enzyme + ' says so in words');
    assert.match(r.basisText, /standing in/);
  }
});

test('an enzyme with its own measured table is not marked as a stand-in', () => {
  const set = ['AATG', 'TTCT', 'GGCA', 'ACCT'];
  for (const enzyme of ['BsaI-HFv2', 'BsmBI-v2', 'Esp3I', 'BbsI-HF']) {
    const r = F.setFidelity(set, { enzyme });
    assert.strictEqual(r.substituted, false, enzyme + ' has its own counts');
    assert.strictEqual(r.enzyme, enzyme);
    assert.doesNotMatch(r.basisText, /standing in/);
  }
});
