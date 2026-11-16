// Primer pair design on a template with limits the person sets: a target the product must contain, a product size range, primer
// length, Tm and GC limits, a G or C clamp, and masks (regions no primer may touch) and variants (known differences between
// individuals that a primer should not sit on).
//
// Every candidate is tested against hard limits first; the number lost to each limit is returned, so when nothing passes the person
// can see which limit to relax. Candidates that pass are ranked by the penalty of pcr.primerPenalty (Tm distance, GC, clamp, runs, the
// fold from fold.js, and how many places the primer binds in the template) plus pair terms. Coordinates are 0-based, half-open, on the
// template's top strand; a reverse primer is given by the top-strand range it covers and its own 5' to 3' sequence.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const fold = (typeof module === 'object' && module.exports) ? require('./fold.js') : root.CloneBio.fold;
  const pr = (typeof module === 'object' && module.exports) ? require('./primers.js') : root.CloneBio.primers;
  const pcr = (typeof module === 'object' && module.exports) ? require('./pcr.js') : root.CloneBio.pcr;
  const api = factory(dna, thermo, fold, pr, pcr);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primerdesign = api;
})(typeof self !== 'undefined' ? self : this, function (dna, thermo, fold, pr, pcr) {
  const rc = dna.reverseComplement;
  const DEFAULTS = {
    product: { min: 100, max: 1000 },
    len: { min: 18, max: 30 },
    tm: { min: 57, opt: 60, max: 63 },
    gc: { min: 40, max: 60 },
    clamp: { min: 1, max: 3 },        // G or C among the last five bases
    variantEnd3: 5, variantAvoid: 'end3', softMask: false, maxTmDiff: 3, maxRun: 4, top: 5, shortlist: 40, conditions: null
  };
  const RULES = ['ambiguous', 'masked', 'variant', 'gc', 'clamp', 'run', 'tm'];

  const overlaps = (a0, a1, b0, b1) => a0 < b1 && b0 < a1;

  // template: a string; opts: { target: { from, to } (required), product, len, tm, gc, clamp, masks: [{ from, to }], variants: [pos | { from, to }],
  // variantEnd3, variantAvoid ('end3' | 'anywhere'), softMask, maxTmDiff, maxRun, top, conditions }.
  // Returns { pairs, rejected: { fwd: {rule: n}, rev: {rule: n} }, candidates: { fwd, rev }, notes }.
  function designPrimers(template, opts) {
    const o = Object.assign({}, DEFAULTS, opts || {});
    for (const k of ['product', 'len', 'tm', 'gc', 'clamp']) o[k] = Object.assign({}, DEFAULTS[k], (opts || {})[k] || {});
    const raw = String(template), seq = raw.toUpperCase().replace(/[^A-Z]/g, ''), n = seq.length;
    if (!o.target || !(o.target.from >= 0 && o.target.to > o.target.from && o.target.to <= n)) throw new Error('Choose a target range inside the template.');
    const T = o.target;
    const masks = (o.masks || []).map(m => ({ from: m.from, to: m.to }));
    if (o.softMask) { const letters = raw.replace(/[^A-Za-z]/g, ''); let start = -1; for (let i = 0; i <= letters.length; i++) { const low = i < letters.length && letters[i] === letters[i].toLowerCase() && letters[i] !== letters[i].toUpperCase(); if (low && start < 0) start = i; if (!low && start >= 0) { masks.push({ from: start, to: i }); start = -1; } } }
    const variants = (o.variants || []).map(v => (typeof v === 'number' ? { from: v, to: v + 1 } : { from: v.from, to: v.to == null ? v.from + 1 : v.to }));
    const notes = [], rejected = { fwd: {}, rev: {} }, count = (side, rule) => { rejected[side][rule] = (rejected[side][rule] || 0) + 1; };
    if (o.product.max < T.to - T.from) notes.push('The largest product allowed (' + o.product.max + ') is shorter than the target (' + (T.to - T.from) + ').');

    // test one candidate (top-strand range [from, to), side 'fwd' or 'rev'); returns the rule that failed, or null
    function test(from, to, side, primerSeq) {
      if (/[^ACGT]/.test(primerSeq)) return 'ambiguous';
      if (masks.some(m => overlaps(from, to, m.from, m.to))) return 'masked';
      for (const v of variants) {
        if (!overlaps(from, to, v.from, v.to)) continue;
        if (o.variantAvoid === 'anywhere') return 'variant';
        const end3 = side === 'fwd' ? [to - o.variantEnd3, to] : [from, from + o.variantEnd3];
        if (overlaps(v.from, v.to, end3[0], end3[1])) return 'variant';
      }
      const gc = pr.gcPercent(primerSeq);
      if (gc < o.gc.min || gc > o.gc.max) return 'gc';
      const clamp = (primerSeq.slice(-5).match(/[GC]/g) || []).length;
      if (clamp < o.clamp.min || clamp > o.clamp.max) return 'clamp';
      if (pr.longestRun(primerSeq) > o.maxRun) return 'run';
      const t = thermo.tm(primerSeq, o.conditions, { role: 'binding' }).tm;
      if (!(t >= o.tm.min && t <= o.tm.max)) return 'tm';
      return null;
    }

    const fwd = [], rev = [];
    const sLo = Math.max(0, T.to - o.product.max), eHi = Math.min(n, T.from + o.product.max);
    for (let s = sLo; s <= T.from; s++) {
      for (let len = o.len.min; len <= o.len.max && s + len <= n; len++) {
        const b = seq.slice(s, s + len), why = test(s, s + len, 'fwd', b);
        if (why) count('fwd', why); else fwd.push({ seq: b, from: s, to: s + len });
      }
    }
    for (let e = T.to; e <= eHi; e++) {
      for (let len = o.len.min; len <= o.len.max && e - len >= 0; len++) {
        const b = rc(seq.slice(e - len, e)), why = test(e - len, e, 'rev', b);
        if (why) count('rev', why); else rev.push({ seq: b, from: e - len, to: e });
      }
    }
    // a cheap first ranking keeps the expensive checks (fold, binding search) to a shortlist
    const cheap = c => { const t = thermo.tm(c.seq, o.conditions, { role: 'binding' }).tm; c.tm = t; return Math.abs(t - o.tm.opt) + 0.05 * c.seq.length; };
    const shortlist = list => { for (const c of list) c.cheap = cheap(c); return list.sort((a, b) => a.cheap - b.cheap || a.from - b.from || a.to - b.to).slice(0, o.shortlist); };
    const F = shortlist(fwd), R = shortlist(rev);
    const doc = { seq, circular: false };
    const detail = c => {
      const sites = pcr.bindingSites(doc, c.seq, { minExact: Math.min(c.seq.length, 14) }).length;
      const sc = pcr.primerPenalty(c.seq, { targetTm: o.tm.opt, conditions: o.conditions }, sites);
      const d = sc.info;
      c.gc = d.gc; c.clamp = d.clamp; c.hairpin = d.hairpin.dg; c.selfDimer = d.selfDimer.dg; c.threePrime = d.threePrime; c.sites = sites;
      c.pen = sc.pen + (d.threePrime < -9 ? 2 + (-9 - d.threePrime) : 0); c.notes = sc.notes.slice();
      if (d.threePrime < -9) c.notes.push('very stable 3′ end');
      const hit = variants.filter(v => overlaps(c.from, c.to, v.from, v.to));
      if (hit.length) c.notes.push('covers ' + (hit.length === 1 ? 'a variant' : hit.length + ' variants') + ' away from the 3′ end');
      c.warnings = d.warnings;
    };
    F.forEach(detail); R.forEach(detail);
    const pairs = [];
    for (const f of F) for (const r of R) {
      const size = r.to - f.from;
      if (size < o.product.min || size > o.product.max) continue;
      const diff = Math.abs(f.tm - r.tm);
      if (diff > o.maxTmDiff) continue;
      const cross = fold.dimer(f.seq, r.seq);
      let pen = f.pen + r.pen + 1.5 * diff + 0.001 * (size - o.product.min);
      const pn = [];
      if (cross.dg <= -8) pen += -cross.dg - 7;
      if (cross.endsAt3 && cross.dg <= -5) { pen += 3; pn.push('the primers can pair at a 3′ end (primer-dimer risk)'); }
      pairs.push({ fwd: f, rev: r, size, tmDiff: diff, cross: { dg: cross.dg, endsAt3: cross.endsAt3 }, penalty: pen, notes: pn });
    }
    pairs.sort((a, b) => a.penalty - b.penalty || a.fwd.from - b.fwd.from || a.rev.to - b.rev.to);
    const out = [], seen = new Set();
    for (const p of pairs) { const key = p.fwd.from + ':' + p.fwd.to + ':' + p.rev.from + ':' + p.rev.to; if (seen.has(key)) continue; seen.add(key); out.push(p); if (out.length >= o.top) break; }
    if (!out.length) {
      const sum = side => RULES.filter(r => rejected[side][r]).map(r => rejected[side][r] + ' by ' + r).join(', ') || 'none';
      notes.push('No pair passes every limit. Forward candidates lost: ' + sum('fwd') + '. Reverse candidates lost: ' + sum('rev') + '. ' + (F.length && R.length ? 'Primers passed on both sides but no pair fits the product size and Tm difference limits.' : 'Relax the limit that removed the most.'));
    }
    return { pairs: out, rejected, candidates: { fwd: fwd.length, rev: rev.length }, notes };
  }

  return { DEFAULTS, RULES, designPrimers };
});
