// Properties of a protein sequence: mass, charge and isoelectric point, extinction coefficient, hydropathy, stability.
//
//   const P = CloneBio.protein;
//   P.properties('MKT...')  -> { length, mass, pI, charge7, extinctionReduced, extinctionOxidised, gravy, instability,
//                                aliphatic, composition, unknown[] }
//   P.hydropathy(seq, 9)    -> per-residue Kyte-Doolittle values averaged over a window (null near the ends)
//
// Letters that are not one of the 20 standard amino acids (X, B, Z, U, * and so on) are left out of every figure and
// reported in `unknown`, so a number is never quietly wrong because of them.
// The methods follow ExPASy ProtParam and Biopython's ProtParam, and are checked against Biopython in the tests.
(function (root, factory) {
  const data = (typeof module === 'object' && module.exports) ? require('../data/protein-constants.js') : root.CloneBioData.protein;
  const api = factory(data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).protein = api;
})(typeof self !== 'undefined' ? self : this, function (D) {
  const STANDARD = 'ACDEFGHIKLMNPQRSTVWY';
  const isStandard = new Set(STANDARD);

  // Upper-case residues only, with what was left out.
  function clean(seq) {
    const letters = String(seq == null ? '' : seq).toUpperCase().replace(/[\s\d-]/g, '');
    let kept = '';
    const unknown = {};
    for (const c of letters) { if (isStandard.has(c)) kept += c; else unknown[c] = (unknown[c] || 0) + 1; }
    return { seq: kept, unknown: Object.keys(unknown).sort().map(k => k + (unknown[k] > 1 ? ' ×' + unknown[k] : '')) };
  }

  function counts(seq) {
    const c = {};
    for (const a of STANDARD) c[a] = 0;
    for (const a of seq) c[a]++;
    return c;
  }

  // Sum of the free amino acid masses less one water per peptide bond.
  function molecularWeight(seq, mono) {
    if (!seq.length) return 0;
    const w = mono ? D.mono : D.average, water = mono ? D.waterMono : D.water;
    let sum = 0;
    for (const a of seq) sum += w[a];
    return sum - (seq.length - 1) * water;
  }

  // Charge at a pH from the Henderson-Hasselbalch equation, using the pK of each charged side chain and of the two ends.
  function charge(seq, pH) {
    if (!seq.length) return 0;
    const c = counts(seq);
    const pos = Object.assign({}, D.posPK), neg = Object.assign({}, D.negPK);
    if (D.nterm[seq[0]] != null) pos.Nterm = D.nterm[seq[0]];
    if (D.cterm[seq[seq.length - 1]] != null) neg.Cterm = D.cterm[seq[seq.length - 1]];
    let q = 0;
    for (const [k, pK] of Object.entries(pos)) q += (k === 'Nterm' ? 1 : c[k]) / (Math.pow(10, pH - pK) + 1);
    for (const [k, pK] of Object.entries(neg)) q -= (k === 'Cterm' ? 1 : c[k]) / (Math.pow(10, pK - pH) + 1);
    return q;
  }

  // The pH at which the charge is zero, found by bisection.
  function isoelectricPoint(seq) {
    if (!seq.length) return NaN;
    let lo = 4.05, hi = 12;
    for (let i = 0; i < 60; i++) {
      const mid = (lo + hi) / 2, q = charge(seq, mid);
      if (Math.abs(q) < 1e-9) return mid;
      if (q > 0) lo = mid; else hi = mid;
    }
    return (lo + hi) / 2;
  }

  // Extinction coefficient at 280 nm in M-1 cm-1 (Pace et al. 1995): tryptophan, tyrosine and, for the oxidised form, cystine.
  function extinction(seq) {
    const c = counts(seq), base = c.W * 5500 + c.Y * 1490;
    return { reduced: base, oxidised: base + Math.floor(c.C / 2) * 125 };
  }

  const gravy = seq => (seq.length ? [...seq].reduce((s, a) => s + D.kd[a], 0) / seq.length : NaN);

  // Guruprasad et al. 1990: above 40 predicts an unstable protein.
  function instability(seq) {
    if (seq.length < 2) return NaN;
    let sum = 0;
    for (let i = 0; i < seq.length - 1; i++) sum += D.diwv[seq[i]][seq[i + 1]];
    return (10 / seq.length) * sum;
  }

  // Ikai 1980: the relative volume taken by the aliphatic side chains.
  function aliphatic(seq) {
    if (!seq.length) return NaN;
    const c = counts(seq), n = seq.length;
    return 100 * (c.A / n + 2.9 * (c.V / n) + 3.9 * ((c.I + c.L) / n));
  }

  function hydropathy(seq, window) {
    const w = window % 2 ? window : window + 1, half = (w - 1) / 2, out = new Array(seq.length).fill(null);
    if (seq.length < w) return out;
    let sum = 0;
    for (let i = 0; i < w; i++) sum += D.kd[seq[i]];
    out[half] = sum / w;
    for (let i = half + 1; i < seq.length - half; i++) { sum += D.kd[seq[i + half]] - D.kd[seq[i - half - 1]]; out[i] = sum / w; }
    return out;
  }

  function properties(text) {
    const { seq, unknown } = clean(text), c = counts(seq), e = extinction(seq);
    return {
      length: seq.length, seq, unknown,
      mass: molecularWeight(seq), monoisotopicMass: molecularWeight(seq, true),
      pI: isoelectricPoint(seq), charge7: charge(seq, 7),
      extinctionReduced: e.reduced, extinctionOxidised: e.oxidised,
      gravy: gravy(seq), instability: instability(seq), aliphatic: aliphatic(seq),
      composition: STANDARD.split('').map(a => ({ aa: a, count: c[a], percent: seq.length ? (c[a] / seq.length) * 100 : 0 }))
    };
  }

  return { STANDARD, clean, counts, molecularWeight, charge, isoelectricPoint, extinction, gravy, instability, aliphatic, hydropathy, properties };
});
