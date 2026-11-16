// Charge against pH and the isoelectric point as a range over several sets of pK values (Wave 1 spec 05, P2).
//
//   const H = CloneBio.proteincharge;
//   H.sets()                         the sets, each with id, name, source, status ('verified' or 'UNVERIFIED') and checkedOn
//   H.charge(seq, pH, set, opts)     net charge at a pH   (opts.disulfides: number of Cys pairs held in disulfides, which do not ionise)
//   H.isoelectricPoint(seq, set, opts)
//   H.curve(seq, { from, to, step, sets, disulfides }) -> { pH: [..], series: [{ id, name, status, charge: [..], pI }] }
//   H.piRange(seq, { sets, disulfides }) -> { perSet: [{ id, name, status, pI }], min, max, spread, verified: { min, max, n } | null }
//
// Each ionisable group contributes a fraction of a charge by the Henderson-Hasselbalch relation: a group with pK, positive when protonated
// (N-end, Lys, Arg, His), is +1 / (1 + 10^(pH - pK)); a group that is negative when deprotonated (C-end, Asp, Glu, Cys, Tyr) is
// -1 / (1 + 10^(pK - pH)). The pI is the pH where the sum is zero; the charge falls as pH rises, so it is found by bisection between 0 and 14.
// A range is shown because published pK sets disagree and because every real protein shifts pK values with its surroundings.
(function (root, factory) {
  const P = (typeof module === 'object' && module.exports) ? require('./protein.js') : root.CloneBio.protein;
  const SETS = (typeof module === 'object' && module.exports) ? require('../data/pka-sets.js') : root.CloneBioData.pkaSets;
  const api = factory(P, SETS);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).proteincharge = api;
})(typeof self !== 'undefined' ? self : this, function (P, SETS) {
  const sets = () => SETS.map(s => ({ id: s.id, name: s.name, source: s.source, status: s.status, checkedOn: s.checkedOn, note: s.note }));
  const find = set => (typeof set === 'string' ? SETS.find(s => s.id === set) : set) || SETS[0];

  function charge(text, pH, set, opts) {
    const s = find(set), seq = P.clean(text).seq, c = P.counts(seq);
    if (!seq.length) return 0;
    const free = Math.max(0, c.C - 2 * Math.max(0, Math.floor((opts && opts.disulfides) || 0)));
    const count = { K: c.K, R: c.R, H: c.H, D: c.D, E: c.E, C: free, Y: c.Y };
    const nPK = s.ntermByResidue && s.ntermByResidue[seq[0]] != null ? s.ntermByResidue[seq[0]] : s.nterm;
    const cPK = s.ctermByResidue && s.ctermByResidue[seq[seq.length - 1]] != null ? s.ctermByResidue[seq[seq.length - 1]] : s.cterm;
    let q = 1 / (Math.pow(10, pH - nPK) + 1) - 1 / (Math.pow(10, cPK - pH) + 1);
    for (const k of ['K', 'R', 'H']) q += count[k] / (Math.pow(10, pH - s.side[k]) + 1);
    for (const k of ['D', 'E', 'C', 'Y']) q -= count[k] / (Math.pow(10, s.side[k] - pH) + 1);
    return q;
  }

  function isoelectricPoint(text, set, opts) {
    if (!P.clean(text).seq.length) return NaN;
    let lo = 0, hi = 14;
    for (let i = 0; i < 80; i++) { const mid = (lo + hi) / 2; if (charge(text, mid, set, opts) > 0) lo = mid; else hi = mid; }
    return (lo + hi) / 2;
  }

  function curve(text, opts) {
    const o = opts || {}, from = o.from == null ? 0 : o.from, to = o.to == null ? 14 : o.to, step = o.step || 0.1;
    const list = (o.sets || SETS.map(s => s.id)).map(find);
    const pH = [];
    for (let i = 0; from + i * step <= to + 1e-9; i++) pH.push(Math.round((from + i * step) * 1e6) / 1e6);
    return {
      pH,
      series: list.map(s => ({ id: s.id, name: s.name, status: s.status, charge: pH.map(x => charge(text, x, s, o)), pI: isoelectricPoint(text, s, o) }))
    };
  }

  function piRange(text, opts) {
    const o = opts || {}, list = (o.sets || SETS.map(s => s.id)).map(find);
    const perSet = list.map(s => ({ id: s.id, name: s.name, status: s.status, pI: isoelectricPoint(text, s, o) }));
    const vals = perSet.map(x => x.pI).filter(Number.isFinite), ver = perSet.filter(x => x.status === 'verified').map(x => x.pI).filter(Number.isFinite);
    if (!vals.length) return { perSet, min: NaN, max: NaN, spread: NaN, verified: null };
    const min = Math.min(...vals), max = Math.max(...vals);
    return { perSet, min, max, spread: max - min, verified: ver.length ? { min: Math.min(...ver), max: Math.max(...ver), n: ver.length } : null };
  }

  return { sets, charge, isoelectricPoint, curve, piRange };
});
