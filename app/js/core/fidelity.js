// Golden Gate overhang fidelity: how well a set of four-base overhangs keeps each part joining only its true neighbour, and the
// design of a good set.
//
// Formula (Potapov et al. 2018, ACS Synth Biol 7:2665, doi:10.1021/acssynbio.8b00333): the fidelity of one overhang is the share of
// its ligation events that pair with its true partner, correct / (correct + all incorrect), where "incorrect" counts every pairing with
// the other overhangs of the set and their reverse complements; the fidelity of a whole assembly is the product over its junctions.
//
// DATA: the affinity of two overhangs comes from app/js/data/ligation-data.js, which holds the measured counts of Potapov et al. 2018
// (T4 DNA ligase, 18 h at 37 C) and says so (`basis: 'measured'`). If those counts were ever absent the module falls back to a
// structural model and every result says so (`basis: 'placeholder'`), because then the numbers are estimates, not measurements.
//
// Conventions: an overhang is four bases, written 5' to 3' on the top strand of the joint. Its true partner is its reverse complement.
// The pair weight of overhang x against overhang y is the product over positions k of w(x[k], y[3-k]).
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const data = (typeof module === 'object' && module.exports) ? require('../data/ligation-data.js') : root.CloneBioData.ligation;
  const api = factory(dna, data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).fidelity = api;
})(typeof self !== 'undefined' ? self : this, function (dna, DATA) {
  const rc = dna.reverseComplement;
  const LIMITS = { medium: 0.9, high: 0.8 };   // set fidelity below these is reported as a risk (rule of thumb, spec 04 section 8, question 4)
  const ALL = (() => { const out = []; for (const a of 'ACGT') for (const b of 'ACGT') for (const c of 'ACGT') for (const d of 'ACGT') out.push(a + b + c + d); return out; })();
  const usable = x => /^[ACGT]{4}$/.test(x) && x !== rc(x);
  const canonical = x => (x < rc(x) ? x : rc(x));

  const basisOf = data => (data && data.meta && data.meta.verified && data.counts ? 'measured' : 'placeholder');
  const PLACEHOLDER_TEXT = 'An estimate from a simple pairing model, not measured data: the measured table has not been entered yet (UNVERIFIED).';
  const basisTextOf = d => {
    if (basisOf(d) !== 'measured') return PLACEHOLDER_TEXT;
    const m = d.meta, where = m.source && m.source.citation;
    return 'From measured ligation counts' + (m.condition ? ' for ' + m.condition : '') + (where ? ' (' + where + ')' : '') + '.';
  };
  const BASIS_TEXT = { measured: basisTextOf(DATA), placeholder: PLACEHOLDER_TEXT };
  // The table to use, and whether it is the one measured with this assembly's own enzyme. A table given outright is taken as
  // given. Otherwise the enzyme's own table is used; if there is none for it, the usual table stands in and `substituted` says
  // so, because counts measured with one enzyme are not a measurement of another.
  function tableFor(opts) {
    if (opts && opts.data) return { data: opts.data, asked: null, substituted: false };
    const asked = (opts && opts.enzyme) || null;
    if (asked && typeof DATA.forEnzyme === 'function') { const d = DATA.forEnzyme(asked); if (d) return { data: d, asked, substituted: false }; }
    return { data: DATA, asked, substituted: !!asked };
  }
  function dataFor(opts) { return tableFor(opts).data; }

  const isWobble = (a, b) => (a === 'G' && b === 'T') || (a === 'T' && b === 'G');
  // The signal of overhang x meeting overhang y (both 5' to 3'); the pair that belongs together is y = rc(x).
  function affinity(x, y, d) {
    d = d || DATA;
    if (d.counts && d.meta && d.meta.verified && d.counts[x] && d.counts[x][y] !== undefined) return d.counts[x][y];
    if (d.counts && d.meta && d.meta.verified) return 0;
    const m = d.model;
    let w = 1;
    for (let k = 0; k < 4; k++) {
      const a = x[k], b = y[3 - k];
      w *= dna.COMPLEMENT[a] === b ? m.wc : isWobble(a, b) ? m.wobble : m.mismatch;
    }
    return w;
  }

  // Normalise a list of overhangs to upper case four-base strings, returning problems found.
  function check(set) {
    const list = set.map(x => String(x).toUpperCase()), problems = [];
    list.forEach((x, i) => {
      if (!/^[ACGT]{4}$/.test(x)) problems.push({ code: 'not-four-bases', overhang: x, message: 'The overhang ' + x + ' is not four bases of A, C, G and T.' });
      else if (x === rc(x)) problems.push({ code: 'palindrome', overhang: x, message: x + ' reads the same on both strands, so it can join to itself.' });
      list.forEach((y, j) => {
        if (j <= i || !/^[ACGT]{4}$/.test(x) || !/^[ACGT]{4}$/.test(y)) return;
        if (x === y) problems.push({ code: 'repeated', overhang: x, message: x + ' is used at more than one joint.' });
        else if (x === rc(y)) problems.push({ code: 'reverse-complement', overhang: x, message: x + ' and ' + y + ' are reverse complements of each other, so they pair with each other.' });
      });
    });
    return { list, problems };
  }

  // Fidelity of each overhang of `set` and of the whole set.
  // Returns { fidelity, junctions: [{ overhang, fidelity, correct, wrong, worst: [{ partner, share }] }], problems, basis, basisText, note }.
  function setFidelity(set, opts) {
    const picked = tableFor(opts), d = picked.data, { list, problems } = check(set), basis = basisOf(d);
    const measuredWith = (d.meta && d.meta.enzyme) || null;
    const standIn = picked.substituted && basis === 'measured'
      ? ' No counts have been measured for ' + picked.asked + ', so this is the table for ' + measuredWith + ' standing in; treat it as a guide, not a measurement of ' + picked.asked + '.'
      : '';
    const out = { fidelity: 0, junctions: [], problems, basis, basisText: basisTextOf(d) + standIn, enzyme: measuredWith, askedEnzyme: picked.asked, substituted: !!standIn, condition: (d.meta && d.meta.condition) || null, weakest: null };
    if (problems.some(p => p.code === 'not-four-bases')) return out;
    const ends = [...new Set(list.concat(list.map(rc)))];
    let product = 1;
    for (const o of list) {
      const correct = affinity(o, rc(o), d);
      const wrongs = ends.filter(y => y !== rc(o)).map(y => ({ partner: y, w: affinity(o, y, d) }));
      const wrong = wrongs.reduce((s, x) => s + x.w, 0);
      const f = correct + wrong > 0 ? correct / (correct + wrong) : 0;
      const worst = wrongs.filter(x => x.w > 0).sort((a, b) => b.w - a.w || (a.partner < b.partner ? -1 : 1)).slice(0, 3).map(x => ({ partner: x.partner, share: x.w / (correct + wrong) }));
      out.junctions.push({ overhang: o, fidelity: f, correct, wrong, worst });
      product *= f;
    }
    out.fidelity = problems.length ? 0 : product;
    out.rawProduct = product;
    out.weakest = out.junctions.length ? out.junctions.reduce((b, j) => (j.fidelity < b.fidelity ? j : b)) : null;
    return out;
  }

  // A plain-language risk level for a set fidelity.
  function risk(f) { return f < LIMITS.high ? 'high' : f < LIMITS.medium ? 'medium' : 'low'; }

  // Best set of n overhangs found by a greedy build then single swaps, deterministic.
  // opts: { fixed: [], exclude: [], data, passes (3) }. Fixed overhangs stay. Returns { set, fidelity, result }.
  function designSet(n, opts) {
    const o = Object.assign({ fixed: [], exclude: [], passes: 3 }, opts || {});
    const fixed = o.fixed.map(x => String(x).toUpperCase());
    const banned = new Set(o.exclude.map(x => String(x).toUpperCase()).flatMap(x => [x, rc(x)]));
    for (const f of fixed) { banned.add(f); banned.add(rc(f)); }
    const pool = ALL.filter(x => usable(x) && x === canonical(x) && !banned.has(x));
    const score = set => { const r = setFidelity(set, o); return r.problems.length ? -1 : r.rawProduct; };
    const set = fixed.slice();
    if (n < fixed.length) return { set: fixed.slice(0, n), fidelity: score(fixed.slice(0, n)), result: setFidelity(fixed.slice(0, n), o) };
    while (set.length < n) {
      let best = null;
      for (const c of pool) {
        if (set.includes(c) || set.includes(rc(c))) continue;
        const s = score(set.concat([c]));
        if (!best || s > best.s + 1e-12) best = { c, s };
      }
      if (!best) break;
      set.push(best.c);
    }
    for (let pass = 0; pass < o.passes; pass++) {
      let improved = false;
      for (let i = fixed.length; i < set.length; i++) {
        let cur = score(set);
        for (const c of pool) {
          if (set.includes(c) || set.includes(rc(c))) continue;
          const t = set.slice(); t[i] = c;
          const s = score(t);
          if (s > cur + 1e-12) { set[i] = c; cur = s; improved = true; }
        }
      }
      if (!improved) break;
    }
    const result = setFidelity(set, o);
    return { set, fidelity: result.fidelity, result };
  }

  // Choose the overhang for each requested split point of a sequence. `positions` are 0-based indexes where a joint's four bases
  // start (the top-strand overhang is seq.slice(p, p + 4)); `opts.window` (default 8) lets each move by up to that many bases either
  // way. The overhang is read from the sequence so no base changes. `opts.fixed` are overhangs already in use (such as the vector's).
  // Returns { choices: [{ target, position, overhang }], fidelity, result } or { error }.
  function designJunctions(seq, positions, opts) {
    const o = Object.assign({ window: 8, fixed: [], beam: 24 }, opts || {});
    const s = String(seq).toUpperCase();
    const fixed = o.fixed.map(x => String(x).toUpperCase());
    const cands = positions.map(p => {
      const list = [];
      for (let q = Math.max(0, p - o.window); q <= Math.min(s.length - 4, p + o.window); q++) {
        const oh = s.slice(q, q + 4);
        if (usable(oh) && !fixed.includes(oh) && !fixed.includes(rc(oh))) list.push({ position: q, overhang: oh, target: p });
      }
      return list.sort((a, b) => Math.abs(a.position - a.target) - Math.abs(b.position - b.target) || a.position - b.position);
    });
    if (cands.some(c => !c.length)) return { error: 'No usable four-base overhang lies within ' + o.window + ' bases of one of the split points.' };
    let beam = [{ picks: [], score: 1 }];
    for (const list of cands) {
      const next = [];
      for (const b of beam) for (const c of list) {
        const taken = b.picks.map(x => x.overhang);
        if (taken.includes(c.overhang) || taken.includes(rc(c.overhang))) continue;
        // joints must also be in order and apart: the next joint starts at least 4 bases after the previous one
        const prev = b.picks[b.picks.length - 1];
        if (prev && c.position < prev.position + 4) continue;
        const picks = b.picks.concat([c]), r = setFidelity(fixed.concat(picks.map(x => x.overhang)), o);
        next.push({ picks, score: r.rawProduct });
      }
      const key = b => b.picks.map(x => String(1000000 + x.position)).join();
      next.sort((a, b) => (b.score - a.score) || (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0));
      beam = next.slice(0, o.beam);
      if (!beam.length) return { error: 'The split points are too close together or too few distinct overhangs exist among them.' };
    }
    const best = beam[0], result = setFidelity(fixed.concat(best.picks.map(x => x.overhang)), o);
    return { choices: best.picks, fidelity: result.fidelity, result };
  }

  return { LIMITS, DATA, ALL, affinity, check, setFidelity, risk, designSet, designJunctions, usable, basisOf, basisTextOf, dataFor, tableFor, BASIS_TEXT };
});
