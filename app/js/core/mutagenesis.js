// Site-directed mutagenesis: which method suits a change, the primers for each method, and a saturation wizard.
//
// A change is one of (all coordinates 0-based, half-open as everywhere in CloneBio):
//   { type: 'substitution', from, to, replacement }   bases [from, to) become `replacement` (may contain IUPAC codes for a degenerate codon)
//   { type: 'deletion', from, to }                    bases [from, to) are removed
//   { type: 'insertion', at, insert }                 `insert` goes in before base `at`
//
// Methods (geometry, section 4.5 of docs/specs/wave1/04-cloning-design.md):
//   overlapping    a pair of complementary primers, each carrying the change between two annealing flanks
//   back-to-back   two primers side by side pointing away from the change; the ends of the product are joined by ligation
//   inverse        the same geometry as back-to-back; for an insertion of 15 or more bases both 5' tails carry the whole insertion
//                  so the ends join by their overlap, without a ligase
//   single-primer  one primer (the overlapping forward primer) copied around the plasmid; yield builds up linearly
// The method scores are rules of thumb (LIMITS); they rank, they do not promise.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const deg = (typeof module === 'object' && module.exports) ? require('./degenerate.js') : root.CloneBio.degenerate;
  const api = factory(dna, thermo, deg);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).mutagenesis = api;
})(typeof self !== 'undefined' ? self : this, function (dna, thermo, deg) {
  const rc = dna.reverseComplement;
  const METHODS = ['overlapping', 'back-to-back', 'inverse', 'single-primer'];
  const LABEL = { overlapping: 'Overlapping (complementary pair)', 'back-to-back': 'Back-to-back', inverse: 'Inverse PCR', 'single-primer': 'Single primer' };
  const LIMITS = { tailMax: 30, overlapTailMin: 15, minFlank: 12, longPrimer: 60, targetTm: 60, minLen: 18, maxLen: 35 };

  const cleanRep = s => String(s || '').toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, '');

  // Normalises any of the change shapes to { type, from, to, rep }.
  function normalise(change, n) {
    let from, to, rep;
    if (change.type === 'insertion') { from = to = change.at; rep = cleanRep(change.insert); if (!rep) throw new Error('Enter the bases to insert.'); }
    else if (change.type === 'deletion') { from = change.from; to = change.to; rep = ''; if (!(to > from)) throw new Error('Choose the bases to delete.'); }
    else { from = change.from; to = change.to; rep = cleanRep(change.replacement); if (!(to > from) && !rep) throw new Error('Choose the bases to change.'); }
    if (!(from >= 0 && to >= from && (n == null || to <= n))) throw new Error('Choose the bases to change inside the sequence.');
    return { type: change.type || (rep.length === 0 ? 'deletion' : to === from ? 'insertion' : 'substitution'), from, to, rep };
  }

  // The sequence after the change.
  function apply(seq, change) { const c = normalise(change, seq.length); return seq.slice(0, c.from) + c.rep + seq.slice(c.to); }

  // ── choosing a method ─────────────────────────────────────

  // Ranks the methods for a change on a template { circular, length }. Returns [{ method, label, score, reasons, cautions }], best first.
  function chooseMethod(change, template) {
    const c = normalise(change), circular = !template || template.circular !== false;
    const size = Math.max(c.rep.length, c.to - c.from), ins = c.rep.length, del = c.to - c.from;
    const out = METHODS.map(method => ({ method, label: LABEL[method], score: 0, reasons: [], cautions: [] }));
    const get = m => out.find(x => x.method === m);
    const add = (m, score, why, caution) => { const o = get(m); o.score = score; if (why) o.reasons.push(why); if (caution) o.cautions.push(caution); };

    // overlapping
    if (c.type === 'substitution') add('overlapping', size <= 6 ? 85 : size <= 20 ? 65 : 30, size <= 6 ? 'A short substitution sits in the middle of two complementary primers, with no ligation step.' : 'The change makes the primers long.', size > 20 ? 'The primers would be longer than ' + (LIMITS.longPrimer - 10) + ' bases; consider back-to-back.' : '');
    else if (c.type === 'insertion') add('overlapping', ins <= 15 ? 75 : ins <= 30 ? 50 : 15, ins <= 15 ? 'A short insertion fits inside a complementary pair.' : 'The insertion is carried by both primers in full, so they get long.', ins > 30 ? 'Primers over ' + LIMITS.longPrimer + ' bases are costly and error-prone; split the insertion with back-to-back or inverse.' : '');
    else add('overlapping', 70, 'A complementary pair whose two flanks meet joins the ends across the deletion.', del > 100 ? 'Both flanks must bridge a ' + del + ' bp gap by annealing to the template far apart; the first rounds copy only the flanks.' : '');
    // back-to-back
    if (c.type === 'deletion') add('back-to-back', 90, 'The two primers sit on either side of the deleted bases and point away from them; any size of deletion is the same job.', 'The linear product needs its ends joined (phosphorylated primers or treated ends, then ligation).');
    else if (c.type === 'insertion') add('back-to-back', ins <= 2 * LIMITS.tailMax ? 85 : 40, 'The insertion sits in the 5′ tails of the primers (split between the two when it is long).', 'The linear product needs its ends joined by ligation.');
    else add('back-to-back', size <= 3 ? 70 : 75, 'The new bases ride on the 5′ end of one primer; the two annealing parts do not overlap, so they cannot form a primer dimer.', 'The linear product needs its ends joined by ligation.');
    // inverse
    if (ins >= LIMITS.overlapTailMin) add('inverse', ins <= 120 ? 80 : 60, 'An insertion of ' + ins + ' bases is carried whole by both tails, so the ends of the product join by their overlap with no ligase.', ins > 120 ? 'Tails longer than 120 bases need long, purified primers; consider assembling the insert as a separate piece.' : '');
    else add('inverse', c.type === 'deletion' ? 70 : 50, 'Same geometry as back-to-back with the ends joined afterwards.', 'The product must be circularised before transformation.');
    // single primer
    add('single-primer', c.type === 'substitution' && size <= 3 ? 30 : 10, 'Only one primer is needed.', 'Yield builds up linearly, not exponentially, so few colonies are expected; use it only when a second primer is unwanted.');

    if (!circular) {
      for (const o of out) { if (o.method !== 'overlapping') { o.score = Math.round(o.score * 0.2); o.cautions.push('These primers amplify around a circle; this template is linear.'); } }
      get('overlapping').reasons.push('On a linear template the complementary pair can be used in two overlapping PCR products that are then joined.');
    }
    out.sort((a, b) => b.score - a.score || METHODS.indexOf(a.method) - METHODS.indexOf(b.method));
    out.forEach(o => { o.cautions = o.cautions.filter(Boolean); });
    return out;
  }

  // ── primer design ─────────────────────────────────────────

  // Designs the primers for a method. opts: { method (default: the top-ranked), targetTm (60), minLen (18), maxLen (35), tailMax (30),
  // circularise ('ligation' | 'overlap'), conditions }.
  // Returns { method, label, change, primers, product, productLength, delta, circularise, notes, warnings }. Each primer has
  // { name, seq, length, role, tail, annealed, tm, site: [from, to] } where tm is for the annealing part (for the overlapping pair, for each flank's
  // lower value) and site is where the annealing part lies on the template's top strand.
  function design(doc, change, opts) {
    const o = Object.assign({ method: null, targetTm: LIMITS.targetTm, minLen: LIMITS.minLen, maxLen: LIMITS.maxLen, tailMax: LIMITS.tailMax, circularise: null, conditions: null }, opts || {});
    const seq = String(doc.seq).toUpperCase(), n = seq.length, c = normalise(change, n);
    const method = o.method || chooseMethod(c, { circular: !!doc.circular })[0].method;
    if (!METHODS.includes(method)) throw new Error('Unknown mutagenesis method: ' + method);
    const warnings = [], notes = [];
    const tmOf = s => thermo.tm(s, o.conditions).tm;
    // the shortest stretch from `at` going right (dir 1) or left (dir -1) whose Tm reaches the target; returns { s, from, to }
    const grow = (at, dir, minLen) => {
      let last = null;
      const circ = !!doc.circular;
      for (let len = minLen; len <= o.maxLen; len++) {
        let s, from, to;
        if (dir > 0) { from = at; to = at + len; } else { from = at - len; to = at; }
        if (circ) { s = ''; for (let k = from; k < to; k++) s += seq[((k % n) + n) % n]; } else { if (from < 0 || to > n) break; s = seq.slice(from, to); }
        last = { s, from, to };
        if (/[^ACGT]/.test(s)) continue;
        if (tmOf(s) >= o.targetTm) return last;
      }
      if (!last) throw new Error('The change is too close to the end of the sequence to design primers on a linear template.');
      return last;
    };
    const rep = c.rep;
    let primers = [], circularise = null;
    const mk = (name, tail, annealed, role, site, extra) => Object.assign({ name, seq: tail + annealed, length: (tail + annealed).length, tail, annealed, role, site, tm: tmOf(annealed) }, extra || {});

    if (method === 'overlapping' || method === 'single-primer') {
      const left = grow(c.from, -1, LIMITS.minFlank), right = grow(c.to, 1, LIMITS.minFlank);
      const fwd = left.s + rep + right.s;
      const tmL = tmOf(left.s), tmR = tmOf(right.s);
      const common = { flankTm: [tmL, tmR], tm: Math.min(tmL, tmR), whole: fwd };
      primers.push(Object.assign(mk('mut-fwd', '', fwd, 'forward, carries the change between two annealing flanks', [left.from, right.to]), common, { annealed: left.s + '|' + right.s, left: left.s, right: right.s, tail: rep, tm: common.tm }));
      if (method === 'overlapping') primers.push(Object.assign(mk('mut-rev', '', rc(fwd), 'reverse, complementary to the forward primer', [left.from, right.to]), common, { annealed: rc(right.s) + '|' + rc(left.s), left: rc(right.s), right: rc(left.s), tail: rc(rep), tm: common.tm }));
      else notes.push('Only one primer is used. The product builds up linearly; digest the template (DpnI is the usual choice for plasmid from a dam+ strain) and expect fewer colonies than with a pair.');
      if (fwd.length > LIMITS.longPrimer) warnings.push('The primers are ' + fwd.length + ' bases long; very long primers may need PAGE purification and have more synthesis errors.');
      if (Math.abs(tmL - tmR) > 3) warnings.push('The two flanks differ by more than 3 °C (' + tmL.toFixed(1) + ' and ' + tmR.toFixed(1) + ').');
      if (c.type === 'deletion') notes.push('The primer joins the two sides of the deletion; each flank must pair with the template while the other hangs off.');
      circularise = 'none';
    } else {
      // back-to-back or inverse
      const down = grow(c.to, 1, o.minLen), up = grow(c.from, -1, o.minLen);
      let want = o.circularise || (method === 'inverse' && rep.length >= LIMITS.overlapTailMin ? 'overlap' : 'ligation');
      if (want === 'overlap' && rep.length < LIMITS.overlapTailMin) { warnings.push('An insertion under ' + LIMITS.overlapTailMin + ' bases is too short to join the ends by overlap; they are joined by ligation instead.'); want = 'ligation'; }
      let fTail, rTail;
      if (want === 'overlap') { fTail = rep; rTail = rc(rep); notes.push('Both primers carry the whole insertion, so the two ends of the product share ' + rep.length + ' bases and join by their overlap (for example in an assembly reaction).'); }
      else if (rep.length <= o.tailMax) { fTail = rep; rTail = ''; }
      else {
        const k = Math.ceil(rep.length / 2);
        fTail = rep.slice(k); rTail = rc(rep.slice(0, k));
        notes.push('The ' + rep.length + ' new bases are split between the two 5′ tails (' + (rep.length - k) + ' on the forward primer, ' + k + ' on the reverse), so after ligation the whole insertion reads in order.');
      }
      primers.push(mk('mut-fwd', fTail, down.s, 'forward: ' + (fTail ? fTail.length + ' new bases, then ' : '') + down.s.length + ' bases that anneal just after the change', [down.from, down.to], { phosphorylate: want === 'ligation' }));
      primers.push(mk('mut-rev', rTail, rc(up.s), 'reverse: ' + (rTail ? rTail.length + ' new bases, then ' : '') + up.s.length + ' bases that anneal just before the change', [up.from, up.to], { phosphorylate: want === 'ligation' }));
      circularise = want;
      if (want === 'ligation') notes.push('The product is linear with ends that abut: have the primers 5′ phosphorylated (or treat the product with a kinase), cut the template (DpnI is the usual choice) and ligate before transforming.');
      if (Math.abs(primers[0].tm - primers[1].tm) > 3) warnings.push('The two annealing parts differ by more than 3 °C.');
      if (primers.some(p => p.length > LIMITS.longPrimer)) warnings.push('A primer is over ' + LIMITS.longPrimer + ' bases; very long primers may need PAGE purification.');
    }
    for (const p of primers) if (/[RYSWKMBDHVN]/.test(p.seq)) p.degenerate = true;
    if (primers.some(p => p.degenerate)) notes.push('The primers carry degenerate bases, so each is a mixture of ' + Math.max(...primers.map(p => (p.degenerate ? deg.expandPrimer(p.seq, 1e9).length : 1))) + ' real sequences; the melting temperature is for the annealing flanks only.');
    const product = seq.slice(0, c.from) + rep + seq.slice(c.to);
    return { method, label: LABEL[method], change: c, primers, product, productLength: product.length, delta: rep.length - (c.to - c.from), circularise, notes, warnings };
  }

  // ── saturation wizard ─────────────────────────────────────

  // Saturation (or any degenerate-codon) mutagenesis of codons of a coding sequence.
  // spec: { cds: { from, to, strand (1 or -1, default 1) } (half-open, top-strand coordinates), codons: [1-based codon numbers],
  //         scheme: a name from degenerate.SCHEMES or a degenerate codon (default 'NNK'), method (default 'overlapping'), ...design options }
  // The mixture schemes (22c, small-intelligent) are several oligos, so they are returned as one design per component codon.
  function saturation(doc, spec) {
    const seq = String(doc.seq).toUpperCase(), cds = spec.cds, strand = cds.strand === -1 ? -1 : 1;
    const len = cds.to - cds.from;
    if (len % 3 !== 0) throw new Error('The coding sequence is ' + len + ' bases long, which is not a whole number of codons.');
    if (cds.from < 0 || cds.to > seq.length) throw new Error('The coding sequence runs outside the sequence.');
    const scheme = spec.scheme || 'NNK', info = deg.analyse(scheme);
    const parts = (deg.SCHEMES[scheme] || { codons: [[scheme, 1]] }).codons;
    const total = len / 3, positions = [], notes = [];
    for (const num of spec.codons) {
      if (!(num >= 1 && num <= total)) throw new Error('Codon ' + num + ' is outside the coding sequence (1 to ' + total + ').');
      const from = strand === 1 ? cds.from + 3 * (num - 1) : cds.to - 3 * num, site = seq.slice(from, from + 3);
      const wt = strand === 1 ? site : rc(site);
      const designs = parts.map(([codon, ratio]) => {
        const d = design(doc, { type: 'substitution', from, to: from + 3, replacement: strand === 1 ? codon : rc(codon) }, Object.assign({ method: spec.method || 'overlapping' }, spec.options || {}));
        d.codon = codon; d.ratio = ratio; return d;
      });
      positions.push({ codonNumber: num, wildType: wt, wildTypeAa: dna.CODON[wt] || 'X', from, to: from + 3, designs });
    }
    if (parts.length > 1) notes.push('This scheme is a mixture: order one primer set per component codon and mix the oligos in the ratio ' + parts.map(p => p[1]).join(':') + ' (' + parts.map(p => p[0]).join(', ') + ').');
    const lib = deg.multiSite(positions.map(() => scheme));
    return { scheme, info, positions, library: lib, notes };
  }

  return { METHODS, LABEL, LIMITS, normalise, apply, chooseMethod, design, saturation };
});
