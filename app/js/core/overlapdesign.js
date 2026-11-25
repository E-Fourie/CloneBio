// Overlap design for homology-based assembly: kit presets and an optimiser that chooses, for every joint, how long the shared stretch
// is and how much of it each side contributes, then writes the primers.
//
// The presets are GENERIC parameter sets (a length range and a melting-temperature target for the overlap). They are not any
// manufacturer's protocol and make no claim to match one. Every number in them is a starting value that the owner has not yet compared
// with the published range (`rangeChecked: false`, spec 04 section 5.2); each carries the citation of the method paper it belongs to
// (`citationChecked`: true where authors, journal, volume and pages match the Europe PMC record on 2026-11-21; the HiFi entry cites the Gibson paper as a related chemistry and stays false).
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const fold = (typeof module === 'object' && module.exports) ? require('./fold.js') : root.CloneBio.fold;
  const pr = (typeof module === 'object' && module.exports) ? require('./primers.js') : root.CloneBio.primers;
  const pcr = (typeof module === 'object' && module.exports) ? require('./pcr.js') : root.CloneBio.pcr;
  const api = factory(dna, thermo, fold, pr, pcr);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).overlapdesign = api;
})(typeof self !== 'undefined' ? self : this, function (dna, thermo, fold, pr, pcr) {
  const rc = dna.reverseComplement;
  const LIMITS = { gcLow: 40, gcHigh: 60, runFrom: 5, hairpinDg: -2, dimerDg: -6, repeatPenalty: 20, lengthWeight: 0.02, balanceWeight: 0.01, bindMin: 18, bindMax: 30, bindTm: 60 };

  const PRESETS = {
    gibson: { id: 'gibson', label: 'Gibson-style', minOverlap: 15, maxOverlap: 25, targetTm: 55, citation: 'Gibson DG et al. Nat Methods 2009;6:343-345', about: 'Exonuclease, polymerase and ligase in one isothermal reaction; overlaps of 15 to 25 bases for two or three pieces (the maker gives 20 to 80 for four to six).' },
    hifi: { id: 'hifi', label: 'HiFi-style', minOverlap: 15, maxOverlap: 30, targetTm: 52, citation: 'Gibson DG et al. Nat Methods 2009;6:343-345 (same chemistry family)', about: 'A Gibson-family mix tuned for shorter overlaps.' },
    infusion: { id: 'infusion', label: 'In-Fusion-style', minOverlap: 15, maxOverlap: 25, targetTm: 50, citation: 'Zhu B et al. BioTechniques 2007;43:354-359', about: 'Poxvirus-polymerase-based joining of ends with about fifteen bases in common.' },
    slic: { id: 'slic', label: 'SLIC', minOverlap: 20, maxOverlap: 30, targetTm: 55, citation: 'Li MZ, Elledge SJ. Nat Methods 2007;4:251-256', about: 'T4 polymerase chews the ends back; annealed overlaps are repaired in the cell.' },
    cpec: { id: 'cpec', label: 'CPEC', minOverlap: 20, maxOverlap: 35, targetTm: 60, citation: 'Quan J, Tian J. PLoS ONE 2009;4:e6441', about: 'The overlaps prime each other in a PCR without added primers, so their Tm should be near the annealing temperature.' },
    user: { id: 'user', label: 'USER', minOverlap: 8, maxOverlap: 14, targetTm: 35, citation: 'Geu-Flores F et al. Nucleic Acids Res 2007;35:e55', about: 'A uracil in the primer is cut out to leave a short 3′ overhang; the overlap is short, so its Tm is low. Replace one T inside the overlap with U in the primer.' }
  };
  for (const p of Object.values(PRESETS)) { p.status = 'generic'; p.rangeChecked = false; p.citationChecked = false; p.note = 'Generic starting values, not a manufacturer protocol: check the instructions of the reagent you use.'; }
  // What was read (Europe PMC records and full text on 2026-11-21; maker pages on 2026-11-21 in a browser, text read as shown).
  // Takara's In-Fusion pages answered with a bot-check page and were not bypassed; Zhu 2007 and Li and Elledge 2007 are not open access.
  const CITED = { gibson: 1, infusion: 1, slic: 1, cpec: 1, user: 1 };
  for (const id of Object.keys(CITED)) PRESETS[id].citationChecked = true; // authors, journal, volume and pages match the Europe PMC record
  // Overlap lengths below are the maker's printed ranges; the Tm targets are the program's own setting (the maker's Tm rule uses the 2 and 4 degree count, a different scale from the nearest-neighbour Tm used here).
  PRESETS.hifi.rangeChecked = true;
  PRESETS.hifi.evidence = 'NEB protocol "NEBuilder HiFi DNA Assembly Reaction Protocol" (neb.com, read 2026-11-21): "design 15-20 bp overlap regions" for 2 to 3 fragments and "20-30 bp" for 4 to 6 fragments; the page opens with "overlaps (15-30 bp)". The program range 15-30 equals that. The Tm of 52 is not from NEB (its FAQ gives a minimum of 48 on the 2 and 4 degree count, a different scale), so the target Tm stays the program\'s own setting.';
  PRESETS.gibson.rangeChecked = true;
  PRESETS.gibson.evidence = 'NEB FAQ pages for the Gibson Assembly Master Mix (neb.com, read 2026-11-21): 2 to 3 pieces use "15-25 nt overlaps" and 4 to 6 pieces "20-80 nt"; at least 15 bp with a Tm of 48 or more on the 2 and 4 degree count; at most 100 bp. The product page also says "varied overlaps (15-80 bp)". The preset was changed on 2026-11-21 from 20-40 to 15-25, NEB\'s range for the usual two or three pieces. The Tm of 55 is not from NEB, so the target Tm stays the program\'s own setting.';
  PRESETS.cpec.evidence = 'Quan and Tian 2009 (PLoS ONE 4:e6441, PMC2713398, read in full text): overlap Tm "typically 55-70 C" (also "between 60-70 C" for the examples), supports the target Tm of 60; no overlap length range is stated, so 20-35 is not confirmed.';
  PRESETS.user.evidence = 'Geu-Flores et al. 2007 (Nucleic Acids Res 35:e55, PMC1874642, read in full text): overhangs of 7-9 nt were used and longer ones are "expected to work"; about 8 nt is the design. The 8-14 range and the Tm of 35 are not stated, so they are not confirmed.';
  PRESETS.slic.evidence = 'No maker or method text with this range could be read (Li and Elledge 2007 is not open access). A 2013 PLoS ONE comparison of ligation-independent cloning methods (PMC3871625, read) says only that SLIC "can work well with overhangs of ~15 bp"; that is a second-hand statement, so 20-30 is not confirmed.';
  PRESETS.infusion.evidence = 'No source with this range could be read: the Takara pages answered with a bot-check page (not bypassed) and Zhu et al. 2007 is not open access.';

  const gcOf = s => (s.length ? (100 * (s.match(/[GC]/g) || []).length) / s.length : 0);
  const presetOf = p => (typeof p === 'string' ? PRESETS[p] : p);

  // Penalty (lower is better) and notes for one candidate overlap sequence.
  function scoreOverlap(O, preset, ctx) {
    const cond = ctx && ctx.conditions, notes = [];
    const tm = thermo.tmOverlap(O, cond).tm, gc = gcOf(O);
    let pen = Math.abs(tm - preset.targetTm);
    if (gc < LIMITS.gcLow) { pen += (LIMITS.gcLow - gc) * 0.2; notes.push('GC ' + gc.toFixed(0) + '% is low'); }
    else if (gc > LIMITS.gcHigh) { pen += (gc - LIMITS.gcHigh) * 0.2; notes.push('GC ' + gc.toFixed(0) + '% is high'); }
    const run = pr.longestRun(O);
    if (run >= LIMITS.runFrom) { pen += (run - LIMITS.runFrom + 1) * 2; notes.push('run of ' + run + ' of one base'); }
    const hp = fold.hairpin(O), dm = fold.dimer(O, O);
    if (hp.dg < LIMITS.hairpinDg) { pen += (LIMITS.hairpinDg - hp.dg) * 1.5; notes.push('can fold into a hairpin (' + hp.dg.toFixed(1) + ' kcal/mol)'); }
    if (dm.dg < LIMITS.dimerDg) { pen += (LIMITS.dimerDg - dm.dg); notes.push('can pair with itself (' + dm.dg.toFixed(1) + ' kcal/mol)'); }
    for (const other of (ctx && ctx.others) || []) if (other && (other.includes(O) || other.includes(rc(O)))) { pen += LIMITS.repeatPenalty; notes.push('also occurs inside a piece, so the joint could form in the wrong place'); break; }
    pen += LIMITS.lengthWeight * O.length;
    return { pen, notes, tm, gc, hairpin: hp.dg, selfDimer: dm.dg };
  }

  // The best overlap between the end of `left` and the start of `right` for a preset.
  // opts: { leftMode: 'pcr' | 'fixed', rightMode, conditions, others: [sequences to check for repeats], top (3) }.
  // A side that is 'fixed' cannot be given a tail, so the other side carries the whole overlap.
  // Returns { a (bases taken from the end of left), b (from the start of right), overlap, length, tm, gc, pen, notes, alternatives } or { error }.
  function optimiseJunction(left, right, presetIn, opts) {
    const preset = presetOf(presetIn), o = Object.assign({ leftMode: 'pcr', rightMode: 'pcr', top: 3 }, opts || {});
    if (!preset) return { error: 'Unknown preset.' };
    const L = String(left).toUpperCase(), R = String(right).toUpperCase();
    if (o.leftMode === 'fixed' && o.rightMode === 'fixed') return { error: 'Neither piece is amplified, so no primers can create an overlap; the pieces must already share one.' };
    const cands = [];
    for (let len = preset.minOverlap; len <= preset.maxOverlap; len++) {
      for (let a = 0; a <= len; a++) {
        const b = len - a;
        if (o.leftMode === 'fixed' && b > 0) continue;
        if (o.rightMode === 'fixed' && a > 0) continue;
        if (a > L.length || b > R.length) continue;
        const O = L.slice(L.length - a) + R.slice(0, b);
        if (/[^ACGT]/.test(O)) continue;
        const sc = scoreOverlap(O, preset, o);
        const both = o.leftMode === 'pcr' && o.rightMode === 'pcr';
        cands.push(Object.assign({ a, b, overlap: O, length: len }, sc, { pen: sc.pen + (both ? LIMITS.balanceWeight * Math.abs(a - b) : 0) }));
      }
    }
    if (!cands.length) return { error: 'No overlap of ' + preset.minOverlap + ' to ' + preset.maxOverlap + ' bases can be made from these ends.' };
    cands.sort((x, y) => x.pen - y.pen || x.length - y.length || Math.abs(x.a - x.b) - Math.abs(y.a - y.b) || x.a - y.a);
    return Object.assign({}, cands[0], { alternatives: cands.slice(1, 1 + o.top).map(c => ({ a: c.a, b: c.b, overlap: c.overlap, tm: c.tm, pen: c.pen })), preset: preset.id });
  }

  // The best annealing part for a primer at the start (side 'start') or end ('end') of a piece, by the same penalty as the PCR designer.
  function bindBest(seq, side, o) {
    let best = null;
    const doc = { seq, circular: false };
    for (let len = LIMITS.bindMin; len <= Math.min(LIMITS.bindMax, seq.length); len++) {
      const b = side === 'start' ? seq.slice(0, len) : rc(seq.slice(seq.length - len));
      if (/[^ACGT]/.test(b)) continue;
      const sc = pcr.primerPenalty(b, { targetTm: LIMITS.bindTm, conditions: o.conditions }, pcr.bindingSites(doc, b, { minExact: Math.min(b.length, 14) }).length);
      if (!best || sc.pen < best.pen) best = { binding: b, pen: sc.pen, notes: sc.notes, tm: sc.info.tm };
    }
    return best;
  }

  // Plans a whole assembly. pieces: [{ name, seq, mode: 'pcr' | 'fixed' }] in the order they join; the last joins the first unless opts.linear.
  // Returns { preset, junctions: [{ between: [i, j], a, b, overlap, length, tm, gc, notes, alternatives }], pieces: [{ name, mode, fwd, rev, productLength }], notes }.
  function planAssembly(pieces, presetIn, opts) {
    const preset = presetOf(presetIn), o = Object.assign({ linear: false, conditions: null }, opts || {});
    if (!preset) throw new Error('Unknown preset: ' + presetIn);
    const n = pieces.length, S = pieces.map(p => String(p.seq).toUpperCase());
    const out = { preset, junctions: [], pieces: [], notes: ['Generic ' + preset.label + ' starting values (' + preset.minOverlap + ' to ' + preset.maxOverlap + ' bases, overlap Tm near ' + preset.targetTm + ' °C): ' + preset.note] };
    if (n < 2) { out.notes.push('Add at least two pieces.'); return out; }
    const count = o.linear ? n - 1 : n;
    for (let i = 0; i < count; i++) {
      const j = (i + 1) % n;
      const others = S.filter((_, k) => k !== i && k !== j).concat([S[i], S[j]]);
      const r = optimiseJunction(S[i], S[j], preset, { leftMode: pieces[i].mode || 'pcr', rightMode: pieces[j].mode || 'pcr', conditions: o.conditions, others });
      if (r.error) { out.junctions.push({ between: [i, j], error: r.error }); out.notes.push('Joint ' + (i + 1) + ' to ' + (j + 1) + ': ' + r.error); }
      else out.junctions.push({ between: [i, j], a: r.a, b: r.b, overlap: r.overlap, length: r.length, tm: r.tm, gc: r.gc, notes: r.notes, alternatives: r.alternatives });
    }
    pieces.forEach((p, i) => {
      const info = { name: p.name || 'piece ' + (i + 1), mode: p.mode || 'pcr', length: S[i].length };
      if (info.mode === 'pcr') {
        const prevJ = out.junctions.find(x => x.between[1] === i && !x.error), nextJ = out.junctions.find(x => x.between[0] === i && !x.error);
        const f = bindBest(S[i], 'start', o), r = bindBest(S[i], 'end', o);
        if (!f || !r) out.notes.push(info.name + ': no annealing part with a usable melting temperature could be made from the ends of the piece.');
        else {
          const prevSeq = prevJ ? S[prevJ.between[0]] : '', nextSeq = nextJ ? S[nextJ.between[1]] : '';
          const ftail = prevJ && prevJ.a ? prevSeq.slice(prevSeq.length - prevJ.a) : '', rtail = nextJ && nextJ.b ? rc(nextSeq.slice(0, nextJ.b)) : '';
          info.fwd = { name: info.name + '_F', tail: ftail, binding: f.binding, seq: ftail + f.binding, tm: f.tm, notes: f.notes };
          info.rev = { name: info.name + '_R', tail: rtail, binding: r.binding, seq: rtail + r.binding, tm: r.tm, notes: r.notes };
          info.productLength = ftail.length + S[i].length + (rtail ? rtail.length : 0);
        }
      }
      out.pieces.push(info);
    });
    if (preset.id === 'user') out.notes.push('For USER, replace one T inside each tail with a uracil (deoxyuridine) when ordering the primers; the uracil should not be in the annealing part.');
    return out;
  }

  return { LIMITS, PRESETS, presetOf, scoreOverlap, optimiseJunction, planAssembly };
});
