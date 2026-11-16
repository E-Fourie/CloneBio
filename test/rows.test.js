const test = require('node:test');
const assert = require('node:assert');
const rows = require('../app/js/core/rows.js');
const dna = require('../app/js/core/dna.js');
const fmt = require('../app/js/core/formats.js');

function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
const feat = (id, type, name, strand, locs, extra) => Object.assign({ id, type, name, strand, locations: locs.map(l => Object.assign({ strand }, l)), qualifiers: {}, color: '#a9d6f5' }, extra || {});
const mk = (seq, features, circular) => fmt.makeDoc({ name: 'r', seq, circular: !!circular, features });

test('bases per line is whatever the person asks for, within limits', () => {
  assert.strictEqual(rows.clampPerRow(80), 80);
  assert.strictEqual(rows.clampPerRow('37'), 37);
  assert.strictEqual(rows.clampPerRow(3), rows.MIN_PER_ROW);
  assert.strictEqual(rows.clampPerRow(99999), rows.MAX_PER_ROW);
  assert.strictEqual(rows.clampPerRow('x'), rows.DEFAULT_PER_ROW);
  assert.strictEqual(rows.clampPerRow(60.6), 61);
});

test('rows cover every base once, in order, with the last row short', () => {
  const seq = randomSeq(1234, 5), m = rows.buildModel(mk(seq, []), { perRow: 100 });
  assert.strictEqual(m.rowCount, 13);
  let text = '';
  for (let i = 0; i < m.rowCount; i++) { const r = m.row(i); assert.strictEqual(r.from, i * 100); text += r.seq; }
  assert.strictEqual(text, seq);
  assert.strictEqual(m.row(12).seq.length, 34);
  assert.throws(() => m.row(13), RangeError);
  assert.strictEqual(rows.buildModel(mk('', []), {}).rowCount, 0);
});

test('an annotation is cut at the row ends, keeps its lane, and says where it really starts and ends', () => {
  const d = mk(randomSeq(300, 7), [feat(1, 'gene', 'g1', 1, [{ from: 50, to: 170 }]), feat(2, 'promoter', 'p', 1, [{ from: 60, to: 80 }]), feat(3, 'misc_feature', 'far', -1, [{ from: 250, to: 260 }])]);
  const m = rows.buildModel(d, { perRow: 100 });
  const r0 = m.row(0), r1 = m.row(1), r2 = m.row(2);
  const g0 = r0.features.find(f => f.id === 1), g1 = r1.features.find(f => f.id === 1);
  assert.deepStrictEqual([g0.c0, g0.c1, g0.startsHere, g0.endsHere], [50, 100, true, false]);
  assert.deepStrictEqual([g1.c0, g1.c1, g1.startsHere, g1.endsHere], [0, 70, false, true]);
  assert.strictEqual(g0.lane, g1.lane, 'the same lane on every row');
  const p = r0.features.find(f => f.id === 2);
  assert.notStrictEqual(p.lane, g0.lane, 'overlapping annotations are in different lanes');
  assert.strictEqual(r1.features.some(f => f.id === 3), false);
  assert.deepStrictEqual(r2.features.map(f => [f.id, f.c0, f.c1, f.strand]), [[3, 50, 60, -1]]);
  assert.strictEqual(r0.featureLanes, 2);
  assert.strictEqual(r2.featureLanes, 1);
});

test('an annotation over the origin of a circular sequence appears at both ends', () => {
  const d = mk(randomSeq(200, 9), [feat(1, 'gene', 'wrap', 1, [{ from: 180, to: 20 }])], true);
  const m = rows.buildModel(d, { perRow: 50 });
  assert.deepStrictEqual(m.row(0).features.map(f => [f.c0, f.c1]), [[0, 20]]);
  assert.deepStrictEqual(m.row(3).features.map(f => [f.c0, f.c1]), [[30, 50]]);
});

test('amino acids sit under the middle base of each codon, in the right frame and direction', () => {
  const cds = 'ATGGCCAAATTTGGGTAA';                          // M A K F G *
  const seq = 'CCCCC' + cds + 'CCCCC';
  const fwd = mk(seq, [feat(1, 'CDS', 'c', 1, [{ from: 5, to: 5 + cds.length }])]);
  const c = rows.codonsOf(fwd, fwd.features[0]);
  assert.strictEqual(c.map(x => x.aa).join(''), 'MAKFG*');
  assert.deepStrictEqual(c.map(x => x.pos), [6, 9, 12, 15, 18, 21]);
  const m = rows.buildModel(fwd, { perRow: 10 });
  const all = [];
  for (let i = 0; i < m.rowCount; i++) for (const t of m.row(i).translations) for (const k of t.codons) all.push([i * 10 + k.col, k.aa]);
  assert.deepStrictEqual(all, [[6, 'M'], [9, 'A'], [12, 'K'], [15, 'F'], [18, 'G'], [21, '*']]);
  // the same gene on the other strand reads backwards from its far end
  const rev = mk(dna.reverseComplement(cds).padStart(cds.length + 5, 'C').padEnd(cds.length + 10, 'C'), [feat(1, 'CDS', 'c', -1, [{ from: 5, to: 5 + cds.length }])]);
  assert.strictEqual(rows.codonsOf(rev, rev.features[0]).map(x => x.aa).join(''), 'MAKFG*');
  // codon_start 2 drops the first base
  const cs = mk('A' + cds, [feat(1, 'CDS', 'c', 1, [{ from: 0, to: cds.length + 1 }], { qualifiers: { codon_start: ['2'] } })]);
  assert.strictEqual(rows.codonsOf(cs, cs.features[0]).map(x => x.aa).join(''), 'MAKFG*');
  // switching translations off removes the lanes
  assert.strictEqual(rows.buildModel(fwd, { perRow: 10, translations: false }).translationLanes, 0);
});

test('a joined coding annotation keeps its frame across the gap', () => {
  const seq = 'ATGGC' + 'TTTTT' + 'CAAATTTTAA';              // exon 1 ATGGC, exon 2 CAAATTTTAA: ATG GCC AAA TTT TAA
  const d = mk(seq, [feat(1, 'CDS', 'j', 1, [{ from: 0, to: 5 }, { from: 10, to: 20 }])]);
  assert.strictEqual(rows.codonsOf(d, d.features[0]).map(x => x.aa).join(''), 'MAKF*');
});

test('only the rows in view are asked for: the window follows the scroll position, and row heights follow the lanes', () => {
  const d = mk(randomSeq(60000, 3), [feat(1, 'gene', 'big', 1, [{ from: 100, to: 59000 }])]);
  const m = rows.buildModel(d, { perRow: 60, translations: false });
  const h = rows.heights(m, { base: 20, featureLane: 10, gap: 10, comp: 0, transLane: 0 });
  assert.strictEqual(h.tops.length, m.rowCount + 1);
  assert.strictEqual(h.tops[0], 0);
  assert.strictEqual(h.tops[1], 20 + 10, 'a row with no annotation is base + gap');
  assert.strictEqual(h.tops[2] - h.tops[1], 20 + 10 + 10, 'a row with one lane is base + lane + gap');
  const w = rows.windowRows(h.tops, 20000, 600, 2);
  assert.ok(w.first <= w.last && w.last - w.first < 40, 'a few dozen rows, not a thousand');
  assert.ok(h.tops[w.first] <= 20000 && h.tops[w.last + 1] >= 20600);
  assert.deepStrictEqual(rows.windowRows(h.tops, 0, 100, 0).first, 0);
  assert.strictEqual(rows.windowRows(h.tops, 1e12, 100, 0).last, m.rowCount - 1);
  assert.deepStrictEqual(rows.windowRows(new Float64Array(1), 0, 100), { first: 0, last: -1 });
});

test('a very long sequence is cut into rows without building them all', () => {
  const d = mk(randomSeq(2000000, 11), []);
  const m = rows.buildModel(d, { perRow: 100 });
  const mid = m.row(10000);
  assert.strictEqual(mid.seq.length, 100);
  assert.strictEqual(m.rowCount, 20000);
});

test('printing groups whole rows into pages', () => {
  const d = mk(randomSeq(5000, 4), [feat(1, 'gene', 'g', 1, [{ from: 0, to: 5000 }])]);
  const m = rows.buildModel(d, { perRow: 50, translations: false });
  const sizes = { base: 20, featureLane: 10, gap: 10, comp: 0, transLane: 0 };
  const pages = rows.pages(m, sizes, 400);
  assert.ok(pages.length > 1);
  assert.strictEqual(pages[0].first, 0);
  assert.strictEqual(pages[pages.length - 1].last, m.rowCount - 1);
  pages.forEach((p, i) => { if (i) assert.strictEqual(p.first, pages[i - 1].last + 1); });
  for (const p of pages) assert.ok((p.last - p.first + 1) * 40 <= 400 + 1e-9);
  assert.deepStrictEqual(rows.pages(rows.buildModel(mk('', []), {}), sizes, 400), []);
});
