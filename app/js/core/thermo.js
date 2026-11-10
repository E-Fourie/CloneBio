// The one place that evaluates a melting temperature (Tm). Everything that shows or uses a Tm calls this module.
//
// Model: unified nearest-neighbour parameters of SantaLucia (1998, Proc Natl Acad Sci USA 95:1460-1465, table 1),
// two-state Tm equation, salt correction of that paper (0.368 per phosphate pair) applied to an effective
// monovalent concentration that counts magnesium after the dNTPs have bound their share (the form of
// von Ahsen, Wittwer and Schutz 2001, Clin Chem 47:1956-1961). Concentration term of Marky and Breslauer (1987).
//
// NN values, initiation terms and the 0.368 and 120 coefficients below were transcribed from memory of those papers;
// they are frozen by the regression pins and the reference fixture in test/, but have NOT been re-checked against
// the printed tables (spec 04, 2.1). Mark: VERIFY.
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

  const DEFAULT_CONDITIONS = { mono: 50, mg: 1.5, dntp: 0.8, conc: 500 };   // mM, mM, mM (total), nM (each primer)

  const clean = s => String(s).toUpperCase().replace(/[^ACGT]/g, '');

  function conditions(c) { return Object.assign({}, DEFAULT_CONDITIONS, c || {}); }

  // Sodium equivalent of the salts in the reaction, in mM. Magnesium counts only after the dNTPs, which bind
  // it, have taken their share.
  function effectiveMonovalent(c) {
    const free = c.mg - c.dntp;
    return c.mono + (free > 0 ? 120 * Math.sqrt(free) : 0);
  }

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

  // The arithmetic of the model, on cleaned input. Returns the number only.
  function coreTm(s, c) {
    if (s.length < 2) return NaN;
    let { dH, dS } = sums(s);
    const selfComplementary = dna.reverseComplement(s) === s;
    if (selfComplementary) dS += SYMMETRY_DS;
    dS += 0.368 * (s.length - 1) * Math.log(effectiveMonovalent(c) / 1000);      // salt, per phosphate
    const ct = (c.conc * 1e-9) / (selfComplementary ? 1 : 4);
    return (dH * 1000) / (dS + R * Math.log(ct)) - 273.15;
  }

  // The long-DNA formula (Tm = 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length): a rough guide for long duplexes.
  function longDnaTm(gcPercent, length, cond) {
    const c = conditions(cond);
    return 81.5 + 16.6 * Math.log10(Math.max(1e-3, effectiveMonovalent(c) / 1000)) + 0.41 * gcPercent - 675 / length;
  }

  const MODEL = 'sl98+vonahsen';

  function describeAssumptions(c) {
    return [
      'Nearest-neighbour set: SantaLucia 1998 (unified)',
      'Na+ equivalent ' + (Math.round(effectiveMonovalent(c) * 10) / 10) + ' mM (' + c.mono + ' mM + Mg2+ ' + Math.max(0, c.mg - c.dntp) + ' mM free after dNTP)',
      'No dangling ends, terminal mismatches or internal mismatches'
    ];
  }

  const RANGE_NOTE = ' This is outside the range the published correction was fitted to; treat the number as a rough guide.';

  // Checks on the input and the conditions. Returns { fatal: [..], range: [..] }: fatal problems give NaN.
  function checkInput(raw, s, c) {
    const fatal = [], range = [];
    const compact = String(raw).toUpperCase().replace(/\s+/g, '');
    if (s.length !== compact.length) fatal.push('The sequence has letters other than A, C, G and T (such as N or U), so no melting temperature is calculated.');
    else if (s.length < 2) fatal.push('A melting temperature needs at least 2 bases.');
    const bad = k => !(Number.isFinite(c[k]));
    if (bad('mono') || bad('mg') || bad('dntp') || bad('conc')) fatal.push('A salt or concentration setting is not a number.');
    else {
      if (c.conc <= 0) fatal.push('The primer concentration must be above zero.');
      if (c.mono < 0 || c.mg < 0 || c.dntp < 0) fatal.push('Salt and dNTP amounts cannot be negative.');
      else if (!(effectiveMonovalent(c) > 0)) fatal.push('There is no salt (monovalent ions or free Mg2+) in the conditions, so no melting temperature is calculated.');
    }
    if (!fatal.length) {
      const na = effectiveMonovalent(c), free = Math.max(0, c.mg - c.dntp);
      if (na < 50 - 1e-9 || na > 1100) range.push('The sodium equivalent (' + Math.round(na * 10) / 10 + ' mM) is outside 50 to 1100 mM.' + RANGE_NOTE);
      if (free > 10) range.push('Free Mg2+ above 10 mM.' + RANGE_NOTE);
      if (free === 0 && c.mono < 20) range.push('Very little salt (no free Mg2+ and under 20 mM monovalent).' + RANGE_NOTE);
      if (s.length < 8 || s.length > 60) range.push('A length of ' + s.length + ' bases is outside 8 to 60.' + RANGE_NOTE);
      if (c.conc < 10 || c.conc > 10000) range.push('A primer concentration of ' + c.conc + ' nM is outside 10 nM to 10 µM.' + RANGE_NOTE);
    }
    return { fatal, range };
  }

  // Melting temperature of `seq` paired with its perfect complement. Returns
  // { tm, model, conditions, assumptions, warnings, parts, upperBound, additiveShift }. tm is NaN, with a
  // warning saying why, for anything that cannot be calculated; letters outside A, C, G, T are never dropped.
  function tm(seq, cond, opts) {
    const o = opts || {};
    const c = conditions(cond), s = clean(seq);
    const chk = checkInput(seq, s, c);
    const warnings = chk.fatal.concat(chk.range);
    if (o.upperBound) warnings.push('Contains mismatches or gaps; the Tm of a perfect duplex of these bases is an upper bound.');
    return {
      tm: chk.fatal.length ? NaN : coreTm(s, c), model: MODEL, conditions: c, assumptions: describeAssumptions(c), warnings,
      parts: { role: o.role || 'full', seq: s, from: o.from || 0, to: (o.from || 0) + s.length },
      upperBound: !!o.upperBound, additiveShift: null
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

  // The shared overlap of two joined pieces, as a fully complementary duplex.
  function tmOverlap(overlapSeq, cond) { return api.tm(overlapSeq, cond, { role: 'overlap' }); }

  // Callers inside this module go through `api` so a test can replace `api.tm` and watch every route.
  const api = { tm, tmPrimer, tmOverlap, longDnaTm, duplexDG, stackDG, clean, conditions, effectiveMonovalent, describeAssumptions, NN, DEFAULT_CONDITIONS, MODEL_IDS: [MODEL] };
  return api;
});
