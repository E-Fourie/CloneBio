// Primer maths: melting temperature, quality checks, and estimates of hairpin and dimer stability.
//
// Melting temperature is computed in thermo.js (the only place that evaluates it); `tm` here is a number-only
// wrapper. Hairpin and dimer free energies are estimates from stacking energies, for ranking and flagging;
// they are not a full thermodynamic fold.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const api = factory(dna, thermo);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primers = api;
})(typeof self !== 'undefined' ? self : this, function (dna, thermo) {
  const NN = thermo.NN, DEFAULT_CONDITIONS = thermo.DEFAULT_CONDITIONS;
  const clean = thermo.clean, effectiveMonovalent = thermo.effectiveMonovalent;
  // the old four-field conditions with defaults filled in (the stored shape); the model itself reads schema 2
  const conditions = c => Object.assign({}, DEFAULT_CONDITIONS, c || {});
  const duplexDG = thermo.duplexDG, stackDG = thermo.stackDG;

  // Melting temperature in °C of `seq` paired with its perfect complement: a number. The full result (model,
  // conditions, warnings, role) is thermo.tm; this wrapper keeps the old contract for existing callers.
  function tm(seq, cond) { return thermo.tm(seq, cond).tm; }

  const gcPercent = seq => { const s = clean(seq); return s.length ? (100 * (s.match(/[GC]/g) || []).length) / s.length : 0; };

  // Longest run of one base, and of a two-base repeat (such as ATATAT), as counts of bases.
  function longestRun(s) { let best = 0, run = 0; for (let i = 0; i < s.length; i++) { run = i && s[i] === s[i - 1] ? run + 1 : 1; best = Math.max(best, run); } return best; }
  function longestDinucRepeat(s) {
    let best = 0;
    for (let i = 0; i + 3 < s.length; i++) {
      if (s[i] === s[i + 1]) continue;
      let k = 2;
      while (i + k < s.length && s[i + k] === s[i + (k % 2)]) k++;
      best = Math.max(best, k);
    }
    return best;
  }

  const MISMATCH = 1.0;     // kcal/mol added for an internal mismatch
  const INIT = 0.98;        // kcal/mol to start a helix

  // Estimated ΔG (kcal/mol) of the most stable way two oligos can pair: a paired stretch of at least 3 bases,
  // read along one diagonal, allowing up to two internal mismatches that each cost MISMATCH. Returns
  // { dg, length, endsAt3 }; endsAt3 says the stretch reaches the last base of `a`, so a primer extended from
  // there could copy the other. More negative means stickier.
  function dimerEstimate(a, b) {
    const x = clean(a), y = dna.reverseComplement(clean(b));
    let best = { dg: 0, length: 0, endsAt3: false };
    for (let shift = -(y.length - 1); shift < x.length; shift++) {
      let cur = null, prevMatch = false;
      for (let i = 0; i < x.length; i++) {
        const j = i - shift;
        if (j < 0 || j >= y.length) { cur = null; prevMatch = false; continue; }
        if (x[i] !== y[j]) {
          if (cur) { cur.e += MISMATCH; cur.mm++; if (cur.mm > 2 || cur.e > 0) cur = null; }
          prevMatch = false;
          continue;
        }
        if (!cur) cur = { e: INIT, len: 1, mm: 0 };
        else { cur.e += prevMatch ? stackDG(x[i - 1], x[i]) : 0.5 * stackDG(x[i - 1], x[i]); cur.len++; }
        prevMatch = true;
        if (cur.len >= 3 && cur.e < best.dg) best = { dg: cur.e, length: cur.len, endsAt3: i === x.length - 1 };
      }
    }
    return best;
  }

  // Estimated ΔG of the best hairpin: a stem of at least 3 pairs (one internal mismatch allowed) closing a
  // loop of 3 to 12 bases.
  const LOOP = { 3: 3.5, 4: 3.5, 5: 3.3, 6: 4.0, 7: 4.2, 8: 4.3, 9: 4.5, 10: 4.6 };
  const loopPenalty = l => (LOOP[l] !== undefined ? LOOP[l] : 4.6 + 0.3 * Math.log(l / 10));
  function hairpinEstimate(seq) {
    const s = clean(seq), n = s.length;
    let best = { dg: 0, stem: 0, loop: 0 };
    for (let a0 = 0; a0 < n; a0++) {
      for (let loop = 3; loop <= 12; loop++) {
        const b0 = a0 + loop + 1;
        if (b0 >= n) break;
        if (dna.COMPLEMENT[s[a0]] !== s[b0]) continue;
        let e = loopPenalty(loop), mm = 0, pairs = 1;
        for (let k = 1; a0 - k >= 0 && b0 + k < n; k++) {
          const a = a0 - k, b = b0 + k;
          if (dna.COMPLEMENT[s[a]] === s[b]) { e += stackDG(s[a], s[a + 1]); pairs++; if (pairs >= 3 && e < best.dg) best = { dg: e, stem: pairs, loop }; } else { mm++; if (mm > 1) break; e += MISMATCH; }
        }
      }
    }
    return best;
  }

  // Everything worth knowing about one primer, with plain-language warnings. The sequence given is taken to be the part
  // that pairs with the template, so its Tm is the 'binding' Tm (tmInfo has the model, conditions and warnings).
  function describe(seq, cond) {
    const s = clean(seq), warnings = [];
    const tmInfo = thermo.tm(seq, cond, { role: 'binding' }), t = tmInfo.tm, gc = gcPercent(s);
    const last5 = s.slice(-5), clamp = (last5.match(/[GC]/g) || []).length;
    const self = dimerEstimate(s, s), hp = hairpinEstimate(s);
    if (s.length !== String(seq).toUpperCase().replace(/\s+/g, '').length) warnings.push('Letters other than A, C, G and T were left out of the checks below, and no melting temperature is given.');
    if (s.length < 15) warnings.push('Short: under 15 bases may bind many places.');
    if (gc < 35 || gc > 65) warnings.push('GC content ' + gc.toFixed(0) + '% is outside 35–65%.');
    if (clamp === 0) warnings.push('The last 5 bases have no G or C, so the 3′ end may bind weakly.');
    if (clamp === 5) warnings.push('The last 5 bases are all G/C; a very strong 3′ end can mis-prime.');
    if (longestRun(s) >= 5) warnings.push('A run of ' + longestRun(s) + ' of the same base.');
    if (longestDinucRepeat(s) >= 8) warnings.push('A repeat of two bases (such as ATATATAT).');
    if (self.endsAt3 && self.dg <= -6) warnings.push('The 3′ end can pair with another copy of this primer (self-dimer, about ' + self.dg.toFixed(1) + ' kcal/mol).');
    else if (self.dg <= -9) warnings.push('Can pair with itself (self-dimer, about ' + self.dg.toFixed(1) + ' kcal/mol).');
    if (hp.dg <= -3) warnings.push('Can fold back on itself (hairpin, about ' + hp.dg.toFixed(1) + ' kcal/mol).');
    return { seq: s, length: s.length, tm: t, tmInfo, gc, clamp, selfDimer: self, hairpin: hp, warnings };
  }

  // Length, GC content and melting temperature of any piece of DNA. Short pieces (8 to 70 bases of A, C, G and T) use the
  // nearest-neighbour method like primers; longer ones the GC-content formula for long duplexes
  // (Tm = 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length), which is only a rough guide. The two methods give
  // different numbers where they meet (a step of about 1.7 °C between 70 and 71 bases), so the result names the method:
  // `label` is the short wording for a status bar, `note` the sentence for a tooltip or footer, `rough` is true for the formula.
  // Whether to extend the nearest-neighbour method to 120 bases is an open owner decision (spec 04, Q6); not changed here.
  function dnaFacts(text, cond) {
    const s = String(text || '').toUpperCase().replace(/[^A-Z]/g, ''), acgt = s.replace(/[^ACGT]/g, '');
    const gc = acgt.length ? (acgt.replace(/[^GC]/g, '').length / acgt.length) * 100 : NaN;
    let t = NaN, method = '', label = '', note = '', rough = false, info = null;
    if (acgt.length >= 8 && acgt.length === s.length && acgt.length <= 70) {
      info = thermo.tm(acgt, cond, { role: 'full' }); t = info.tm; method = 'nearest-neighbour'; label = 'nearest-neighbour';
      note = thermo.describeConditions(cond, info).tooltip;
    } else if (acgt.length > 70) {
      t = thermo.longDnaTm(gc, acgt.length, cond); method = 'GC formula for long DNA'; label = 'long-DNA formula (rough)'; rough = true;
      note = 'Tm from the long-DNA formula 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length with a sodium equivalent of ' + (Math.round(thermo.effectiveMonovalent(cond) * 10) / 10) + ' mM. A rough guide only; it does not agree exactly with the nearest-neighbour value used for shorter pieces.';
    }
    return { length: s.length, gc, tm: t, method, label, note, rough, info };
  }

  return { dnaFacts, NN, DEFAULT_CONDITIONS, conditions, effectiveMonovalent, tm, duplexDG, gcPercent, longestRun, longestDinucRepeat, dimerEstimate, hairpinEstimate, describe, clean };
});
