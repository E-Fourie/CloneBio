// Property catalogue P1 to P5, P8 to P11, P14, P17, P18 (Wave 0 spec 03, section 9). Seeds and reproduction: see test/lib/property.js.
const assert = require('node:assert');
const { property } = require('../lib/property.js');
const P = require('../lib/prng.js');
const dna = require('../../app/js/core/dna.js');
const enz = require('../../app/js/core/enzymes.js');
const dig = require('../../app/js/core/digest.js');
const align = require('../../app/js/core/align.js');
const primers = require('../../app/js/core/primers.js');
const layout = require('../../app/js/core/layout.js');
const gel = require('../../app/js/core/gel.js');

const F = 'test/property/sequence.test.js';
const sorted = a => a.slice().sort((x, y) => x - y);
const SMALL = ['EcoRI', 'BamHI', 'HindIII', 'PstI', 'SalI', 'XbaI', 'KpnI', 'SacI', 'EcoRV', 'SmaI'];
const PAL = SMALL.filter(n => enz.isPalindrome(enz.byName[n]));
const lengths = (doc, names) => dig.digest(doc, names).fragments.map(f => f.length);

property('P1 reverse complement twice is the identity for every IUPAC string', { file: F, iterations: 500, gen: r => P.dnaString(r, 0, 200, P.IUPAC), check: s => assert.strictEqual(dna.reverseComplement(dna.reverseComplement(s)), s) });

property('P2 translation has floor(len/3) residues', { file: F, iterations: 300, gen: r => P.dnaString(r, 0, 300), check: s => assert.strictEqual(dna.translate(s).length, Math.floor(s.length / 3)) });

const plasmidAndEnzymes = r => ({ seq: P.dnaString(r, 300, 2500), circular: r() < 0.6, names: P.subset(r, SMALL, P.int(r, 1, 5)), k: r() });
property('P3 digest fragments add up to the sequence, with the right count', {
  file: F, iterations: 100, gen: plasmidAndEnzymes, shrink: () => [],
  check: x => {
    const doc = { seq: x.seq, circular: x.circular, features: [] };
    const r = dig.digest(doc, x.names), n = r.cuts.length;
    assert.strictEqual(r.fragments.reduce((t, f) => t + f.length, 0), x.seq.length, 'lengths sum');
    if (x.circular) assert.strictEqual(r.fragments.length, n === 0 ? 1 : n, 'circular: n cuts give n fragments');
    else assert.strictEqual(r.fragments.length, n + 1, 'linear: n cuts give n+1 fragments');
  },
});
property('P4 a rotated circular sequence gives the same fragment lengths', {
  file: F, iterations: 100, gen: plasmidAndEnzymes, shrink: () => [],
  check: x => {
    const k = Math.floor(x.k * x.seq.length), rot = x.seq.slice(k) + x.seq.slice(0, k);
    assert.deepStrictEqual(sorted(lengths({ seq: rot, circular: true, features: [] }, x.names)), sorted(lengths({ seq: x.seq, circular: true, features: [] }, x.names)));
  },
});
property('P5 the reverse complement gives the same fragment lengths (palindromic enzyme)', {
  file: F, iterations: 100, gen: r => ({ seq: P.dnaString(r, 300, 2500), circular: r() < 0.6, names: [P.pick(r, PAL)] }), shrink: () => [],
  check: x => assert.deepStrictEqual(sorted(lengths({ seq: dna.reverseComplement(x.seq), circular: x.circular, features: [] }, x.names)), sorted(lengths({ seq: x.seq, circular: x.circular, features: [] }, x.names))),
});

property('P8 global alignment score is symmetric', {
  file: F, iterations: 200, gen: r => { const a = P.dnaString(r, 1, 80); return [a, r() < 0.5 ? P.mutate(r, a, 0.2) || 'A' : P.dnaString(r, 1, 80)]; }, shrink: () => [],
  check: ([a, b]) => assert.strictEqual(align.pairwise(a, b, { mode: 'global' }).score, align.pairwise(b, a, { mode: 'global' }).score),
});
property('P9 removing the gaps from either row gives the input back', {
  file: F, iterations: 200, gen: r => { const a = P.dnaString(r, 1, 120); return [a, P.mutate(r, a, 0.15) || 'A']; }, shrink: () => [],
  check: ([a, b]) => { const x = align.pairwise(a, b, { mode: 'global' }); assert.strictEqual(x.a.replace(/-/g, ''), a); assert.strictEqual(x.b.replace(/-/g, ''), b); },
});
property('P10 the banded and exact aligners agree on the score when the true alignment lies in the band', {
  file: F, iterations: 6, gen: r => { const a = P.dnaString(r, 2000, 2200); return [a, P.mutate(r, a, 0.02)]; }, shrink: () => [],
  check: ([a, b]) => { const fast = align.pairwise(a, b, { mode: 'global' }), exact = align.pairwise(a, b, { mode: 'global', band: false }); assert.ok(fast.score <= exact.score + 1e-9, 'banded never beats exact'); assert.ok(exact.score - fast.score < 1e-9, 'banded ' + fast.score + ' exact ' + exact.score); },
});
property('P11 self alignment has identity 1 and the diagonal score', {
  file: F, iterations: 100, gen: r => P.dnaString(r, 1, 150),
  check: s => { const x = align.pairwise(s, s, { mode: 'global' }); assert.strictEqual(x.identity, 1); assert.strictEqual(x.score, 5 * s.length); },
});

const ext = r => { const n = P.int(r, 12, 40); return { s: P.dnaString(r, n), tail: P.pick(r, ['G', 'C']) }; };
property('P14 extending a primer with G or C at the 3-prime end does not lower its Tm (fixed salt)', {
  file: F, iterations: 300, gen: ext, shrink: () => [],
  check: x => { const a = primers.tm(x.s), b = primers.tm(x.s + x.tail); assert.ok(b >= a - 1e-9, x.s + ' ' + a.toFixed(2) + ' -> ' + b.toFixed(2)); },
  todo: 'NOT a defect: inherent to the published nearest-neighbour model (SantaLucia 1998). It only happens when the old last base is A or T: the new G or C replaces a terminal A.T penalty (+2.3 kcal/mol, +4.1 cal/K/mol) with the smaller G.C one and adds a stack (AG, TG, AC or TC). Tm is a ratio, total enthalpy over total entropy, so a piece whose own ratio (about 75 C for that swap) is below the primer Tm (77 to 92 C for these 20 to 39-mers) lowers it. test/thermo-extension.test.js pins this and checks the property holds when the last base is G or C.',
});

property('P17 items sharing a lane never overlap, and lanes are at most the greatest depth plus one', {
  file: F, iterations: 300, shrink: () => [],
  gen: r => Array.from({ length: P.int(r, 1, 30) }, () => { const from = P.int(r, 0, 900); return { from, to: from + P.int(r, 1, 120) }; }),
  check: iv => {
    const items = iv.map(x => ({ parts: [{ from: x.from, to: x.to }] }));
    const lanes = layout.assignLanes(items, 1000);
    for (let i = 0; i < iv.length; i++) for (let j = i + 1; j < iv.length; j++) if (lanes[i] === lanes[j]) assert.ok(iv[i].to <= iv[j].from || iv[j].to <= iv[i].from, 'overlap in lane ' + lanes[i]);
    let depth = 0; for (let p = 0; p < 1000; p++) depth = Math.max(depth, iv.filter(x => x.from <= p && p < x.to).length);
    assert.ok(Math.max(...lanes) + 1 <= depth + 1, 'lanes ' + (Math.max(...lanes) + 1) + ' depth ' + depth);
  },
});

property('P18 a larger fragment never runs further than a smaller one', {
  file: F, iterations: 200, shrink: () => [],
  gen: r => ({ a: P.int(r, 50, 20000), b: P.int(r, 50, 20000), pct: P.pick(r, [0.7, 1, 1.5, 2, 3]) }),
  check: x => { const lo = Math.min(x.a, x.b), hi = Math.max(x.a, x.b); assert.ok(gel.migration(hi, x.pct) <= gel.migration(lo, x.pct) + 1e-12); },
});
