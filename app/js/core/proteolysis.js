// Protease digests, peptide masses, cleavage-site finding and intact mass with modifications (Wave 1 spec 05, P4).
//
//   const L = CloneBio.proteolysis;
//   L.proteases()                         [{ id, name, kind, rule text, source, status }]
//   L.sites(seq, id, { ignoreProline })   -> [{ after, p1, p1prime, blocked? }]   `after` = index of the last residue before the cut (0-based);
//                                            the cut is between residue after and after + 1; 1-based, residue after + 1 is the last residue before it
//   L.digest(seq, id, { missed, minLength, maxLength, fixed: ['carbamidomethyl'], charges: [1,2,3] }) -> [{ from, to, seq, missed, mono, average, mz }]
//   L.composition(seq) / L.mass(formula, kind) / L.intactMass(seq, { mods, disulfides, removeMet, cTermAmide, charges })
//
// Masses come from element counts: sum of the residue formulae plus one water per chain, plus the change for each modification. Monoisotopic
// and average masses use the element masses in data/mass-data.js (cited there). m/z for charge z is (M + z x proton) / z using monoisotopic M.
// Cleavage rules are the usual textbook specificities, simplified: they are listed with their source and status, and every protease rule is
// UNVERIFIED against a primary source (the rules were written from memory); test/proteolysis.test.js fails if a rule is marked verified
// without a source and a check date. Real enzymes cut some sites partly or not at all; a site list is where cutting is expected, not a promise.
(function (root, factory) {
  const P = (typeof module === 'object' && module.exports) ? require('./protein.js') : root.CloneBio.protein;
  const M = (typeof module === 'object' && module.exports) ? require('../data/mass-data.js') : root.CloneBioData.mass;
  const api = factory(P, M);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).proteolysis = api;
})(typeof self !== 'undefined' ? self : this, function (P, M) {
  const un = (extra) => Object.assign({ status: 'UNVERIFIED', checkedOn: null }, extra);
  // `cut(s, i, o)` is true when the enzyme cuts between residue i and i + 1 of s (both exist, except for the end checks done by the caller).
  const PROTEASES = [
    un({ id: 'trypsin', name: 'Trypsin', kind: 'enzyme', rule: 'after Lys or Arg, not before Pro', source: 'Olsen JV, Ong SE, Mann M (2004) Mol Cell Proteomics 3:608-614 describes cleavage after Lys and Arg; the proline exception is the textbook rule and is switchable', cut: (s, i, o) => 'KR'.includes(s[i]) && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'lysc', name: 'Lys-C', kind: 'enzyme', rule: 'after Lys (also before Pro)', source: 'textbook specificity', cut: (s, i) => s[i] === 'K' }),
    un({ id: 'argc', name: 'Arg-C', kind: 'enzyme', rule: 'after Arg, not before Pro', source: 'textbook specificity', cut: (s, i, o) => s[i] === 'R' && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'gluc', name: 'Glu-C (bicarbonate)', kind: 'enzyme', rule: 'after Glu, not before Pro', source: 'textbook specificity', cut: (s, i, o) => s[i] === 'E' && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'gluc-phos', name: 'Glu-C (phosphate)', kind: 'enzyme', rule: 'after Glu or Asp, not before Pro', source: 'textbook specificity', cut: (s, i, o) => 'ED'.includes(s[i]) && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'aspn', name: 'Asp-N', kind: 'enzyme', rule: 'before Asp', source: 'textbook specificity', cut: (s, i) => s[i + 1] === 'D' }),
    un({ id: 'chymo-high', name: 'Chymotrypsin (high specificity)', kind: 'enzyme', rule: 'after Phe, Tyr or Trp, not before Pro', source: 'textbook specificity', cut: (s, i, o) => 'FYW'.includes(s[i]) && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'chymo-low', name: 'Chymotrypsin (low specificity)', kind: 'enzyme', rule: 'after Phe, Tyr, Trp, Leu or Met, not before Pro', source: 'textbook specificity', cut: (s, i, o) => 'FYWLM'.includes(s[i]) && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'cnbr', name: 'Cyanogen bromide (chemical)', kind: 'chemical', rule: 'after Met; the Met becomes homoserine lactone', source: 'Gross E, Witkop B (1961) J Am Chem Soc 83:1510-1511', cut: (s, i) => s[i] === 'M', cTermDelta: M.homoserineLactone }),
    un({ id: 'tev', name: 'TEV protease', kind: 'enzyme', rule: 'ENLYFQ then Gly or Ser: cuts between Q and the next residue', source: 'Kapust RB et al. (2001) Protein Eng 14:993-1000 (consensus ENLYFQ-G/S)', cut: (s, i) => i >= 5 && s.slice(i - 5, i + 1) === 'ENLYFQ' && 'GS'.includes(s[i + 1]) }),
    un({ id: 'thrombin', name: 'Thrombin (LVPR-GS site)', kind: 'enzyme', rule: 'LVPR then Gly: cuts after the Arg', source: 'supplier-documented site; not checked against a primary source', cut: (s, i) => i >= 3 && s.slice(i - 3, i + 1) === 'LVPR' && s[i + 1] === 'G' }),
    un({ id: 'factorxa', name: 'Factor Xa', kind: 'enzyme', rule: 'Ile, Glu or Asp, Gly, Arg: cuts after the Arg', source: 'supplier-documented site; not checked against a primary source', cut: (s, i) => i >= 3 && s[i - 3] === 'I' && 'ED'.includes(s[i - 2]) && s[i - 1] === 'G' && s[i] === 'R' }),
    un({ id: 'enterokinase', name: 'Enterokinase', kind: 'enzyme', rule: 'DDDDK: cuts after the Lys, not before Pro', source: 'supplier-documented site; not checked against a primary source', cut: (s, i, o) => i >= 4 && s.slice(i - 4, i + 1) === 'DDDDK' && (o.ignoreProline || s[i + 1] !== 'P') }),
    un({ id: 'prescission', name: 'HRV 3C (PreScission) site', kind: 'enzyme', rule: 'LEVLFQ then Gly-Pro: cuts after Gln', source: 'supplier-documented site; not checked against a primary source', cut: (s, i) => i >= 5 && s.slice(i - 5, i + 1) === 'LEVLFQ' && s[i + 1] === 'G' && s[i + 2] === 'P' })
  ];
  const byId = id => PROTEASES.find(p => p.id === id);
  const proteases = () => PROTEASES.map(p => ({ id: p.id, name: p.name, kind: p.kind, rule: p.rule, source: p.source, status: p.status, checkedOn: p.checkedOn }));

  // Cut positions. For rules that name a "not before Pro" exception, a site that the exception blocks is listed with blocked: true so the
  // person can see where a cut was expected but is not made.
  function sites(text, id, opts) {
    const o = opts || {}, p = byId(id);
    if (!p) throw new Error('Unknown protease: ' + id);
    const s = P.clean(text).seq, out = [];
    for (let i = 0; i < s.length - 1; i++) {
      if (p.cut(s, i, o)) out.push({ after: i, p1: s[i], p1prime: s[i + 1] });
      else if (!o.ignoreProline && s[i + 1] === 'P' && p.cut(s, i, Object.assign({}, o, { ignoreProline: true }))) out.push({ after: i, p1: s[i], p1prime: 'P', blocked: true });
    }
    return out;
  }

  // ── masses ──
  function composition(text) {
    const s = P.clean(text).seq, c = { C: 0, H: 0, N: 0, O: 0, S: 0, P: 0 };
    for (const a of s) for (const [k, v] of Object.entries(M.residues[a])) c[k] += v;
    for (const [k, v] of Object.entries(M.water)) c[k] += s.length ? v : 0;
    return c;
  }
  function add(c, delta, times) { for (const [k, v] of Object.entries(delta)) c[k] = (c[k] || 0) + v * (times == null ? 1 : times); return c; }
  function mass(formula, kind) {
    const t = kind === 'average' ? M.average : M.mono;
    let m = 0;
    for (const [k, v] of Object.entries(formula)) m += v * t[k];
    return m;
  }
  const mz = (mono, z) => (mono + z * M.proton) / z;
  const formulaText = f => ['C', 'H', 'N', 'O', 'P', 'S'].filter(k => f[k]).map(k => k + (f[k] === 1 ? '' : f[k])).join('');
  const modById = id => M.modifications.find(m => m.id === id);

  function peptideFormula(seq, o, isProteinN, isProteinC, cutByChemical) {
    const c = composition(seq);
    for (const id of o.fixed || []) {
      const m = modById(id);
      if (!m) throw new Error('Unknown modification: ' + id);
      const n = [...seq].filter(a => m.on.replace(/N-term|C-term/g, '').replace(/\s/g, '').includes(a)).length;
      add(c, m.delta, n);
    }
    if (cutByChemical && !isProteinC && cutByChemical.cTermDelta && seq.endsWith('M')) add(c, cutByChemical.cTermDelta, 1);
    return c;
  }

  // Peptides from a complete digest, allowing `missed` cleavages (0 to 3 or more). The protein's own ends need no cut.
  function digest(text, id, opts) {
    const o = Object.assign({ missed: 0, minLength: 1, maxLength: Infinity, charges: [1, 2, 3] }, opts || {});
    const p = byId(id);
    if (!p) throw new Error('Unknown protease: ' + id);
    const s = P.clean(text).seq, cuts = sites(s, id, o).filter(x => !x.blocked).map(x => x.after + 1);
    const bounds = [0].concat(cuts, [s.length]), out = [];
    for (let a = 0; a < bounds.length - 1; a++) {
      for (let m = 0; m <= o.missed && a + 1 + m < bounds.length; m++) {
        const from = bounds[a], to = bounds[a + 1 + m], seq = s.slice(from, to);
        if (seq.length < o.minLength || seq.length > o.maxLength || !seq.length) continue;
        const f = peptideFormula(seq, o, from === 0, to === s.length, p);
        const mono = mass(f, 'mono');
        out.push({ from, to, seq, missed: m, formula: formulaText(f), mono, average: mass(f, 'average'), mz: Object.fromEntries(o.charges.map(z => [z, mz(mono, z)])) });
      }
    }
    return out.sort((x, y) => x.from - y.from || x.to - y.to);
  }

  // The mass of a whole protein with changes. mods: [{ id, count }] each applied `count` times (default 1); the program checks that
  // enough eligible residues exist and says so in `warnings` rather than refusing.
  function intactMass(text, opts) {
    const o = opts || {}, cl = P.clean(text), s0 = cl.seq, warnings = [];
    if (!s0.length) return { formula: {}, mono: 0, average: 0, ions: [], warnings: ['No residues.'] };
    const removeMet = !!o.removeMet && s0[0] === 'M';
    if (o.removeMet && !removeMet) warnings.push('The first residue is not Met, so none was removed.');
    const s = removeMet ? s0.slice(1) : s0, f = composition(s), n = P.counts(s);
    for (const m of o.mods || []) {
      const def = modById(m.id);
      if (!def) { warnings.push('Unknown modification: ' + m.id); continue; }
      const times = m.count == null ? 1 : m.count;
      const sideLetters = def.on.replace(/N-term|C-term/g, '').replace(/\s/g, '');
      const ends = /N-term|C-term/.test(def.on);
      const eligible = sideLetters.split('').reduce((t, a) => t + n[a], 0) + (/N-term/.test(def.on) ? 1 : 0) + (/C-term/.test(def.on) ? 1 : 0);
      if (def.on.trim() && !(ends && !sideLetters) && times > eligible) warnings.push(def.name + ' x' + times + ' asked for but only ' + eligible + ' eligible site(s).');
      if (def.on === 'N-term' && def.id === 'pyroglu-q' && s[0] !== 'Q') warnings.push('Pyroglutamate from Gln needs Gln as the first residue.');
      if (def.on === 'N-term' && def.id === 'pyroglu-e' && s[0] !== 'E') warnings.push('Pyroglutamate from Glu needs Glu as the first residue.');
      add(f, def.delta, times);
    }
    const bonds = Math.max(0, Math.floor(o.disulfides || 0));
    if (bonds * 2 > n.C) warnings.push('Disulfides x' + bonds + ' need ' + bonds * 2 + ' Cys but there are only ' + n.C + '.');
    add(f, M.disulfide, bonds);
    if (o.cTermAmide) add(f, modById('amidation').delta, 1);
    const mono = mass(f, 'mono'), avg = mass(f, 'average');
    const zs = o.charges || [1, 2, 3, 5, 10, 20];
    return { formula: f, formulaText: formulaText(f), mono, average: avg, ions: zs.map(z => ({ z, mz: mz(mono, z) })), warnings, unknown: cl.unknown };
  }

  return { PROTEASES: proteases, proteases, sites, digest, composition, mass, intactMass, formulaText, mz, modifications: () => M.modifications.map(m => ({ id: m.id, name: m.name, on: m.on, note: m.note })) };
});
