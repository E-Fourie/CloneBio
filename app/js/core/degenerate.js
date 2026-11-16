// Degenerate-codon library design: what a degenerate codon encodes, how many clones to pick, and which codon to use.
//
// Coverage maths (uniform library, N equally likely variants, T clones picked):
//   P(one given variant is present) = 1 - (1 - 1/N)^T, so for a chosen probability P the clones needed are
//   T = ln(1 - P) / ln(1 - 1/N)            (Bosley AD, Ostermeier M. Biomol Eng 2005;22:57-61, "Mathematical expressions useful in the
//                                           construction, description and evaluation of protein libraries")
// For variants of unequal frequency p_i: expected fraction present = mean of 1 - (1 - p_i)^T, and the chance that every variant is
// present is approximated by the product of (1 - (1 - p_i)^T) (treating variants as independent, a standard approximation).
//
// Named mixtures: "22c-trick" NDT, VHG and TGG in the ratio 12:9:1 (Kille S, et al. ACS Synth Biol 2013;2:83-92) and
// "small-intelligent" NDT, VMA, ATG and TGG in the ratio 12:6:1:1 (Tang L, et al. Chem Biol 2012 "Small-intelligent" libraries).
// Their ratios here are the published ratios of the oligonucleotides to mix; no other claim is made about them.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).degenerate = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const IUPAC_LETTERS = Object.keys(dna.IUPAC);
  const AMINO = 'ACDEFGHIKLMNPQRSTVWY';
  const LIMITS = { maxExpand: 4096 };

  const SCHEMES = {
    NNN: { codons: [['NNN', 1]], about: 'All 64 codons: every amino acid, three stops.' },
    NNK: { codons: [['NNK', 1]], about: 'K is G or T: 32 codons, all 20 amino acids, one stop (TAG).' },
    NNS: { codons: [['NNS', 1]], about: 'S is G or C: 32 codons, all 20 amino acids, one stop (TAG).' },
    NDT: { codons: [['NDT', 1]], about: 'D is A, G or T: 12 codons for 12 amino acids, no stop.' },
    DBK: { codons: [['DBK', 1]], about: 'D is A, G or T; B is C, G or T; K is G or T: 18 codons, 12 amino acids, no stop.' },
    '22c': { codons: [['NDT', 12], ['VHG', 9], ['TGG', 1]], about: 'The 22c-trick: NDT, VHG and TGG mixed 12:9:1 give all 20 amino acids with fewer redundant codons (Kille et al. 2013).' },
    'small-intelligent': { codons: [['NDT', 12], ['VMA', 6], ['ATG', 1], ['TGG', 1]], about: 'NDT, VMA, ATG and TGG mixed 12:6:1:1 (Tang et al. 2012).' }
  };

  function expandCodon(codon) {
    const c = String(codon).toUpperCase();
    if (!/^[ACGTRYSWKMBDHVN]{3}$/.test(c)) throw new Error('A codon is three letters from A, C, G, T and the IUPAC codes; got "' + codon + '".');
    const out = [];
    for (const a of dna.IUPAC[c[0]]) for (const b of dna.IUPAC[c[1]]) for (const d of dna.IUPAC[c[2]]) out.push(a + b + d);
    return out;
  }

  // frequencies by amino acid ('*' for stop) of a list of [codon, weight] parts; every real codon inside a part has equal weight
  function mixtureFreq(parts) {
    const total = parts.reduce((s, p) => s + p[1], 0), freq = {}, codonCount = {};
    for (const [codon, weight] of parts) {
      const list = expandCodon(codon);
      for (const x of list) { const aa = dna.CODON[x]; freq[aa] = (freq[aa] || 0) + (weight / total) / list.length; codonCount[aa] = (codonCount[aa] || 0) + 1; }
    }
    return { freq, codonCount };
  }

  // What a degenerate codon (or a named scheme) encodes.
  // { name, codons (number of real codons), perAa: { aa: codons }, aas (amino acids, sorted, no stop), nAA, stops, pStop, freq: { aa: share }, minFreq, maxFreq, about }
  function analyse(codonOrScheme) {
    const key = String(codonOrScheme);
    const scheme = SCHEMES[key] || SCHEMES[key.toUpperCase()] || { codons: [[key, 1]], about: '' };
    const { freq, codonCount } = mixtureFreq(scheme.codons);
    const aas = Object.keys(freq).filter(a => a !== '*').sort();
    const perAa = {}; for (const a of Object.keys(codonCount)) perAa[a] = codonCount[a];
    const shares = aas.map(a => freq[a]);
    return {
      name: key, codons: scheme.codons.reduce((s, p) => s + expandCodon(p[0]).length, 0), perAa, aas, nAA: aas.length,
      stops: perAa['*'] || 0, pStop: freq['*'] || 0, freq, minFreq: shares.length ? Math.min(...shares) : 0, maxFreq: shares.length ? Math.max(...shares) : 0, about: scheme.about,
      mixture: scheme.codons.length > 1
    };
  }

  // ── coverage ──────────────────────────────────────────────

  // Clones needed so that one given variant, among N equally likely ones, is present with probability P.
  function clonesForCoverage(N, P) {
    if (!(N >= 1) || !(P > 0 && P < 1)) return NaN;
    if (N === 1) return 1;
    return Math.ceil(Math.log(1 - P) / Math.log(1 - 1 / N) - 1e-9);
  }
  // The same for one variant with frequency p.
  function clonesForVariant(p, P) { return !(p > 0 && p < 1) || !(P > 0 && P < 1) ? NaN : Math.ceil(Math.log(1 - P) / Math.log(1 - p) - 1e-9); }
  // Expected fraction of the variants present among T clones; `freqs` is a list of variant frequencies.
  function expectedCoverage(freqs, T) { return freqs.length ? freqs.reduce((s, p) => s + (1 - Math.pow(1 - p, T)), 0) / freqs.length : NaN; }
  // Smallest T so that every variant is present with probability P (independence approximation), by doubling then bisection.
  function clonesForAll(freqs, P) {
    if (!freqs.length || !(P > 0 && P < 1)) return NaN;
    const ok = T => { let lp = 0; for (const p of freqs) lp += Math.log(1 - Math.pow(1 - p, T)); return lp >= Math.log(P); };
    let hi = 1; while (!ok(hi)) { hi *= 2; if (hi > 1e12) return Infinity; }
    let lo = Math.floor(hi / 2);
    while (hi - lo > 1) { const mid = Math.floor((lo + hi) / 2); if (ok(mid)) hi = mid; else lo = mid; }
    return hi;
  }

  // The library made by several sites, each with a scheme. `schemes` is a list of scheme names or codons.
  // { sites, variantsDna, variantsProtein, pStop (chance a clone has a stop at any site), clonesAny (95% of one given protein variant, equal-share approximation),
  //   clonesRarest (95% of the rarest protein variant), note }
  function multiSite(schemes, opts) {
    const P = (opts && opts.coverage) || 0.95;
    const a = schemes.map(analyse);
    const variantsDna = a.reduce((s, x) => s * x.codons, 1), variantsProtein = a.reduce((s, x) => s * x.nAA, 1);
    const pNoStop = a.reduce((s, x) => s * (1 - x.pStop), 1);
    const pmin = a.reduce((s, x) => s * x.minFreq / Math.max(1e-12, 1 - x.pStop), 1);   // rarest protein variant among the stop-free clones
    return {
      sites: a.length, variantsDna, variantsProtein, pStop: 1 - pNoStop, coverage: P,
      clonesDna: clonesForCoverage(variantsDna, P), clonesProtein: clonesForCoverage(variantsProtein, P),
      clonesRarest: clonesForVariant(pmin * pNoStop, P),
      note: 'Clones needed for ' + Math.round(P * 100) + '% chance that one given variant is present: ln(1-P)/ln(1-1/N) (Bosley and Ostermeier 2005). clonesProtein treats every amino-acid variant as equally likely; clonesRarest uses the rarest variant.'
    };
  }

  // ── choosing a codon ──────────────────────────────────────

  // The degenerate codon that encodes every amino acid in `want` (a string of one-letter codes) with the fewest others.
  // opts: { maxExtra (amino acids encoded that were not wanted, default: no limit), allowStop (default false) }.
  // Ranking: fewest extra amino acids, then no stops, then fewest codons. Ties are broken alphabetically so the answer is repeatable.
  function findCodon(opts) {
    const want = new Set(String(opts.want || '').toUpperCase().split('').filter(a => AMINO.includes(a)));
    if (!want.size) return null;
    const maxExtra = opts.maxExtra == null ? Infinity : opts.maxExtra;
    let best = null;
    for (const a of IUPAC_LETTERS) for (const b of IUPAC_LETTERS) for (const c of IUPAC_LETTERS) {
      const codon = a + b + c, list = expandCodon(codon), enc = new Set(list.map(x => dna.CODON[x]));
      if (![...want].every(w => enc.has(w))) continue;
      const stops = list.filter(x => dna.CODON[x] === '*').length;
      if (stops && !opts.allowStop) continue;
      const extra = [...enc].filter(x => x !== '*' && !want.has(x)).length;
      if (extra > maxExtra) continue;
      const cand = { codon, extra, stops, codons: list.length, aas: [...enc].filter(x => x !== '*').sort() };
      if (!best || extra < best.extra || (extra === best.extra && (stops < best.stops || (stops === best.stops && (cand.codons < best.codons || (cand.codons === best.codons && codon < best.codon)))))) best = cand;
    }
    return best;
  }

  // The real sequences behind a primer that carries IUPAC codes; throws above `limit` (default 4096) so a library is never expanded by accident.
  function expandPrimer(seq, limit) {
    const s = String(seq).toUpperCase(), max = limit || LIMITS.maxExpand;
    let size = 1;
    for (const ch of s) { if (!dna.IUPAC[ch]) throw new Error('"' + ch + '" is not a base or IUPAC code.'); size *= dna.IUPAC[ch].length; if (size > max) throw new Error('This primer stands for more than ' + max + ' sequences.'); }
    let out = [''];
    for (const ch of s) { const next = []; for (const x of out) for (const b of dna.IUPAC[ch]) next.push(x + b); out = next; }
    return out;
  }

  return { LIMITS, SCHEMES, AMINO, expandCodon, analyse, mixtureFreq, clonesForCoverage, clonesForVariant, expectedCoverage, clonesForAll, multiSite, findCodon, expandPrimer };
});
