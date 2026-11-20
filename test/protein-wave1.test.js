// Wave 1 spec 05, protein items P1 (extinction and concentration), P2 (charge curve and pI range), P3 (indices, wheel, moment),
// P15 (gel size with modifications). Worked examples are in the comments, with the arithmetic done by hand.
const test = require('node:test');
const assert = require('node:assert');
const K = require('../app/js/core/protein-calc.js');
const H = require('../app/js/core/protein-charge.js');
const G = require('../app/js/core/gelmw.js');
const P = require('../app/js/core/protein.js');
const D = require('../app/js/data/protein-constants.js');
const SETS = require('../app/js/data/pka-sets.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' got ' + a + ' expected ' + b);

const HBB = 'MVHLTPEEKSAVTALWGKVNVDEVGGEALGRLLVVYPWTQRFFESFGDLSTPDAVMGNPKVKAHGKKVLGAFSDGLAHLDNLKGTFATLSELHCDKLHVDPENFRLLGNVLVCVLAHHFGKEFTPPVQAAYQKVVAGVANALAHKYH';

// ── P1 ──
test('P1 extinction: one Trp, one Tyr, two Cys: 5500 + 1490 = 6990 free, 6990 + 125 = 7115 with the cystine; method cited', () => {
  const e = K.extinction('AWYCCA', { disulfides: 'none' });
  assert.deepStrictEqual([e.W, e.Y, e.C], [1, 1, 2]);
  assert.strictEqual(e.reduced, 6990); assert.strictEqual(e.oxidised, 7115); assert.strictEqual(e.epsilon, 6990);
  assert.strictEqual(K.extinction('AWYCCA', { disulfides: 'all' }).epsilon, 7115);
  assert.strictEqual(K.extinction('AWYCCA', { disulfides: 1 }).cystines, 1);
  assert.match(e.source, /Pace.*1995.*Protein Sci 4:2411/);
  assert.match(e.source, /Gill.*1989/);
});

test('P1 more disulfides than Cys pairs are capped and said so; no Trp or Tyr is warned about', () => {
  const e = K.extinction('AWYCCCA', { disulfides: 5 });
  assert.strictEqual(e.cystines, 1);
  assert.ok(e.notes.some(n => /at most 1 disulfide/.test(n)));
  assert.ok(K.extinction('AAAAC').notes.some(n => /no Trp or Tyr/.test(n)));
});

test('P1 concentration: A280 0.7115 in a 1 cm cell with e 7115 is 1.0e-4 M; mg/mL is that times the mass; dilution and baseline apply', () => {
  const e = K.extinction('AWYCCA', { disulfides: 'all' });
  const c = K.concentration({ absorbance: 0.7115, extinction: e.epsilon, pathLength: 1, mass: e.mass });
  near(c.molar, 1e-4, 1e-12);
  near(c.mgPerMl, 1e-4 * e.mass, 1e-9);
  near(K.concentration({ absorbance: 0.7115, extinction: 7115, pathLength: 0.5 }).molar, 2e-4, 1e-12, 'half the path, twice the concentration');
  near(K.concentration({ absorbance: 0.7215, baseline: 0.01, extinction: 7115, dilution: 10 }).molar, 1e-3, 1e-12);
  near(K.absorbanceFor({ molar: 1e-4, extinction: 7115 }), 0.7115, 1e-12);
  near(e.abs01, 7115 / e.mass, 1e-9, 'A280 of 1 mg/mL is e / mass');
  assert.ok(Number.isNaN(K.concentration({ absorbance: 1, extinction: 0 }).molar));
});

test('P1 the new extinction agrees with the figure the Protein pane already shows', () => {
  const old = P.extinction(HBB), e = K.extinction(HBB, { disulfides: 'all' });
  assert.strictEqual(e.reduced, old.reduced); assert.strictEqual(e.oxidised, old.oxidised);
  assert.strictEqual(e.reduced, 2 * 5500 + 3 * 1490);   // beta-globin has 2 Trp and 3 Tyr
});

// ── P2 ──
test('P2 pK sets: each has a source; one marked verified needs a check date; unverified ones say so; the verified set equals the program’s own table', () => {
  assert.ok(SETS.length >= 3);
  assert.ok(SETS.some(s => s.status === 'verified'));
  assert.deepStrictEqual(SETS.map(s => s.id), ['bjellqvist', 'iep-table', 'grimsley'], 'the two sets that could not be checked were removed');
  for (const s of SETS) {
    assert.ok(s.source && s.source.length > 20, s.id + ' needs a source');
    assert.ok(['verified', 'UNVERIFIED'].includes(s.status), s.id + ' status');
    if (s.status === 'verified') assert.match(s.checkedOn || '', /^\d{4}-\d{2}-\d{2}$/, s.id + ' is marked verified without a check date');
    else assert.strictEqual(s.checkedOn, null, s.id + ' is unverified and must not carry a check date');
    for (const k of ['K', 'R', 'H', 'D', 'E', 'C', 'Y']) assert.ok(Number.isFinite(s.side[k]), s.id + ' ' + k);
  }
  const ex = SETS.find(s => s.id === 'bjellqvist');
  assert.strictEqual(ex.nterm, D.posPK.Nterm); assert.strictEqual(ex.cterm, D.negPK.Cterm);
  for (const k of ['K', 'R', 'H']) assert.strictEqual(ex.side[k], D.posPK[k]);
  for (const k of ['D', 'E', 'C', 'Y']) assert.strictEqual(ex.side[k], D.negPK[k]);
  assert.deepStrictEqual(ex.ntermByResidue, D.nterm); assert.deepStrictEqual(ex.ctermByResidue, D.cterm);
});

test('P2 the audit rule itself: a set marked verified with no source or no date is caught', () => {
  const audit = s => (s.status !== 'verified') || (!!s.source && /^\d{4}-\d{2}-\d{2}$/.test(s.checkedOn || ''));
  assert.strictEqual(audit({ status: 'verified', source: '', checkedOn: '2026-01-01' }), false);
  assert.strictEqual(audit({ status: 'verified', source: 'a paper', checkedOn: null }), false);
  assert.strictEqual(audit({ status: 'verified', source: 'a paper', checkedOn: '2026-01-01' }), true);
  assert.ok(SETS.every(audit));
  const shown = H.sets();
  assert.ok(shown.every(s => s.status && s.source), 'the interface gets the status and source of every set');
});

test('P2 pI of Gly-Gly with N-end pK 8 and C-end pK 4 is 6, the mean of the two (hand check: equal and opposite fractions at pH 6)', () => {
  const set = { nterm: 8, cterm: 4, side: { K: 10, R: 12, H: 6, D: 4, E: 4.5, C: 9, Y: 10 } };
  near(H.isoelectricPoint('GG', set), 6, 1e-6);
  near(H.charge('GG', 6, set), 0, 1e-9);
  near(H.charge('GG', 8, set), 0.5 - 1 / (1 + Math.pow(10, 4 - 8)), 1e-9, 'at the N-end pK the amino group is half charged');
});

test('P2 the verified set gives the same pI as the program’s existing calculation, and the curve falls with pH', () => {
  near(H.isoelectricPoint(HBB, 'bjellqvist'), P.isoelectricPoint(HBB), 1e-3);
  const c = H.curve(HBB, { step: 0.5 });
  assert.strictEqual(c.pH[0], 0); assert.strictEqual(c.pH[c.pH.length - 1], 14);
  for (const s of c.series) { for (let i = 1; i < s.charge.length; i++) assert.ok(s.charge[i] <= s.charge[i - 1] + 1e-12, s.id + ' not falling'); assert.ok(s.charge[0] > 0 && s.charge[s.charge.length - 1] < 0); }
  assert.strictEqual(c.series.length, SETS.length);
});

test('P2 the pI range spans the sets, carries each set’s status, and a disulfide removes the Cys charge', () => {
  const r = H.piRange(HBB);
  assert.strictEqual(r.perSet.length, SETS.length);
  assert.ok(r.min <= r.max && Math.abs(r.spread - (r.max - r.min)) < 1e-12);
  assert.ok(r.perSet.every(x => x.status === 'verified' || x.status === 'UNVERIFIED'));
  assert.strictEqual(r.verified.n, r.perSet.filter(x => x.status === 'verified').length); assert.ok(r.verified.min <= r.verified.max);
  assert.ok(r.min > 5 && r.max < 9, 'beta-globin is near neutral: ' + r.min + ' to ' + r.max);
  // two Cys: with the pair in a disulfide the Cys term is gone, so the charge at high pH is less negative
  assert.ok(H.charge('ACCA', 12, 'bjellqvist', { disulfides: 1 }) > H.charge('ACCA', 12, 'bjellqvist'));
  assert.ok(Number.isNaN(H.isoelectricPoint('', 'bjellqvist')));
});

// ── P3 ──
test('P3 hydrophobic moment: two Ile 100 degrees apart (KD 4.5) give 4.5 x 2 cos 50 = 5.785; 180 degrees apart cancel; one residue is its own value', () => {
  near(K.moment('II', { angle: 100 }).mu, 4.5 * 2 * Math.cos(50 * Math.PI / 180), 1e-9);
  near(K.moment('II', { angle: 100 }).mu, 5.7851, 1e-4);
  near(K.moment('II', { angle: 180 }).mu, 0, 1e-9);
  near(K.moment('I').mu, 4.5, 1e-12);
  near(K.moment('II', { angle: 100 }).direction, 50, 1e-9, 'the moment points half way between the two residues');
  assert.match(K.moment('II').source, /Eisenberg.*1982/);
});

test('P3 helical wheel: residue i sits at i x 100 degrees, wrapped, radius 1, first at the top', () => {
  const w = K.wheel('AAAAAA');
  assert.deepStrictEqual(w.map(x => x.angle), [0, 100, 200, 300, 40, 140]);
  near(w[0].x, 0, 1e-12); near(w[0].y, 1, 1e-12);
  near(w[1].x, Math.sin(100 * Math.PI / 180), 1e-12);
  near(K.wheel('AA', { angle: 160 })[1].angle, 160, 0);
  assert.strictEqual(K.wheel('AG')[1].h, D.kd.G);
});

test('P3 the Eisenberg scale is verified with a source and date, and the Kyte-Doolittle scale is the program’s own table', () => {
  assert.strictEqual(K.SCALES.eisenberg.status, 'verified'); assert.match(K.SCALES.eisenberg.checkedOn, /^\d{4}-\d{2}-\d{2}$/); assert.match(K.SCALES.eisenberg.source, /ProtScale/);
  assert.strictEqual(K.SCALES.kd.values, D.kd);
  assert.strictEqual(K.moment('II', { scale: 'eisenberg' }).scaleStatus, 'verified');
  assert.strictEqual(K.momentScan('IIIIIIIIIIIIII', { window: 11 }).length, 4);
});

test('P3 indices: aliphatic index of AVIL is 100 x (0.25 + 2.9 x 0.25 + 3.9 x 0.5) = 292.5; instability verdict uses 40; sources named', () => {
  const x = K.indices('AVIL');
  near(x.aliphatic.value, 292.5, 1e-9);
  assert.strictEqual(K.indices('A').instability.verdict, 'too short');
  assert.ok(['predicted stable', 'predicted unstable'].includes(K.indices(HBB).instability.verdict));
  assert.match(x.instability.source, /Guruprasad.*1990/); assert.match(x.aliphatic.source, /Ikai.*1980/); assert.match(x.gravy.source, /Kyte.*1982/);
});

// ── P15 ──
test('P15 calibration: markers 100 kDa at 0.2 and 10 kDa at 0.8 give log10 size = 2.3333 - 1.6667 x mobility, so 0.5 is 31.6 kDa', () => {
  const cal = G.calibrate([{ kDa: 100, rf: 0.2 }, { kDa: 10, rf: 0.8 }]);
  near(cal.b, -1 / 0.6, 1e-9); near(cal.a, 2 + 0.2 / 0.6, 1e-9); near(cal.r2, 1, 1e-12);
  near(G.sizeAt(cal, 0.5), Math.pow(10, 1.5), 1e-9);
  near(G.rfOf(cal, 100), 0.2, 1e-12);
  assert.throws(() => G.calibrate([{ kDa: 10, rf: 0.5 }]), /Two marker/);
});

test('P15 mass with modifications: a phospho site adds 79.966 to the mass; the sequon N-X-S/T (X not Pro) is found and widens the range', () => {
  const plain = G.estimate('AANASAAGGSAAK');
  assert.deepStrictEqual(plain.glycoSites, [3]);
  assert.strictEqual(plain.range.high - plain.range.low, 2500);
  assert.strictEqual(G.estimate('AANPSAAGGSAAK').glycoSites.length, 0, 'Asn-Pro-Ser is not a sequon');
  const ph = G.estimate('AAAGGSAAK', { mods: [{ id: 'phospho', count: 1 }] });
  near(ph.withMods - ph.theoretical, 79.96633 + 0 + (1.00794 - 1.00782503207) + 30.973762 - 30.97376163 + 3 * (15.9994 - 15.99491461956) - 3 * 0 , 0.1);
  assert.ok(ph.flags.some(f => f.id === 'phospho'));
  assert.ok(G.estimate('AAAGGSAAK', { mods: [{ id: 'phospho', count: 3 }] }).warnings.some(w => /eligible/.test(w)));
});

test('P15 flags: acidic runs slower, a membrane-like stretch runs faster, glycosylation smears, unreduced Cys, very small; each flag gives its rule', () => {
  const acid = G.estimate('DEDEDEDEDEAAAAKAAAAK'.repeat(2));
  assert.ok(acid.flags.some(f => f.id === 'acidic' && f.direction === 'slower' && /Guan/.test(f.basis)));
  const tm = G.estimate('AAAAKAAAA' + 'LLLLLLLLLLLLLLLLLLLLLL' + 'KKAAAA');
  assert.ok(tm.flags.some(f => f.id === 'membrane' && f.direction === 'faster'));
  const gl = G.estimate('AANASAAGGSAAK'.repeat(2));
  assert.ok(gl.flags.some(f => f.id === 'glyco' && f.direction === 'smear'));
  assert.ok(G.estimate('AACAACAA', { reduced: false }).flags.some(f => f.id === 'disulfide'));
  assert.ok(!G.estimate('AACAACAA', { reduced: true }).flags.some(f => f.id === 'disulfide'));
  assert.ok(G.estimate('AAGGSAAK').flags.some(f => f.id === 'small'));
  assert.deepStrictEqual(G.estimate(HBB).flags.map(f => f.id).filter(id => id === 'acidic' || id === 'membrane'), [], 'beta-globin is not flagged as anomalous');
  assert.ok(G.thresholds.acidic > 0);
});
