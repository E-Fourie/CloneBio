// Protein calculators (Wave 1 spec 05, P1 and P3): extinction coefficient and concentration, and the sequence indices with a helical wheel and moment.
//
//   const K = CloneBio.proteincalc;
//   K.extinction(seq, { disulfides: 'none' | 'all' | n })  -> { W, Y, C, cystines, epsilon, reduced, oxidised, mass, abs01, ... }
//   K.concentration({ absorbance, extinction, pathLength, dilution, baseline, mass }) -> { molar, mgPerMl }
//   K.absorbanceFor({ mgPerMl | molar, extinction, pathLength, mass }) -> absorbance
//   K.indices(seq) -> { instability: {value, verdict}, aliphatic, gravy, hydropathy(window) ... } each with its published source
//   K.wheel(seq, { angle, scale }) -> [{ index, aa, angle, x, y, h }]    K.moment(seq, { angle, scale, from, to }) -> { mu, perResidue, direction, n }
//   K.momentScan(seq, { window, angle, scale }) -> [{ start, mu, perResidue }]
//
// Extinction coefficient at 280 nm, Pace CN, Vajdos F, Fee L, Grimsley G, Gray T (1995) Protein Sci 4:2411-2423, who refined the method of
// Gill SC, von Hippel PH (1989) Anal Biochem 182:319-326:  e280 = nTrp x 5500 + nTyr x 1490 + nCystine x 125   (M-1 cm-1),
// for the protein unfolded in 6 M guanidinium chloride. Those authors report the calculated value within about 5 percent of measured values for
// proteins that contain Trp and Tyr; a native protein can differ more, and a protein with no Trp and no Tyr is poorly predicted.
// Concentration is the Beer-Lambert law: A = e c l.
//
// Hydrophobic moment: Eisenberg D, Weiss RM, Terwilliger TC (1982) Nature 299:371-374. For residues i with hydrophobicity h_i and angle
// delta x i between neighbours (100 degrees for an alpha helix), mu = sqrt((sum h_i sin(i delta))^2 + (sum h_i cos(i delta))^2).
(function (root, factory) {
  const P = (typeof module === 'object' && module.exports) ? require('./protein.js') : root.CloneBio.protein;
  const D = (typeof module === 'object' && module.exports) ? require('../data/protein-constants.js') : root.CloneBioData.protein;
  const api = factory(P, D);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).proteincalc = api;
})(typeof self !== 'undefined' ? self : this, function (P, D) {
  const EPS = { W: 5500, Y: 1490, cystine: 125 };
  const SOURCES = {
    extinction: 'Pace CN et al. (1995) Protein Sci 4:2411-2423, after Gill SC and von Hippel PH (1989) Anal Biochem 182:319-326',
    instability: 'Guruprasad K, Reddy BV, Pandit MW (1990) Protein Eng 3:155-161',
    aliphatic: 'Ikai A (1980) J Biochem 88:1895-1898',
    hydropathy: 'Kyte J, Doolittle RF (1982) J Mol Biol 157:105-132',
    moment: 'Eisenberg D, Weiss RM, Terwilliger TC (1982) Nature 299:371-374'
  };
  // Scales for the moment and wheel. Kyte-Doolittle is the table already in the program. The Eisenberg consensus scale
  // (Eisenberg D, Schwarz E, Komaromy M, Wall R (1984) J Mol Biol 179:125-142, normalised values) was compared value by value with the Swiss Institute of Bioinformatics ProtScale table on 2026-11-18 (all 20 match); the paper itself was not read.
  const SCALES = {
    kd: { name: 'Kyte-Doolittle', status: 'verified', source: SOURCES.hydropathy, values: D.kd },
    eisenberg: {
      name: 'Eisenberg consensus', status: 'verified', checkedOn: '2026-11-18', source: 'Eisenberg D, Schwarz E, Komaromy M, Wall R (1984) J Mol Biol 179:125-142; values compared with the Swiss Institute of Bioinformatics ProtScale table "Normalized consensus hydrophobicity scale" (page web protscale, pscale file Hphob.Eisenberg), all 20 equal, checked 2026-11-18; the paper itself was not read',
      values: { A: 0.62, R: -2.53, N: -0.78, D: -0.9, C: 0.29, Q: -0.85, E: -0.74, G: 0.48, H: -0.4, I: 1.38, L: 1.06, K: -1.5, M: 0.64, F: 1.19, P: 0.12, S: -0.18, T: -0.05, W: 0.81, Y: 0.26, V: 1.08 }
    }
  };

  // ── P1 ──
  // disulfides: 'none' (all Cys free), 'all' (every pair of Cys is a cystine, floor(C / 2)), or a number of cystines (at most floor(C / 2)).
  function extinction(text, opts) {
    const o = opts || {}, c = P.clean(text), n = P.counts(c.seq);
    const maxPairs = Math.floor(n.C / 2);
    let pairs = o.disulfides === 'all' ? maxPairs : Number.isFinite(o.disulfides) ? Math.max(0, Math.floor(o.disulfides)) : 0;
    const notes = [];
    if (pairs > maxPairs) { notes.push('The protein has ' + n.C + ' Cys, enough for at most ' + maxPairs + ' disulfide bond(s); ' + maxPairs + ' used.'); pairs = maxPairs; }
    const base = n.W * EPS.W + n.Y * EPS.Y;
    const massUsed = P.molecularWeight(c.seq) - pairs * 2 * 1.00794;   // each disulfide bond takes two hydrogens off
    const out = {
      length: c.seq.length, W: n.W, Y: n.Y, C: n.C, cystines: pairs, maxCystines: maxPairs,
      reduced: base, oxidised: base + maxPairs * EPS.cystine, epsilon: base + pairs * EPS.cystine,
      mass: massUsed, abs01: massUsed ? (base + pairs * EPS.cystine) / massUsed : NaN, unknown: c.unknown, notes, source: SOURCES.extinction,
      caveat: 'For the unfolded protein in 6 M guanidinium chloride, good to about 5 percent for proteins with Trp and Tyr. A native protein can differ.'
    };
    if (!n.W && !n.Y) out.notes.push('There is no Trp or Tyr, so absorbance at 280 nm is small and this estimate is unreliable.');
    return out;
  }

  // c = (A - baseline) x dilution / (e x l). The baseline (for example the reading at 340 nm) is taken off first.
  function concentration(o) {
    const l = o.pathLength == null ? 1 : o.pathLength, dil = o.dilution == null ? 1 : o.dilution, a = o.absorbance - (o.baseline || 0);
    if (!(o.extinction > 0) || !(l > 0)) return { molar: NaN, mgPerMl: NaN, absorbanceUsed: a };
    const molar = (a * dil) / (o.extinction * l);
    return { molar, mgPerMl: o.mass > 0 ? molar * o.mass : NaN, micromolar: molar * 1e6, absorbanceUsed: a };
  }
  // The reading to expect from a known concentration (the other way round).
  function absorbanceFor(o) {
    const l = o.pathLength == null ? 1 : o.pathLength;
    const molar = o.molar != null ? o.molar : o.mgPerMl / o.mass;
    return o.extinction * molar * l;
  }

  // ── P3 ──
  function indices(text, opts) {
    const o = opts || {}, c = P.clean(text), s = c.seq;
    const inst = P.instability(s);
    return {
      length: s.length, unknown: c.unknown,
      instability: { value: inst, verdict: Number.isFinite(inst) ? (inst > 40 ? 'predicted unstable' : 'predicted stable') : 'too short', threshold: 40, source: SOURCES.instability },
      aliphatic: { value: P.aliphatic(s), source: SOURCES.aliphatic },
      gravy: { value: P.gravy(s), source: SOURCES.hydropathy },
      hydropathy: P.hydropathy(s, o.window || 9)
    };
  }

  const scaleOf = id => SCALES[id || 'kd'] || SCALES.kd;
  // Position on a helical wheel: residue i sits i x angle degrees round from the top, radius 1, y up.
  function wheel(text, opts) {
    const o = opts || {}, angle = o.angle == null ? 100 : o.angle, sc = scaleOf(o.scale), s = P.clean(text).seq;
    return [...s].map((aa, i) => {
      const deg = (i * angle) % 360, r = deg * Math.PI / 180;
      return { index: i, aa, angle: deg, x: Math.sin(r), y: Math.cos(r), h: sc.values[aa] };
    });
  }
  function moment(text, opts) {
    const o = opts || {}, angle = o.angle == null ? 100 : o.angle, sc = scaleOf(o.scale);
    const all = P.clean(text).seq, s = all.slice(o.from || 0, o.to == null ? all.length : o.to);
    let sx = 0, sy = 0;
    for (let i = 0; i < s.length; i++) { const r = (i * angle) * Math.PI / 180, h = sc.values[s[i]]; sx += h * Math.sin(r); sy += h * Math.cos(r); }
    const mu = Math.sqrt(sx * sx + sy * sy);
    return { mu, perResidue: s.length ? mu / s.length : NaN, direction: ((Math.atan2(sx, sy) * 180 / Math.PI) + 360) % 360, n: s.length, angle, scale: o.scale || 'kd', scaleStatus: sc.status, source: SOURCES.moment };
  }
  function momentScan(text, opts) {
    const o = opts || {}, w = o.window || 11, s = P.clean(text).seq, out = [];
    for (let i = 0; i + w <= s.length; i++) { const m = moment(s, { from: i, to: i + w, angle: o.angle, scale: o.scale }); out.push({ start: i, mu: m.mu, perResidue: m.perResidue }); }
    return out;
  }

  return { EPS, SOURCES, SCALES, extinction, concentration, absorbanceFor, indices, wheel, moment, momentScan };
});
