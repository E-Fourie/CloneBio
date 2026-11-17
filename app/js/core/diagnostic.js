// Diagnostic digests and a "what could go wrong" list for an assembly.
//
// designDigest ranks enzyme choices (one enzyme, or two together) by how many wrong products they tell apart from the right one on a gel,
// keeping every fragment inside a size window and neighbouring bands apart. Two fragments are taken to be one band when their lengths differ
// by less than `bandRatio` (10 % by default, a rule of thumb for an agarose gel).
//
// assemblyRisks reads a finished design and lists, in plain words, what might go wrong at the bench. The thresholds are in LIMITS, are rules of
// thumb, and are open to change by the owner (spec 04 section 8).
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const enz = (typeof module === 'object' && module.exports) ? require('./enzymes.js') : root.CloneBio.enzymes;
  const dig = (typeof module === 'object' && module.exports) ? require('./digest.js') : root.CloneBio.digest;
  const fid = (typeof module === 'object' && module.exports) ? require('./fidelity.js') : root.CloneBio.fidelity;
  const api = factory(dna, enz, dig, fid);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).diagnostic = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, dig, fid) {
  const rc = dna.reverseComplement;
  const LIMITS = { bandRatio: 0.1, minFragment: 100, maxFragment: 12000, maxFragments: 6, maxSitesPerEnzyme: 4, repeatLength: 20, gcWindow: 100, gcLow: 25, gcHigh: 75, smallPiece: 100, manyParts: 6, bigProduct: 15000, weakOverlapTm: 45, shortOverlap: 15 };
  // enzymes most benches own; used unless the caller gives a list
  const COMMON = ['EcoRI', 'BamHI', 'HindIII', 'XhoI', 'XbaI', 'SalI', 'PstI', 'KpnI', 'SacI', 'NcoI', 'NdeI', 'NotI', 'SpeI', 'EcoRV', 'SmaI', 'ApaI', 'BglII', 'ClaI', 'MluI', 'NheI', 'AvrII', 'PvuI', 'PvuII', 'ScaI', 'SphI', 'XmaI', 'AflII', 'AgeI', 'DraI', 'BstBI', 'SacII', 'StuI', 'NruI', 'HpaI', 'BspHI', 'AseI', 'NsiI', 'BsrGI', 'PciI', 'AatII'];

  const lengthsOf = (doc, names) => dig.digest(doc, names, {}).fragments.map(f => f.length).sort((a, b) => b - a);
  const sameBand = (a, b) => Math.abs(a - b) <= LIMITS.bandRatio * Math.max(a, b);
  // two patterns look the same on a gel when they have the same number of bands and every band matches in order
  function samePattern(p, q) { return p.length === q.length && p.every((x, i) => sameBand(x, q[i])); }
  // bands that would run as one
  function mergedBands(p) { const out = []; for (let i = 1; i < p.length; i++) if (sameBand(p[i - 1], p[i])) out.push([p[i - 1], p[i]]); return out; }

  // expected: { name, doc } or a doc; alternatives: [{ name, doc }] (the wrong products: the empty vector, the insert the other way round, ...).
  // opts: { enzymes: [names] (default COMMON), maxEnzymes (2), top (5), minFragment, maxFragment }.
  // Returns [{ enzymes, expected: [lengths], distinguishes: [{ name, pattern, distinct }], distinguished, total, resolvable, notes, score }], best first.
  function designDigest(expected, alternatives, opts) {
    const o = Object.assign({ enzymes: COMMON, maxEnzymes: 2, top: 5, minFragment: LIMITS.minFragment, maxFragment: LIMITS.maxFragment }, opts || {});
    const exp = expected.doc || expected, alts = (alternatives || []).map((a, i) => ({ name: a.name || 'alternative ' + (i + 1), doc: a.doc || a }));
    const pool = o.enzymes.filter(n => enz.byName[n]);
    const cutters = pool.filter(n => { const k = enz.findSites(exp.seq, !!exp.circular, enz.byName[n]).length; return k >= 1 && k <= LIMITS.maxSitesPerEnzyme; });
    const combos = cutters.map(n => [n]);
    if (o.maxEnzymes >= 2) for (let i = 0; i < cutters.length; i++) for (let j = i + 1; j < cutters.length; j++) combos.push([cutters[i], cutters[j]]);
    const results = [];
    for (const names of combos) {
      const pat = lengthsOf(exp, names);
      if (!pat.length) continue;
      const notes = [];
      let resolvable = true;
      if (pat.some(l => l < o.minFragment)) { resolvable = false; notes.push('a fragment under ' + o.minFragment + ' bp is hard to see'); }
      if (pat.some(l => l > o.maxFragment)) { resolvable = false; notes.push('a fragment over ' + o.maxFragment + ' bp runs poorly on a standard gel'); }
      const merged = mergedBands(pat);
      if (merged.length) { resolvable = false; notes.push('fragments of ' + merged.map(m => m[0] + ' and ' + m[1]).join(', ') + ' bp would run as one band'); }
      const distinguishes = alts.map(a => { const p = lengthsOf(a.doc, names); return { name: a.name, pattern: p, distinct: !samePattern(pat, p) }; });
      const got = distinguishes.filter(d => d.distinct).length;
      const score = (alts.length ? 100 * got / alts.length : 50) + (resolvable ? 20 : 0) - 3 * Math.max(0, pat.length - LIMITS.maxFragments) - 5 * (names.length - 1) - (pat.length === 1 ? 1 : 0);
      results.push({ enzymes: names, expected: pat, distinguishes, distinguished: got, total: alts.length, resolvable, notes, score });
    }
    results.sort((a, b) => b.score - a.score || a.enzymes.length - b.enzymes.length || (a.enzymes.join() < b.enzymes.join() ? -1 : 1));
    return results.slice(0, o.top);
  }

  // Repeated stretches of at least `k` bases in a sequence (direct, and inverted when `inverted`): [{ a, b, length, inverted }], longest first, at most `max`.
  function repeats(seq, circular, k, max) {
    const s = String(seq).toUpperCase(), n = s.length, K = k || LIMITS.repeatLength, out = [];
    const ext = circular ? s + s.slice(0, K - 1) : s;
    const map = new Map();
    for (let i = 0; i + K <= ext.length && i < n; i++) { const w = ext.slice(i, i + K); if (/[^ACGT]/.test(w)) continue; if (!map.has(w)) map.set(w, []); map.get(w).push(i); }
    const seen = new Set();
    for (const [w, allPos] of map) {
      // a k-mer that occurs hundreds of times (a tandem repeat) would make the pair loop below very slow; the first 60 places are enough to report it
      const pos = allPos.length > 60 ? allPos.slice(0, 60) : allPos;
      for (let x = 0; x < pos.length; x++) for (let y = x + 1; y < pos.length; y++) {
        const a = pos[x], b = pos[y];
        if (b - a < K) continue;
        let len = K; while (len < n && ext[(a + len) % ext.length] === ext[(b + len) % ext.length] && a + len < b) len++;
        if (seen.has(a + ':' + b) || seen.has((a - 1) + ':' + (b - 1))) continue;
        seen.add(a + ':' + b); out.push({ a, b, length: len, inverted: false });
      }
      const r = rc(w);
      if (r !== w && map.has(r)) { for (const a of pos) for (const b of map.get(r)) { if (a < b && b - a >= K && !seen.has('i' + a + ':' + b)) { seen.add('i' + a + ':' + b); out.push({ a, b, length: K, inverted: true }); } } }
    }
    out.sort((p, q) => q.length - p.length || p.a - q.a);
    return out.slice(0, max || 5);
  }

  const sev = { high: 0, medium: 1, low: 2 };

  // spec: { method: 'golden' | 'overlap' | 'restriction' | 'ends', product: { seq, circular, name }, parts: [{ name, seq }], enzyme / enzymes,
  //         overhangs: [four-base overhangs of a golden gate set], overlaps: [{ overlap, tm }], endKinds: ['blunt', ...], singleEnzyme: bool }.
  // Returns [{ severity: 'high' | 'medium' | 'low', code, message }], most serious first.
  function assemblyRisks(spec) {
    const risks = [], add = (severity, code, message) => risks.push({ severity, code, message });
    const product = spec.product || null, parts = spec.parts || [];
    const names = [].concat(spec.enzymes || [], spec.enzyme ? [spec.enzyme] : []);
    if (spec.method === 'golden') {
      for (const nm of names) {
        const e = enz.byName[nm];
        if (e && product) { const k = enz.findSites(product.seq, !!product.circular, e).length; if (k) add('high', 'recut', 'The assembled product still has ' + k + ' ' + nm + ' site' + (k === 1 ? '' : 's') + ', so the enzyme in the same tube can cut the product again and lower the yield.'); }
        for (const p of parts) { if (e && p.seq) { const k = enz.findSites(p.seq, false, e).length; if (k > 2) add('medium', 'internal-sites', (p.name || 'A part') + ' has ' + k + ' ' + nm + ' sites inside it; a part meant to be released should have only the two at its ends.'); } }
      }
      if (spec.overhangs && spec.overhangs.length) {
        const f = fid.setFidelity(spec.overhangs);
        for (const p of f.problems) add('high', 'overhang-' + p.code, p.message);
        if (!f.problems.length) {
          const level = fid.risk(f.fidelity);
          if (level !== 'low') add(level, 'low-fidelity', 'The overhang set is estimated to join correctly about ' + (100 * f.fidelity).toFixed(0) + '% of the time' + (f.weakest ? ' (weakest overhang ' + f.weakest.overhang + ', ' + (100 * f.weakest.fidelity).toFixed(0) + '%)' : '') + '. ' + (f.basis === 'placeholder' ? 'This is an estimate from a simple model, not measured data.' : 'Based on measured ligation counts.') + ' Change the overhangs with the lowest scores.');
        }
      }
      if (parts.length > LIMITS.manyParts) add('medium', 'many-parts', 'Joining ' + parts.length + ' parts in one reaction lowers the number of correct clones; screen more colonies, or build in two steps.');
    }
    if (spec.method === 'overlap') {
      (spec.overlaps || []).forEach((j, i) => {
        const where = 'Joint ' + (i + 1);
        if (j.overlap && j.overlap.length < LIMITS.shortOverlap) add('medium', 'short-overlap', where + ' shares only ' + j.overlap.length + ' bases, which is short for a reliable join.');
        if (isFinite(j.tm) && j.tm < LIMITS.weakOverlapTm) add('medium', 'weak-overlap', where + ' has an overlap with a melting temperature of about ' + j.tm.toFixed(0) + ' °C, which may anneal weakly.');
        if (j.error) add('high', 'no-overlap', where + ': ' + j.error);
      });
    }
    if (spec.method === 'restriction' || spec.method === 'ends') {
      if (spec.singleEnzyme) add('medium', 'single-enzyme', 'Both ends are cut with one enzyme, so the vector can close on itself and the insert can go in either direction. Dephosphorylate the vector and check the direction of the clones.');
      if ((spec.endKinds || []).includes('blunt')) add('low', 'blunt', 'A blunt end joins either way round and ligates less efficiently than a sticky end; expect to screen more colonies for direction.');
    }
    if (product && product.seq) {
      const s = String(product.seq).toUpperCase();
      const rep = repeats(s, !!product.circular, LIMITS.repeatLength, 3);
      if (rep.length) add('medium', 'repeats', 'The product contains ' + (rep.length === 3 ? 'at least ' : '') + rep.length + ' repeated stretch' + (rep.length === 1 ? '' : 'es') + ' of ' + LIMITS.repeatLength + ' or more bases (the longest is ' + rep[0].length + ' bases' + (rep[0].inverted ? ', inverted' : '') + ', at ' + (rep[0].a + 1) + ' and ' + (rep[0].b + 1) + '). Repeats can recombine in the host or make the joints ambiguous.');
      const W = LIMITS.gcWindow;
      let lowAt = -1, highAt = -1;
      for (let i = 0; i + W <= s.length; i += W / 2) {
        const gc = (s.slice(i, i + W).match(/[GC]/g) || []).length * 100 / W;
        if (gc > LIMITS.gcHigh && highAt < 0) highAt = i;
        if (gc < LIMITS.gcLow && lowAt < 0) lowAt = i;
      }
      if (highAt >= 0) add('low', 'gc-rich', 'A ' + W + ' bp stretch near ' + (highAt + 1) + ' is over ' + LIMITS.gcHigh + '% GC, which makes PCR and synthesis harder.');
      if (lowAt >= 0) add('low', 'at-rich', 'A ' + W + ' bp stretch near ' + (lowAt + 1) + ' is under ' + LIMITS.gcLow + '% GC, which can make PCR and sequencing harder.');
      if (s.length > LIMITS.bigProduct) add('low', 'big-product', 'The product is ' + s.length.toLocaleString('en-US') + ' bp; large plasmids transform less efficiently.');
    }
    for (const p of parts) if (p.seq && p.seq.length < LIMITS.smallPiece && p.pcr) add('low', 'small-piece', (p.name || 'A piece') + ' is only ' + p.seq.length + ' bp and may be lost in a column clean-up.');
    risks.sort((a, b) => sev[a.severity] - sev[b.severity] || (a.code < b.code ? -1 : a.code > b.code ? 1 : 0));
    return risks;
  }

  return { LIMITS, COMMON, designDigest, assemblyRisks, repeats, samePattern, mergedBands };
});
