// The one place that evaluates a melting temperature (Tm). Everything that shows or uses a Tm calls this module.
//
// Model: unified nearest-neighbour parameters of SantaLucia (1998, Proc Natl Acad Sci USA 95:1460-1465, table 1),
// two-state Tm equation, salt correction of that paper (0.368 per phosphate pair) applied to an effective
// monovalent concentration that counts magnesium after the dNTPs have bound their share (the form of
// von Ahsen, Wittwer and Schutz 2001, Clin Chem 47:1956-1961). Concentration term of Marky and Breslauer (1987).
//
// Everything marked VERIFY below was transcribed from memory of the papers and has NOT been re-checked against
// the printed tables or equations: the NN values and initiation terms (frozen by the regression pins and the
// reference fixture, which prove the code agrees with an independent implementation of the same model, not
// with the paper), the Owczarzy et al. coefficients (model disabled until verified). The additive coefficients and
// the Mg-dNTP association constant were checked on 2026-11-18 as far as stated at ADDITIVE_DEFAULTS and MG_DNTP_K.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).thermo = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const R = 1.9872;   // cal / (K mol)

  // Nearest-neighbour enthalpy (kcal/mol) and entropy (cal/K/mol) for a stacked pair, read 5'→3' on one strand
  // (SantaLucia 1998, table 1).  VERIFY against the paper.
  const NN = {
    AA: [-7.9, -22.2], TT: [-7.9, -22.2], AT: [-7.2, -20.4], TA: [-7.2, -21.3],
    CA: [-8.5, -22.7], TG: [-8.5, -22.7], GT: [-8.4, -22.4], AC: [-8.4, -22.4],
    CT: [-7.8, -21.0], AG: [-7.8, -21.0], GA: [-8.2, -22.2], TC: [-8.2, -22.2],
    CG: [-10.6, -27.2], GC: [-9.8, -24.4], GG: [-8.0, -19.9], CC: [-8.0, -19.9]
  };
  const INIT_GC = [0.1, -2.8], INIT_AT = [2.3, 4.1], SYMMETRY_DS = -1.4;

  // The four numbers the app has always stored (mM, mM, mM total, nM each primer). Kept so old callers and the
  // stored settings of earlier versions keep working; schema 2 (below) is what the model reads.
  const DEFAULT_CONDITIONS = { mono: 50, mg: 1.5, dntp: 0.8, conc: 500 };

  const clean = s => String(s).toUpperCase().replace(/[^ACGT]/g, '');

  // ── conditions, schema 2 ───────────────────────────────────

  // Generic presets. They set numbers only; they do not claim to reproduce any manufacturer's buffer or rule.
  // The proofreading and high-Mg numbers are placeholders chosen to be typical (spec 04, open question 2).
  const APPROX = 'Generic approximation. Your enzyme\'s own instructions take priority.';
  const PRESETS = {
    'generic-taq': { id: 'generic-taq', label: 'Standard thermostable polymerase, generic buffer', mono_mM: 50, mg_mM: 1.5, dntp_mM: 0.8, primer_nM: 500, annealRule: 'standard', approximation: true, note: APPROX },
    'generic-taq-highmg': { id: 'generic-taq-highmg', label: 'Standard thermostable polymerase, generic buffer, higher Mg²⁺', mono_mM: 50, mg_mM: 2.5, dntp_mM: 0.8, primer_nM: 500, annealRule: 'standard', approximation: true, note: APPROX },
    'generic-proofreading': { id: 'generic-proofreading', label: 'Proofreading high-fidelity polymerase, typical buffer', mono_mM: 50, mg_mM: 2.0, dntp_mM: 0.8, primer_nM: 500, annealRule: 'proofreading', approximation: true, note: 'Approximation only: these enzymes often work best a few degrees above the lower primer Tm, and their buffers are not fully described by these numbers.' },
    'reference-1M': { id: 'reference-1M', label: 'Reference: 1 M Na⁺, no Mg²⁺', mono_mM: 1000, mg_mM: 0, dntp_mM: 0, primer_nM: 1000, annealRule: 'none', approximation: false, note: 'For checking against the tables of the paper; not a reaction buffer.' },
    custom: { id: 'custom', label: 'Custom', annealRule: 'standard', approximation: false, note: 'Your own numbers.' }
  };
  const PRESET_FIELDS = ['mono_mM', 'mg_mM', 'dntp_mM', 'primer_nM'];

  const SALT_MODELS = ['sl98-vonahsen', 'sl98-mono-only', 'owczarzy'];
  const STRAND_MODELS = ['ct4', 'primerExcess', 'equimolar'];
  // The Owczarzy et al. (2004, 2008) salt corrections. Switched on 2026-11-18, after the checks described at owczarzyTm. If a
  // coefficient is ever in doubt again, set this false: a request for the model then falls back to the default with a warning.
  const EXPERIMENTAL = { owczarzy: true };
  // Additive coefficients, °C per 1 percent (v/v). Checked 2026-11-18 as a RANGE, not as single exact figures; no source gives -0.6 or -0.65 as one fixed law.
  //  DMSO -0.6: von Ahsen N, Wittwer CT, Schutz E (2001) Clin Chem 47:1956-1961 (PDF read in full, https://www.gene-quantification.de/ahsen-hrm-2004.pdf) found
  //  -0.75 C per 1% DMSO on 475 duplexes and states that earlier studies on polymer DNA gave -0.6 (their ref 20, Musielski H et al. 1981), -0.675 (ref 22,
  //  Escara JF, Hutton JR 1980 Biopolymers 19:1315-1327) and -0.5 (ref 21, Cullen BR, Bick MD 1976). So the published range is -0.5 to -0.75 and the
  //  program's -0.6 lies inside it (and equals the Musielski figure as reported by von Ahsen; Musielski, Escara and Cullen themselves were NOT read).
  //  Chester N, Marshak DR (1993) Anal Biochem 209:284-290: abstract read only; it gives no per-percent figure, so it is not a source for this number.
  //  Formamide -0.65: Blake RD, Delcourt SG (1996) Nucleic Acids Res 24:2095-2103 (abstract read, PMC145899; full text not retrievable) gives a lowering of
  //  2.4 to 2.9 C per mole of formamide depending on G+C. Neat formamide is 1.1334 g/mL (PubChem CID 713) of molar mass 45.041, i.e. 25.2 M, so 1% v/v is
  //  0.252 M and the range is 0.60 to 0.73 C per 1% v/v (our conversion). -0.65 lies inside it. McConaughy BL et al. 1969 Biochemistry 8:3289 was not read.
  //  An additive's effect also depends on G+C and length; the shift is advisory and never added to the Tm (see additiveShift).
  const ADDITIVE_DEFAULTS = { dmso: -0.6, formamide: -0.65 };
  const ADDITIVE_RANGES = { dmso: { lo: -0.75, hi: -0.5, status: 'VERIFIED-RANGE' }, formamide: { lo: -0.73, hi: -0.60, status: 'VERIFIED-RANGE' } };
  // Mg2+ / dNTP association constant, M^-1, for the optional equilibrium free-Mg model. Checked 2026-11-18 only as an ORDER OF MAGNITUDE, no dNTP-specific
  // measurement could be read. Gong S et al. (2021) J Biol Chem 296:100184 (PMC7948414, read in full) state that the Mg.dNTP complex has Kd = 28 uM and use
  // Ka = 34,800 M^-1 (their Table 6, constants of Mg.ATP, taken from Storer et al. 1976 and Martell et al. 1964, used for the Mg.dNTP calculation). The BioNumbers entry
  // BNID 101872 lists log K 4.34 (2.2e4 M^-1) for Mg.ATP at 37 C, 0.1 M Me4N+, from Smith, Martell, Chen 1991 Pure Appl Chem 63:1015 (Table 6; the paper itself
  // was blocked, 403, so this is a secondary listing). So 3e4 lies between 2.2e4 and 3.5e4 but is the program's rounded choice; the real value depends on
  // pH, temperature and ionic strength. The default subtraction model (free Mg = Mg - dNTP) does not use it.
  const MG_DNTP_K = 3e4;
  const MG_DNTP_K_CHECK = { lo: 2.2e4, hi: 3.5e4, status: 'VERIFIED-RANGE (Mg.ATP/Mg.dNTP literature values; no dNTP-specific constant read)' };

  function num(v, def) { return v === undefined ? def : (typeof v === 'number' ? v : Number(v)); }
  function presetOf(c) {
    for (const id of ['generic-taq', 'generic-taq-highmg', 'generic-proofreading', 'reference-1M']) {
      const p = PRESETS[id];
      if (PRESET_FIELDS.every(k => c[k] === p[k]) && c.tris_mM === 0) return id;
    }
    return 'custom';
  }

  // Any older or partial conditions object ({ mono, mg, dntp, conc } or schema-2 fields, any mix) to the complete
  // schema-2 object. Per field the schema-2 name wins, then the old name, then the default.
  function normaliseConditions(input) {
    const i = input || {};
    const pick = (nk, lk, def) => (i[nk] !== undefined ? num(i[nk], def) : (lk && i[lk] !== undefined ? num(i[lk], def) : def));
    const add = i.additives || {};
    const c = {
      schema: 2, preset: 'custom', nn: 'sl98',
      saltModel: SALT_MODELS.includes(i.saltModel) ? i.saltModel : 'sl98-vonahsen',
      freeMg: i.freeMg === 'equilibrium' ? 'equilibrium' : 'subtract',
      mono_mM: pick('mono_mM', 'mono', DEFAULT_CONDITIONS.mono), tris_mM: pick('tris_mM', null, 0),
      mg_mM: pick('mg_mM', 'mg', DEFAULT_CONDITIONS.mg), dntp_mM: pick('dntp_mM', 'dntp', DEFAULT_CONDITIONS.dntp),
      primer_nM: pick('primer_nM', 'conc', DEFAULT_CONDITIONS.conc), template_nM: pick('template_nM', null, 0),
      strandModel: STRAND_MODELS.includes(i.strandModel) ? i.strandModel : 'ct4',
      overlapConc_nM: i.overlapConc_nM === undefined || i.overlapConc_nM === null ? null : num(i.overlapConc_nM, null),
      mgDntpK_perM: num(i.mgDntpK_perM, MG_DNTP_K),
      additives: { dmso_pct: num(add.dmso_pct, 0) || 0, formamide_pct: num(add.formamide_pct, 0) || 0, customShiftPerPct: add.customShiftPerPct === undefined || add.customShiftPerPct === null ? null : num(add.customShiftPerPct, null) }
    };
    // a named preset only stands while the numbers still equal it
    const named = i.preset && PRESETS[i.preset] && i.preset !== 'custom' ? i.preset : null;
    const found = presetOf(c);
    c.preset = named && found === named ? named : found;
    return c;
  }

  // The same object plus the four old fields, so an older version of the app reading the stored settings still
  // finds mono, mg, dntp and conc.
  function toStored(c) {
    const n = normaliseConditions(c);
    return Object.assign({}, n, { mono: n.mono_mM, mg: n.mg_mM, dntp: n.dntp_mM, conc: n.primer_nM });
  }

  // Old name of normaliseConditions, kept for callers that wanted the legacy merge semantics (now schema 2).
  const conditions = normaliseConditions;

  // Applies a change to a conditions object: { preset } writes the preset's numbers; a numeric field edit
  // (or a model choice) leaves or sets the preset to custom when the numbers no longer equal it.
  function applyChange(current, patch) {
    const c = normaliseConditions(current), p = patch || {};
    if (p.preset && PRESETS[p.preset] && p.preset !== 'custom') {
      const pr = PRESETS[p.preset];
      return normaliseConditions(Object.assign({}, c, { preset: p.preset }, PRESET_FIELDS.reduce((o, k) => { o[k] = pr[k]; return o; }, {})));
    }
    const merged = Object.assign({}, c, p);
    if (p.additives) merged.additives = Object.assign({}, c.additives, p.additives);
    delete merged.preset;
    return normaliseConditions(merged);
  }

  // ── persistence: the only functions that touch the settings store (easy to rewire) ──

  function loadConditions(store) {
    try { return normaliseConditions(store && store.getConditions ? store.getConditions() : null); } catch (_) { return normaliseConditions(null); }
  }
  function saveConditions(store, c) { store.setConditions(toStored(c)); }

  // ── free magnesium and the sodium equivalent ───────────────

  // Free Mg2+ in mM after the dNTPs have taken theirs: the 1:1 subtraction, or the equilibrium solution.
  function freeMg(c) {
    if (c.freeMg === 'equilibrium' && c.mgDntpK_perM > 0 && c.mg_mM > 0 && c.dntp_mM > 0) {
      const K = c.mgDntpK_perM, M = c.mg_mM / 1000, D = c.dntp_mM / 1000, b = K * (M + D) + 1;
      const x = (b - Math.sqrt(b * b - 4 * K * K * M * D)) / (2 * K);       // bound Mg-dNTP, molar
      return Math.max(0, (M - x) * 1000);
    }
    const free = c.mg_mM - c.dntp_mM;
    return free > 0 ? free : 0;
  }

  // Sodium equivalent of the salts in the reaction, in mM (von Ahsen et al. 2001 form): monovalent ions, half
  // the Tris, and 120 times the square root of the free Mg2+ in mM. Accepts old or schema-2 conditions.
  function effectiveMonovalent(cond) {
    const c = normaliseConditions(cond), f = freeMg(c);
    return c.mono_mM + c.tris_mM / 2 + (f > 0 ? 120 * Math.sqrt(f) : 0);
  }
  // The sodium equivalent the chosen salt model uses for its 0.368 term.
  function naFor(c) {
    return c.saltModel === 'sl98-mono-only' ? c.mono_mM + c.tris_mM / 2 : effectiveMonovalent(c);
  }

  // ── the arithmetic ─────────────────────────────────────────

  // Sums of the duplex of an A, C, G, T string: { dH (kcal/mol), dS (cal/K/mol) } with initiation, no salt term.
  function sums(s) {
    let dH = 0, dS = 0;
    for (let i = 0; i + 1 < s.length; i++) { const p = NN[s.slice(i, i + 2)]; dH += p[0]; dS += p[1]; }
    for (const end of [s[0], s[s.length - 1]]) { const t = end === 'G' || end === 'C' ? INIT_GC : INIT_AT; dH += t[0]; dS += t[1]; }
    return { dH, dS };
  }

  // Free energy (kcal/mol, 37 °C) of a perfectly paired stretch: stacks plus initiation.
  function duplexDG(seq) {
    const s = clean(seq);
    if (s.length < 2) return 0;
    const t = sums(s);
    return t.dH - (310.15 * t.dS) / 1000;
  }

  // Free energy (kcal/mol, 37 °C) of the stack of two neighbouring pairs, from the same nearest-neighbour table.
  function stackDG(a, b) { const t = NN[a + b]; return t[0] - (310.15 * t[1]) / 1000; }

  // Effective strand concentration in mol/L for the Tm equation. A self-complementary oligo is one species, so its
  // total strand concentration is the primer concentration in every model.
  function strandConc(c, selfComplementary, overlap) {
    if (overlap) return ((c.overlapConc_nM === null ? c.primer_nM : c.overlapConc_nM) * 1e-9) / (selfComplementary ? 1 : 4);
    if (selfComplementary) return c.primer_nM * 1e-9;
    if (c.strandModel === 'primerExcess') return (c.primer_nM - c.template_nM / 2) * 1e-9;
    if (c.strandModel === 'equimolar') return (2 * c.primer_nM * 1e-9) / 4;
    return (c.primer_nM * 1e-9) / 4;
  }

  // Owczarzy et al. salt corrections to a Tm at 1 M Na+ (kelvin in, kelvin out).
  // Checked 2026-11-18. The monovalent line (4.29, 3.95, 9.40e-6) is equation 22 of Owczarzy R et al. (2004) Biochemistry 43:3537, read in
  // the paper itself; the paper tested it for 6 to 60 base pairs and 11 mM to 1.02 M Na+. The magnesium equations (Owczarzy R et al. (2008)
  // Biochemistry 47:5336) has two parts. (1) The magnesium-dominated equation, with a to g (3.92, -0.911, 6.26, 1.42, -48.2, 52.5, 8.31, all
  // times 1e-5), is printed by the same authors in Owczarzy R et al. (2008) Nucleic Acids Res 36:W163-W169 (open access, read in full): checked.
  // (2) The mixed-ion forms of a, d and g (0.843, 0.352, 1.279, 4.03e-3, 8.03e-3, 0.486, 0.258, 5.25e-3) and the 0.22 and 6 limits on
  // sqrt[Mg]/[Mon] were compared only with an independent published implementation (a widely used open-source one), because the 2008 Biochemistry paper
  // is not freely available. That comparison and the paper above found two slips here, fixed: c is 6.26e-5 (it had been written 6.26e-6)
  // and the ln^2 term of d in the mixed range is 8.03e-3 (it had been written 8.00e-6).
  function owczarzyTm(tm1M, s, c) {
    const fGC = (s.match(/[GC]/g) || []).length / s.length, nbp = s.length;
    const mon = (c.mono_mM + c.tris_mM / 2) / 1000, mg = freeMg(c) / 1000;
    const lnMon = Math.log(mon);
    const monovalent = () => 1 / tm1M + (4.29 * fGC - 3.95) * 1e-5 * lnMon + 9.40e-6 * lnMon * lnMon;
    if (!(mg > 0)) return 1 / monovalent();
    const lnMg = Math.log(mg), ratio = mon > 0 ? Math.sqrt(mg) / mon : Infinity;
    if (ratio < 0.22) return 1 / monovalent();
    let a = 3.92e-5, d = 1.42e-5, g = 8.31e-5;
    if (ratio < 6) {
      a = 3.92e-5 * (0.843 - 0.352 * Math.sqrt(mon) * lnMon);
      d = 1.42e-5 * (1.279 - 4.03e-3 * lnMon - 8.03e-3 * lnMon * lnMon);
      g = 8.31e-5 * (0.486 - 0.258 * lnMon + 5.25e-3 * lnMon * lnMon * lnMon);
    }
    const b = -9.11e-6, cc = 6.26e-5, e = -4.82e-4, f = 5.25e-4;
    return 1 / (1 / tm1M + a + b * lnMg + fGC * (cc + d * lnMg) + (1 / (2 * (nbp - 1))) * (e + f * lnMg + g * lnMg * lnMg));
  }

  // The arithmetic of the model on cleaned input and normalised conditions.
  // Returns { tm, dH, dS, dG37, na, ceff }; tm is NaN when the input is too short.
  function core(s, c, overlap) {
    if (s.length < 2) return { tm: NaN, dH: NaN, dS: NaN, dG37: NaN, na: NaN, ceff: NaN };
    let { dH, dS } = sums(s);
    const selfComplementary = dna.reverseComplement(s) === s;
    if (selfComplementary) dS += SYMMETRY_DS;
    const ceff = strandConc(c, selfComplementary, overlap);
    const dG37 = dH - (310.15 * dS) / 1000;
    let t;
    if (c.saltModel === 'owczarzy' && EXPERIMENTAL.owczarzy) {
      t = owczarzyTm((dH * 1000) / (dS + R * Math.log(ceff)), s, c) - 273.15;
      return { tm: t, dH, dS, dG37, na: c.mono_mM + c.tris_mM / 2, ceff };
    }
    const na = naFor(c);
    dS += 0.368 * (s.length - 1) * Math.log(na / 1000);      // salt, per phosphate
    t = (dH * 1000) / (dS + R * Math.log(ceff)) - 273.15;
    return { tm: t, dH, dS, dG37, na, ceff };
  }

  // The long-DNA formula (Tm = 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length): a rough guide for long duplexes.
  function longDnaTm(gcPercent, length, cond) {
    return 81.5 + 16.6 * Math.log10(Math.max(1e-3, effectiveMonovalent(cond) / 1000)) + 0.41 * gcPercent - 675 / length;
  }

  // ── labels ─────────────────────────────────────────────────

  function modelId(c) {
    const salt = c.saltModel === 'owczarzy' && EXPERIMENTAL.owczarzy ? 'owczarzy' : (c.saltModel === 'sl98-mono-only' ? 'mono-only' : 'vonahsen');
    return 'sl98+' + salt + (c.strandModel !== 'ct4' ? '/' + c.strandModel : '') + (c.freeMg === 'equilibrium' ? '/mg-equilibrium' : '');
  }
  const MODEL_IDS = ['sl98+vonahsen', 'sl98+mono-only', 'sl98+owczarzy'];

  const fix = (x, d) => String(Math.round(x * Math.pow(10, d)) / Math.pow(10, d));
  const SALT_LABEL = { 'sl98-vonahsen': 'salt correction of von Ahsen 2001', 'sl98-mono-only': 'monovalent ions only (Mg²⁺ ignored)', owczarzy: 'Owczarzy 2004/2008' };
  const STRAND_LABEL = { ct4: 'C/4 form', primerExcess: 'primer in excess', equimolar: 'equimolar strands' };
  const PART_LABEL = { binding: 'pairing part of each primer (a 5′ tail is not counted)', full: 'whole primer', overlap: 'shared overlap' };

  // Advisory shift, °C, from additives; null when none is set. Never added to the Tm.
  function additiveShift(cond) {
    const c = normaliseConditions(cond), a = c.additives, d = a.dmso_pct, f = a.formamide_pct;
    if (!(d > 0 || f > 0)) return null;
    if (a.customShiftPerPct !== null && Number.isFinite(a.customShiftPerPct)) return a.customShiftPerPct * (d + f);
    return ADDITIVE_DEFAULTS.dmso * d + ADDITIVE_DEFAULTS.formamide * f;
  }
  function additiveText(c) {
    const a = c.additives, sh = additiveShift(c);
    if (sh === null) return '';
    const parts = [];
    if (a.dmso_pct > 0) parts.push('DMSO ' + fix(a.dmso_pct, 2) + '%');
    if (a.formamide_pct > 0) parts.push('formamide ' + fix(a.formamide_pct, 2) + '%');
    return '; ' + parts.join(', ') + ' (advisory shift about ' + fix(sh, 1) + ' °C, not included in the Tm shown)';
  }
  const presetLabel = c => { const p = PRESETS[c.preset] || PRESETS.custom; return p.label + (p.approximation ? ' (approximation)' : ''); };

  // The words that go with a Tm: { footer, tooltip, lines }. `result` (a thermo.tm result, optional) adds the part
  // used to the footer and the number to the tooltip; `role` can be given instead ('binding', 'full', 'overlap').
  function describeConditions(cond, result, role0) {
    const c = normaliseConditions(cond), free = freeMg(c);
    const role = role0 || (result && result.parts ? result.parts.role : 'binding');
    const noMg = free === 0 && (c.mg_mM > 0 || c.dntp_mM > 0);
    const footer = 'Tm: nearest-neighbour model (SantaLucia 1998), ' + (SALT_LABEL[c.saltModel] || SALT_LABEL['sl98-vonahsen']) + '; ' +
      fix(c.mono_mM, 3) + ' mM Na⁺/K⁺, ' + fix(c.mg_mM, 3) + ' mM Mg²⁺, ' + fix(c.dntp_mM, 3) + ' mM dNTP, ' + fix(role === 'overlap' && c.overlapConc_nM !== null ? c.overlapConc_nM : c.primer_nM, 3) + ' nM ' + (role === 'overlap' ? 'strands' : 'primer') + ' (' + (role === 'overlap' ? 'C/4 form' : STRAND_LABEL[c.strandModel]) + ')' + additiveText(c) + '. ' +
      (noMg ? 'No free Mg²⁺ after dNTP binding. ' : '') +
      'Preset: ' + presetLabel(c) + '. Part used: ' + (PART_LABEL[role] || PART_LABEL.binding) + '. Calculated Tm is an estimate; other tools can differ by several °C.';
    const partWord = { binding: 'the pairing part', full: 'the whole primer', overlap: 'the shared overlap' }[role] || 'the pairing part';
    const len = result && result.parts ? ' (' + result.parts.seq.length + ' bases)' : '';
    const tooltip = (result && Number.isFinite(result.tm) ? (result.upperBound ? 'Up to ' : 'Tm ') + result.tm.toFixed(1) + ' °C. ' : '') +
      'Nearest-neighbour (SantaLucia 1998), ' + fix(c.mono_mM, 3) + ' mM K+/Na+, ' + fix(c.mg_mM, 3) + ' mM Mg2+ (' + fix(free, 2) + ' mM free after ' + fix(c.dntp_mM, 3) + ' mM dNTP), ' +
      fix(c.primer_nM, 3) + ' nM primer, ' + (additiveShift(c) === null ? 'no additives' : 'additives advisory only') + '. Of ' + partWord + len + '.' + (result && result.upperBound ? ' The site is imperfect, so the real Tm is lower.' : '');
    return { footer, tooltip, lines: describeAssumptions(c) };
  }

  function describeAssumptions(cond) {
    const c = normaliseConditions(cond), free = freeMg(c);
    return [
      'Nearest-neighbour set: SantaLucia 1998 (unified)',
      'Na+ equivalent ' + fix(naFor(c), 1) + ' mM (' + fix(c.mono_mM, 3) + ' mM' + (c.tris_mM ? ' + Tris/2 ' + fix(c.tris_mM / 2, 3) + ' mM' : '') + (c.saltModel === 'sl98-mono-only' ? ', Mg2+ ignored' : ' + Mg2+ ' + fix(free, 2) + ' mM free after dNTP') + ')',
      'Strand model: ' + STRAND_LABEL[c.strandModel] + ' (' + fix(c.primer_nM, 3) + ' nM primer)',
      'No dangling ends, terminal mismatches or internal mismatches'
    ];
  }

  // The lines of the details popover: assumptions, warnings, equations with citations, numbers. `result` is a
  // thermo.tm result (its own numbers are included); without one, the lines describe the conditions `cond` only.
  function detailLines(result, cond) {
    const out = [].concat(result ? result.assumptions : describeAssumptions(cond));
    if (result) for (const w of result.warnings) out.push('Warning: ' + w);
    out.push('Tm = 1000 ΔH / (ΔS + 0.368 (n − 1) ln[Na⁺] + R ln C_eff) − 273.15 (SantaLucia 1998; Marky and Breslauer 1987)');
    out.push('[Na⁺] equivalent = [monovalent] + 120 √[free Mg²⁺] (von Ahsen et al. 2001)');
    if (result && result.energies && Number.isFinite(result.energies.dH)) {
      const e = result.energies;
      out.push('ΔH ' + fix(e.dH, 1) + ' kcal/mol, ΔS ' + fix(e.dS, 1) + ' cal/K/mol, ΔG37 ' + fix(e.dG37, 2) + ' kcal/mol; equivalent monovalent ' + fix(e.na, 1) + ' mM; strand term ' + fix(e.ceff * 1e9, 3) + ' nM');
    }
    out.push('Different tools use different nearest-neighbour sets, salt corrections and concentration conventions, so the same primer can show several degrees\' difference. What matters is using one model consistently when comparing your own primers.');
    return out;
  }

  const escHtml = x => String(x).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // The note that goes under every table or panel showing a Tm, as an HTML string in the app's small muted hint style:
  // the footer wording, and a small native disclosure (reachable by keyboard) with the details. `sample` is an optional
  // thermo.tm result whose own numbers go in the details.
  function noteHtml(cond, role, sample) {
    const d = describeConditions(cond, sample || null, role), lines = detailLines(sample || null, cond);
    return '<div class="pp-hint pp-tmnote">' + escHtml(d.footer) + ' <details class="pp-tmdet" style="display:inline"><summary style="display:inline;cursor:pointer" title="How this Tm was calculated" aria-label="Details of the Tm calculation">ⓘ</summary><ul>' +
      lines.map(l => '<li>' + escHtml(l) + '</li>').join('') + '</ul></details></div>';
  }
  const tipText = (cond, result) => describeConditions(cond, result).tooltip;

  // ── input checks and the public Tm ─────────────────────────

  const RANGE_NOTE = ' This is outside the range the published correction was fitted to; treat the number as a rough guide.';

  // Checks on the input and the conditions. Returns { fatal: [..], range: [..] }: fatal problems give NaN.
  function checkInput(raw, s, c) {
    const fatal = [], range = [];
    const compact = String(raw).toUpperCase().replace(/\s+/g, '');
    if (s.length !== compact.length) fatal.push('The sequence has letters other than A, C, G and T (such as N or U), so no melting temperature is calculated.');
    else if (s.length < 2) fatal.push('A melting temperature needs at least 2 bases.');
    const nums = ['mono_mM', 'tris_mM', 'mg_mM', 'dntp_mM', 'primer_nM', 'template_nM'];
    if (nums.some(k => !Number.isFinite(c[k]))) fatal.push('A salt or concentration setting is not a number.');
    else {
      if (c.primer_nM <= 0) fatal.push('The primer concentration must be above zero.');
      else if (c.strandModel === 'primerExcess' && !(c.primer_nM - c.template_nM / 2 > 0)) fatal.push('The template concentration is too high for the primer-in-excess model.');
      if (c.overlapConc_nM !== null && !(c.overlapConc_nM > 0)) fatal.push('The overlap concentration must be above zero.');
      if (nums.some(k => c[k] < 0)) fatal.push('Salt, dNTP and concentration amounts cannot be negative.');
      else if (!(naFor(c) > 0)) fatal.push('There is no salt (monovalent ions or free Mg2+) in the conditions, so no melting temperature is calculated.');
    }
    if (!fatal.length) {
      const na = naFor(c), free = c.saltModel === 'sl98-mono-only' ? 0 : freeMg(c);
      if (na < 50 - 1e-9 || na > 1100) range.push('The sodium equivalent (' + fix(na, 1) + ' mM) is outside 50 to 1100 mM.' + RANGE_NOTE);
      if (free > 10) range.push('Free Mg2+ above 10 mM.' + RANGE_NOTE);
      if (free === 0 && c.mono_mM < 20) range.push('Very little salt (no free Mg2+ and under 20 mM monovalent).' + RANGE_NOTE);
      if (s.length < 8 || s.length > 60) range.push('A length of ' + s.length + ' bases is outside 8 to 60.' + RANGE_NOTE);
      if (c.primer_nM < 10 || c.primer_nM > 10000) range.push('A primer concentration of ' + fix(c.primer_nM, 3) + ' nM is outside 10 nM to 10 µM.' + RANGE_NOTE);
    }
    return { fatal, range };
  }

  // Melting temperature of `seq` paired with its perfect complement. Returns
  // { tm, model, conditions, assumptions, warnings, parts, upperBound, additiveShift, energies }. tm is NaN, with a
  // warning saying why, for anything that cannot be calculated; letters outside A, C, G, T are never dropped.
  // additiveShift is the advisory °C from additives (null if none); it is never part of tm.
  function tm(seq, cond, opts) {
    const o = opts || {};
    const c = normaliseConditions(cond), s = clean(seq);
    const chk = checkInput(seq, s, c);
    const warnings = chk.fatal.concat(chk.range);
    if (c.saltModel === 'owczarzy') {
      if (!EXPERIMENTAL.owczarzy) warnings.push('The Owczarzy salt model is switched off until its coefficients are verified; the default salt model was used.');
      else {
        warnings.push('Owczarzy salt model: the sodium part was checked against the 2004 paper and the magnesium-dominated equation against the authors\u2019 2008 Nucleic Acids Research paper; only the mixed sodium and magnesium coefficients (when both matter) were checked against an independent implementation, not the Biochemistry 2008 paper.');
        if (s.length < 6 || s.length > 60) warnings.push('The Owczarzy salt correction was tested on duplexes of 6 to 60 base pairs; this one has ' + s.length + '.');
      }
    }
    if (o.upperBound) warnings.push('Contains mismatches or gaps; the Tm of a perfect duplex of these bases is an upper bound.');
    const e = chk.fatal.length ? { tm: NaN, dH: NaN, dS: NaN, dG37: NaN, na: NaN, ceff: NaN } : core(s, c, o.role === 'overlap');
    return {
      tm: e.tm, model: modelId(c), conditions: c, assumptions: describeAssumptions(c), warnings,
      parts: { role: o.role || 'full', seq: s, from: o.from || 0, to: (o.from || 0) + s.length },
      upperBound: !!o.upperBound, additiveShift: additiveShift(c), energies: { dH: e.dH, dS: e.dS, dG37: e.dG37, na: e.na, ceff: e.ceff }
    };
  }

  // A primer with a 5′ tail: `binding` is the part that pairs with the template, `full` is the whole primer
  // against its perfect complement. Give `annealedLength` (3′ bases that pair) or `tail` (5′ bases that do not).
  function tmPrimer(fullSeq, where, cond) {
    const w = where || {}, s = String(fullSeq).toUpperCase().replace(/\s+/g, '');
    const tail = w.annealedLength !== undefined ? Math.max(0, s.length - w.annealedLength) : (w.tail || 0);
    return {
      full: api.tm(s, cond, { role: 'full' }),
      binding: api.tm(s.slice(tail), cond, { role: 'binding', from: tail, upperBound: !!w.upperBound }),
      usedFor: 'binding', tail: s.slice(0, tail)
    };
  }

  // The shared overlap of two joined pieces, as a fully complementary duplex at the overlap concentration
  // (conditions.overlapConc_nM, or the primer concentration when that is not set).
  function tmOverlap(overlapSeq, cond) { return api.tm(overlapSeq, cond, { role: 'overlap' }); }

  // ── annealing guidance: advice, separate from Tm ───────────

  const EXTENSION_C = 72;   // the extension temperature the proofreading rule is capped against
  // Each rule gives the range as offsets from the lower primer Tm. Placeholder numbers: owner choice (spec 04, Q2).
  const ANNEAL_RULES = {
    standard: { from: -5, to: -3, cap: null },
    proofreading: { from: 0, to: 3, cap: EXTENSION_C - 2 },
    none: null
  };

  // Starting-point advice for the annealing step from the pairing-part results of a pair's primers (thermo.tm
  // results, or objects with { tm, upperBound }) and the preset's rule. Not a prediction; wording per spec 04, 8.
  function annealing(results, cond) {
    const c = normaliseConditions(cond), preset = PRESETS[c.preset] || PRESETS.custom;
    const rule = ANNEAL_RULES[preset.annealRule];
    const list = (results || []).filter(r => r && Number.isFinite(r.tm));
    if (!rule) return { suggestion: NaN, text: 'No annealing advice for this preset; follow your polymerase\'s own instructions.', basis: 'preset ' + preset.id };
    if (!list.length) return { suggestion: NaN, text: '', basis: 'no melting temperature available' };
    const low = Math.min(...list.map(r => r.tm));
    let x = low + rule.from, y = low + rule.to;
    if (rule.cap !== null) { y = Math.min(y, rule.cap); x = Math.min(x, y); }
    const text = 'Starting point for annealing: ' + fix(x, 0) + ' to ' + fix(y, 0) + ' °C. This is advice from a general rule for the chosen preset, based on the lower primer Tm of the pairing parts (' + fix(low, 1) + ' °C); follow your polymerase\'s own instructions and optimise with a gradient.' +
      (list.some(r => r.upperBound) ? ' One primer pairs imperfectly; the real Tm is lower.' : '');
    return { suggestion: x, range: [x, y], text, basis: 'lower pairing-part Tm ' + fix(low, 1) + ' °C, preset ' + preset.id };
  }

  // Callers inside this module go through `api` so a test can replace `api.tm` and watch every route.
  const api = {
    tm, tmPrimer, tmOverlap, longDnaTm, duplexDG, stackDG, clean, annealing, additiveShift,
    normaliseConditions, toStored, applyChange, loadConditions, saveConditions, describeConditions, describeAssumptions, detailLines, noteHtml, tipText,
    conditions: normaliseConditions, effectiveMonovalent, freeMg, NN, DEFAULT_CONDITIONS, PRESETS, MODEL_IDS, SALT_MODELS, STRAND_MODELS, EXPERIMENTAL, ADDITIVE_DEFAULTS, ADDITIVE_RANGES, MG_DNTP_K, MG_DNTP_K_CHECK
  };
  return api;
});
