// Golden values, properties, conditions schema 2, presets, labels and annealing advice (spec 04, 9.2, 9.3, 9.5).
// The nearest-neighbour table itself is still marked VERIFY in thermo.js: these values were derived by hand from it.
const test = require('node:test');
const assert = require('node:assert');
const thermo = require('../app/js/core/thermo.js');

const REF = thermo.applyChange(null, { preset: 'reference-1M' });     // 1 M Na+, no Mg, 1000 nM, C/4 form
const rc = s => require('../app/js/core/dna.js').reverseComplement(s);
const G = 'GTAAAACGACGGCCAGT';

test('golden values: hand-derivable oligos at 1 M Na+', () => {
  const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, msg + ': ' + a + ' vs ' + b);
  const a = thermo.tm('CGTTGA', REF);
  near(a.energies.dH, -41.2, 1e-9, 'CGTTGA dH'); near(a.energies.dS, -115.4, 1e-9, 'CGTTGA dS');
  near(a.energies.dG37, -5.41, 0.01, 'CGTTGA dG37'); near(a.tm, 9.80, 0.05, 'CGTTGA Tm');
  const b = thermo.tm('CGCGAATTCGCG', REF);                                    // self-complementary: symmetry term, C_T not C_T/4
  near(b.energies.dG37, -16.28, 0.01, 'palindrome dG37'); near(b.tm, 62.78, 0.05, 'palindrome Tm');
  near(thermo.tm(G, REF).tm, 68.62, 0.05, '17-mer 1 M');
  near(thermo.tm(G, { mono: 50, mg: 0, dntp: 0, conc: 250, saltModel: 'sl98-vonahsen' }).tm, 51.67, 0.05, '17-mer 50 mM mono (SantaLucia salt correction)');
  const c = thermo.tm('ACGTCAGTCAGGCTAGCTAC', REF);
  near(c.tm, 72.57, 0.05, '20-mer 1 M'); near(c.energies.dG37, -25.44, 0.01, '20-mer dG37');
  near(thermo.tm(G, { saltModel: 'sl98-vonahsen' }).tm, 58.00, 0.01, 'default conditions, SantaLucia with von Ahsen');
  near(thermo.tm(G).tm, 56.86, 0.01, 'default conditions, Owczarzy (the default since 0.7.2)');
});

test('property: reverse complement, case, whitespace', () => {
  for (const s of [G, 'TAATACGACTCACTATAGGG', 'CCATGGAGCTCAAGCTTGGATCCT', 'ATTATAAATTTATAATAT']) {
    assert.ok(Math.abs(thermo.tm(s).tm - thermo.tm(rc(s)).tm) < 1e-9);
    assert.strictEqual(thermo.tm(s.toLowerCase()).tm, thermo.tm(s).tm);
    assert.strictEqual(thermo.tm(s.slice(0, 6) + ' \n ' + s.slice(6)).tm, thermo.tm(s).tm);
  }
});

test('property: Tm rises with salt, free Mg and primer concentration, in every strand model', () => {
  const s = 'ACGTCAGTCAGGCTAGCTAC';
  for (const strandModel of thermo.STRAND_MODELS) {
    const base = { strandModel };
    assert.ok(thermo.tm(s, Object.assign({}, base, { mono_mM: 100 })).tm > thermo.tm(s, Object.assign({}, base, { mono_mM: 40 })).tm);
    assert.ok(thermo.tm(s, Object.assign({}, base, { mg_mM: 3 })).tm > thermo.tm(s, Object.assign({}, base, { mg_mM: 1.5 })).tm);
    assert.ok(thermo.tm(s, Object.assign({}, base, { primer_nM: 1000 })).tm > thermo.tm(s, Object.assign({}, base, { primer_nM: 100 })).tm);
  }
  // magnesium that the dNTPs fully bind gives the no-Mg value
  assert.strictEqual(thermo.tm(s, { mg_mM: 1.5, dntp_mM: 1.5 }).tm, thermo.tm(s, { mg_mM: 0, dntp_mM: 0 }).tm);
  assert.strictEqual(thermo.tm(s, { mg_mM: 1.0, dntp_mM: 1.5 }).tm, thermo.tm(s, { mg_mM: 0, dntp_mM: 0 }).tm);
});

test('property: whole repeat units lengthen the Tm (single-base steps are not asserted: terminal pairs swap)', () => {
  for (const unit of ['ACGT', 'GATTACA', 'CCGAT', 'TGCAAG']) {
    let prev = -Infinity;
    for (let k = 2; k <= 6; k++) { const t = thermo.tm(unit.repeat(k)).tm; assert.ok(t > prev, unit + ' x' + k); prev = t; }
  }
});

test('property: a palindrome gets the symmetry term and C_T; a near-palindrome does not', () => {
  const pal = thermo.tm('GAATTCGAATTC', REF), near = thermo.tm('GAATTCGAATTA', REF);
  assert.ok(Math.abs(pal.energies.ceff - 1000e-9) < 1e-15);          // total strand concentration, no /4
  assert.ok(Math.abs(near.energies.ceff - 250e-9) < 1e-15);
});

test('property: the primer-in-excess model at 500 nM equals the C/4 form at 2000 nM', () => {
  assert.ok(Math.abs(thermo.tm(G, { strandModel: 'primerExcess', primer_nM: 500 }).tm - thermo.tm(G, { primer_nM: 2000 }).tm) < 1e-12);
  assert.ok(Math.abs(thermo.tm(G, { strandModel: 'primerExcess', primer_nM: 500 }).tm - 59.12) < 0.01);
  assert.ok(thermo.tm(G, { strandModel: 'primerExcess', primer_nM: 500, template_nM: 100 }).tm < thermo.tm(G, { strandModel: 'primerExcess', primer_nM: 500 }).tm);
  assert.ok(thermo.tm(G, { strandModel: 'equimolar' }).tm > thermo.tm(G).tm);
  assert.ok(Number.isNaN(thermo.tm(G, { strandModel: 'primerExcess', primer_nM: 100, template_nM: 300 }).tm));
});

test('property: additives are returned separately and never change tm', () => {
  const plain = thermo.tm(G), dmso = thermo.tm(G, { additives: { dmso_pct: 5 } });
  assert.strictEqual(dmso.tm, plain.tm);
  assert.strictEqual(plain.additiveShift, null);
  assert.ok(Math.abs(dmso.additiveShift - (-3)) < 1e-9);
  assert.ok(Math.abs(thermo.tm(G, { additives: { formamide_pct: 2 } }).additiveShift - (-1.3)) < 1e-9);
  assert.ok(Math.abs(thermo.tm(G, { additives: { dmso_pct: 2, customShiftPerPct: -0.5 } }).additiveShift - (-1)) < 1e-9);
  assert.match(thermo.describeConditions({ additives: { dmso_pct: 5 } }).footer, /; DMSO 5% \(advisory shift about -3 °C, not included in the Tm shown\)\./);
});

test('the Owczarzy salt model is the default since 0.7.2, is monotonic, and can still be switched off or replaced by the older correction', () => {
  assert.strictEqual(thermo.EXPERIMENTAL.owczarzy, true);
  assert.strictEqual(thermo.normaliseConditions({}).saltModel, 'owczarzy');
  const on = thermo.tm(G);
  assert.strictEqual(on.model, 'sl98+owczarzy');
  assert.deepStrictEqual(on.warnings, []);
  assert.ok(on.assumptions.some(a => /free Mg2\+/.test(a) && /Owczarzy/.test(a)));
  const old = thermo.tm(G, { saltModel: 'sl98-vonahsen' });
  assert.strictEqual(old.model, 'sl98+vonahsen');
  assert.notStrictEqual(on.tm, old.tm);
  assert.ok(thermo.tm('ATGCATGC' + 'A'.repeat(70), {}).warnings.some(w => /6 to 60 base pairs/.test(w)));
  for (const mg of [0, 1.5, 3, 6]) {
    const lo = thermo.tm(G, { saltModel: 'owczarzy', mono_mM: 40, mg_mM: mg + 0.8, dntp_mM: 0.8 }).tm, hi = thermo.tm(G, { saltModel: 'owczarzy', mono_mM: 120, mg_mM: mg + 0.8, dntp_mM: 0.8 }).tm;
    assert.ok(hi > lo, 'mono, extra Mg ' + mg);
  }
  assert.ok(thermo.tm(G, { saltModel: 'owczarzy', mg_mM: 3 }).tm > thermo.tm(G, { saltModel: 'owczarzy', mg_mM: 1.5 }).tm);
  thermo.EXPERIMENTAL.owczarzy = false;
  try {
    const off = thermo.tm(G, { saltModel: 'owczarzy' });
    assert.strictEqual(off.tm, old.tm);
    assert.ok(off.warnings.some(w => /switched off/.test(w)));
    assert.strictEqual(thermo.normaliseConditions({}).saltModel, 'sl98-vonahsen');
  } finally { thermo.EXPERIMENTAL.owczarzy = true; }
});

test('Owczarzy 2004 equation 22 at 1 M sodium is the identity, and the sodium-only line has the coefficients of the paper', () => {
  // with no Mg the model is 1/Tm = 1/Tm(1 M) + (4.29 fGC - 3.95)e-5 ln[Na] + 9.40e-6 ln^2[Na]; check one value by hand
  const seq = 'GCGCGCATATATGCGCGC', fGC = 12 / 18;
  const c = { saltModel: 'owczarzy', mono_mM: 1000, mg_mM: 0, dntp_mM: 0, primer_nM: 500 };
  const ref = thermo.tm(seq, Object.assign({}, c, { saltModel: 'sl98-mono-only' }));
  const at1M = thermo.tm(seq, c).tm;
  assert.ok(Math.abs(at1M - ref.tm) < 0.05, 'at 1 M the correction is nothing (the two models share the 1 M Tm): ' + at1M + ' vs ' + ref.tm);
  const lowNa = thermo.tm(seq, Object.assign({}, c, { mono_mM: 100 })).tm + 273.15;
  const lnN = Math.log(0.1), expected = 1 / (1 / (at1M + 273.15) + (4.29 * fGC - 3.95) * 1e-5 * lnN + 9.40e-6 * lnN * lnN) - 273.15;
  assert.ok(Math.abs(lowNa - 273.15 - expected) < 1e-6, (lowNa - 273.15) + ' vs ' + expected);
});

test('Owczarzy 2008 magnesium equation: the corrected coefficients reproduce a hand calculation in the Mg-dominated range', () => {
  const seq = 'ATGCGTACCTGAAGCTTACG', n = seq.length, fGC = (seq.match(/[GC]/g) || []).length / n;
  const cond = { saltModel: 'owczarzy', mono_mM: 0, tris_mM: 0, mg_mM: 2, dntp_mM: 0, primer_nM: 500, freeMg: 'subtract' };
  const got = thermo.tm(seq, cond).tm + 273.15;
  const oneM = thermo.tm(seq, Object.assign({}, cond, { mono_mM: 1000, mg_mM: 0 })).tm + 273.15;
  const lnMg = Math.log(0.002);
  const corr = 3.92e-5 + (-9.11e-6) * lnMg + fGC * (6.26e-5 + 1.42e-5 * lnMg) + (1 / (2 * (n - 1))) * (-4.82e-4 + 5.25e-4 * lnMg + 8.31e-5 * lnMg * lnMg);
  const expected = 1 / (1 / oneM + corr);
  assert.ok(Math.abs(got - expected) < 1e-6, got + ' vs ' + expected);
});

test('equilibrium free-Mg option sits between the subtraction rule and no dNTP binding', () => {
  const eq = thermo.normaliseConditions({ freeMg: 'equilibrium' }), f = thermo.freeMg(eq);
  assert.ok(f > 0.7 - 1e-9 && f < 1.5, 'free Mg ' + f);
  assert.ok(thermo.freeMg(thermo.normaliseConditions({ freeMg: 'equilibrium', mg_mM: 0.8, dntp_mM: 0.8 })) > 0);
  assert.strictEqual(thermo.tm(G, { freeMg: 'equilibrium' }).model, 'sl98+owczarzy/mg-equilibrium');
  assert.strictEqual(thermo.tm(G, { freeMg: 'equilibrium', saltModel: 'sl98-vonahsen' }).model, 'sl98+vonahsen/mg-equilibrium');
});

test('old four-field conditions migrate to schema 2 without loss; stored objects keep the old four fields', () => {
  const n = thermo.normaliseConditions({ mono: 100, mg: 2, dntp: 0.4, conc: 200 });
  assert.deepStrictEqual([n.schema, n.preset, n.mono_mM, n.mg_mM, n.dntp_mM, n.primer_nM], [2, 'custom', 100, 2, 0.4, 200]);
  assert.strictEqual(thermo.normaliseConditions({ mono: 50, mg: 1.5, dntp: 0.8, conc: 500 }).preset, 'generic-taq');
  assert.strictEqual(thermo.normaliseConditions(null).preset, 'generic-taq');
  assert.strictEqual(thermo.normaliseConditions({ mono: 50, mg: 2, dntp: 0.8, conc: 500 }).preset, 'generic-proofreading');
  const stored = thermo.toStored(n);
  assert.deepStrictEqual([stored.mono, stored.mg, stored.dntp, stored.conc], [100, 2, 0.4, 200]);
  assert.deepStrictEqual(thermo.normaliseConditions(stored), n);                       // the loader accepts both shapes
  const legacy = { mono: stored.mono, mg: stored.mg, dntp: stored.dntp, conc: stored.conc };
  assert.strictEqual(thermo.tm(G, legacy).tm, thermo.tm(G, stored).tm);
  assert.strictEqual(thermo.tm(G).tm, thermo.tm(G, { mono: 50, mg: 1.5, dntp: 0.8, conc: 500 }).tm);   // defaults equal the old defaults
});

test('presets write the numbers; editing a number makes the preset custom; the footer follows', () => {
  let c = thermo.applyChange(null, { preset: 'generic-proofreading' });
  assert.deepStrictEqual([c.preset, c.mg_mM], ['generic-proofreading', 2.0]);
  assert.match(thermo.describeConditions(c).footer, /Preset: Proofreading high-fidelity polymerase, typical buffer \(approximation\)\./);
  c = thermo.applyChange(c, { mg_mM: 2.2 });
  assert.strictEqual(c.preset, 'custom');
  assert.match(thermo.describeConditions(c).footer, /Preset: Custom\./);
  assert.strictEqual(thermo.applyChange(c, { preset: 'generic-taq' }).mg_mM, 1.5);
  for (const p of Object.values(thermo.PRESETS)) assert.ok(!/[®™]/.test(JSON.stringify(p)), p.id + ' carries a trademark sign');   // generic wording only; the owner reviews preset text (Q2)
  assert.ok(Object.values(thermo.PRESETS).filter(p => p.approximation).every(p => /approximation/i.test(p.note)));
});

test('settings persistence goes through two functions and round-trips', () => {
  const mem = {};
  const store = { getConditions: () => Object.assign({ mono: 50, mg: 1.5, dntp: 0.8, conc: 500 }, mem.c || {}), setConditions: c => { mem.c = JSON.parse(JSON.stringify(c)); } };
  assert.strictEqual(thermo.loadConditions(store).preset, 'generic-taq');
  thermo.saveConditions(store, thermo.applyChange(thermo.loadConditions(store), { mono_mM: 80 }));
  assert.strictEqual(mem.c.mono, 80);                                                  // legacy field written too
  assert.strictEqual(thermo.loadConditions(store).mono_mM, 80);
  assert.strictEqual(thermo.loadConditions(null).mono_mM, 50);
});

test('the footer and tooltip match the standard wording exactly', () => {
  const f = thermo.describeConditions(null, thermo.tm(G), 'binding').footer;
  assert.strictEqual(f, 'Tm: nearest-neighbour model (SantaLucia 1998), Owczarzy 2004/2008; 50 mM Na⁺/K⁺, 1.5 mM Mg²⁺, 0.8 mM dNTP, 500 nM primer (C/4 form). Preset: Standard thermostable polymerase, generic buffer (approximation). Part used: pairing part of each primer (a 5′ tail is not counted). Calculated Tm is an estimate; other tools can differ by several °C.');
  assert.match(thermo.describeConditions(null, null, 'overlap').footer, /Part used: shared overlap\./);
  assert.match(thermo.describeConditions(null, null, 'full').footer, /Part used: whole primer\./);
  assert.match(thermo.describeConditions({ mg: 0.5, dntp: 0.8 }).footer, /No free Mg²⁺ after dNTP binding\. Preset/);
  assert.doesNotMatch(thermo.describeConditions(REF).footer, /No free Mg/);
  assert.match(thermo.describeConditions({ strandModel: 'primerExcess' }).footer, /\(primer in excess\)/);
  const tip = thermo.describeConditions(null, thermo.tm(G, null, { role: 'binding' })).tooltip;
  assert.strictEqual(tip, 'Tm 56.9 °C. Nearest-neighbour (SantaLucia 1998), 50 mM K+/Na+, 1.5 mM Mg2+ (0.7 mM free after 0.8 mM dNTP), 500 nM primer, no additives. Of the pairing part (17 bases).');
  assert.match(thermo.describeConditions(null, thermo.tm(G, null, { role: 'binding', upperBound: true })).tooltip, /^Up to 56\.9 °C\./);
  assert.ok(thermo.detailLines(thermo.tm(G)).some(l => /ΔG37/.test(l)));
});

test('overlap Tm uses the overlap concentration when it is set', () => {
  const o = 'CATTCTTTATCAATGGGACCTGTACTTAGG';
  assert.strictEqual(thermo.tmOverlap(o).tm, thermo.tm(o).tm);                         // unset: primer concentration, C/4 form
  assert.ok(thermo.tmOverlap(o, { overlapConc_nM: 10 }).tm < thermo.tmOverlap(o).tm);
});

test('annealing guidance is advice from the preset rule, and says so', () => {
  const a = thermo.tm(G), b = thermo.tm('TAATACGACTCACTATAGGG');           // 56.9 and 52.1
  const r = thermo.annealing([a, b], null);
  assert.ok(Math.abs(r.range[0] - (b.tm - 5)) < 1e-9 && Math.abs(r.range[1] - (b.tm - 3)) < 1e-9);
  assert.strictEqual(r.text, 'Starting point for annealing: 47 to 49 °C. This is advice from a general rule for the chosen preset, based on the lower primer Tm of the pairing parts (52.1 °C); follow your polymerase\'s own instructions and optimise with a gradient.');
  assert.match(thermo.annealing([Object.assign({}, a, { upperBound: true }), b], null).text, / One primer pairs imperfectly; the real Tm is lower\.$/);
  const p = thermo.annealing([{ tm: 68 }, { tm: 75 }], thermo.applyChange(null, { preset: 'generic-proofreading' }));
  assert.deepStrictEqual(p.range, [68, 70]);                                            // Tm + 3 capped at 70
  assert.ok(Number.isNaN(thermo.annealing([a], REF).suggestion));
  assert.strictEqual(thermo.annealing([{ tm: NaN }], null).text, '');
});

test('additive coefficients and the Mg-dNTP constant lie inside the published ranges they were checked against (2026-11-18)', () => {
  const A = thermo.ADDITIVE_DEFAULTS, R = thermo.ADDITIVE_RANGES;
  // DMSO: -0.5 to -0.75 C per 1 % (von Ahsen 2001 and the studies it lists); formamide: 2.4 to 2.9 C per mol (Blake & Delcourt 1996) = 0.60 to 0.73 C per 1 % v/v
  for (const k of ['dmso', 'formamide']) { assert.ok(A[k] >= R[k].lo && A[k] <= R[k].hi, k); assert.strictEqual(R[k].status, 'VERIFIED-RANGE'); }
  const perPct = 1.1334 / 45.041 * 1000 / 100;   // mol/L of formamide in 1 % v/v
  assert.ok(Math.abs(2.4 * perPct - 0.60) < 0.01 && Math.abs(2.9 * perPct - 0.73) < 0.01);
  assert.ok(thermo.MG_DNTP_K >= thermo.MG_DNTP_K_CHECK.lo && thermo.MG_DNTP_K <= thermo.MG_DNTP_K_CHECK.hi);
});
