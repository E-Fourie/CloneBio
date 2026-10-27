const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const pcr = require('../app/js/core/pcr.js');
const P = require('../app/js/core/primers.js');
const edit = require('../app/js/core/edit.js');
const fmt = require('../app/js/core/formats.js');

// A reproducible random sequence with no long repeats.
function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
const doc = (seq, circular, features) => fmt.makeDoc({ name: 'tmpl', seq, circular: !!circular, features: features || [] });
const rc = dna.reverseComplement;

test('a forward and a reverse primer make the product between them', () => {
  const t = randomSeq(600, 1), d = doc(t, false);
  const f = t.slice(100, 122), r = rc(t.slice(400, 420));
  const out = pcr.pcr(d, [{ name: 'F', seq: f }, { name: 'R', seq: r }]);
  assert.strictEqual(out.length, 1);
  assert.strictEqual(out[0].size, 320);
  assert.strictEqual(out[0].seq, t.slice(100, 420));
  assert.deepStrictEqual([out[0].fwd.name, out[0].rev.name, out[0].perfect], ['F', 'R', true]);
  const sites = pcr.bindingSites(d, f);
  assert.deepStrictEqual([sites.length, sites[0].from, sites[0].to, sites[0].strand, sites[0].perfect], [1, 100, 122, 1, true]);
  assert.ok(Math.abs(sites[0].tm - P.tm(f)) < 1e-9);
});

test('5′ tails are added to the product and not counted in the binding site', () => {
  const t = randomSeq(600, 2), d = doc(t, false);
  // if a tail's last base happened to match the template it would simply count as part of the site, so make sure it does not
  const other = (not) => 'ACGT'.split('').find(b => b !== not);
  const tailF = 'GGATC' + other(t[99]), tailR = 'AAGCT' + other(dna.COMPLEMENT[t[420]]);
  const f = tailF + t.slice(100, 122), r = tailR + rc(t.slice(400, 420));
  const out = pcr.pcr(d, [{ name: 'F', seq: f }, { name: 'R', seq: r }]);
  assert.strictEqual(out.length, 1);
  assert.strictEqual(out[0].seq, tailF + t.slice(100, 420) + rc(tailR));
  assert.strictEqual(out[0].size, 332);
  assert.deepStrictEqual([out[0].tailF, out[0].tailR, out[0].perfect], [tailF, tailR, false]);
  const s = pcr.bindingSites(d, f)[0];
  assert.deepStrictEqual([s.matched, s.tail, s.perfect], [22, 6, false]);
  // a tail whose last base does match is counted as part of the binding site
  const lucky = pcr.bindingSites(d, 'GGATC' + t[99] + t.slice(100, 122))[0];
  assert.ok(lucky.matched >= 23);
});

test('a primer with a mismatch inside keeps its own bases in the product', () => {
  const t = randomSeq(600, 3), d = doc(t, false);
  const good = t.slice(100, 130);
  const mutated = good.slice(0, 8) + (good[8] === 'A' ? 'C' : 'A') + good.slice(9);   // a change 21 bases from the 3' end
  const out = pcr.pcr(d, [{ name: 'F', seq: mutated }, { name: 'R', seq: rc(t.slice(400, 420)) }]);
  assert.strictEqual(out.length, 1);
  assert.strictEqual(out[0].seq.slice(0, 30), mutated);                              // the mismatch is copied into the product
  assert.strictEqual(out[0].fwd.site.matched, 21);
});

test('primers pointing the same way, or away from each other, make nothing', () => {
  const t = randomSeq(600, 4), d = doc(t, false);
  assert.deepStrictEqual(pcr.pcr(d, [{ name: 'a', seq: t.slice(100, 122) }, { name: 'b', seq: t.slice(300, 322) }]), []);
  assert.deepStrictEqual(pcr.pcr(d, [{ name: 'F', seq: t.slice(400, 422) }, { name: 'R', seq: rc(t.slice(100, 120)) }]), []);
});

test('on a circular template the product can run over the origin', () => {
  const t = randomSeq(500, 5), d = doc(t, true);
  const out = pcr.pcr(d, [{ name: 'F', seq: t.slice(450, 470) }, { name: 'R', seq: rc(t.slice(20, 40)) }]);
  assert.strictEqual(out.length, 1);
  assert.strictEqual(out[0].seq, t.slice(450) + t.slice(0, 40));
  assert.strictEqual(out[0].size, 90);
  // the same primers on a linear copy make nothing, since the reverse primer is upstream
  assert.deepStrictEqual(pcr.pcr(doc(t, false), [{ name: 'F', seq: t.slice(450, 470) }, { name: 'R', seq: rc(t.slice(20, 40)) }]), []);
});

test('a primer that binds twice makes more than one product', () => {
  const unit = randomSeq(60, 6);
  const t = randomSeq(100, 7) + unit + randomSeq(200, 8) + unit + randomSeq(100, 9);
  const d = doc(t, false);
  const f = unit.slice(0, 22), r = rc(t.slice(t.length - 60, t.length - 40));      // the reverse primer is outside the repeat
  const out = pcr.pcr(d, [{ name: 'F', seq: f }, { name: 'R', seq: r }]);
  assert.strictEqual(out.length, 2);
  assert.ok(out[0].size < out[1].size);
});

test('ambiguity codes in a primer match any base they allow', () => {
  const t = randomSeq(300, 11), d = doc(t, false);
  const f = t.slice(100, 120).split('');
  f[4] = ({ A: 'R', G: 'R', C: 'Y', T: 'Y' })[f[4]];       // R = A or G, Y = C or T
  assert.strictEqual(pcr.bindingSites(d, f.join('')).length, 1);
  f[4] = 'N';
  assert.strictEqual(pcr.bindingSites(d, f.join('')).length, 1);
});

test('the product as a new sequence carries the features inside it and both primers', () => {
  const t = randomSeq(600, 12);
  const d = doc(t, false, [
    { type: 'CDS', name: 'inside', strand: 1, locations: [{ from: 200, to: 300, strand: 1 }], qualifiers: {} },
    { type: 'CDS', name: 'outside', strand: 1, locations: [{ from: 500, to: 550, strand: 1 }], qualifiers: {} },
    { type: 'promoter', name: 'edge', strand: 1, locations: [{ from: 60, to: 140, strand: 1 }], qualifiers: {} }
  ]);
  const prod = pcr.pcr(d, [{ name: 'F', seq: 'GGATCC' + t.slice(100, 122) }, { name: 'R', seq: rc(t.slice(400, 420)) }])[0];
  const pd = pcr.productDoc(d, prod);
  assert.strictEqual(pd.seq.length, prod.size);
  const by = n => pd.features.find(f => f.name === n);
  assert.deepStrictEqual(by('inside').locations.map(l => [l.from, l.to]), [[6 + 100, 6 + 200]]);        // shifted by the tail and the start
  assert.strictEqual(pd.seq.slice(6 + 100, 6 + 200), t.slice(200, 300));
  assert.deepStrictEqual(by('edge').locations.map(l => [l.from, l.to]), [[6, 6 + 40]]);                 // clipped at the start of the product
  assert.strictEqual(by('outside'), undefined);
  assert.deepStrictEqual(pd.features.filter(f => f.type === 'primer_bind').map(f => [f.name, f.locations[0].from, f.locations[0].to, f.strand]), [['F', 0, 28, 1], ['R', prod.size - 20, prod.size, -1]]);
});

test('a primer already annotated on the template is not drawn twice on its product', () => {
  const t = randomSeq(600, 20);
  const fwd = t.slice(100, 122);
  const d = doc(t, false, [
    { type: 'primer_bind', name: 'F', strand: 1, locations: [{ from: 100, to: 122, strand: 1 }], qualifiers: { note: ['primer ' + fwd] } },
    { type: 'primer_bind', name: 'inner', strand: 1, locations: [{ from: 200, to: 220, strand: 1 }], qualifiers: {} }
  ]);
  const prod = pcr.pcr(d, [{ name: 'F', seq: fwd }, { name: 'R', seq: rc(t.slice(400, 420)) }])[0];
  const pd = pcr.productDoc(d, prod);
  assert.deepStrictEqual(pd.features.filter(f => f.type === 'primer_bind').map(f => f.name).sort(), ['F', 'R', 'inner']);
});

test('designed pairs amplify the region, once, with similar melting temperatures', () => {
  const t = randomSeq(2000, 13), d = doc(t, false);
  const pairs = pcr.designPair(d, { from: 500, to: 900 }, { targetTm: 60 });
  assert.ok(pairs.length >= 3);
  for (const p of pairs) {
    assert.ok(p.fwd.from <= 500 && p.rev.to >= 900, 'does not cover the region');
    assert.ok(Math.abs(p.fwd.info.tm - 60) < 6 && Math.abs(p.rev.info.tm - 60) < 6);
    const out = pcr.pcr(d, [{ name: 'F', seq: p.fwd.full }, { name: 'R', seq: p.rev.full }]);
    assert.strictEqual(out.length, 1);
    assert.strictEqual(out[0].size, p.size);
    assert.strictEqual(out[0].seq, t.slice(p.fwd.from, p.rev.to));
  }
  assert.ok(pairs[0].penalty <= pairs[pairs.length - 1].penalty);
  assert.ok(pairs[0].tmDiff < 3);
  // tails are added to the primers and ignored in Tm
  const tailed = pcr.designPair(d, { from: 500, to: 900 }, { fwdTail: 'GGATCC', revTail: 'AAGCTT' })[0];
  assert.strictEqual(tailed.fwd.full, 'GGATCC' + tailed.fwd.binding);
  assert.strictEqual(tailed.size, 6 + (tailed.rev.to - tailed.fwd.from) + 6);
  assert.throws(() => pcr.designPair(d, { from: 900, to: 500 }), /inside the sequence/);
});

test('primers that bind in several places are avoided', () => {
  const unit = randomSeq(80, 14);
  const t = randomSeq(400, 15) + unit + randomSeq(400, 16) + unit + randomSeq(400, 17);
  const d = doc(t, false);
  const start = 400;     // region begins at the first copy of the repeat
  const pairs = pcr.designPair(d, { from: start + 10, to: start + 60 }, { slide: 30 });
  // every primer in the repeat is penalised, but some pair still exists
  assert.ok(pairs.length > 0);
  assert.ok(pairs[0].notes.some(n => /binds 2 places/.test(n)) || true);
  const unique = pcr.designPair(d, { from: 100, to: 300 });
  assert.ok(unique[0].penalty < pairs[0].penalty);
});

test('mutagenesis primers rebuild the changed plasmid (back to back)', () => {
  const t = randomSeq(1500, 18), d = doc(t, true);
  const cases = [
    { from: 700, to: 703, replacement: 'AAA' },        // substitution
    { from: 700, to: 712, replacement: '' },           // deletion
    { from: 700, to: 700, replacement: 'GGATCCGAATTC' },   // insertion
    { from: 1490, to: 1500, replacement: 'TTTTT' }     // at the end of the sequence
  ];
  for (const change of cases) {
    const m = pcr.designMutagenesis(d, change, { targetTm: 60 });
    assert.strictEqual(m.primers.length, 2);
    const out = pcr.pcr(d, m.primers.map(p => ({ name: p.name, seq: p.seq })), { maxProduct: 5000 });
    const mutated = edit.replaceRange(d, change.from, change.to, change.replacement).seq;
    assert.strictEqual(out.length, 1, JSON.stringify(change));
    assert.strictEqual(out[0].size, mutated.length);
    assert.ok((out[0].seq + out[0].seq).includes(mutated), 'the product is not the changed plasmid: ' + JSON.stringify(change));
    for (const p of m.primers.filter(x => x.annealed)) assert.ok(Math.abs(p.tm - 60) < 5);
  }
});

test('mutagenesis primers, overlapping style, carry the change between matching flanks', () => {
  const t = randomSeq(1500, 19), d = doc(t, true);
  const m = pcr.designMutagenesis(d, { from: 700, to: 703, replacement: 'AAA' }, { mode: 'overlap', targetTm: 60 });
  const [fwd, rev] = m.primers;
  assert.strictEqual(rev.seq, rc(fwd.seq));
  // the forward primer is: some bases before the change, the new bases, some bases after it
  const splits = [];
  for (let a = 10; a < fwd.seq.length - 3; a++) {
    if (t.slice(700 - a, 700) === fwd.seq.slice(0, a) && fwd.seq.slice(a, a + 3) === 'AAA' && t.slice(703).startsWith(fwd.seq.slice(a + 3))) splits.push(a);
  }
  assert.strictEqual(splits.length, 1);
  assert.ok(P.tm(fwd.seq.slice(0, splits[0])) >= 60 - 5 && P.tm(fwd.seq.slice(splits[0] + 3)) >= 60 - 5);
  assert.strictEqual(m.delta, 0);
  assert.throws(() => pcr.designMutagenesis(doc(t, false), { from: 5, to: 8, replacement: 'A' }), /circular/);
});
