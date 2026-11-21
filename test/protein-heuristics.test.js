// Wave 2 slice A, P5 and P6: protein features by simple rules. Each rule is checked on sequences worked by hand. These tests say that the rule does
// what its description says; none says that the rule is right about real proteins, and every result must say it is a heuristic.
const test = require('node:test');
const assert = require('node:assert');
const H = require('../app/js/core/protein-heuristics.js');
const D = require('../app/js/data/protein-constants.js');

const near = (a, b, tol) => assert.ok(Math.abs(a - b) <= (tol || 1e-9), 'got ' + a + ' expected ' + b);

test('every result is labelled HEURISTIC, cites its method, and marks its parameter status', () => {
  for (const r of [H.lowComplexity('ACDEFGHIKLMNPQRSTVWY'), H.coiledCoil('ACDEFGHIKLMNPQRSTVWYACDEFGHIKLMNPQRSTVWY'), H.disorder('ACDEFGHIKLMNPQRSTVWYACDEFGHIKLMNPQRSTVWYACDEFGHIKLMNPQRSTVWY'), H.modifications('NASA')]) {
    assert.strictEqual(r.label, 'HEURISTIC'); assert.ok(r.method.length > 40);
  }
  assert.strictEqual(H.coiledCoil('A').params.status, 'UNVERIFIED'); assert.strictEqual(H.disorder('A').params.status, 'UNVERIFIED');
  const lcp = H.lowComplexity('A').params; assert.strictEqual(lcp.status, 'verified'); assert.match(lcp.checkedOn, /^\d{4}-\d{2}-\d{2}$/); assert.ok(lcp.source);
  const ver = H.CATALOGUE.filter(m => m.status === 'verified').map(m => m.id).sort();
  assert.deepStrictEqual(ver, ['14-3-3', 'ck2', 'n-glyc', 'n-myr', 'pka', 'sumo']);   // PROSITE PS00006, PS00004, PS00001, PS00008, the Yaffe 1997 abstract and the Rodriguez 2001 paper
  for (const m of H.CATALOGUE) {
    assert.ok(['verified', 'UNVERIFIED'].includes(m.status)); assert.match(m.source, /\b(19|20)\d\d\b/, m.id + ' cites a year');
    if (m.status === 'verified') { assert.match(m.checkedOn || '', /^\d{4}-\d{2}-\d{2}$/, m.id + ' verified needs a date'); assert.match(m.checkedHow || '', /PROSITE|Europe PMC|full paper/, m.id + ' verified needs how'); }
    else assert.ok(m.note, m.id + ' unverified says why');
  }
});

test('low complexity: an alanine run has entropy 0 and is found; twelve different residues have log2(12) = 3.585 and are not', () => {
  const s = 'ACDEFGHIKLMN' + 'A'.repeat(14) + 'PQRSTVWYACDE';
  const r = H.lowComplexity(s);
  // the 14 alanines (positions 12 to 25) lie inside the region, which also takes in the mixed windows around them whose entropy is still 2.2 or less
  assert.strictEqual(r.regions.length, 1);
  assert.ok(r.regions[0].from <= 12 && r.regions[0].to >= 26, JSON.stringify(r.regions[0]));
  near(H.lowComplexity('ACDEFGHIKLMN').windows[0], Math.log2(12), 1e-12);
  assert.strictEqual(H.lowComplexity('ACDEFGHIKLMN').regions.length, 0);
  near(H.lowComplexity('A'.repeat(12)).windows[0], 0);
  // two letters in equal numbers is 1 bit, under the 2.2 trigger
  near(H.lowComplexity('AGAGAGAGAGAG').windows[0], 1, 1e-12);
  assert.strictEqual(H.lowComplexity('AGAGAGAGAGAG').regions.length, 1);
  // the trigger is adjustable: 3 bits flags a window of 8 different residues repeated? 12 residues with 8 kinds:
  assert.strictEqual(H.lowComplexity('ACDEFGHIACDE', { trigger: 3 }).regions.length, 1);
  assert.strictEqual(H.lowComplexity('short').regions.length, 0);
  assert.throws(() => H.lowComplexity('AAAA', { window: 2 }), /whole number of residues/);
});

test('low complexity: the exact merged region for a run, worked out', () => {
  // 20 residues of distinct kinds can not exist, so pad with a repeating 20-letter run: the first and last windows are mixed.
  const left = 'ACDEFGHIKLMNPQRSTVWY', run = 'Q'.repeat(15);
  const r = H.lowComplexity(left + run + left, { window: 12, trigger: 2.2 });
  // a window has entropy <= 2.2 once it holds at least 12 - k distinct others: windows of 12 with at most a few non-Q residues. The first window flagged
  // starts where the window holds at least 8 Q: entropy of 8 Q + 4 distinct = 1.5 + ... we check by brute force instead of by hand below.
  const brute = [];
  const s = left + run + left;
  for (let i = 0; i + 12 <= s.length; i++) { const c = {}; for (const ch of s.slice(i, i + 12)) c[ch] = (c[ch] || 0) + 1; let e = 0; for (const n of Object.values(c)) e -= (n / 12) * Math.log2(n / 12); if (e <= 2.2) brute.push([i, i + 12]); }
  assert.deepStrictEqual(r.regions.map(x => [x.from, x.to]), [[brute[0][0], brute[brute.length - 1][1]]]);
  // and by hand: 12 Q is 0 bits; 8 Q and 4 different others: 8/12 log2(12/8) x ... = 0.390 + 4 x (1/12) x log2 12 = 1.195 -> 1.585 + ... under 2.2
  const eight = 'QQQQQQQQ' + 'ACDE';
  const e = -(8 / 12) * Math.log2(8 / 12) - 4 * (1 / 12) * Math.log2(1 / 12);
  near(H.lowComplexity(eight).windows[0], e, 1e-12);
  assert.ok(e < 2.2);
});

test('coiled coil: a perfect heptad L at a and d, A elsewhere, scores 1 and is found; A alone, or L everywhere, scores low', () => {
  const heptad = 'LAALAAA';                              // positions a..g with L at a (0) and d (3)
  const perfect = heptad.repeat(5);                       // 35 residues
  const r = H.coiledCoil(perfect);
  near(Math.max(...r.scores), 1, 1e-12);
  assert.strictEqual(r.regions.length, 1); assert.strictEqual(r.regions[0].from, 0); assert.strictEqual(r.regions[0].to, 35);
  assert.strictEqual(r.regions[0].register, 0);
  // a shifted start reports the register that puts the L back at a and d: dropping 2 residues moves the pattern
  const shifted = H.coiledCoil(perfect.slice(2));
  near(Math.max(...shifted.scores), 1, 1e-12);
  assert.notStrictEqual(shifted.regions[0].register, 0);
  assert.strictEqual(H.coiledCoil('A'.repeat(40)).regions.length, 0);
  assert.strictEqual(H.coiledCoil('L'.repeat(40)).regions.length, 0, 'all hydrophobic is not a heptad: the score is 1 - 1 = 0');
  near(Math.max(...H.coiledCoil('L'.repeat(40)).scores), 0);
  assert.strictEqual(H.coiledCoil('LAALAAA').regions.length, 0, 'shorter than the window');
  assert.throws(() => H.coiledCoil('AAAA', { window: 5 }), /whole number of residues/);
});

test('disorder: a charged, polar stretch is on the unfolded side of the boundary; a hydrophobic one is not; arithmetic by hand', () => {
  // all K: Kyte-Doolittle -3.9 -> (-3.9 + 4.5) / 9 = 0.0667; net charge 1 per residue; boundary (1 + 1.151) / 2.785 = 0.7724; 0.0667 < 0.7724
  const k = H.disorder('K'.repeat(50)).whole;
  near(k.hydropathy, 0.6 / 9, 1e-12); near(k.charge, 1); near(k.boundary, 2.151 / 2.785, 1e-12); assert.strictEqual(k.disordered, true);
  // all I: (4.5 + 4.5) / 9 = 1; no charge; boundary 1.151 / 2.785 = 0.4133; 1 is above it
  const i = H.disorder('I'.repeat(50)).whole;
  near(i.hydropathy, 1); near(i.charge, 0); assert.strictEqual(i.disordered, false);
  assert.strictEqual(H.disorder('K'.repeat(100)).regions.length, 1);
  assert.deepStrictEqual([H.disorder('K'.repeat(100)).regions[0].from, H.disorder('K'.repeat(100)).regions[0].to], [0, 100]);
  assert.strictEqual(H.disorder('I'.repeat(100)).regions.length, 0);
  assert.ok(D.kd.K === -3.9 && D.kd.I === 4.5, 'the scale is the Kyte-Doolittle one already in the program');
  assert.deepStrictEqual(H.disorder('KKKK').regions, []);
  assert.throws(() => H.disorder('K', { window: 3 }), /whole number of residues/);
});

test('modification motifs: N-X-S/T finds NAS and NGT but not NPS; a match reports the site and says it proves nothing', () => {
  const r = H.modifications('MNASKNPSLNGTQ');
  const g = r.motifs.filter(m => m.id === 'n-glyc');
  assert.deepStrictEqual(g.map(m => [m.from, m.to, m.match, m.site]), [[1, 5, 'NASK', 1], [9, 13, 'NGTQ', 9]]);
  assert.deepStrictEqual(H.modifications('NGTP').motifs.filter(m => m.id === 'n-glyc'), []);   // PROSITE: no Pro after the S/T either
  assert.match(g[0].note, /does not show the site is modified/);
  assert.strictEqual(r.motifs.every(m => m.status === H.CATALOGUE.find(c => c.id === m.id).status), true);
  assert.strictEqual(g.every(m => m.status === 'verified'), true);
});

test('modification motifs: the other consensus patterns, one worked example each, and the N-terminal one only at the start', () => {
  const one = (seq, id) => H.modifications(seq).motifs.filter(m => m.id === id).map(m => [m.from, m.match, m.site]);
  assert.deepStrictEqual(one('AAAASAADAAA', 'ck2'), [[4, 'SAAD', 4]]);         // S-x-x-D
  assert.deepStrictEqual(one('GGRKASGG', 'pka'), [[2, 'RKAS', 5]]);            // R-K-x-S: the S is the site
  assert.deepStrictEqual(one('GRSASAPG', '14-3-3'), [[1, 'RSASAP', 4]]);        // R-S-x-S-x-P: the second S is the site
  assert.deepStrictEqual(one('GIKAEG', 'sumo'), [[1, 'IKAE', 2]]);              // hydrophobic-K-x-E: K is the site
  assert.deepStrictEqual(one('MGAAASA', 'n-myr'), [[1, 'GAAASA', 1]]);   // PROSITE G-{EDRKHPFYW}-x(2)-[STAGCN]-{P}, anywhere in the chain
  assert.deepStrictEqual(one('MGAAASP', 'n-myr'), []);
  assert.deepStrictEqual(one('MGEAASA', 'n-myr'), []);
  assert.deepStrictEqual(H.modifications('').motifs, []);
  assert.deepStrictEqual(H.modifications('N').motifs, []);
});

test('inputs are cleaned the same way for every rule: case, spaces and digits do not matter', () => {
  assert.deepStrictEqual(H.modifications('m n a s k').motifs.map(m => m.match), ['NASK']);
  assert.strictEqual(H.lowComplexity('aaaa aaaa aaaa 12').regions.length, 1);
});
