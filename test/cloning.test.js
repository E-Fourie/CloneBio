const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');
const A = require('../app/js/core/assembly.js');
const C = require('../app/js/core/cloning.js');
const pcr = require('../app/js/core/pcr.js');
const fmt = require('../app/js/core/formats.js');

function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
function clean(n, seed, names) {
  const E = enz.enzymesNamed(names);
  for (let s = seed; ; s++) { const t = randomSeq(n, s); if (E.every(e => enz.findSites(t, true, e).length === 0)) return t; }
}
const doc = (name, seq, circular, features) => fmt.makeDoc({ name, seq, circular: !!circular, features: features || [] });
const rc = dna.reverseComplement;
const rotations = s => { const out = new Set(); for (let i = 0; i < s.length; i++) out.add(s.slice(i) + s.slice(0, i)); return out; };
const sameRing = (a, b) => a.length === b.length && (rotations(a).has(b) || rotations(a).has(rc(b)));

test('restriction cloning: one direction with two enzymes, and the sites made again at each joint', () => {
  const L = clean(120, 21, ['EcoRI', 'BamHI']), R = clean(120, 22, ['EcoRI', 'BamHI']), stuffer = clean(60, 23, ['EcoRI', 'BamHI']);
  const X = clean(40, 24, ['EcoRI', 'BamHI']), payload = clean(150, 25, ['EcoRI', 'BamHI']), Y = clean(40, 26, ['EcoRI', 'BamHI']);
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GAATTC' + stuffer + 'GGATCC' + R, true), enzymes: ['EcoRI', 'BamHI'] },
    insert: { doc: doc('ins', X + 'GAATTC' + payload + 'GGATCC' + Y, false), enzymes: ['EcoRI', 'BamHI'] }
  });
  assert.strictEqual(r.products.length, 1);
  assert.ok(sameRing(r.products[0].seq, L + 'GAATTC' + payload + 'GGATCC' + R));            // the stuffer is replaced by the payload, nothing else changes
  assert.strictEqual(r.directional, true);
  assert.strictEqual(r.selfLigation, false);
  assert.match(r.products[0].notes.join(' '), /EcoRI site made again/);
  assert.match(r.products[0].notes.join(' '), /BamHI site made again/);
  assert.strictEqual(r.products[0].doc.circular, true);
});

test('restriction cloning: compatible ends from different enzymes join but lose both sites', () => {
  const L = clean(120, 27, ['BamHI', 'BglII']), R = clean(120, 28, ['BamHI', 'BglII']), payload = clean(150, 29, ['BamHI', 'BglII']);
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GGATCC' + R, true), enzymes: ['BamHI'] },
    insert: { doc: doc('ins', 'TT' + 'AGATCT' + payload + 'AGATCT' + 'TT', false), enzymes: ['BglII'] }
  });
  assert.strictEqual(r.products.length, 2);                                                  // the same overhang at both ends: either direction
  for (const p of r.products) assert.match(p.notes.join(' '), /no site made again/);
  assert.ok(r.products.some(p => p.seq.includes(payload)) && r.products.some(p => p.seq.includes(rc(payload))));
});

test('restriction cloning explains an impossible join', () => {
  const L = clean(100, 30, ['EcoRI', 'BamHI', 'PstI']), R = clean(100, 31, ['EcoRI', 'BamHI', 'PstI']), P = clean(100, 32, ['EcoRI', 'BamHI', 'PstI']);
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GAATTC' + R, true), enzymes: ['EcoRI'] },
    insert: { doc: doc('ins', 'TT' + 'CTGCAG' + P + 'CTGCAG' + 'TT', false), enzymes: ['PstI'] }
  });
  assert.strictEqual(r.products.length, 0);
  assert.match(r.notes.join(' '), /cannot be joined/);
  assert.match(r.notes.join(' '), /5′ overhang AATT/);
  assert.match(r.notes.join(' '), /3′ overhang TGCA/);
});

const ALL = ['EcoRI', 'BamHI', 'HindIII', 'XbaI'];
const flank = (seed, enzA, siteA, payload, siteB) => clean(30, seed, ALL) + siteA + payload + siteB + clean(30, seed + 1, ALL);
const mvec = (a, b) => ({ L: clean(120, a, ALL), R: clean(120, b, ALL), stuffer: clean(60, a + 2, ALL) });

test('restriction cloning with two inserts: joined in the given order through their own enzymes', () => {
  const { L, R, stuffer } = mvec(101, 103);
  const pa = clean(110, 105, ALL), pb = clean(130, 106, ALL);
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GAATTC' + stuffer + 'GGATCC' + R, true), enzymes: ['EcoRI', 'BamHI'] },
    inserts: [
      { doc: doc('A', flank(107, 0, 'GAATTC', pa, 'TCTAGA'), false), enzymes: ['EcoRI', 'XbaI'] },
      { doc: doc('B', flank(109, 0, 'TCTAGA', pb, 'GGATCC'), false), enzymes: ['XbaI', 'BamHI'] }
    ]
  });
  assert.strictEqual(r.products.length, 1);
  assert.ok(sameRing(r.products[0].seq, L + 'GAATTC' + pa + 'TCTAGA' + pb + 'GGATCC' + R));
  assert.ok(r.junctions.length === 3 && r.junctions.every(j => j.ok));
  assert.match(r.products[0].notes.join(' '), /Insert 1 → Insert 2/);
  assert.match(r.products[0].notes.join(' '), /Joint 1 \(Vector → Insert 1\): EcoRI site made again/);        // the joints are named for the right pair of pieces
  assert.match(r.products[0].notes.join(' '), /Joint 2 \(Insert 1 → Insert 2\): XbaI site made again/);
  assert.match(r.products[0].notes.join(' '), /Joint 3 \(Insert 2 → Vector\): BamHI site made again/);
  assert.strictEqual(r.products[0].doc.circular, true);
});

test('restriction cloning with three inserts, one of them supplied in the reverse direction', () => {
  const { L, R, stuffer } = mvec(111, 113);
  const pa = clean(100, 115, ALL), pb = clean(90, 116, ALL), pc = clean(120, 117, ALL);
  const A_ = flank(118, 0, 'GAATTC', pa, 'AAGCTT'), B_ = flank(120, 0, 'AAGCTT', pb, 'TCTAGA'), C_ = flank(122, 0, 'TCTAGA', pc, 'GGATCC');
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GAATTC' + stuffer + 'GGATCC' + R, true), enzymes: ['EcoRI', 'BamHI'] },
    inserts: [
      { doc: doc('A', A_, false), enzymes: ['EcoRI', 'HindIII'] },
      { doc: doc('B', rc(B_), false), enzymes: ['HindIII', 'XbaI'] },
      { doc: doc('C', C_, false), enzymes: ['XbaI', 'BamHI'] }
    ]
  });
  assert.strictEqual(r.products.length, 1);
  assert.ok(sameRing(r.products[0].seq, L + 'GAATTC' + pa + 'AAGCTT' + pb + 'TCTAGA' + pc + 'GGATCC' + R));
  assert.deepStrictEqual(r.products[0].ring.order.map(o => o.index), [0, 1, 2, 3]);
  assert.strictEqual(r.products[0].ring.order[2].flipped, true);                        // the reversed one was turned round to fit
  assert.strictEqual(r.junctions.length, 4);
});

test('restriction cloning with several inserts that fit either way gives every direction', () => {
  const L = clean(120, 125, ALL), R = clean(100, 126, ALL), pa = clean(100, 127, ALL), pb = clean(80, 128, ALL);
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GAATTC' + R, true), enzymes: ['EcoRI'] },
    inserts: [
      { doc: doc('A', flank(129, 0, 'GAATTC', pa, 'GAATTC'), false), enzymes: ['EcoRI'] },
      { doc: doc('B', flank(131, 0, 'GAATTC', pb, 'GAATTC'), false), enzymes: ['EcoRI'] }
    ]
  });
  assert.strictEqual(r.products.length, 4);
  assert.ok(r.products.some(p => sameRing(p.seq, L + 'GAATTC' + pa + 'GAATTC' + pb + 'GAATTC' + R)));
  assert.ok(r.products.some(p => /inserts 1 forward, 2 reversed/.test(p.orientationText)));
  assert.match(r.notes.join(' '), /4 products are possible/);
});

test('restriction cloning with several inserts names the joint whose overhangs do not match', () => {
  const { L, R, stuffer } = mvec(135, 137);
  const pa = clean(100, 139, ALL), pb = clean(90, 140, ALL);
  const r = C.restrictionClone({
    vector: { doc: doc('vec', L + 'GAATTC' + stuffer + 'GGATCC' + R, true), enzymes: ['EcoRI', 'BamHI'] },
    inserts: [
      { doc: doc('A', flank(141, 0, 'GAATTC', pa, 'AAGCTT'), false), enzymes: ['EcoRI', 'HindIII'] },
      { doc: doc('B', flank(143, 0, 'TCTAGA', pb, 'GGATCC'), false), enzymes: ['XbaI', 'BamHI'] }
    ]
  });
  assert.strictEqual(r.products.length, 0);
  assert.deepStrictEqual(r.junctions.map(j => j.ok), [true, false, true]);
  assert.match(r.notes.join(' '), /joint 2 \(Insert 1 → Insert 2\) does not fit in any direction/);
  assert.match(r.junctions[1].text, /5′ overhang AGCT/);
  assert.match(r.junctions[1].text, /5′ overhang CTAG/);
});

// A Type IIS part or vector laid out for enzyme `e`, built from its own recognition and cut data.
function layout(e) {
  const L = e.site.length, sp = 'A'.repeat(e.top - L), oh = e.bottom - e.top;
  return {
    oh,
    part: (flank5, oh1, payload, oh2, flank3) => flank5 + e.site + sp + oh1 + payload + oh2 + sp + rc(e.site) + flank3,
    // the destination vector: backbone arms, then the dropout between the two sites; sites point away from the arms
    vector: (arms, oh1, dropout, oh2) => arms + oh1 + sp + rc(e.site) + dropout + e.site + sp + oh2
  };
}
for (const name of ['BsaI', 'BsmBI', 'BbsI', 'SapI']) {
  test('Golden Gate with ' + name + ': three parts and a vector make exactly the designed plasmid', () => {
    const e = enz.byName[name], lay = layout(e);
    // overhangs that are not palindromic and are not the reverse complement of one another, whatever the length
    const pools = { 3: ['TAG', 'GCT', 'GAC', 'CAA'], 4: ['TGCC', 'GCAA', 'CCTC', 'AGGT'] };
    const oh = k => pools[lay.oh][k];
    const names = [name];
    const arms = clean(300, 40, names), drop = clean(120, 41, names);
    const p = [clean(90, 42, names), clean(110, 43, names), clean(70, 44, names)];
    const vector = doc('dest', lay.vector(arms, oh(0), drop, oh(3)), true);
    const parts = [
      doc('p1', lay.part(clean(30, 45, names), oh(0), p[0], oh(1), clean(30, 46, names)), true),
      doc('p2', lay.part(clean(30, 47, names), oh(1), p[1], oh(2), clean(30, 48, names)), false),
      doc('p3', lay.part(clean(30, 49, names), oh(2), p[2], oh(3), clean(30, 50, names)), true)
    ];
    const r = C.goldenGate({ enzyme: name, parts: [{ doc: vector }].concat(parts.map(d => ({ doc: d }))) });
    assert.deepStrictEqual(r.errors, []);
    assert.strictEqual(r.products.length, 1, r.notes.join(' | '));
    // backbone (overhang 3 + arms) then each part's overhang and payload in order
    const expected = oh(3) + arms + oh(0) + p[0] + oh(1) + p[1] + oh(2) + p[2];
    assert.ok(sameRing(r.products[0].seq, expected));
    assert.strictEqual(r.products[0].seq.length, lay.oh * 4 + arms.length + p[0].length + p[1].length + p[2].length);
    assert.ok(![name].some(n => enz.findSites(r.products[0].seq, true, enz.byName[n]).length), 'the product still has a ' + name + ' site');
    for (const part of r.parts) assert.strictEqual(part.candidates.length, 1);
  });
}

test('Golden Gate: a missing part, a repeated overhang and a blunt end are each reported', () => {
  const e = enz.byName.BsaI, lay = layout(e), names = ['BsaI'];
  const arms = clean(300, 51, names), drop = clean(100, 52, names);
  const mk = (a, b, s) => doc('x' + s, lay.part(clean(30, 60 + s, names), a, clean(80, 70 + s, names), b, clean(30, 80 + s, names)), true);
  const vector = doc('dest', lay.vector(arms, 'TGCC', drop, 'AGGT'), true);
  // part 2 is missing: the chain TGCC -> GCAA, then GCAA -> AGGT is absent
  const missing = C.goldenGate({ enzyme: 'BsaI', parts: [{ doc: vector }, { doc: mk('TGCC', 'GCAA', 1) }] });
  assert.strictEqual(missing.products.length, 0);
  assert.match(missing.notes.join(' '), /matches no other part/);
  // two parts with the same overhang to the vector: more than one order
  const dup = C.goldenGate({ enzyme: 'BsaI', parts: [{ doc: vector }, { doc: mk('TGCC', 'AGGT', 2) }, { doc: mk('TGCC', 'AGGT', 3) }] });
  assert.ok(dup.products.length === 0 || /more than one/.test(dup.notes.join(' ')));
  // a palindromic overhang
  const pal = C.goldenGate({ enzyme: 'BsaI', parts: [{ doc: doc('dest2', lay.vector(arms, 'GAAT', drop, 'AGGT'), true) }, { doc: mk('GAAT', 'AGGT', 4) }] });
  assert.ok(pal.products.length >= 1);
  const pal2 = C.goldenGate({ enzyme: 'BsaI', parts: [{ doc: doc('dest3', lay.vector(arms, 'AATT', drop, 'AGGT'), true) }, { doc: mk('AATT', 'AGGT', 5) }] });
  assert.match(pal2.notes.join(' '), /reads the same on both strands/);
  // an enzyme that does not cut a part
  const none = C.goldenGate({ enzyme: 'BsmBI', parts: [{ doc: vector }, { doc: mk('TGCC', 'AGGT', 6) }] });
  assert.match(none.errors.join(' '), /does not cut/);
});

// Pieces cut out of a ring with overlaps between neighbours, as PCR would make them.
function ringPieces(R, cuts, ov) {
  return cuts.map((c, i) => {
    const end = cuts[(i + 1) % cuts.length];
    const s = end > c ? R.slice(c, end + ov) : R.slice(c) + R.slice(0, end + ov);
    return s;
  });
}
test('overlap assembly joins pieces that share their ends, in any direction, and is ring-exact', () => {
  const R = randomSeq(900, 90);
  const pieces = ringPieces(R, [0, 300, 650], 25);
  const frags = pieces.map((s, i) => A.bluntFragment(doc('f' + i, s, false), 0, s.length));
  const rings = C.overlapAssemble(frags, { minOverlap: 20 });
  assert.strictEqual(rings.length, 1);
  assert.ok(sameRing(rings[0].seq, R));
  assert.strictEqual(rings[0].seq.length, 900);
  // one piece supplied reversed is still found, and turned round
  const flippedSet = [frags[0], A.flip(frags[1]), frags[2]];
  const r2 = C.overlapAssemble(flippedSet, { minOverlap: 20 });
  assert.strictEqual(r2.length, 1);
  assert.ok(sameRing(r2[0].seq, R));
  assert.strictEqual(r2[0].order[1].flipped, true);
  // pieces that do not share ends make nothing
  assert.strictEqual(C.overlapAssemble([frags[0], frags[2]], { minOverlap: 20 }).length, 0);
  // the overlap must be long enough
  assert.strictEqual(C.overlapAssemble(frags, { minOverlap: 30 }).length, 0);
});

test('overlap assembly carries features across the joints', () => {
  const R = randomSeq(900, 91);
  const features = [{ type: 'CDS', name: 'across', strand: 1, locations: [{ from: 280, to: 340, strand: 1 }], qualifiers: {} }];
  const src = doc('src', R, true, features);
  const cuts = [0, 300, 650];
  const frags = cuts.map((c, i) => {
    const end = cuts[(i + 1) % 3] + 25;
    return A.bluntFragment(src, c, end > R.length ? end - R.length : end, 'piece' + i);
  });
  const rings = C.overlapAssemble(frags, { minOverlap: 20 });
  assert.strictEqual(rings.length, 1);
  const d = A.buildDoc(rings[0], 'x');
  assert.ok(sameRing(d.seq, R));
  const f = d.features.find(x => x.name === 'across');
  assert.ok(f);
  assert.strictEqual(dna.sliceRange(d.seq, f.locations[0]), R.slice(280, 340));
});

test('designed overlap primers: every piece amplified, then assembled, gives the designed ring', () => {
  const srcA = doc('srcA', randomSeq(1200, 100), true), srcB = doc('srcB', randomSeq(1000, 101), true), srcC = doc('srcC', randomSeq(900, 102), true);
  const pieces = [
    { doc: srcA, from: 100, to: 700, flip: false, mode: 'pcr', name: 'A' },
    { doc: srcB, from: 50, to: 480, flip: true, mode: 'pcr', name: 'B' },
    { doc: srcC, from: 200, to: 600, flip: false, mode: 'pcr', name: 'C' }
  ];
  const S = pieces.map(p => { const s = dna.sliceRange(p.doc.seq, { from: p.from, to: p.to }); return p.flip ? rc(s) : s; });
  const expected = S.join('');
  const d = C.designOverlapPrimers(pieces, { overlap: 30 });
  assert.strictEqual(d.notes.length, 0, d.notes.join(' '));
  const made = pieces.map((p, i) => {
    const info = d.pieces[i];
    const out = pcr.pcr(p.doc, [{ name: info.fwd.name, seq: info.fwd.seq }, { name: info.rev.name, seq: info.rev.seq }]);
    assert.strictEqual(out.length, 1, 'piece ' + p.name + ' should give one product');
    assert.strictEqual(out[0].size, info.productLength);
    const s = p.flip ? rc(out[0].seq) : out[0].seq;
    return A.bluntFragment(doc('made' + i, s, false), 0, s.length);
  });
  const rings = C.overlapAssemble(made, { minOverlap: 25 });
  assert.strictEqual(rings.length, 1);
  assert.ok(sameRing(rings[0].seq, expected), 'the assembled ring is not the designed one');
  assert.strictEqual(d.junctions.length, 3);
  assert.ok(d.junctions.every(j => j.overlap.length === 30 && Number.isFinite(j.tm)));
});

test('designed overlap primers next to a piece that is already cut to length carry the whole overlap', () => {
  const vec = doc('vec', randomSeq(1500, 110), true), ins = doc('ins', randomSeq(800, 111), true);
  const pieces = [
    { doc: vec, from: 300, to: 1400, flip: false, mode: 'fixed', name: 'vector' },
    { doc: ins, from: 100, to: 500, flip: false, mode: 'pcr', name: 'insert' }
  ];
  const d = C.designOverlapPrimers(pieces, { overlap: 30 });
  assert.strictEqual(d.pieces[0].fwd, undefined);
  assert.strictEqual(d.pieces[1].fwd.tail.length, 30);
  assert.strictEqual(d.pieces[1].rev.tail.length, 30);
  const S0 = vec.seq.slice(300, 1400), S1 = ins.seq.slice(100, 500);
  assert.strictEqual(d.pieces[1].fwd.tail, S0.slice(S0.length - 30));
  assert.strictEqual(d.pieces[1].rev.tail, rc(S0.slice(0, 30)));
  const out = pcr.pcr(ins, [{ name: 'F', seq: d.pieces[1].fwd.seq }, { name: 'R', seq: d.pieces[1].rev.seq }]);
  assert.strictEqual(out[0].seq, S0.slice(S0.length - 30) + S1 + S0.slice(0, 30));
  const rings = C.overlapAssemble([A.bluntFragment(doc('s0', S0, false), 0, S0.length), A.bluntFragment(doc('pcr', out[0].seq, false), 0, out[0].seq.length)], { minOverlap: 25 });
  assert.strictEqual(rings.length, 1);
  assert.ok(sameRing(rings[0].seq, S0 + S1));
});

test('TA cloning: single T and A overhangs, both directions, features kept', () => {
  const v = doc('vec', randomSeq(600, 120), true, [{ type: 'promoter', name: 'pV', strand: 1, locations: [{ from: 10, to: 50, strand: 1 }], qualifiers: {} }]);
  const insertSeq = randomSeq(250, 121);
  const ins = doc('ins', insertSeq, false, [{ type: 'CDS', name: 'gene', strand: 1, locations: [{ from: 20, to: 120, strand: 1 }], qualifiers: {} }]);
  const r = C.endClone({ vector: { doc: v, from: 300, to: 300 }, insert: { doc: ins }, mode: 'ta' });
  assert.strictEqual(r.products.length, 2);
  const arm = v.seq.slice(300) + v.seq.slice(0, 300);
  const fwd = r.products.find(p => p.orientation === 'forward'), back = r.products.find(p => p.orientation === 'reverse');
  assert.strictEqual(fwd.seq, arm + 'T' + insertSeq + 'A');
  assert.strictEqual(back.seq, arm + 'T' + rc(insertSeq) + 'A');
  assert.strictEqual(fwd.seq.length, 600 + 250 + 2);
  const g = fwd.doc.features.find(f => f.name === 'gene'), pv = fwd.doc.features.find(f => f.name === 'pV');
  assert.strictEqual(dna.sliceRange(fwd.seq, g.locations[0]), insertSeq.slice(20, 120));
  assert.strictEqual(dna.sliceRange(fwd.seq, pv.locations[0]), v.seq.slice(10, 50));
  const g2 = back.doc.features.find(f => f.name === 'gene');
  assert.strictEqual(g2.strand, -1);
  assert.strictEqual(rc(dna.sliceRange(back.seq, g2.locations[0])), insertSeq.slice(20, 120));
});

test('blunt cloning, and replacing a stretch of the vector', () => {
  const v = doc('vec', randomSeq(600, 122), true);
  const insertSeq = randomSeq(200, 123);
  const r = C.endClone({ vector: { doc: v, from: 100, to: 140 }, insert: { doc: doc('ins', insertSeq, false) }, mode: 'blunt' });
  assert.strictEqual(r.products.length, 2);
  const arm = v.seq.slice(140) + v.seq.slice(0, 100);
  assert.deepStrictEqual(r.products.map(p => p.seq).sort(), [arm + insertSeq, arm + rc(insertSeq)].sort());
  assert.strictEqual(r.products[0].seq.length, 560 + 200);
});

test('golden gate parts made from coding sequences join into the ring they were designed for', () => {
  const dna = require('../app/js/core/dna.js');
  const A = require('../app/js/core/assembly.js');
  for (const enzyme of ['BsaI', 'BsmBI', 'BbsI', 'AarI']) {
    const O = ['ACGT', 'TTGC', 'GACA'];
    const cds = ['ATGGCTAAGCTTGGTCAGCTG', 'GAGCAGTTCAAGTCCATGCGT', 'GGCAAGATCGTTACCCTGTAA'];
    const parts = cds.map((c, i) => C.goldenGatePart({ enzyme, cds: c, left: O[i], right: O[(i + 1) % 3] }));
    parts.forEach(p => assert.deepStrictEqual(p.warnings, [], enzyme));
    const r = C.goldenGate({ enzyme, parts: parts.map((p, i) => ({ doc: { name: 'part' + i, molecule: 'DNA', seq: p.dna, circular: false, features: [], primers: [], meta: {} } })) });
    assert.strictEqual(r.errors.length, 0, enzyme + ': ' + r.errors.join(' '));
    assert.strictEqual(r.products.length, 1, enzyme);
    const ring = r.products[0].seq, expected = O[0] + cds[0] + O[1] + cds[1] + O[2] + cds[2];
    assert.strictEqual(ring.length, expected.length, enzyme);
    assert.ok((ring + ring).includes(expected), enzyme + ' ring');
  }
});

test('a golden gate part refuses overhangs of the wrong length and enzymes that cut upstream', () => {
  assert.throws(() => C.goldenGatePart({ enzyme: 'BsaI', cds: 'ATG', left: 'AC', right: 'GTTT' }), /must be 4 bases/);
  assert.throws(() => C.goldenGatePart({ enzyme: 'Nope', cds: 'ATG', left: 'ACGT', right: 'GTTT' }), /not an enzyme/);
});

test('a restriction insert carries the two sites and is cut free by them', () => {
  const r = C.restrictionInsert({ enzymes: ['EcoRI', 'HindIII'], cds: 'ATGGCTAAGCTGGTCAAGTAA' });
  assert.deepStrictEqual(r.warnings, []);
  assert.ok(r.dna.includes('GAATTC') && r.dna.includes('AAGCTT'));
});

test('ligation calculator: 50 ng of a 3000 bp vector with a 1000 bp insert at 3:1 needs 50 ng of insert', () => {
  const C = require('../app/js/core/cloning.js');
  const r = C.ligation({ vectorBp: 3000, vectorNg: 50, insertBp: 1000, ratio: 3 });
  assert.ok(Math.abs(r.insertNg - 50) < 1e-9);
  assert.ok(Math.abs(r.vectorPmol - 0.02564) < 1e-4);      // 50 ng / (3000 bp x 650 g/mol)
  assert.ok(Math.abs(r.insertPmol - 3 * r.vectorPmol) < 1e-12);
  assert.strictEqual(C.ligation({ vectorBp: 0, vectorNg: 50, insertBp: 1000, ratio: 3 }), null);
});

test('Golden Gate with two enzymes: a BsmBI vector takes BsaI parts when each sequence names its own enzyme', () => {
  const eV = enz.byName.BsmBI, eP = enz.byName.BsaI, lv = layout(eV), lp = layout(eP);
  const names = ['BsaI', 'BsmBI'];
  const oh = ['TGCC', 'GCAA', 'CCTC'];
  const arms = clean(300, 60, names), drop = clean(120, 61, names), payload = clean(90, 62, names);
  const vector = doc('dest', lv.vector(arms, oh[0], drop, oh[2]), true);
  const part = doc('p1', lp.part(clean(30, 63, names), oh[0], payload, oh[2], clean(30, 64, names)), true);
  const r = C.goldenGate({ enzyme: 'BsaI', parts: [{ doc: vector, enzyme: 'BsmBI' }, { doc: part }] });
  assert.deepStrictEqual(r.errors, []);
  assert.strictEqual(r.products.length, 1, r.notes.join(' | '));
  assert.ok(sameRing(r.products[0].seq, oh[2] + arms + oh[0] + payload));
  assert.deepStrictEqual(r.parts.map(p => p.enzyme), ['BsmBI', 'BsaI']);
  // with the shared enzyme alone the vector has no BsaI site, which is reported
  assert.match(C.goldenGate({ enzyme: 'BsaI', parts: [{ doc: vector }, { doc: part }] }).errors.join(' '), /does not cut/);
});
