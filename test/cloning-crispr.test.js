// Wave 2 spec 02, C15: CRISPR guide finder (rule-based), off-target counting in a given sequence, guide-cloning oligos.
const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/crispr.js');
const dna = require('../app/js/core/dna.js');
const DATA = require('../app/js/data/crispr-data.js');

const rc = dna.reverseComplement;
function rng(seed) { let a = seed; return () => { a = (a * 1103515245 + 12345) & 0x7fffffff; return a / 0x7fffffff; }; }
function randomSeq(n, seed) { const r = rng(seed); let s = ''; for (let i = 0; i < n; i++) s += 'ACGT'[Math.floor(r() * 4)]; return s; }
const G = 'ACGTACGATCGATTGCAGCT';       // 20 bases, GC 50%, no run, no poly-T

test('the PAM table is unverified, sourced, and may only be marked verified with a note of what it was checked against', () => {
  assert.ok(C.PAMS.length >= 8);
  const ids = new Set();
  for (const p of DATA.pams) {
    assert.ok(!ids.has(p.id)); ids.add(p.id);
    assert.ok(p.pam && /^[ACGTRYSWKMBDHVN]+$/.test(p.pam), p.id + ' PAM is IUPAC');
    assert.ok(p.source && /\d{4}/.test(p.source), p.id + ' has a citation with a year');
    assert.ok(p.side === 'after' || p.side === 'before');
    assert.ok(p.guideLength >= 17);
    if (p.verified) assert.ok(p.checkedAgainst && String(p.checkedAgainst).trim(), p.id + ' is verified without a note of what it was checked against');
    assert.strictEqual(p.verified, false, p.id + ' is marked verified: nobody has checked it');
  }
  for (const want of ['NGG', 'NG', 'NNGRRT', 'TTTV']) assert.ok(C.PAMS.some(p => p.pam === want), want + ' is in the table');
});

test('worked example: AAAA + guide + TGG + CCCC has one forward guide, its cut is 3 bases before the PAM, and the reverse complement gives the mirrored guide', () => {
  const seq = 'AAAA' + G + 'TGG' + 'CCCC';          // guide at 4 to 24, PAM at 24 to 27
  const f = C.findGuides(seq, { pam: 'spcas9' });
  assert.strictEqual(f.length, 1);
  assert.deepStrictEqual([f[0].strand, f[0].from, f[0].to, f[0].cut, f[0].protospacer, f[0].pam, f[0].pamFrom, f[0].pamTo], [1, 4, 24, 21, G, 'TGG', 24, 27]);
  const r = C.findGuides(rc(seq), { pam: 'spcas9' });
  assert.strictEqual(r.length, 1);
  const n = seq.length;
  assert.deepStrictEqual([r[0].strand, r[0].from, r[0].to, r[0].cut, r[0].protospacer, r[0].pam], [-1, n - 24, n - 4, n - 21, G, 'TGG']);
  assert.strictEqual(f[0].basis, 'heuristic');
  assert.match(f[0].basisText, /not a prediction of cutting and not a published model/);
});

test('every guide is a real protospacer: the guide plus its PAM reads off the right strand at the stated place, for both strands', () => {
  const seq = randomSeq(600, 3);
  for (const g of C.findGuides(seq, { pam: 'spcas9' })) {
    const top = seq.slice(g.from, g.to), pamTop = seq.slice(g.pamFrom, g.pamTo);
    if (g.strand === 1) { assert.strictEqual(top, g.protospacer); assert.strictEqual(pamTop, g.pam); }
    else { assert.strictEqual(rc(top), g.protospacer); assert.strictEqual(rc(pamTop), g.pam); }
    assert.match(g.pam, /^[ACGT]GG$/);
    assert.strictEqual(g.protospacer.length, 20);
    assert.ok(g.score >= 0 && g.score <= 100);
  }
  // count: forward NGG sites plus reverse
  const fwd = (seq.match(/(?=[ACGT]{20}[ACGT]GG)/g) || []).length;
  let n = 0; for (let i = 0; i + 23 <= seq.length; i++) if (/^[ACGT]GG$/.test(seq.slice(i + 20, i + 23))) n++;
  assert.ok(fwd >= 0);
  const rseq = rc(seq); let m = 0; for (let i = 0; i + 23 <= rseq.length; i++) if (/^[ACGT]GG$/.test(rseq.slice(i + 20, i + 23))) m++;
  assert.strictEqual(C.findGuides(seq, { pam: 'spcas9', max: 99999 }).length, n + m);
});

test('other PAMs: a 5-prime PAM (TTTV) comes before the guide, and NNGRRT needs R at both R positions', () => {
  const cas12 = 'CC' + 'TTTA' + G + 'AA';
  const f = C.findGuides(cas12, { pam: 'cas12a' }).filter(x => x.strand === 1);
  assert.strictEqual(f.length, 0, 'the guide is 23 long for this nuclease, so 20 bases do not fit');
  const g23 = G + 'CAT';
  const f2 = C.findGuides('CC' + 'TTTG' + g23 + 'AA', { pam: 'cas12a' }).filter(x => x.strand === 1);
  assert.strictEqual(f2.length, 1);
  assert.deepStrictEqual([f2[0].pam, f2[0].protospacer, f2[0].from, f2[0].to], ['TTTG', g23, 6, 29]);
  const g21 = G + 'C';
  assert.strictEqual(C.findGuides('A' + g21 + 'TTGAAT' + 'TT', { pam: 'sacas9' }).filter(x => x.strand === 1).length, 1, 'TTGAAT = NNGRRT with R = A, A');
  assert.strictEqual(C.findGuides('A' + g21 + 'TTGCAT' + 'TT', { pam: 'sacas9' }).filter(x => x.strand === 1).length, 0, 'TTGCAT has C where R is needed');
});

test('a region limits the guides, and a guide over the origin of a circular sequence is found', () => {
  const seq = randomSeq(300, 8);
  const all = C.findGuides(seq, { pam: 'spcas9', max: 9999 });
  const some = C.findGuides(seq, { pam: 'spcas9', region: { from: 50, to: 150 }, max: 9999 });
  assert.ok(some.length > 0 && some.length < all.length);
  for (const g of some) assert.ok(g.from >= 50 && g.to <= 150);
  // a protospacer split over the origin: last 5 bases of the guide first... build the ring
  const ring = G.slice(5) + 'TGG' + 'ACACACAC'.repeat(3) + G.slice(0, 5);   // guide = G.slice(0,5) wraps to the start of the ring
  const found = C.findGuides(ring, { pam: 'spcas9', circular: true }).filter(g => g.protospacer === G);
  assert.strictEqual(found.length, 1);
  assert.ok(found[0].from > found[0].to, 'the range wraps over the origin');
});

test('heuristic score: every deduction is listed, poly-T and extreme GC cost points, and a clean guide scores 100', () => {
  const spec = C.pamOf('spcas9');
  const clean = C.score(G, spec);
  assert.strictEqual(clean.score, 100);
  assert.deepStrictEqual(clean.reasons, []);
  const polyT = C.score('ACGTTTTCGATCGATGCATC', spec);
  assert.ok(polyT.flags.includes('poly-T'));
  assert.strictEqual(polyT.score, 100 - 30 - 0, 'only the poly-T rule fires on this guide (GC 40%)');
  assert.ok(polyT.reasons.some(x => /U6/.test(x)));
  const gcRich = C.score('GCGCGCCGGCGCGGCCGCGC', spec);
  assert.ok(gcRich.score < 80 && gcRich.reasons.some(x => /GC is 100%/.test(x)));
  // GC 35% (7 of 20): (40 - 35) * 0.8 = 4 points off, nothing else fires
  const low = C.score('ATGACATAGCATGATCAGAT', spec);
  assert.strictEqual(low.score, 96);
  assert.ok(low.reasons.length === 1 && /GC is 35%, under 40%/.test(low.reasons[0]));
  assert.deepStrictEqual(C.score(G, spec), clean, 'the same answer twice');
});

test('worked example: off-targets count a planted site with one mismatch, ignore one with four at the limit of three, skip the target itself, and say it is not a genome search', () => {
  const target = 'AAAA' + G + 'TGG' + 'CCCC';
  const one = G.slice(0, 5) + (G[5] === 'A' ? 'C' : 'A') + G.slice(6);
  const four = G.split('').map((c, i) => (i < 4 ? (c === 'A' ? 'C' : 'A') : c)).join('');
  const hay = 'GGGGGG' + target + 'TTTTTT' + one + 'AGG' + 'TTTTTT' + four + 'CGG' + 'TTTTTT';
  const r = C.offTargets(G, 'spcas9', hay, { maxMismatch: 3, exclude: { from: 10, to: 30, strand: 1 } });
  assert.deepStrictEqual(r.counts, [0, 1, 0, 0], 'the target is excluded, the one-mismatch site counts, the four-mismatch site does not');
  assert.strictEqual(r.sites.length, 1);
  assert.deepStrictEqual([r.sites[0].mismatches, r.sites[0].positions, r.sites[0].seedMismatches], [1, [6], 0]);
  const more = C.offTargets(G, 'spcas9', hay, { maxMismatch: 4, exclude: { from: 10, to: 30, strand: 1 } });
  assert.deepStrictEqual(more.counts, [0, 1, 0, 0, 1]);
  const withTarget = C.offTargets(G, 'spcas9', hay, { maxMismatch: 0 });
  assert.deepStrictEqual(withTarget.counts, [1]);
  assert.match(r.scope, /not a genome/);
  assert.match(r.scope, /no bulges/);
  assert.ok(r.notes.some(n => /not a genome/.test(n)));
  assert.deepStrictEqual(C.offTargets(G, 'spcas9', hay, { maxMismatch: 3, exclude: { from: 10, to: 30, strand: 1 } }), r, 'the same answer twice');
});

test('off-targets are found on the other strand, and a seed mismatch is counted as one', () => {
  const near = G.slice(0, 19) + (G[19] === 'A' ? 'C' : 'A');            // mismatch at the base next to the PAM
  const hay = 'TTTTTT' + rc(near + 'AGG') + 'TTTTTT';
  const r = C.offTargets(G, 'spcas9', hay, { maxMismatch: 2 });
  assert.deepStrictEqual(r.counts, [0, 1, 0]);
  assert.strictEqual(r.sites[0].strand, -1);
  assert.strictEqual(r.sites[0].seedMismatches, 1);
  assert.deepStrictEqual(r.sites[0].positions, [20]);
  const n = C.offTargets(G, 'spcas9', 'ACGT'.repeat(3), {});
  assert.strictEqual(n.total, 0);
});

test('worked example: oligos for a guide starting with A are CACCG + guide and AAAC + reverse complement + C', () => {
  const o = C.cloningOligos(G);
  assert.strictEqual(o.top, 'CACCG' + G);
  assert.strictEqual(o.bottom, 'AAAC' + rc(G) + 'C');
  assert.strictEqual(o.extraG, true);
  assert.ok(o.notes.some(n => /added at the 5′ end/.test(n)));
  const g = 'G' + G.slice(1);
  const o2 = C.cloningOligos(g);
  assert.strictEqual(o2.top, 'CACC' + g);
  assert.strictEqual(o2.bottom, 'AAAC' + rc(g));
  assert.strictEqual(o2.extraG, false);
  assert.strictEqual(C.cloningOligos(G, { overhang: 'plain-cacc' }).top, 'CACC' + G);
  assert.strictEqual(C.cloningOligos(G, { overhang: 'u6-cacc', extraG: 'always' }).top, 'CACCG' + G);
  const c = C.cloningOligos(G, { overhang: 'custom', top: 'TTGG', bottom: 'AACC' });
  assert.deepStrictEqual([c.top, c.bottom], ['TTGG' + G, 'AACC' + rc(G)]);
  assert.throws(() => C.cloningOligos(G, { overhang: 'custom', top: 'TT-G', bottom: 'AACC' }));
  assert.throws(() => C.cloningOligos('ACG'));
});

test('property: annealing the two oligos gives a duplex whose strands match and whose overhangs are the stated ones; a guide that makes a cloning-enzyme site is flagged', () => {
  const r = rng(11);
  for (let t = 0; t < 40; t++) {
    let g = ''; for (let i = 0; i < 20; i++) g += 'ACGT'[Math.floor(r() * 4)];
    const o = C.cloningOligos(g, { name: 'x' });
    const insertTop = o.top.slice(o.overhangs.top.length), insertBot = o.bottom.slice(o.overhangs.bottom.length);
    assert.strictEqual(insertTop, rc(insertBot), 'the insert parts pair with each other');
    assert.ok(insertTop.endsWith(g));
    assert.deepStrictEqual(C.cloningOligos(g, { name: 'x' }), o);
  }
  const withSite = C.cloningOligos('ACGTGAAGACGTAGCTAGCA');          // GAAGAC is a BbsI site
  assert.ok(withSite.notes.some(n => /BbsI site/.test(n)));
  assert.ok(C.cloningOligos('ACGTTTTTCGTAGCTAGCA').notes.some(n => /four or more T/.test(n)));
});
