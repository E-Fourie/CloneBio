// A size estimate for a protein on an SDS gel that knows about modifications, with flags for sequences known to run at the wrong size
// (Wave 1 spec 05, P15).
//
//   const G = CloneBio.gelmw;
//   G.estimate(seq, { mods: [{ id, count }], glycanMass, reduced }) -> { theoretical, withMods, range: { low, high }, flags: [...], stats }
//   G.calibrate(markers [{ kDa, rf }]) -> { a, b, r2 }   straight-line fit of log10(size) against relative mobility
//   G.sizeAt(cal, rf) -> kDa     G.rfOf(cal, kDa) -> relative mobility
//
// Calibration: SDS-polyacrylamide gels separate by size so that log10(mass) falls roughly linearly with relative mobility (Weber K, Osborn M
// (1969) J Biol Chem 244:4406-4412; Laemmli UK (1970) Nature 227:680-685 for the gel system).
// The estimate is the mass of the chain with its modifications (computed from composition, see proteolysis.js). It is NOT a prediction of
// where the band will run: it is the mass the band would show if SDS bound evenly. The flags name the known reasons a band runs apart from that mass.
// Flag thresholds are CloneBio's own setting, no source exists for them (UNVERIFIED as thresholds): they are shown with each flag. Checked 2026-11-18 for a
// published equivalent and none matches. Guan et al. 2015 (PMC4550835, read) give only a fitted line for acidic proteins, y = 276.5x - 31.33 (extra apparent mass in Da per residue,
// x = percent acidic residues, valid for 11.4 to 51.1 percent, fitted on fragments of one zebrafish protein), not a cut-off; the program's 25 percent lies inside that range but is not taken from it.
// No published figure was found for the basic, proline, 19-residue hydropathy window or 10 kDa limits.
// The qualitative effects are described in: Rath A et al. (2009) Proc Natl Acad Sci USA 106:1760-1765 (membrane proteins bind extra SDS and run
// faster); Guan Y et al. (2015) Sci Rep 5:13370, doi 10.1038/srep13370 (acidic proteins run slower than their mass). Both citations confirmed in Crossref/Europe PMC 2026-11-18; Guan was also read.
(function (root, factory) {
  const P = (typeof module === 'object' && module.exports) ? require('./protein.js') : root.CloneBio.protein;
  const L = (typeof module === 'object' && module.exports) ? require('./proteolysis.js') : root.CloneBio.proteolysis;
  const api = factory(P, L);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).gelmw = api;
})(typeof self !== 'undefined' ? self : this, function (P, L) {
  const T = { acidic: 0.25, basic: 0.2, proline: 0.1, tmWindow: 19, tmAverage: 1.6, small: 10000 };   // the rules of thumb, shown to the person

  // sites of the form Asn, any residue except Pro, then Ser or Thr (the N-glycosylation sequon)
  function sequons(s) { const at = []; for (let i = 0; i + 2 < s.length; i++) if (s[i] === 'N' && s[i + 1] !== 'P' && 'ST'.includes(s[i + 2])) at.push(i); return at; }

  function estimate(text, opts) {
    const o = Object.assign({ mods: [], glycanMass: 2500, reduced: true }, opts || {});
    const cl = P.clean(text), s = cl.seq, n = s.length;
    if (!n) return { theoretical: 0, withMods: 0, range: { low: 0, high: 0 }, flags: [], stats: {} };
    const plain = L.intactMass(s, {}), withMods = L.intactMass(s, { mods: o.mods, removeMet: o.removeMet });
    const c = P.counts(s);
    const stats = { acidic: (c.D + c.E) / n, basic: (c.K + c.R) / n, proline: c.P / n, gravy: P.gravy(s), pI: P.isoelectricPoint(s), cys: c.C };
    const hp = n >= T.tmWindow ? P.hydropathy(s, T.tmWindow).filter(x => x != null) : [], tm = hp.filter(x => x >= T.tmAverage).length ? 1 : 0;
    const sites = sequons(s), phospho = (o.mods.find(m => m.id === 'phospho') || {}).count || 0;
    const lipid = o.mods.filter(m => ['myristoyl', 'palmitoyl', 'farnesyl'].includes(m.id)).length;
    const flags = [];
    const flag = (id, direction, strength, text, basis) => flags.push({ id, direction, strength, text, basis });
    if (stats.acidic >= T.acidic || stats.pI < 4.5) flag('acidic', 'slower', 'likely', 'Rich in Asp and Glu (' + (stats.acidic * 100).toFixed(0) + '%, pI ' + stats.pI.toFixed(1) + '): acidic proteins bind less SDS and usually run as if larger than their mass.', 'acidic fraction at or above ' + T.acidic * 100 + '% or pI below 4.5; Guan et al. 2015');
    if (stats.basic >= T.basic) flag('basic', 'slower', 'possible', 'Rich in Lys and Arg (' + (stats.basic * 100).toFixed(0) + '%): very basic proteins such as histones can run slower than their mass.', 'basic fraction at or above ' + T.basic * 100 + '%');
    if (tm) flag('membrane', 'faster', 'likely', 'A stretch of 19 residues with average hydropathy at or above 1.6 suggests a membrane-spanning segment. Such proteins bind extra SDS and often run faster than their mass, and may aggregate on boiling.', 'Kyte and Doolittle window of 19 averaging at least 1.6; Rath et al. 2009');
    else if (stats.gravy >= 0.4) flag('hydrophobic', 'faster', 'possible', 'Very hydrophobic overall (GRAVY ' + stats.gravy.toFixed(2) + '): can bind extra SDS and run faster than its mass.', 'GRAVY at or above 0.4');
    if (stats.proline >= T.proline) flag('proline', 'slower', 'possible', 'Proline-rich (' + (stats.proline * 100).toFixed(0) + '%): stiff chains often run slower than their mass.', 'proline fraction at or above ' + T.proline * 100 + '%');
    if (sites.length) flag('glyco', 'smear', 'likely', sites.length + ' possible N-glycosylation site(s) (Asn, not Pro, then Ser or Thr). A glycosylated protein runs larger than its chain and often as a smear or several bands.', 'sequon N-X-S/T with X not Pro; at ' + o.glycanMass + ' Da per occupied site (an assumption you can change)');
    if (phospho) flag('phospho', 'slower', 'possible', 'Phosphorylation adds only 80 Da per site to the mass but often shifts a band upward.', 'phosphorylation entered');
    if (lipid) flag('lipid', 'faster', 'possible', 'A fatty-acid or prenyl group can make a protein bind more SDS and run faster.', 'lipid modification entered');
    if (!o.reduced && c.C >= 2) flag('disulfide', 'either', 'possible', 'Not reduced: disulfide bonds inside the chain make it compact and run faster; bonds between chains join them into larger species.', 'two or more Cys and no reducing agent');
    if (withMods.average < T.small) flag('small', 'note', 'likely', 'Under 10 kDa: such small proteins are poorly resolved on ordinary glycine gels. Use a Tricine system or a high-percentage gel.', 'mass below 10,000 Da');
    const extra = sites.length * o.glycanMass;
    return {
      theoretical: plain.average, withMods: withMods.average, range: { low: withMods.average, high: withMods.average + (sites.length ? extra : 0) },
      glycoSites: sites.map(i => i + 1), flags, stats, thresholds: T, warnings: withMods.warnings, unknown: cl.unknown
    };
  }

  // Least-squares line of log10(kDa) = a + b x rf through the marker bands.
  function calibrate(markers) {
    const pts = markers.filter(m => m.kDa > 0 && Number.isFinite(m.rf)).map(m => [m.rf, Math.log10(m.kDa)]);
    if (pts.length < 2) throw new Error('Two marker bands are needed to calibrate.');
    const n = pts.length, mx = pts.reduce((t, p) => t + p[0], 0) / n, my = pts.reduce((t, p) => t + p[1], 0) / n;
    let sxx = 0, sxy = 0, syy = 0;
    for (const [x, y] of pts) { sxx += (x - mx) ** 2; sxy += (x - mx) * (y - my); syy += (y - my) ** 2; }
    if (!sxx) throw new Error('The marker bands all have the same position.');
    const b = sxy / sxx, a = my - b * mx;
    return { a, b, r2: syy ? (sxy * sxy) / (sxx * syy) : 1, n };
  }
  const sizeAt = (cal, rf) => Math.pow(10, cal.a + cal.b * rf);
  const rfOf = (cal, kDa) => (Math.log10(kDa) - cal.a) / cal.b;

  return { thresholds: T, sequons, estimate, calibrate, sizeAt, rfOf };
});
