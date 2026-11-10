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
  near(thermo.tm(G, { mono: 50, mg: 0, dntp: 0, conc: 250 }).tm, 51.67, 0.05, '17-mer 50 mM mono');
  const c = thermo.tm('ACGTCAGTCAGGCTAGCTAC', REF);
  near(c.tm, 72.57, 0.05, '20-mer 1 M'); near(c.energies.dG37, -25.44, 0.01, '20-mer dG37');
  near(thermo.tm(G).tm, 58.00, 0.01, 'default conditions');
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
  assert.ok(Math.abs(thermo.tm(G, { strandModel: 'primerExcess', primer_nM: 500 }).tm - 60.28) < 0.01);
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

test('the Owczarzy salt model is switched off until verified; behind the flag it is monotonic and labelled unverified', () => {
  const off = thermo.tm(G, { saltModel: 'owczarzy' });
  assert.strictEqual(off.tm, thermo.tm(G).tm);
  assert.ok(off.warnings.some(w => /switched off/.test(w)));
  thermo.EXPERIMENTAL.owczarzy = true;
  try {
    const on = thermo.tm(G, { saltModel: 'owczarzy' });
    assert.notStrictEqual(on.tm, off.tm);
    assert.ok(on.warnings.some(w => /unverified/.test(w)));
    assert.strictEqual(on.model, 'sl98+owczarzy');
    for (const mg of [0, 1.5, 3, 6]) {
      const lo = thermo.tm(G, { saltModel: 'owczarzy', mono_mM: 40, mg_mM: mg + 0.8, dntp_mM: 0.8 }).tm, hi = thermo.tm(G, { saltModel: 'owczarzy', mono_mM: 120, mg_mM: mg + 0.8, dntp_mM: 0.8 }).tm;
      assert.ok(hi > lo, 'mono, extra Mg ' + mg);
    }
    assert.ok(thermo.tm(G, { saltModel: 'owczarzy', mg_mM: 3 }).tm > thermo.tm(G, { saltModel: 'owczarzy', mg_mM: 1.5 }).tm);
  } finally { thermo.EXPERIMENTAL.owczarzy = false; }
});

test('equilibrium free-Mg option sits between the subtraction rule and no dNTP binding', () => {
  const eq = thermo.normaliseConditions({ freeMg: 'equilibrium' }), f = thermo.freeMg(eq);
  assert.ok(f > 0.7 - 1e-9 && f < 1.5, 'free Mg ' + f);
  assert.ok(thermo.freeMg(thermo.normaliseConditions({ freeMg: 'equilibrium', mg_mM: 0.8, dntp_mM: 0.8 })) > 0);
  assert.strictEqual(thermo.tm(G, { freeMg: 'equilibrium' }).model, 'sl98+vonahsen/mg-equilibrium');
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
  for (const p of Object.values(thermo.PRESETS)) assert.ok(!/primer3|neb\b|thermo ?fisher|invitrogen|takara|qiagen|promega|phusion|\bq5\b|®/i.test(JSON.stringify(p)), p.id + ' names a vendor');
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
  assert.strictEqual(f, 'Tm: nearest-neighbour model (SantaLucia 1998), salt correction of von Ahsen 2001; 50 mM Na⁺/K⁺, 1.5 mM Mg²⁺, 0.8 mM dNTP, 500 nM primer (C/4 form). Preset: Standard thermostable polymerase, generic buffer (approximation). Part used: pairing part of each primer (a 5′ tail is not counted). Calculated Tm is an estimate; other tools can differ by several °C.');
  assert.match(thermo.describeConditions(null, null, 'overlap').footer, /Part used: shared overlap\./);
  assert.match(thermo.describeConditions(null, null, 'full').footer, /Part used: whole primer\./);
  assert.match(thermo.describeConditions({ mg: 0.5, dntp: 0.8 }).footer, /No free Mg²⁺ after dNTP binding\. Preset/);
  assert.doesNotMatch(thermo.describeConditions(REF).footer, /No free Mg/);
  assert.match(thermo.describeConditions({ strandModel: 'primerExcess' }).footer, /\(primer in excess\)/);
  const tip = thermo.describeConditions(null, thermo.tm(G, null, { role: 'binding' })).tooltip;
  assert.strictEqual(tip, 'Tm 58.0 °C. Nearest-neighbour (SantaLucia 1998), 50 mM K+/Na+, 1.5 mM Mg2+ (0.7 mM free after 0.8 mM dNTP), 500 nM primer, no additives. Of the pairing part (17 bases).');
  assert.match(thermo.describeConditions(null, thermo.tm(G, null, { role: 'binding', upperBound: true })).tooltip, /^Up to 58\.0 °C\./);
  assert.ok(thermo.detailLines(thermo.tm(G)).some(l => /ΔG37/.test(l)));
});

test('overlap Tm uses the overlap concentration when it is set', () => {
  const o = 'CATTCTTTATCAATGGGACCTGTACTTAGG';
  assert.strictEqual(thermo.tmOverlap(o).tm, thermo.tm(o).tm);                         // unset: primer concentration, C/4 form
  assert.ok(thermo.tmOverlap(o, { overlapConc_nM: 10 }).tm < thermo.tmOverlap(o).tm);
});

test('annealing guidance is advice from the preset rule, and says so', () => {
  const a = thermo.tm(G), b = thermo.tm('TAATACGACTCACTATAGGG');           // 58.0 and 53.1
  const r = thermo.annealing([a, b], null);
  assert.ok(Math.abs(r.range[0] - (b.tm - 5)) < 1e-9 && Math.abs(r.range[1] - (b.tm - 3)) < 1e-9);
  assert.strictEqual(r.text, 'Starting point for annealing: 48 to 50 °C. This is advice from a general rule for the chosen preset, based on the lower primer Tm of the pairing parts (53.1 °C); follow your polymerase\'s own instructions and optimise with a gradient.');
  assert.match(thermo.annealing([Object.assign({}, a, { upperBound: true }), b], null).text, / One primer pairs imperfectly; the real Tm is lower\.$/);
  const p = thermo.annealing([{ tm: 68 }, { tm: 75 }], thermo.applyChange(null, { preset: 'generic-proofreading' }));
  assert.deepStrictEqual(p.range, [68, 70]);                                            // Tm + 3 capped at 70
  assert.ok(Number.isNaN(thermo.annealing([a], REF).suggestion));
  assert.strictEqual(thermo.annealing([{ tm: NaN }], null).text, '');
});
