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
// Cleavage rules are listed with their source and status. On 2026-11-18 each rule was compared with curated documentation (SIB
// PeptideCutter, MEROPS); rules that could not be checked (Glu-C in phosphate, HRV 3C) stay UNVERIFIED and say why. Rules that disagreed
// with the source were corrected (Arg-C, chymotrypsin, enterokinase) and trypsin follows the documented exceptions. test/proteolysis.test.js
// fails if a rule is marked verified without a source and a check date. Real enzymes cut some sites partly or not at all; a site list is
// where cutting is expected, not a promise.
(function (root, factory) {
  const P = (typeof module === 'object' && module.exports) ? require('./protein.js') : root.CloneBio.protein;
  const M = (typeof module === 'object' && module.exports) ? require('../data/mass-data.js') : root.CloneBioData.mass;
  const api = factory(P, M);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).proteolysis = api;
})(typeof self !== 'undefined' ? self : this, function (P, M) {
  // Every rule carries the status of the check made on 2026-11-18: 'verified' means the rule was compared with the named source text in that
  // session; 'UNVERIFIED' means it could not be (the reason is in `source`). test/proteolysis.test.js fails if a rule is marked verified
  // without a source and a check date.
  const CHECKED = '2026-11-18';
  const un = (extra) => Object.assign({ status: 'UNVERIFIED', checkedOn: null }, extra);
  const ok = (extra) => Object.assign({ status: 'verified', checkedOn: CHECKED }, extra);
  const PC = 'SIB Swiss Institute of Bioinformatics, PeptideCutter, "Cleavage specificities of selected enzymes and chemicals" (page peptide_cutter/peptidecutter_enzymes.html on the SIB web server), which cites Keil (1992) and Barrett et al. (1998); the page text and its P4-P2\' table were read and compared with this rule (Keil and Barrett themselves were not read)';
  const PROLINE = o => o.ignoreProline;
  // `cut(s, i, o)` is true when the enzyme cuts between residue i and i + 1 of s (both exist, except for the end checks done by the caller).
  const PROTEASES = [
    ok({ id: 'trypsin', name: 'Trypsin', kind: 'enzyme', rule: 'after Lys or Arg, not before Pro (unless Trp-Lys-Pro or Met-Arg-Pro); not at the five Keil blocking contexts', source: PC + '. Table: P1 K or R, P1\' not P; Pro exceptions W-K-P and M-R-P still cut; no cut at C/D-K-D, C-K-H, C-K-Y, C-R-K, R-R-H, R-R-R. All of these are implemented here.',
      cut: (s, i, o) => {
        const p1 = s[i], p2 = s[i - 1], q = s[i + 1];
        if (p1 !== 'K' && p1 !== 'R') return false;
        if (q === 'P' && !PROLINE(o) && !((p1 === 'K' && p2 === 'W') || (p1 === 'R' && p2 === 'M'))) return false;
        if (p1 === 'K' && (((p2 === 'C' || p2 === 'D') && q === 'D') || (p2 === 'C' && (q === 'H' || q === 'Y')))) return false;
        if (p1 === 'R' && ((p2 === 'C' && q === 'K') || (p2 === 'R' && (q === 'H' || q === 'R')))) return false;
        return true;
      } }),
    ok({ id: 'lysc', name: 'Lys-C', kind: 'enzyme', rule: 'after Lys (also before Pro)', source: PC + '. Table: P1 K, no restriction at P1\'.', cut: (s, i) => s[i] === 'K' }),
    ok({ id: 'argc', name: 'Arg-C', kind: 'enzyme', rule: 'after Arg (also before Pro)', source: PC + '. Table: P1 R, no restriction at P1\' (text: "only moderately affected by residues in position P1\'"). CORRECTED on 2026-11-18: the earlier rule blocked cuts before Pro, which this source does not say.', cut: (s, i) => s[i] === 'R' }),
    ok({ id: 'gluc', name: 'Glu-C (bicarbonate)', kind: 'enzyme', rule: 'after Glu, not before Pro', source: PC + '. Table: P1 E (Glu-specific; Asp cut 100 to 1000 fold less). The Pro block is the page\'s text "disfavouring of Pro in position P1\'" (not a table column), kept as the switchable not-before-Pro rule.', cut: (s, i, o) => s[i] === 'E' && (o.ignoreProline || s[i + 1] !== 'P') }),
    ok({ id: 'gluc-phos', name: 'Glu-C (phosphate)', kind: 'enzyme', rule: 'after Glu or Asp, not before Pro', source: 'Promega Glu-C, Sequencing Grade, product information sheet (Literature 9PIV165, revised 1/18; read 2026-11-18 at https://ch.promega.com/resources/protocols/product-information-sheets/n/gluc-sequencing-grade-protocol): "In phosphate buffers cleavage occurs at the aspartic and glutamic residues" (in ammonium bicarbonate and ammonium acetate the enzyme prefers glutamic residues). The sheet does not mention the proline exception; that part is carried over from the bicarbonate rule (see Glu-C bicarbonate).', cut: (s, i, o) => 'ED'.includes(s[i]) && (o.ignoreProline || s[i + 1] !== 'P') }),
    ok({ id: 'aspn', name: 'Asp-N', kind: 'enzyme', rule: 'before Asp', source: PC + '. Table: P1\' D, no other column.', cut: (s, i) => s[i + 1] === 'D' }),
    ok({ id: 'chymo-high', name: 'Chymotrypsin (high specificity)', kind: 'enzyme', rule: 'after Phe or Tyr, or after Trp unless Met follows; not before Pro', source: PC + '. Table: P1 F or Y with P1\' not P; P1 W with P1\' not M or P. CORRECTED on 2026-11-18: Trp followed by Met is now not cut (the earlier rule had only the Pro exception).', cut: (s, i, o) => { const a = s[i], b = s[i + 1]; if (b === 'P' && !o.ignoreProline) return false; return a === 'F' || a === 'Y' || (a === 'W' && b !== 'M'); } }),
    ok({ id: 'chymo-low', name: 'Chymotrypsin (low specificity)', kind: 'enzyme', rule: 'after Phe, Leu, Tyr, Trp, Met or His, with the page\'s exceptions; not before Pro', source: PC + '. Table: F, L, Y (P1\' not P); W (not M or P); M (not P or Y); H (not D, M, P or W). CORRECTED on 2026-11-18: His added as a P1 residue and the Trp-Met, Met-Tyr and His-Asp/Met/Trp exceptions added.', cut: (s, i, o) => { const a = s[i], b = s[i + 1]; if (b === 'P' && !o.ignoreProline) return false; return a === 'F' || a === 'L' || a === 'Y' || (a === 'W' && b !== 'M') || (a === 'M' && b !== 'Y') || (a === 'H' && !'DMW'.includes(b)); } }),
    ok({ id: 'cnbr', name: 'Cyanogen bromide (chemical)', kind: 'chemical', rule: 'after Met; the Met becomes homoserine lactone', source: PC + '. Table: P1 M. The end group: SIB FindMod "Mass values used" (page findmod/findmod_masses.html on the SIB web server) lists Homoserine Lactone (HSL) 100.03985 mono / 100.09714 average, which equals this rule\'s end group (Met residue plus the change plus water) less one hydrogen; checked in test/proteolysis.test.js. The page notes that Ser or Thr after Met can resist CNBr; that is not modelled (a site list is where cutting is expected).', cut: (s, i) => s[i] === 'M', cTermDelta: M.homoserineLactone }),
    ok({ id: 'tev', name: 'TEV protease', kind: 'enzyme', rule: 'ENLYFQ then Gly or Ser: cuts between Q and the next residue', source: 'MEROPS C04.004 tobacco etch virus NIa peptidase (https://www.ebi.ac.uk/merops/cgi-bin/pepsum?id=C04.004: "sequence specificity (ENLYFQ G/S)"; its observed matrix has Gln at P1 in 13 of 14 cleavages and G or S at P1\') and ' + PC + '. Table text: motif E-Xaa-Xaa-Y-Xaa-Q-(G/S), cut between Q and G/S, most common ENLYFQG. This rule requires the full ENLYFQ, which is narrower than the general motif. (Kapust et al. 2001/2002 was not fetched.)', cut: (s, i) => i >= 5 && s.slice(i - 5, i + 1) === 'ENLYFQ' && 'GS'.includes(s[i + 1]) }),
    ok({ id: 'thrombin', name: 'Thrombin (LVPR-GS site)', kind: 'enzyme', rule: 'LVPR then Gly: cuts after the Arg', source: PC + '. Table: P4 and P3 hydrophobic (A,F,G,I,L,T,V,M), P2 P, P1 R, P1\' and P2\' not D or E (and G-R-G). The LVPR|G site fits that motif; MEROPS S01.217 thrombin (https://www.ebi.ac.uk/merops/cgi-bin/pepsum?id=S01.217) pattern "-/-/palg/R sag/-/-/-" agrees. The rule here is the one conventional tag site, narrower than the general motif.', cut: (s, i) => i >= 3 && s.slice(i - 3, i + 1) === 'LVPR' && s[i + 1] === 'G' }),
    ok({ id: 'factorxa', name: 'Factor Xa', kind: 'enzyme', rule: 'Ile, Glu or Asp, Gly, Arg: cuts after the Arg', source: PC + '. Table: P4 A,F,G,I,L,T,V or M, P3 D or E, P2 G, P1 R, no P1\' condition. The I-(E/D)-G-R sites fit that motif; MEROPS S01.216 coagulation factor Xa (https://www.ebi.ac.uk/merops/cgi-bin/pepsum?id=S01.216) shows Gly at P2 in 30 of 63 cleavages and Arg at P1. The rule here is the conventional tag site, narrower than the general motif.', cut: (s, i) => i >= 3 && s[i - 3] === 'I' && 'ED'.includes(s[i - 2]) && s[i - 1] === 'G' && s[i] === 'R' }),
    ok({ id: 'enterokinase', name: 'Enterokinase', kind: 'enzyme', rule: 'DDDDK: cuts after the Lys', source: PC + '. Text: recognises Asp-Asp-Asp-Asp-Lys-|-X, X any residue (the page\'s implemented motif also lets Glu replace Asp, which this rule does not). CORRECTED on 2026-11-18: the earlier rule did not cut before Pro, which this source does not say; MEROPS S01.156 enteropeptidase (https://www.ebi.ac.uk/merops/cgi-bin/pepsum?id=S01.156) shows no Pro at P1\' in 21 cleavages.', cut: (s, i) => i >= 4 && s.slice(i - 4, i + 1) === 'DDDDK' }),
    un({ id: 'prescission', name: 'HRV 3C (PreScission) site', kind: 'enzyme', rule: 'LEVLFQ then Gly-Pro: cuts after Gln', source: 'NOT VERIFIED. The supplier page (Cytiva) returned an empty script-only page, the PeptideCutter list has no HRV 3C entry, and MEROPS C03.007 human rhinovirus 2-type picornain 3C (https://www.ebi.ac.uk/merops/cgi-bin/pepsum?id=C03.007) gives no cleavage specificity or site. The LEVLFQ|GP site is kept as the commonly documented one. 2026-11-21 retry: a search result excerpt of the Cytiva 27-0843-01 sheet says cleavage is between the Gln and Gly of LeuGluValLeuPheGln/GlyPro, but the sheet itself (a copy at pdf.dutscher.com, compressed text) and the Cytiva, Sigma and Fisher pages could not be read here, so it stays UNVERIFIED.', cut: (s, i) => i >= 5 && s.slice(i - 5, i + 1) === 'LEVLFQ' && s[i + 1] === 'G' && s[i + 2] === 'P' })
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
