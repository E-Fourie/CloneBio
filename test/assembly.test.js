const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');
const dig = require('../app/js/core/digest.js');
const A = require('../app/js/core/assembly.js');
const fmt = require('../app/js/core/formats.js');

function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
// random bases that contain none of the given enzymes' sites, so tests control exactly where cuts fall
function clean(n, seed, names) {
  const E = enz.enzymesNamed(names);
  for (let s = seed; ; s++) {
    const t = randomSeq(n, s);
    if (E.every(e => enz.findSites(t, true, e).length === 0)) return t;
  }
}
const doc = (name, seq, circular, features) => fmt.makeDoc({ name, seq, circular: !!circular, features: features || [] });
const rc = dna.reverseComplement;
const rotations = s => { const out = new Set(); for (let i = 0; i < s.length; i++) out.add(s.slice(i) + s.slice(0, i)); return out; };
const sameRing = (a, b) => a.length === b.length && (rotations(a).has(b) || rotations(a).has(rc(b)));

test('fragments with every kind of end: ends read back as built, strands pair, flipping twice changes nothing', () => {
  const ds = 'ACGTTGCAAGGCTTAC';
  const ends = [{ kind: 'blunt', seq: '' }, { kind: '5', seq: 'AATT' }, { kind: '3', seq: 'TGCA' }, { kind: '5', seq: 'GGAC' }, { kind: '3', seq: 'CT' }];
  for (const l of ends) for (const r of ends) {
    const f = A.fragmentWithEnds(ds, l, r);
    assert.deepStrictEqual(A.endInfo(f, 'left'), { kind: l.kind, seq: l.seq }, 'left ' + JSON.stringify([l, r]));
    assert.deepStrictEqual(A.endInfo(f, 'right'), { kind: r.kind, seq: r.seq }, 'right ' + JSON.stringify([l, r]));
    assert.ok(A.isPaired(f));
    const g = A.flip(f);
    assert.ok(A.isPaired(g));
    // the same physical overhang is now on the other side
    assert.deepStrictEqual(A.endInfo(g, 'left'), { kind: r.kind, seq: r.seq });
    assert.deepStrictEqual(A.endInfo(g, 'right'), { kind: l.kind, seq: l.seq });
    const back = A.flip(g);
    assert.deepStrictEqual([back.top, back.bot, back.topFrom, back.botFrom], [f.top, f.bot, f.topFrom, f.botFrom]);
  }
});

test('ends join only when they match: kind, then the reverse complement of the overhang', () => {
  const ds = 'GGCCATATGGCC';
  const e = (l, r) => A.fragmentWithEnds(ds, l, r);
  const blunt = { kind: 'blunt', seq: '' };
  assert.ok(A.canJoin(e(blunt, blunt), e(blunt, blunt)));
  assert.ok(A.canJoin(e(blunt, { kind: '5', seq: 'AATT' }), e({ kind: '5', seq: 'AATT' }, blunt)));          // EcoRI to EcoRI
  assert.ok(!A.canJoin(e(blunt, { kind: '5', seq: 'AATT' }), e({ kind: '5', seq: 'GATC' }, blunt)));          // EcoRI to BamHI
  assert.ok(A.canJoin(e(blunt, { kind: '5', seq: 'AACC' }), e({ kind: '5', seq: 'GGTT' }, blunt)));           // a non-palindromic pair
  assert.ok(!A.canJoin(e(blunt, { kind: '5', seq: 'AACC' }), e({ kind: '5', seq: 'AACC' }, blunt)));          // the same overhang twice does not pair
  assert.ok(A.canJoin(e(blunt, { kind: '3', seq: 'TGCA' }), e({ kind: '3', seq: 'TGCA' }, blunt)));           // PstI to PstI
  assert.ok(!A.canJoin(e(blunt, { kind: '5', seq: 'TGCA' }), e({ kind: '3', seq: 'TGCA' }, blunt)));          // a 5' overhang never pairs with a 3' one
  assert.ok(!A.canJoin(e(blunt, blunt), e({ kind: '5', seq: 'AATT' }, blunt)));
  // a joined pair is a proper duplex with the strands running through
  const j = A.join(e(blunt, { kind: '5', seq: 'AACC' }), e({ kind: '5', seq: 'GGTT' }, blunt));
  assert.ok(A.isPaired(j));
  assert.strictEqual(j.top, e(blunt, { kind: '5', seq: 'AACC' }).top + e({ kind: '5', seq: 'GGTT' }, blunt).top);
});

test('a digest keeps the real ends of each piece, and the pieces put back together are the original', () => {
  const t = clean(900, 1, ['EcoRI', 'HindIII', 'PstI']);
  const full = t.slice(0, 200) + 'GAATTC' + t.slice(200, 500) + 'AAGCTT' + t.slice(500, 650) + 'CTGCAG' + t.slice(650);
  const d = doc('p', full, true);
  const r = A.fragmentsFromDigest(d, ['EcoRI', 'HindIII', 'PstI']);
  assert.strictEqual(r.fragments.length, 3);
  const sizes = dig.digest(d, ['EcoRI', 'HindIII', 'PstI']).fragments.map(f => f.length).sort((a, b) => a - b);
  assert.deepStrictEqual(r.fragments.map(f => f.top.length).sort((a, b) => a - b), sizes);
  assert.strictEqual(r.fragments.reduce((s, f) => s + f.top.length, 0), full.length);
  for (const f of r.fragments) assert.ok(A.isPaired(f));
  const byLeft = Object.fromEntries(r.fragments.map(f => [f.origin.left && f.origin.left[0], f]));
  assert.deepStrictEqual(A.endInfo(byLeft.EcoRI, 'left'), { kind: '5', seq: 'AATT' });
  assert.deepStrictEqual(A.endInfo(byLeft.HindIII, 'left'), { kind: '5', seq: 'AGCT' });
  assert.strictEqual(A.endInfo(byLeft.PstI, 'left').kind, '3');
  // all three together make exactly one ring, and it is the plasmid we started with
  const rings = A.assembleCircular(r.fragments);
  assert.strictEqual(rings.length, 1);
  assert.ok(sameRing(rings[0].seq, full));
});

test('Type IIS cuts leave 4-base overhangs away from the site, and blunt cutters leave none', () => {
  const t = clean(400, 2, ['BsaI', 'EcoRV']);
  const part = t.slice(0, 100) + 'GGTCTC' + 'A' + 'CCAT' + t.slice(100, 300) + 'ATGG' + 'T' + 'GAGACC' + t.slice(300);
  const d = doc('part', part, false);
  const r = A.fragmentsFromDigest(d, ['BsaI']);
  assert.strictEqual(r.fragments.length, 3);
  const mid = r.fragments[1];
  assert.deepStrictEqual(A.endInfo(mid, 'left'), { kind: '5', seq: 'CCAT' });
  // the right-hand overhang belongs to the bottom strand, so it is read as the reverse complement of the top-strand bases ATGG
  assert.deepStrictEqual(A.endInfo(mid, 'right'), { kind: '5', seq: rc('ATGG') });
  assert.strictEqual(mid.top, 'CCAT' + t.slice(100, 300));
  const blunt = A.fragmentsFromDigest(doc('b', t.slice(0, 200) + 'GATATC' + t.slice(200), true), ['EcoRV']).fragments[0];
  assert.deepStrictEqual([A.endInfo(blunt, 'left').kind, A.endInfo(blunt, 'right').kind], ['blunt', 'blunt']);
});

test('cloning a fragment between EcoRI and BamHI: one product, exactly the expected sequence', () => {
  const L = clean(120, 3, ['EcoRI', 'BamHI']), R = clean(120, 4, ['EcoRI', 'BamHI']), stuffer = clean(60, 5, ['EcoRI', 'BamHI']);
  const X = clean(40, 6, ['EcoRI', 'BamHI']), payload = clean(150, 7, ['EcoRI', 'BamHI']), Y = clean(40, 8, ['EcoRI', 'BamHI']);
  const vector = doc('vec', L + 'GAATTC' + stuffer + 'GGATCC' + R, true);
  const insert = doc('ins', X + 'GAATTC' + payload + 'GGATCC' + Y, false);
  const vf = A.fragmentsFromDigest(vector, ['EcoRI', 'BamHI']).fragments, inf = A.fragmentsFromDigest(insert, ['EcoRI', 'BamHI']).fragments;
  const backbone = vf.find(f => f.top.length > 100), mid = inf.find(f => f.top.includes(payload));
  const products = A.assembleCircular([backbone, mid]);
  assert.strictEqual(products.length, 1);        // two different enzymes: only one orientation fits
  assert.strictEqual(products[0].seq, 'GATCC' + R + L + 'G' + 'AATTC' + payload + 'G');
  assert.ok((products[0].seq + products[0].seq).includes('GAATTC' + payload + 'GGATCC'));        // both sites are made again
  assert.strictEqual(products[0].seq.length, R.length + L.length + 6 + payload.length + 6);
});

test('with one enzyme the insert can go either way, and the empty vector can close on itself', () => {
  const L = clean(100, 9, ['EcoRI']), R = clean(100, 10, ['EcoRI']), payload = clean(120, 11, ['EcoRI']);
  const vector = doc('vec', L + 'GAATTC' + R, true);
  const insert = doc('ins', 'TTT' + 'GAATTC' + payload + 'GAATTC' + 'AAA', false);
  const vf = A.fragmentsFromDigest(vector, ['EcoRI']).fragments, inf = A.fragmentsFromDigest(insert, ['EcoRI']).fragments;
  const mid = inf.find(f => f.top.includes(payload));
  const both = A.assembleCircular([vf[0], mid]);
  assert.strictEqual(both.length, 2);
  assert.deepStrictEqual(both.map(p => p.order[1].flipped).sort(), [false, true]);
  const flipped = both.find(p => p.order[1].flipped), straight = both.find(p => !p.order[1].flipped);
  assert.ok(straight.seq.includes(payload) && flipped.seq.includes(rc(payload)));
  // the vector alone re-ligates: that is the usual problem with a single enzyme
  assert.strictEqual(A.assembleCircular([vf[0]]).length, 1);
});

test('a product carries its features, turned round and moved with the fragment they sit on', () => {
  const L = clean(100, 12, ['EcoRI']), R = clean(100, 13, ['EcoRI']), payload = clean(120, 14, ['EcoRI']);
  const vector = doc('vec', L + 'GAATTC' + R, true, [{ type: 'promoter', name: 'pV', strand: 1, locations: [{ from: 10, to: 40, strand: 1 }], qualifiers: {} }]);
  const insert = doc('ins', 'TTT' + 'GAATTC' + payload + 'GAATTC' + 'AAA', false, [{ type: 'CDS', name: 'gene', strand: 1, locations: [{ from: 12, to: 112, strand: 1 }], qualifiers: {} }]);
  const vf = A.fragmentsFromDigest(vector, ['EcoRI']).fragments[0], mid = A.fragmentsFromDigest(insert, ['EcoRI']).fragments.find(f => f.top.includes(payload));
  const [straight, flipped] = [A.assembleCircular([vf, mid]).find(p => !p.order[1].flipped), A.assembleCircular([vf, mid]).find(p => p.order[1].flipped)];
  const ds = A.buildDoc(straight, 'x'), df = A.buildDoc(flipped, 'y');
  const gene = d => d.features.find(f => f.name === 'gene');
  // the gene is 100 bases inside the insert; wherever it lands, those bases are the same bases as in the insert (or their reverse complement)
  assert.strictEqual(dna.sliceRange(ds.seq, gene(ds).locations[0]), insert.seq.slice(12, 112));
  assert.strictEqual(gene(ds).strand, 1);
  assert.strictEqual(rc(dna.sliceRange(df.seq, gene(df).locations[0])), insert.seq.slice(12, 112));
  assert.strictEqual(gene(df).strand, -1);
  // the vector's promoter is where the vector fragment put it
  const pv = ds.features.find(f => f.name === 'pV');
  assert.strictEqual(dna.sliceRange(ds.seq, pv.locations[0]), vector.seq.slice(10, 40));
  assert.strictEqual(ds.circular, true);
});
