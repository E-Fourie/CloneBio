// Primer maths: melting temperature, quality checks, and estimates of hairpin and dimer stability.
//
// Melting temperature uses the unified nearest-neighbour parameters of SantaLucia (1998) with the salt
// correction of that paper, applied to an effective monovalent concentration that counts magnesium
// (minus what the dNTPs bind) the way Primer3 does. Values agree with Primer3 to a few hundredths of a
// degree. Hairpin and dimer free energies are estimates from stacking energies (typically within about
// 1 kcal/mol of Primer3's full calculation), for ranking and flagging; they are not a full thermodynamic fold.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primers = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const R = 1.9872;   // cal / (K mol)

  // Nearest-neighbour enthalpy (kcal/mol) and entropy (cal/K/mol) for a stacked pair, read 5'→3' on one strand
  // (SantaLucia 1998, table 1).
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

  // Melting temperature in °C of `seq` (A, C, G, T only) paired with its perfect complement.
  function tm(seq, cond) {
    const s = clean(seq), c = conditions(cond);
    if (s.length < 2) return NaN;
    let dH = 0, dS = 0;
    for (let i = 0; i + 1 < s.length; i++) { const p = NN[s.slice(i, i + 2)]; dH += p[0]; dS += p[1]; }
    for (const end of [s[0], s[s.length - 1]]) { const t = end === 'G' || end === 'C' ? INIT_GC : INIT_AT; dH += t[0]; dS += t[1]; }
    const selfComplementary = dna.reverseComplement(s) === s;
    if (selfComplementary) dS += SYMMETRY_DS;
    dS += 0.368 * (s.length - 1) * Math.log(effectiveMonovalent(c) / 1000);      // salt, per phosphate
    const ct = (c.conc * 1e-9) / (selfComplementary ? 1 : 4);
    return (dH * 1000) / (dS + R * Math.log(ct)) - 273.15;
  }

  // Free energy (kcal/mol, 37 °C) of a perfectly paired stretch: stacks plus initiation.
  function duplexDG(seq) {
    const s = clean(seq);
    if (s.length < 2) return 0;
    let dH = 0, dS = 0;
    for (let i = 0; i + 1 < s.length; i++) { const p = NN[s.slice(i, i + 2)]; dH += p[0]; dS += p[1]; }
    for (const end of [s[0], s[s.length - 1]]) { const t = end === 'G' || end === 'C' ? INIT_GC : INIT_AT; dH += t[0]; dS += t[1]; }
    return dH - (310.15 * dS) / 1000;
  }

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

  // Free energy (kcal/mol, 37 °C) of the stack of two neighbouring pairs, from the same nearest-neighbour table.
  const stackDG = (a, b) => { const t = NN[a + b]; return t[0] - (310.15 * t[1]) / 1000; };
  const MISMATCH = 1.0;     // kcal/mol added for an internal mismatch
  const INIT = 0.98;        // kcal/mol to start a helix

  // Estimated ΔG (kcal/mol) of the most stable way two oligos can pair: a paired stretch of at least 3 bases,
  // read along one diagonal, allowing up to two internal mismatches that each cost MISMATCH. Returns
  // { dg, length, endsAt3 }; endsAt3 says the stretch reaches the last base of `a`, so a primer extended from
  // there could copy the other. More negative means stickier. Typically within about 1 kcal/mol of Primer3.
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

  // Everything worth knowing about one primer, with plain-language warnings.
  function describe(seq, cond) {
    const s = clean(seq), warnings = [];
    const t = tm(s, cond), gc = gcPercent(s);
    const last5 = s.slice(-5), clamp = (last5.match(/[GC]/g) || []).length;
    const self = dimerEstimate(s, s), hp = hairpinEstimate(s);
    if (s.length < 15) warnings.push('Short: under 15 bases may bind many places.');
    if (s.length > 35) warnings.push('Long: over 35 bases is expensive and rarely needed.');
    if (gc < 35 || gc > 65) warnings.push('GC content ' + gc.toFixed(0) + '% is outside 35–65%.');
    if (clamp === 0) warnings.push('The last 5 bases have no G or C, so the 3′ end may bind weakly.');
    if (clamp === 5) warnings.push('The last 5 bases are all G/C; a very strong 3′ end can mis-prime.');
    if (longestRun(s) >= 5) warnings.push('A run of ' + longestRun(s) + ' of the same base.');
    if (longestDinucRepeat(s) >= 8) warnings.push('A repeat of two bases (such as ATATATAT).');
    if (self.endsAt3 && self.dg <= -6) warnings.push('The 3′ end can pair with another copy of this primer (self-dimer, about ' + self.dg.toFixed(1) + ' kcal/mol).');
    else if (self.dg <= -9) warnings.push('Can pair with itself (self-dimer, about ' + self.dg.toFixed(1) + ' kcal/mol).');
    if (hp.dg <= -3) warnings.push('Can fold back on itself (hairpin, about ' + hp.dg.toFixed(1) + ' kcal/mol).');
    return { seq: s, length: s.length, tm: t, gc, clamp, selfDimer: self, hairpin: hp, warnings };
  }

  // Length, GC content and melting temperature of any piece of DNA. Short pieces (up to 70 bases of A, C, G and T) use the
  // nearest-neighbour method like primers; longer ones the GC-content formula for long duplexes
  // (Tm = 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length), which is only a rough guide.
  function dnaFacts(text, cond) {
    const s = String(text || '').toUpperCase().replace(/[^A-Z]/g, ''), acgt = s.replace(/[^ACGT]/g, '');
    const gc = acgt.length ? (acgt.replace(/[^GC]/g, '').length / acgt.length) * 100 : NaN;
    let t = NaN, method = '';
    if (acgt.length >= 8 && acgt.length === s.length && acgt.length <= 70) { t = tm(acgt, cond); method = 'nearest-neighbour'; }
    else if (acgt.length > 70) { const c = conditions(cond); t = 81.5 + 16.6 * Math.log10(Math.max(1e-3, effectiveMonovalent(c) / 1000)) + 0.41 * gc - 675 / acgt.length; method = 'GC formula for long DNA'; }
    return { length: s.length, gc, tm: t, method };
  }

  return { dnaFacts, NN, DEFAULT_CONDITIONS, conditions, effectiveMonovalent, tm, duplexDG, gcPercent, longestRun, longestDinucRepeat, dimerEstimate, hairpinEstimate, describe, clean };
});
