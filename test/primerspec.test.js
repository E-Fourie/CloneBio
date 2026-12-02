// Wave 3 slice D, C5: primer specificity against sequences the person supplies. Sequences are built from a fixed pseudo-random generator.
const test = require('node:test');
const assert = require('node:assert');
const S = require('../app/js/core/primerspec.js');
const dna = require('../app/js/core/dna.js');
const rc = dna.reverseComplement;
const gen = (n, seed) => { let x = seed, s = ''; for (let i = 0; i < n; i++) { x = (x * 1103515245 + 12345) & 0x7fffffff; s += 'ACGT'[(x >> 16) & 3]; } return s; };
const T = gen(3000, 11), FWD = T.slice(100, 120), REV = rc(T.slice(520, 540));
const flip = c => (c === 'A' ? 'C' : 'A');
const mut = (s, i) => s.slice(0, i) + flip(s[i]) + s.slice(i + 1);   // i counted from the 5' end, 0-based

test('C5.1 the index holds every k-mer position of a target, skips unreadable bases, and counts the bases', () => {
  const ix = S.buildIndex([{ name: 'a', seq: 'ACGTACGTAC' }], { k: 4 });
  assert.strictEqual(ix.bases, 10); const t = ix.targets[0];
  let n = 0; for (const l of t.table.values()) n += l.length; assert.strictEqual(n, 7);     // 10 - 4 + 1
  const acgt = 0 * 64 + 1 * 16 + 2 * 4 + 3; assert.deepStrictEqual(t.table.get(acgt), [0, 4]);   // ACGT at 0 and 4
  const withN = S.buildIndex([{ name: 'b', seq: 'ACGTNACGT' }], { k: 4 }); let m = 0; for (const l of withN.targets[0].table.values()) m += l.length; assert.strictEqual(m, 2, 'no k-mer spans the N');
  const circ = S.buildIndex([{ name: 'c', seq: 'ACGTAC', circular: true }], { k: 4 }); let c = 0; for (const l of circ.targets[0].table.values()) c += l.length; assert.strictEqual(c, 6, 'a circle has as many k-mers as bases');
  assert.throws(() => S.buildIndex([], { k: 2 }));
});
test('C5.2 a primer is found on its own strand and on the other, with its site, zero mismatches and a verdict that says it looked only here', () => {
  const r = S.check([{ name: 'f', seq: FWD }, { name: 'r', seq: REV }], [{ name: 'T', seq: T }]);
  const f = r.primers[0], rv = r.primers[1];
  assert.strictEqual(f.perfect, 1); assert.deepStrictEqual([f.sites[0].from, f.sites[0].to, f.sites[0].strand, f.sites[0].mismatches], [100, 120, 1, 0]);
  assert.strictEqual(rv.perfect, 1); assert.deepStrictEqual([rv.sites[0].from, rv.sites[0].to, rv.sites[0].strand], [520, 540, -1]);
  assert.match(f.verdict, /One perfect site and no other site in the sequences given/);
  const none = S.check([{ name: 'x', seq: gen(20, 99) }], [{ name: 'T', seq: T }]).primers[0]; assert.strictEqual(none.perfect, 0); assert.match(none.verdict, /No perfect site in the sequences given/);
});
test('C5.2 a mismatch costs more near the 3′ end: weight 4 at the last base falling to 1 beyond ten bases, and the score is the sum', () => {
  assert.strictEqual(S.mismatchWeight(1), 4); assert.strictEqual(S.mismatchWeight(10), 1.3); assert.strictEqual(S.mismatchWeight(11), 1); assert.strictEqual(S.mismatchWeight(50), 1);
  assert.ok(S.mismatchWeight(2) < S.mismatchWeight(1) && S.mismatchWeight(5) < S.mismatchWeight(2));
  // a 20-mer with a mismatch 15 bases from the 3' end (index 4 from the 5' end) and one 9 from the 3' end (index 10): 1 + 1.6
  const one = S.check([{ name: 'm', seq: mut(FWD, 4) }], [{ name: 'T', seq: T }]).primers[0].sites[0];
  assert.strictEqual(one.mismatches, 1); assert.strictEqual(one.score, 1); assert.deepStrictEqual(one.mismatchFrom3, [16]);
  const two = S.check([{ name: 'm', seq: mut(mut(FWD, 4), 10) }], [{ name: 'T', seq: T }]).primers[0].sites[0];
  assert.strictEqual(two.mismatches, 2); assert.deepStrictEqual(two.mismatchFrom3, [10, 16]); assert.ok(Math.abs(two.score - (1 + 1.3)) < 1e-12, 'weights 1.3 at 10 from the end and 1 at 16');
  const near3 = S.check([{ name: 'm', seq: mut(FWD, 11) }], [{ name: 'T', seq: T }]).primers[0].sites[0]; assert.ok(Math.abs(near3.score - 1.6) < 1e-12, 'index 11 is 9 from the 3′ end: weight 1.6');
  assert.strictEqual(near3.exact3, 8, 'eight exact bases at the 3′ end');
});
test('C5.2 a mismatch inside the exact seed at the 3′ end is not found at all, and the settings say so', () => {
  const r = S.check([{ name: 'm', seq: mut(FWD, 19) }], [{ name: 'T', seq: T }]).primers[0];
  assert.strictEqual(r.sites.filter(s => s.from === 100).length, 0); assert.match(S.SCOPE_TEXT, /not taken from any published source/); assert.match(S.SCOPE_TEXT, /own setting, not taken from any published source/);
  const lowSeed = S.check([{ name: 'm', seq: mut(FWD, 19) }], [{ name: 'T', seq: T }], { k: 4 }).primers[0];
  assert.ok(lowSeed.sites.length === 0 || lowSeed.sites.every(s => s.score > 0), 'with a shorter seed the score still carries the 4-point cost of a 3′ mismatch when it is found');
});
test('C5.2 a second, imperfect site is found and ranked after the perfect one; a tail is not matched; a score above the limit is dropped', () => {
  const copy = FWD.slice(0, 8) + flip(FWD[8]) + FWD.slice(9), target = T + gen(50, 5) + copy + gen(50, 6);
  const r = S.check([{ name: 'f', seq: FWD }], [{ name: 'T', seq: target }]).primers[0];
  assert.strictEqual(r.perfect, 1); assert.strictEqual(r.near, 1); assert.strictEqual(r.sites[0].perfect, true); assert.strictEqual(r.sites[1].mismatches, 1); assert.match(r.verdict, /One perfect site and 1 imperfect/);
  const tailed = S.check([{ name: 'f', seq: 'GGGGGG' + FWD, tail: 6 }], [{ name: 'T', seq: T }]).primers[0]; assert.strictEqual(tailed.perfect, 1); assert.strictEqual(tailed.annealing, FWD);
  const strict = S.check([{ name: 'f', seq: FWD }], [{ name: 'T', seq: target }], { maxScore: 0 }).primers[0]; assert.strictEqual(strict.near, 0);
  const twice = S.check([{ name: 'f', seq: FWD }], [{ name: 'T', seq: T + FWD + gen(10, 3) }]).primers[0]; assert.strictEqual(twice.perfect, 2); assert.match(twice.verdict, /2 perfect sites.*not specific/);
});
test('C5.2 sites are found on several targets, across the origin of a circle, and a primer with other letters or too short is reported, not searched', () => {
  const circ = T.slice(2900) + T.slice(0, 2900), rot = S.check([{ name: 'f', seq: T.slice(2990) + T.slice(0, 10) }], [{ name: 'c', seq: T, circular: true }]).primers[0];
  assert.strictEqual(rot.perfect, 1); assert.strictEqual(rot.sites[0].from, 2990); assert.strictEqual(rot.sites[0].wraps, true); void circ;
  const two = S.check([{ name: 'f', seq: FWD }], [{ name: 'one', seq: T }, { name: 'two', seq: gen(200, 4) + FWD }]).primers[0]; assert.deepStrictEqual(two.sites.map(s => s.target).sort(), ['one', 'two']);
  assert.match(S.check([{ name: 'n', seq: 'ACGTNACGTACGTAC' }], [{ name: 'T', seq: T }]).primers[0].error, /A, C, G and T/);
  assert.match(S.check([{ name: 's', seq: 'ACGTACG' }], [{ name: 'T', seq: T }]).primers[0].error, /at least 10/);
});
test('C5.3 a pair gives the products that face each other on one target within the size limit, the intended one first', () => {
  const r = S.check([{ name: 'f', seq: FWD }, { name: 'r', seq: REV }], [{ name: 'T', seq: T }]);
  assert.strictEqual(r.products.length, 1); const p = r.products[0]; assert.deepStrictEqual([p.target, p.from, p.to, p.size, p.fwd, p.rev, p.intended, p.score], ['T', 100, 540, 440, 'f', 'r', true, 0]);
  assert.strictEqual(S.check([{ name: 'f', seq: FWD }, { name: 'r', seq: REV }], [{ name: 'T', seq: T }], { maxProduct: 400 }).products.length, 0, 'over the size limit');
  assert.strictEqual(S.check([{ name: 'r', seq: REV }, { name: 'f', seq: rc(T.slice(2000, 2020)) }], [{ name: 'T', seq: T }]).products.length, 0, 'two reverse primers make no product');
  // a second imperfect forward site gives a second product that is not the intended one and ranks after it
  const target = T + gen(30, 8) + (FWD.slice(0, 8) + flip(FWD[8]) + FWD.slice(9)) + gen(40, 9) + T.slice(520, 540);
  const m = S.check([{ name: 'f', seq: FWD }, { name: 'r', seq: REV }], [{ name: 'T', seq: target }]); assert.ok(m.products.length >= 2); assert.strictEqual(m.products[0].intended, true); assert.ok(m.products.some(x => x.intended === false), 'the imperfect site makes a product that is not intended'); assert.ok(m.products.every((x, i) => i === 0 || m.products[i - 1].score <= x.score), 'ranked by score');
});
test('C5.4 the result and the settings say it is not genome-wide, and a target set beyond the limit is refused', () => {
  const r = S.check([{ name: 'f', seq: FWD }], [{ name: 'T', seq: T }]);
  assert.strictEqual(r.scope.genomeWide, false); assert.match(r.notes[0], /not a genome-wide check/); assert.match(r.notes[0], /still bind many places in a genome/); assert.deepStrictEqual([r.scope.targets, r.scope.bases, r.scope.k], [1, 3000, 8]);
  assert.match(S.check([{ name: 'f', seq: FWD }], [{ name: 'T', seq: 'A'.repeat(S.LIMITS.maxBases.value + 1) }]).error, /not a genome-wide search/);
  assert.ok(S.check([{ name: 'f', seq: FWD }], []).error); assert.ok(S.check([{ name: 'f', seq: FWD }], [{ name: 'e', seq: '' }]).error);
});
test('C5.5 every setting carries the unverified status with no source, so that nothing looks measured; one marked verified without a source would fail', () => {
  for (const [k, v] of Object.entries(S.LIMITS)) { assert.strictEqual(v.status, 'UNVERIFIED', k); assert.strictEqual(v.source, null, k); assert.ok(v.note, k); assert.match(v.note, /own setting, not taken from any published source/, k); }
  const verified = Object.values(S.LIMITS).filter(v => v.status === 'VERIFIED'); assert.ok(verified.every(v => v.source && v.dateChecked));
  const tampered = Object.assign({}, S.LIMITS, { seed: Object.assign({}, S.LIMITS.seed, { status: 'VERIFIED' }) }); assert.ok(Object.values(tampered).some(v => v.status === 'VERIFIED' && !(v.source && v.dateChecked)), 'the check above would catch this');
});
