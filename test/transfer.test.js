const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const T = require('../app/js/core/transfer.js');
const fmt = require('../app/js/core/formats.js');

function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
const feat = (id, type, name, strand, from, to, extra) => Object.assign({ id, type, name, strand, locations: [{ from, to, strand }], qualifiers: {}, color: '#a9d6f5' }, extra || {});
const noStops = seq => { let s = seq; for (let i = 0; i + 3 <= s.length; i += 3) if (/^(TAA|TAG|TGA)$/.test(s.slice(i, i + 3))) s = s.slice(0, i) + 'GCT' + s.slice(i + 3); return s; };

// 400 bases with a gene (an open frame of 120 codons after a start codon), a promoter before it and a terminator after it
const gene = 'ATG' + noStops(randomSeq(357, 2)) + 'TAA';       // 363 bases: 121 codons, the last a stop
const flankL = randomSeq(150, 3), flankR = randomSeq(150, 4);
const seq = flankL + gene + flankR;
const source = () => fmt.makeDoc({ name: 'src', seq, circular: false, features: [feat(1, 'promoter', 'prom', 1, 20, 120), feat(2, 'CDS', 'orf', 1, 150, 150 + gene.length, { qualifiers: { translation: ['MXX'] } }), feat(3, 'terminator', 'term', 1, 520, 600), feat(4, 'rep_origin', 'ori', -1, 600, 660)] });
const target = s => fmt.makeDoc({ name: 'tgt', seq: s, circular: false, features: [] });
const by = (r, name) => r.features.find(e => e.source.name === name);

test('an identical sequence carries everything across unchanged, at the same places', () => {
  const r = T.transfer(source(), target(seq));
  assert.strictEqual(r.orientation, 'forward');
  assert.deepStrictEqual(r.counts, { identical: 4, mutated: 0, truncated: 0, lost: 0 });
  assert.strictEqual(r.weak, false);
  const cds = by(r, 'orf').target;
  assert.deepStrictEqual(cds.locations, [{ from: 150, to: 150 + gene.length, strand: 1 }]);
  assert.deepStrictEqual(cds.qualifiers.translation, ['MXX'], 'a translation that still holds is kept');
  assert.match(cds.qualifiers.note[0], /Carried from src by alignment: carried across unchanged/);
  assert.strictEqual(cds.id, 0);
});

test('annotations follow the bases when the target has extra bases in front', () => {
  const r = T.transfer(source(), target('GATTACAGATTACA' + seq));
  assert.strictEqual(r.counts.identical, 4);
  assert.deepStrictEqual(by(r, 'prom').target.locations, [{ from: 34, to: 134, strand: 1 }]);
});

test('a cut-short annotation is flagged as truncated, with the bases missing at each end counted in its own direction', () => {
  // the target starts 40 bases into the promoter, and ends 25 bases into the origin (which reads on the reverse strand)
  const r = T.transfer(source(), target(seq.slice(60, 635)));
  const p = by(r, 'prom'), o = by(r, 'ori');
  assert.strictEqual(p.status, 'truncated');
  assert.deepStrictEqual([p.missing5, p.missing3], [40, 0]);
  assert.ok(Math.abs(p.coverage - 0.6) < 1e-9);
  assert.deepStrictEqual(p.target.locations, [{ from: 0, to: 60, strand: 1 }]);
  assert.strictEqual(o.status, 'truncated');
  assert.deepStrictEqual([o.missing5, o.missing3], [25, 0], 'the reverse-strand annotation lost its 5-prime end, which is its high end');
  assert.strictEqual(by(r, 'orf').status, 'identical');
  assert.match(p.target.qualifiers.note.join(' '), /cut short/);
  assert.strictEqual(r.counts.truncated, 2);
});

test('an annotation entirely outside the target is lost, and nothing is made for it', () => {
  const r = T.transfer(source(), target(seq.slice(130, 540)));
  const o = by(r, 'ori'), p = by(r, 'prom');
  assert.strictEqual(o.status, 'lost');
  assert.strictEqual(o.target, null);
  assert.strictEqual(p.status, 'lost');
  assert.ok(T.featuresToAdd(r).length === 2, 'only the two that arrived');
});

test('a substitution in a coding annotation is reported, with what it does to the protein', () => {
  // change the 40th codon to a stop
  const at = 150 + 39 * 3;
  const t = seq.slice(0, at) + 'TAA' + seq.slice(at + 3);
  const r = T.transfer(source(), target(t));
  const c = by(r, 'orf');
  assert.strictEqual(c.status, 'mutated');
  assert.ok(c.mismatches >= 1 && c.mismatches <= 3);
  assert.ok(c.substitutions.every(s => s.sourcePos >= at + 1 && s.sourcePos <= at + 3));
  assert.deepStrictEqual(c.protein.internalStops, [40]);
  assert.strictEqual(c.protein.frameOk, true);
  assert.strictEqual(c.protein.startKept, true);
  assert.ok(c.notes.some(n => /stops early, at codon 40/.test(n)));
  assert.ok(!('translation' in c.target.qualifiers), 'a translation that no longer holds is dropped');
  assert.strictEqual(by(r, 'prom').status, 'identical');
});

test('a deletion that is not a multiple of three breaks the frame and is called mutated', () => {
  const at = 150 + 30;
  const t = seq.slice(0, at) + seq.slice(at + 2);
  const r = T.transfer(source(), target(t));
  const c = by(r, 'orf');
  assert.strictEqual(c.status, 'mutated');
  assert.strictEqual(c.deletedBases, 2);
  assert.strictEqual(c.protein.frameOk, false);
  assert.ok(c.notes.some(n => /reading frame is broken/.test(n)));
  assert.strictEqual(c.target.locations[0].to - c.target.locations[0].from, gene.length - 2);
  // a deletion of three keeps the frame
  const r3 = T.transfer(source(), target(seq.slice(0, at) + seq.slice(at + 3)));
  assert.strictEqual(by(r3, 'orf').protein.frameOk, true);
  assert.strictEqual(by(r3, 'orf').deletedBases, 3);
});

test('a target that is the reverse complement gets the annotations on the other strand, at the mirrored places', () => {
  const r = T.transfer(source(), target(dna.reverseComplement(seq)));
  assert.strictEqual(r.orientation, 'reverse');
  assert.strictEqual(r.counts.identical, 4);
  const cds = by(r, 'orf').target, n = seq.length;
  assert.strictEqual(cds.strand, -1);
  assert.deepStrictEqual(cds.locations, [{ from: n - 150 - gene.length, to: n - 150, strand: -1 }]);
  assert.strictEqual(by(r, 'ori').target.strand, 1, 'a reverse-strand annotation comes out on the forward strand');
});

test('very different sequences are marked weak, mismatched kinds and empty input are refused, and the inputs are never changed', () => {
  const s = source(), before = JSON.stringify(s), t = target(randomSeq(300, 99));
  const r = T.transfer(s, t);
  assert.strictEqual(r.weak, true);
  assert.strictEqual(JSON.stringify(s), before);
  assert.throws(() => T.transfer(s, fmt.makeDoc({ name: 'p', molecule: 'protein', seq: 'MKT', circular: false, features: [] })), /two nucleic acid/);
  assert.throws(() => T.transfer(s, target('')), /at least one letter/);
});

test('an annotation over the origin of a circular source is carried in two pieces, and a site between bases is lost with a reason', () => {
  const circ = fmt.makeDoc({ name: 'c', seq, circular: true, features: [feat(1, 'gene', 'wrap', 1, seq.length - 20, 30), feat(2, 'misc_feature', 'site', 0, 100, 100, { locations: [{ from: 100, to: 100, strand: 0, site: true }] })] });
  const r = T.transfer(circ, target(seq));
  const w = by(r, 'wrap');
  assert.ok(['identical', 'truncated'].includes(w.status));
  assert.ok(w.target.locations.length === 2);
  const s = by(r, 'site');
  assert.strictEqual(s.status, 'lost');
  assert.match(s.notes[0], /between bases/);
});
