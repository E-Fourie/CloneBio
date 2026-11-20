// Primer maths: melting temperature, quality checks, and estimates of hairpin and dimer stability (from the fold in fold.js).
//
// Melting temperature is computed in thermo.js (the only place that evaluates it); `tm` here is a number-only
// wrapper. Hairpin and dimer free energies are estimates from a nearest-neighbour fold, for ranking and flagging;
// they are not a full thermodynamic fold.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const fold = (typeof module === 'object' && module.exports) ? require('./fold.js') : root.CloneBio.fold;
  const api = factory(dna, thermo, fold);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primers = api;
})(typeof self !== 'undefined' ? self : this, function (dna, thermo, fold) {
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

  // Estimated ΔG (kcal/mol) of the most stable way two oligos can pair, and of the best hairpin, from the nearest-neighbour fold in
  // fold.js (stacks from thermo.js). dimerEstimate returns { dg, length, endsAt3 }: endsAt3 says the paired stretch reaches the last
  // base of `a`, so a primer extended from there could copy the other. hairpinEstimate returns { dg, stem, loop }. More negative
  // means stickier. The names and shapes are the old ones; fold.js has the detail (pairs, structure).
  function dimerEstimate(a, b) { const r = fold.dimer(a, b); return { dg: r.dg, length: r.length, endsAt3: r.endsAt3 }; }
  function hairpinEstimate(seq) { const r = fold.hairpin(seq); return { dg: r.dg, stem: r.stem, loop: r.loop }; }

  // Everything worth knowing about one primer, with plain-language warnings. The sequence given is taken to be the part
  // that pairs with the template, so its Tm is the 'binding' Tm (tmInfo has the model, conditions and warnings).
  function describe(seq, cond) {
    const s = clean(seq), warnings = [];
    const tmInfo = thermo.tm(seq, cond, { role: 'binding' }), t = tmInfo.tm, gc = gcPercent(s);
    const last5 = s.slice(-5), clamp = (last5.match(/[GC]/g) || []).length;
    const self = dimerEstimate(s, s), hp = hairpinEstimate(s), threePrime = fold.threePrimeStability(s);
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
    if (threePrime < -9) warnings.push('The last 5 bases are very stable (about ' + threePrime.toFixed(1) + ' kcal/mol); a 3′ end this sticky can mis-prime.');
    return { seq: s, length: s.length, tm: t, tmInfo, gc, clamp, selfDimer: self, hairpin: hp, threePrime, warnings };
  }

  // Length, GC content and melting temperature of any piece of DNA. Short pieces (8 to 120 bases of A, C, G and T) use the
  // nearest-neighbour method like primers, marked rough above 60 bases (the method was tested up to 60); longer ones use the
  // GC-content formula for long duplexes (Tm = 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length), also a rough guide. The result
  // names the method: `label` is the short wording for a status bar, `note` the sentence for a tooltip or footer, `rough` is true
  // above 60 bases. Owner decision 2026-11-21 (spec 04, Q6): nearest-neighbour to 120 bases.
  function dnaFacts(text, cond) {
    const s = String(text || '').toUpperCase().replace(/[^A-Z]/g, ''), acgt = s.replace(/[^ACGT]/g, '');
    const gc = acgt.length ? (acgt.replace(/[^GC]/g, '').length / acgt.length) * 100 : NaN;
    let t = NaN, method = '', label = '', note = '', rough = false, info = null;
    if (acgt.length >= 8 && acgt.length === s.length && acgt.length <= 120) {
      info = thermo.tm(acgt, cond, { role: 'full' }); t = info.tm; method = 'nearest-neighbour'; label = 'nearest-neighbour';
      note = thermo.describeConditions(cond, info).tooltip;
      if (acgt.length > 60) { rough = true; label = 'nearest-neighbour (rough above 60 bases)'; note += ' The nearest-neighbour method was tested on pieces up to 60 bases; for this length treat the number as a rough guide.'; }
    } else if (acgt.length > 120) {
      t = thermo.longDnaTm(gc, acgt.length, cond); method = 'GC formula for long DNA'; label = 'long-DNA formula (rough)'; rough = true;
      note = 'Tm from the long-DNA formula 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length with a sodium equivalent of ' + (Math.round(thermo.effectiveMonovalent(cond) * 10) / 10) + ' mM. A rough guide only; it does not agree exactly with the nearest-neighbour value used for shorter pieces.';
    }
    return { length: s.length, gc, tm: t, method, label, note, rough, info };
  }

  // The Wallace rule: Tm = 2 (A + T) + 4 (G + C) degrees C, a rough figure for a short oligonucleotide (Wallace RB et al. 1979, Nucleic Acids Res 6:3543-3557).
  // It ignores salt and strand concentration and is meant for oligonucleotides of about 14 bases or fewer, so it is offered as a quick estimate,
  // never as the Tm shown for a primer. Ambiguity codes are not counted (returned in `skipped`).
  function wallace(seq) {
    let at = 0, gc = 0, skipped = 0;
    for (const c of String(seq).toUpperCase()) { if (c === 'A' || c === 'T') at++; else if (c === 'G' || c === 'C') gc++; else skipped++; }
    return 2 * at + 4 * gc;
  }

  return { wallace, dnaFacts, NN, DEFAULT_CONDITIONS, conditions, effectiveMonovalent, tm, duplexDG, gcPercent, longestRun, longestDinucRepeat, dimerEstimate, hairpinEstimate, describe, clean };
});
