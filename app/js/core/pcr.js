// @ts-check
// Where primers bind, what a PCR would make, and designing primers.
//
// Conventions (positions as in dna.js, 0-based half-open on the top strand):
//   a forward primer has the same sequence as the top strand and extends to the right;
//   a reverse primer has the same sequence as the bottom strand and extends to the left.
// A binding site is { from, to, strand, matched, tail, perfect, tm }:
//   strand  1 for a forward primer, -1 for a reverse primer;
//   from/to the template bases the primer's 3′ end pairs with, written on the top strand;
//   matched how many bases of the primer's 3′ end pair exactly; tail the unpaired bases left at its 5′ end.
// A primer is paired starting from its 3′ end, since that is the end the polymerase extends. Only an exact
// run of at least `minExact` bases at the 3′ end counts as a site; mismatches further in are not searched for.
(/** @param {{ CloneBio?: any, CloneBioData?: any }} root @param {Function} factory */ function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const pr = (typeof module === 'object' && module.exports) ? require('./primers.js') : root.CloneBio.primers;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const loc = (typeof module === 'object' && module.exports) ? require('./location.js') : root.CloneBio.location;
  const api = factory(dna, pr, thermo, loc);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).pcr = api;
})(typeof self !== 'undefined' ? self : this, function (dna, pr, thermo, loc) {
  const cleanPrimer = s => String(s).toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, '');
  const mod = (a, n) => ((a % n) + n) % n;

  // `len` bases of the top strand starting at `from`, running over the origin when circular.
  function take(seq, from, len, circular) {
    const n = seq.length;
    if (len > n && !circular) return seq.slice(from);
    let out = '';
    for (let i = 0; i < len; i++) { const p = from + i; if (p < 0 || p >= n) { if (!circular) return null; } out += seq[mod(p, n)]; }
    return out;
  }

  // Every place `primer` (5′→3′) anneals on `doc`, for either strand. Options: minExact (default 12).
  function bindingSites(doc, primerSeq, opts) {
    const o = Object.assign({ minExact: 12, conditions: null }, opts || {});
    const p = cleanPrimer(primerSeq), L = p.length, seq = doc.seq, n = seq.length, circular = !!doc.circular;
    const sites = [];
    if (L < o.minExact || n === 0) return sites;
    const cap = Math.min(L, n);
    // forward: the primer's last base sits on top[t3] and the run extends leftward
    for (let t3 = 0; t3 < n; t3++) {
      let k = 0;
      for (; k < cap; k++) {
        let idx = t3 - k;
        if (idx < 0) { if (!circular) break; idx += n; }
        if (!dna.matchesCode(seq[idx], p[L - 1 - k])) break;
      }
      if (k >= o.minExact) sites.push(make(mod(t3 - k + 1, n), mod(t3 + 1, n) || (n), 1, k));
    }
    // reverse: the primer's last base pairs with top[s] and the run extends rightward
    for (let s = 0; s < n; s++) {
      let k = 0;
      for (; k < cap; k++) {
        let idx = s + k;
        if (idx >= n) { if (!circular) break; idx -= n; }
        if (!dna.matchesCode(dna.COMPLEMENT[seq[idx]] || 'N', p[L - 1 - k])) break;
      }
      if (k >= o.minExact) sites.push(make(s, mod(s + k, n) || (n), -1, k));
    }
    // no clean 3′ run: look for a site where the primer pairs with a few single-base gaps or mismatches (opt in with `gapped`)
    if (!sites.length && o.gapped && L >= o.minExact) sites.push(...gappedSites(doc, p, o));
    return sites.sort((a, b) => a.from - b.from || b.strand - a.strand);

    function make(from, to, strand, k) {
      const annealed = p.slice(L - k);
      const tmInfo = thermo.tm(annealed, o.conditions, { role: 'binding', from: L - k });
      return { from, to, strand, matched: k, tail: L - k, perfect: k === L, length: L, tm: tmInfo.tm, tmInfo };
    }
  }

  // Sites where a primer pairs with the template across insertions, deletions and mismatches. Seeds: 8-base words from the primer's
  // 3′ half found in the template; each is extended by an alignment that keeps the primer's 3′ end pinned and lets the 5′ end hang off.
  // A site needs the last 5 bases paired (a gap or two just before them is fine, as the 3′ end is what a polymerase extends); at least `minExact` paired bases overall and 90% of the aligned part
  // paired; at most 2 gaps, and at most 3 changes (mismatches and gaps together; 4 for a primer longer than 30 bases). If the 5′ part of the
  // primer is too different to pass, it is not a reason to refuse the site: the 3′ part that does pass binds, and the rest is a tail.
  function gappedSites(doc, p, o) {
    const L = p.length, seq = doc.seq.toUpperCase(), n = seq.length, circular = !!doc.circular;
    if (n === 0 || n > 400000) return [];
    const out = [], seen = new Set();
    const K = 8, MATCH = 2, MISS = -2, GAP = -3;
    for (const strand of [1, -1]) {
      // on a circle the read continues past the end by one primer's length (and a little more), so a site over the origin is found
      const base = strand > 0 ? seq : dna.reverseComplement(seq);
      const T = circular ? base + base.slice(0, Math.min(n, L + 8)) : base, N = T.length;
      const index = new Map();
      for (let i = 0; i + K <= N; i++) { const w = T.slice(i, i + K); let a = index.get(w); if (!a) index.set(w, a = []); a.push(i); }
      const cands = new Set();
      for (let i = Math.max(0, L - 28); i + K <= L; i++) {
        const hits = index.get(p.slice(i, i + K));
        if (!hits || hits.length > 50) continue;
        for (const q of hits) cands.add(q - i + L);                        // where the primer's last base would sit (one past, in T)
      }
      for (const endGuess of cands) {
        // a site near the start is read a second time, whole, in the stretch added past the end; the cut-short first reading is left out
        if (circular && endGuess - L - 8 < 0 && endGuess + n <= N + 8) continue;
        const w0 = Math.max(0, endGuess - L - 8), w1 = Math.min(N, endGuess + 8), W = w1 - w0;
        if (W < o.minExact) continue;
        const H = [new Int16Array(W + 1)];
        for (let i = 1; i <= L; i++) {
          const row = new Int16Array(W + 1), prev = H[i - 1];
          for (let j = 1; j <= W; j++) {
            const eq = dna.matchesCode(T[w0 + j - 1], p[i - 1]);
            row[j] = Math.max(0, prev[j - 1] + (eq ? MATCH : MISS), prev[j] + GAP, row[j - 1] + GAP);
          }
          H.push(row);
        }
        let bj = -1, bs = 0;
        for (let j = 1; j <= W; j++) if (dna.matchesCode(T[w0 + j - 1], p[L - 1]) && H[L][j] > bs) { bs = H[L][j]; bj = j; }
        if (bj < 0) continue;
        // walk back from the primer's 3′ end, noting each step: paired (m), mismatched (x), a base only in the primer (p) or only in the DNA (t)
        let i = L, j = bj;
        const walk = [];
        while (i > 0 && j > 0 && H[i][j] > 0) {
          const eq = dna.matchesCode(T[w0 + j - 1], p[i - 1]);
          if (H[i][j] === H[i - 1][j - 1] + (eq ? MATCH : MISS)) { walk.push(eq ? 'm' : 'x'); i--; j--; }
          else if (H[i][j] === H[i - 1][j] + GAP) { walk.push('p'); i--; }
          else { walk.push('t'); j--; }
        }
        // Keep as much of the 3′ part as passes the rules; whatever lies beyond it, however messy, is treated as a 5′ tail. The kept part must
        // start with a pair, end with 5 exact pairs at the 3′ end (so a gap or two just upstream of those is fine), and be tidy enough (see above).
        const cap = L > 30 ? 4 : 3;
        let keep = 0, matches = 0, edits = 0;
        for (let k = 1, m = 0, e = 0, g = 0; k <= walk.length; k++) {
          const c = walk[k - 1];
          if (c === 'm') m++; else { e++; if (c !== 'x') g++; }
          if (g > 2 || e > cap) break;                                   // adding more only makes it worse
          if (k >= 5 && c === 'm' && m >= o.minExact && m >= 0.9 * k && walk.slice(0, 5).every(x => x === 'm')) { keep = k; matches = m; edits = e; }
        }
        if (!keep) continue;
        let usedP = 0, usedT = 0;
        for (let k = 0; k < keep; k++) { if (walk[k] !== 't') usedP++; if (walk[k] !== 'p') usedT++; }
        const tail = L - usedP, startT = bj - usedT, endT = bj;
        const f0 = w0 + startT, t0 = w0 + endT;                              // the bound stretch in T, half-open
        // back to places on the top strand; a site over the origin has from > to
        const mod = x => ((x % n) + n) % n;
        const from = strand > 0 ? mod(f0) : mod(n - t0), to = strand > 0 ? mod(t0 - 1) + 1 : mod(n - f0 - 1) + 1, key = strand + ':' + from + ':' + to;
        if (seen.has(key)) continue; seen.add(key);
        const annealed = p.slice(tail);
        // the primer bases here are not all paired, so the Tm of a perfect duplex of them is only an upper bound
        const tmInfo = thermo.tm(annealed, o.conditions, { role: 'binding', from: tail, upperBound: true });
        out.push({ from, to, strand, matched: matches, tail, perfect: false, gapped: true, upperBound: true, edits, length: L, tm: tmInfo.tm, tmInfo });
      }
    }
    return out;
  }

  // Products of a PCR with `primers` ([{ name, seq }]) on `doc`. Options: minExact, maxProduct (default 20000).
  // Each product is { fwd, rev, size, seq, from, to, perfect } where fwd / rev name the primer and its site.
  function pcr(doc, primers, opts) {
    const o = Object.assign({ minExact: 12, maxProduct: 20000, conditions: null }, opts || {});
    const seq = doc.seq, n = seq.length, circular = !!doc.circular;
    const all = primers.map(p => ({ name: p.name, seq: cleanPrimer(p.seq), sites: bindingSites(doc, p.seq, { minExact: o.minExact, conditions: o.conditions }) }));
    /** @type {any[]} */ const products = [];
    for (const f of all) for (const fs of f.sites.filter(s => s.strand === 1)) {
      for (const r of all) for (const rs of r.sites.filter(s => s.strand === -1)) {
        const kf = fs.matched, kr = rs.matched;
        let rel = rs.from - fs.from;                      // distance from the forward site's start to the reverse site's start
        if (circular) rel = mod(rel, n); else if (rel < 0) continue;
        if (rel < kf) continue;                           // the two primers would overlap on the template
        if (circular && rel + kr > n) continue;           // the reverse site runs back past the forward site
        const gap = rel - kf;
        const mid = take(seq, fs.from + kf, gap, circular);
        if (mid === null) continue;
        const tailF = f.seq.slice(0, f.seq.length - kf), tailR = r.seq.slice(0, r.seq.length - kr);
        const size = f.seq.length + gap + r.seq.length;
        if (size > o.maxProduct) continue;
        const product = f.seq + mid + dna.reverseComplement(r.seq);
        products.push({
          fwd: { name: f.name, site: fs, seq: f.seq }, rev: { name: r.name, site: rs, seq: r.seq }, size, seq: product,
          from: fs.from, to: rs.to, templateSpan: kf + gap + kr, tailF, tailR, perfect: fs.perfect && rs.perfect
        });
      }
    }
    products.sort((a, b) => a.size - b.size);
    products.forEach((p, i) => { p.id = i + 1; });
    return products;
  }

  // The product as a new sequence: template features inside the amplified span (clipped to it), plus the two primers.
  function productDoc(doc, product, name) {
    const n = doc.seq.length, tailF = product.tailF.length;
    const spanStart = product.from;
    const rel = p => mod(p - spanStart, n);              // template base position → offset in the amplified span
    const span = product.templateSpan;
    const features = [];
    for (const f of doc.features) {
      // the product's own two primers are added below, so the template's annotation of them is not repeated
      if (f.type === 'primer_bind' && (f.name === product.fwd.name || f.name === product.rev.name)) continue;
      const locs = [];
      let covered = 0, whole = 0;
      for (const part of f.locations) {
        if (loc.isSite(part)) {
          const r = rel(part.from);
          if (r <= span) locs.push(Object.assign({}, part, { from: tailF + r, to: tailF + r, site: true }));
          continue;
        }
        whole += dna.rangeLength(part, n);
        // the pieces of a part come in the order the feature reads them, each clipped to the amplified span
        for (const ph of loc.physicalParts([part], n)) {
          const len = ph.to - ph.from, a = rel(ph.from), hits = [];
          // a feature can start before the span and run into it, so try its start one lap back as well
          for (const start of [a, a - n]) {
            const s = Math.max(0, start), e = Math.min(span, start + len);
            if (e > s) { const lo = ph.from + (s - start); hits.push({ lo, piece: loc.cutPart(ph, lo, lo + (e - s), tailF + s) }); covered += e - s; }
          }
          hits.sort((p, q) => ((part.strand || 0) < 0 ? q.lo - p.lo : p.lo - q.lo));
          for (const h of hits) locs.push(h.piece);
        }
      }
      if (locs.length) {
        const qualifiers = JSON.parse(JSON.stringify(f.qualifiers));
        if (covered < whole) qualifiers.note = (qualifiers.note || []).concat(['partial: the original feature continues beyond this piece']);
        const g = Object.assign({}, f, { id: undefined, locations: locs, qualifiers });
        delete g.remote;
        if (f.qOrder) g.qOrder = JSON.parse(JSON.stringify(f.qOrder));
        features.push(g);
      }
    }
    const size = product.seq.length;
    const prim = (p, from, to, strand) => ({ type: 'primer_bind', name: p.name || 'primer', strand, locations: [{ from, to, strand }], qualifiers: { label: [p.name || 'primer'], note: ['primer ' + p.seq] }, color: '#7fc7e0' });
    features.push(prim(product.fwd, 0, product.fwd.seq.length, 1));
    features.push(prim(product.rev, size - product.rev.seq.length, size, -1));
    return { name: name || (doc.name + ' PCR product'), molecule: 'DNA', seq: product.seq, circular: false, features, primers: [], meta: { definition: 'PCR product of ' + doc.name + ' with ' + product.fwd.name + ' and ' + product.rev.name + '.' } };
  }

  // ── designing primers ──────────────────────────────────────

  // A penalty for one candidate binding sequence; lower is better. Notes explain the largest parts.
  function primerPenalty(binding, o, siteCount) {
    const d = pr.describe(binding, o.conditions), notes = [];
    let pen = Math.abs(d.tm - o.targetTm);
    const last = binding[binding.length - 1];
    if (d.gc < 40) pen += (40 - d.gc) * 0.2; else if (d.gc > 60) pen += (d.gc - 60) * 0.2;
    if (d.clamp === 0) { pen += 2; notes.push('weak 3′ end'); } else if (d.clamp === 5) { pen += 1.5; notes.push('very strong 3′ end'); } else if (d.clamp === 4) pen += 0.4;
    if (last === 'A' || last === 'T') pen += 0.5;
    const run = pr.longestRun(binding);
    if (run >= 4) { pen += (run - 3) * 1.5; notes.push('run of ' + run); }
    if (pr.longestDinucRepeat(binding) >= 6) pen += 2;
    if (d.hairpin.dg < -2.5) { pen += (-d.hairpin.dg - 2.5) * 1.5; notes.push('hairpin'); }
    if (d.selfDimer.dg < -7) pen += (-d.selfDimer.dg - 7);
    if (d.selfDimer.endsAt3 && d.selfDimer.dg < -5) { pen += 3; notes.push('self-dimer at 3′ end'); }
    if (siteCount > 1) { pen += 8 * (siteCount - 1); notes.push('binds ' + siteCount + ' places'); }
    pen += 0.05 * binding.length;
    return { pen, notes, info: d };
  }

  // Candidate primer pairs to amplify `region` ({ from, to }, no wrap) of `doc`. Options: targetTm (60),
  // minLen (18), maxLen (30), slide (40: how far past the region a primer may start), maxTmDiff (3), top (5),
  // fwdTail / revTail (extra 5′ bases added to each primer, not counted in Tm), conditions.
  function designPair(doc, region, opts) {
    const o = Object.assign({ targetTm: 60, minLen: 18, maxLen: 30, slide: 40, maxTmDiff: 3, top: 5, fwdTail: '', revTail: '', conditions: null }, opts || {});
    const seq = doc.seq, n = seq.length;
    if (!(region.from >= 0 && region.to <= n && region.to - region.from >= 1)) throw new Error('Choose a region inside the sequence first.');
    const fwdTail = cleanPrimer(o.fwdTail), revTail = cleanPrimer(o.revTail);
    const specificity = (primer) => bindingSites(doc, primer, { minExact: Math.min(primer.length, 14) }).length;
    // Checking every place a primer binds is the slow part, so only the most promising candidates get it.
    const refine = list => {
      list.sort((a, b) => a.pen - b.pen);
      const top = list.slice(0, 80);
      for (const c of top) {
        const sites = specificity(c.binding);
        if (sites > 1) { c.pen += 8 * (sites - 1); c.notes.push('binds ' + sites + ' places'); }
      }
      return top;
    };

    const fwd = [], rev = [];
    for (let s = Math.max(0, region.from - o.slide); s <= region.from; s++) {
      for (let len = o.minLen; len <= o.maxLen && s + len <= n; len++) {
        const b = seq.slice(s, s + len);
        if (/[^ACGT]/.test(b)) continue;
        const sc = primerPenalty(b, o, 1);
        fwd.push({ binding: b, full: fwdTail + b, from: s, to: s + len, pen: sc.pen, notes: sc.notes, info: sc.info });
      }
    }
    for (let e = region.to; e <= Math.min(n, region.to + o.slide); e++) {
      for (let len = o.minLen; len <= o.maxLen && e - len >= 0; len++) {
        const top = seq.slice(e - len, e);
        if (/[^ACGT]/.test(top)) continue;
        const b = dna.reverseComplement(top);
        const sc = primerPenalty(b, o, 1);
        rev.push({ binding: b, full: revTail + b, from: e - len, to: e, pen: sc.pen, notes: sc.notes, info: sc.info });
      }
    }
    const best = list => refine(list).sort((a, b) => a.pen - b.pen).slice(0, 40);
    const F = best(fwd), Rv = best(rev);
    const pairs = [];
    for (const f of F) for (const r of Rv) {
      const diff = Math.abs(f.info.tm - r.info.tm);
      let pen = f.pen + r.pen + 1.5 * diff + (diff > o.maxTmDiff ? 3 * (diff - o.maxTmDiff) : 0);
      const notes = f.notes.map(x => 'forward: ' + x).concat(r.notes.map(x => 'reverse: ' + x));
      const cross = pr.dimerEstimate(f.full, r.full);
      if (cross.dg <= -8) pen += -cross.dg - 7;
      if (cross.endsAt3 && cross.dg <= -5) { pen += 3; notes.push('the primers can pair at a 3′ end (primer-dimer risk)'); }
      pairs.push({ fwd: f, rev: r, size: fwdTail.length + (r.to - f.from) + revTail.length, tmDiff: diff, cross, penalty: pen, notes });
    }
    pairs.sort((a, b) => a.penalty - b.penalty);
    // keep pairs that differ from each other, so the list is not five copies of the same primer
    const out = [], seen = new Set();
    for (const p of pairs) {
      const key = p.fwd.from + ':' + p.fwd.to + ':' + p.rev.from + ':' + p.rev.to;
      if (seen.has(key)) continue;
      seen.add(key); out.push(p);
      if (out.length >= o.top) break;
    }
    return out;
  }

  // ── mutagenesis primers ────────────────────────────────────

  // Primers to replace bases [from, to) with `replacement` (empty to delete, longer than the region to insert),
  // for a circular template. Mode 'back-to-back' makes two primers that sit side by side and point away from
  // the change (amplify the whole plasmid, then ligate the ends); mode 'overlap' makes a pair that
  // are complementary to each other and carry the change in the middle (whole-plasmid amplification with a complementary pair).
  function designMutagenesis(doc, change, opts) {
    const o = Object.assign({ mode: 'back-to-back', targetTm: 60, minLen: 18, maxLen: 35, conditions: null }, opts || {});
    const seq = doc.seq, n = seq.length;
    const { from, to } = change;
    const rep = cleanPrimer(change.replacement || '');
    if (!doc.circular) throw new Error('Mutagenesis primers are designed for a circular plasmid.');
    if (!(from >= 0 && to >= from && to <= n)) throw new Error('Choose the bases to change inside the sequence first.');
    const warnings = [];
    const tmOf = s => thermo.tm(s, o.conditions).tm;
    // the shortest stretch (starting at `at`, going in `dir`) whose Tm reaches the target
    const grow = (at, dir) => {
      for (let len = o.minLen; len <= o.maxLen; len++) {
        const s = dir > 0 ? take(seq, at, len, true) : take(seq, at - len, len, true);
        if (tmOf(s) >= o.targetTm) return s;
      }
      return dir > 0 ? take(seq, at, o.maxLen, true) : take(seq, at - o.maxLen, o.maxLen, true);
    };
    let primers;
    if (o.mode === 'overlap') {
      const left = grow(from, -1), right = grow(to, 1);
      const fwd = left + rep + right;
      // the two primers are complementary to each other, so the whole primer pairs perfectly with its partner: that is
      // the Tm given (role 'whole primer'); each flank's own Tm is given too, since the flanks are what pair with the template
      const flanks = { tmLeft: tmOf(left), tmRight: tmOf(right), left, right };
      primers = [Object.assign({ name: 'mut-fwd', seq: fwd, role: 'forward, carries the change', whole: fwd }, flanks), Object.assign({ name: 'mut-rev', seq: dna.reverseComplement(fwd), role: 'reverse, complementary to the forward primer', whole: fwd }, { tmLeft: flanks.tmRight, tmRight: flanks.tmLeft, left: dna.reverseComplement(right), right: dna.reverseComplement(left) })];
      if (fwd.length > 45) warnings.push('The primers are ' + fwd.length + ' bases long; very long primers may need PAGE purification.');
    } else {
      const down = grow(to, 1);                              // anneals just after the change
      const up = grow(from, -1);                             // anneals just before it
      primers = [
        { name: 'mut-fwd', seq: rep + down, role: 'forward: new bases first, then ' + down.length + ' bases after the change', annealed: down },
        { name: 'mut-rev', seq: dna.reverseComplement(up), role: 'reverse: anneals just before the change, ' + up.length + ' bases', annealed: dna.reverseComplement(up) }
      ];
      if (Math.abs(tmOf(down) - tmOf(up)) > 3) warnings.push('The two annealing regions differ by more than 3 °C.');
    }
    const result = primers.map(p => Object.assign({}, p, { length: p.seq.length, tm: p.annealed ? tmOf(p.annealed) : tmOf(p.whole), tmPart: p.annealed ? 'pairing part' : 'whole primer (paired with the other primer)' }));
    return { primers: result, mode: o.mode, warnings, replacementLength: rep.length, delta: rep.length - (to - from) };
  }

  return { bindingSites, pcr, productDoc, designPair, designMutagenesis, primerPenalty, cleanPrimer, take };
});
