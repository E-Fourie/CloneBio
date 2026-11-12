// @ts-check
// Which restriction enzymes are blocked by the Dam and Dcm methylation of common E. coli strains.
//
//   const m = CloneBio.methylation;
//   m.sensitivity('XbaI')                                  -> { dam: true, dcm: false }
//   m.blocked(seq, circular, site, 'XbaI', { dam, dcm })   -> ['Dam'] when that site would be blocked
//   m.annotate(seq, circular, sites, 'XbaI', opts)         -> sites with a `blocked` list added
//
// Dam methylates the A of GATC; Dcm methylates the inner C of CCWGG (W is A or T), on both strands. An enzyme
// that is sensitive to one of them is blocked only where a methylated base falls inside its recognition site:
// BamHI contains GATC but is not blocked, while XbaI is blocked when its site is followed by TC (TCTAGATC).
//
// The enzyme list is from the manufacturers' published methylation-sensitivity tables (Takara Bio, Promega),
// which agree where they overlap. It covers the enzymes they document, not every enzyme: an enzyme missing from
// it has simply not been listed here, so the supplier's own notes remain the final word.
(/** @param {{ CloneBio?: any, CloneBioData?: any }} root @param {Function} factory */ function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).methylation = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const DAM = ['AccIII', 'BclI', 'ClaI', 'FbaI', 'MboI', 'MboII', 'MflI', 'NruI', 'TaqI', 'XbaI'];
  const DCM = ['ApaI', 'AvaII', 'BalI', 'BmgT120I', 'Cfr13I', 'EaeI', 'EcoO109I', 'SfiI', 'StuI', 'Van91I', 'VpaK11BI'];
  const dam = new Set(DAM), dcm = new Set(DCM);

  function sensitivity(name) { return { dam: dam.has(name), dcm: dcm.has(name) }; }
  function isListed(name) { return dam.has(name) || dcm.has(name); }

  // Top-strand positions of every base that is methylated, for each kind. Both strands count: the A on the
  // bottom strand of GATC pairs with the T of the top, and the bottom C of CCWGG pairs with the top G.
  function methylated(seq, circular) {
    const n = seq.length, out = { dam: new Set(), dcm: new Set() };
    const last = circular ? n : n - 3;
    for (let i = 0; i < last; i++) {
      const g = k => seq[(i + k) % n];
      if (g(0) === 'G' && g(1) === 'A' && g(2) === 'T' && g(3) === 'C') { out.dam.add((i + 1) % n); out.dam.add((i + 2) % n); }
    }
    const last5 = circular ? n : n - 4;
    for (let i = 0; i < last5; i++) {
      const g = k => seq[(i + k) % n];
      if (g(0) === 'C' && g(1) === 'C' && (g(2) === 'A' || g(2) === 'T') && g(3) === 'G' && g(4) === 'G') { out.dcm.add((i + 1) % n); out.dcm.add((i + 3) % n); }
    }
    return out;
  }

  function inSite(site, pos, n) {
    const len = site.to > site.from ? site.to - site.from : site.to + n - site.from;
    return ((pos - site.from) % n + n) % n < len;
  }

  // `marks` can be passed back in (from methylated()) to avoid scanning the sequence again for every site.
  function blocked(seq, circular, site, name, opts, marks) {
    const o = Object.assign({ dam: true, dcm: true }, opts || {}), s = sensitivity(name), n = seq.length;
    if (!(s.dam && o.dam) && !(s.dcm && o.dcm)) return [];
    const m = marks || methylated(seq, circular), out = [];
    if (s.dam && o.dam) for (const p of m.dam) if (inSite(site, p, n)) { out.push('Dam'); break; }
    if (s.dcm && o.dcm) for (const p of m.dcm) if (inSite(site, p, n)) { out.push('Dcm'); break; }
    return out;
  }

  function annotate(seq, circular, sites, name, opts) {
    if (!isListed(name)) return sites.map(s => Object.assign({}, s, { blocked: [] }));
    const marks = methylated(seq, circular);
    return sites.map(s => Object.assign({}, s, { blocked: blocked(seq, circular, s, name, opts, marks) }));
  }

  // The person's choices from Settings: whose methylation to assume, and whether blocked sites count as uncut.
  function fromSettings(get) { return { dam: !!get('dam', true), dcm: !!get('dcm', true), skipBlocked: !!get('skipBlocked', true) }; }

  return { fromSettings, sensitivity, isListed, methylated, blocked, annotate, DAM, DCM };
});
