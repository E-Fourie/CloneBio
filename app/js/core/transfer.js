// @ts-check
// Annotation transfer (Wave 1 spec 07, S10): aligns a sequence that has annotations to a sequence that has none, or fewer, and carries each annotation
// across, saying for every one whether it arrived whole, arrived with changes, arrived cut short, or did not arrive at all. Nothing is added to a
// document here; the caller decides which of the carried annotations to keep.
//
//   transfer.transfer(source, target, opts) -> {
//     orientation: 'forward' | 'reverse',    the target (or its reverse complement) lined up better; on 'reverse' the strands are flipped
//     identity, aligned, score,              over the columns where both sequences have a base
//     weak,                                  the sequences are too different for the result to mean much (identity under opts.minIdentity, 0.8, or gaps inside the aligned stretch over opts.maxGapShare, 0.2, of it)
//     features: [{ source, status, coverage, identity, mismatches, substitutions: [{ sourcePos, targetPos, from, to }], insertedBases, deletedBases,
//                  missing5, missing3, target, notes: [text], protein }],
//     counts: { identical, mutated, truncated, lost }
//   }
//   status: 'identical' every base lines up with the same base; 'mutated' every base is there but some differ or have bases added or removed inside;
//           'truncated' bases are missing at one or both ends (missing5 and missing3 count them, in the annotation's own reading direction);
//           'lost' nothing, or less than opts.minCoverage (0.1), of it lines up.
//   target: the annotation as it would be in the target ({ id: 0, type, name, strand, locations, qualifiers, color }) with a note saying where it came from, or null
//   protein (coding annotations only): { frameOk, codons, internalStops: [codon numbers], startKept, aaDifferences }
//   transfer.featuresToAdd(result, picks) -> [target annotations] for the picked indexes (all that arrived, when picks is not given)
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('align'), load('rows'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).transfer = api;
})(typeof self !== 'undefined' ? self : this, function (dna, align, rows) {
  const clone = v => JSON.parse(JSON.stringify(v));
  const MAX_SUBS = 25;

  // For every base of the source: the index of the base it lines up with in the target (or -1), from the two gapped rows.
  function columns(A, B) {
    const map = [];
    let ti = 0;
    for (let k = 0; k < A.length; k++) {
      if (A[k] !== '-') map.push(B[k] !== '-' ? ti : -1);
      if (B[k] !== '-') ti++;
    }
    return map;
  }

  function transfer(source, target, opts) {
    const o = Object.assign({ minIdentity: 0.8, maxGapShare: 0.2, minCoverage: 0.1, mode: 'overlap' }, opts || {});
    const protein = source.molecule === 'protein';
    if ((target.molecule === 'protein') !== protein) throw new Error('Annotations can only be carried between two nucleic acid sequences or two protein sequences.');
    const sSeq = String(source.seq).toUpperCase(), tSeq = String(target.seq).toUpperCase();
    if (!sSeq.length || !tSeq.length) throw new Error('Both sequences need at least one letter.');
    const m = tSeq.length, n = sSeq.length;
    const molecule = protein ? 'protein' : 'DNA';
    let aln = align.pairwise(sSeq, tSeq, { mode: o.mode, molecule }), reverse = false;
    if (!protein) {
      const rc = align.pairwise(sSeq, dna.reverseComplement(tSeq), { mode: o.mode, molecule });
      if (rc.score > aln.score) { aln = rc; reverse = true; }
    }
    const rowsB = aln.b, map = columns(aln.a, rowsB);
    // the target's letters in the orientation they were aligned in
    const tAligned = reverse ? dna.reverseComplement(tSeq) : tSeq;
    const toTarget = i => (reverse ? m - 1 - i : i);                       // an index in the aligned orientation -> the target's own index
    // gap columns between the first and the last column that pair two bases: ends that hang free are not counted
    let firstCol = -1, lastCol = -1;
    for (let k = 0; k < aln.a.length; k++) if (aln.a[k] !== '-' && aln.b[k] !== '-') { if (firstCol < 0) firstCol = k; lastCol = k; }
    let innerGaps = 0;
    for (let k = firstCol; k >= 0 && k <= lastCol; k++) if (aln.a[k] === '-' || aln.b[k] === '-') innerGaps++;
    const result = { orientation: reverse ? 'reverse' : 'forward', identity: aln.identity, aligned: aln.aligned, score: aln.score, weak: aln.identity < o.minIdentity || innerGaps > o.maxGapShare * Math.max(1, aln.aligned), features: [], counts: { identical: 0, mutated: 0, truncated: 0, lost: 0 } };

    const list = (source.features || []).filter(f => f.type !== 'source' && f.locations && f.locations.length);
    for (const f of list) {
      // every base of the annotation, part by part (a part that runs over the origin is two pieces)
      const parts = [];
      for (const l of f.locations) {
        if (l.site || l.from === l.to) { continue; }
        if (l.from > l.to) { parts.push([l.from, n]); parts.push([0, l.to]); } else parts.push([l.from, l.to]);
      }
      const total = parts.reduce((t, p) => t + (p[1] - p[0]), 0);
      const notes = [];
      if (!total) { result.features.push({ source: f, status: 'lost', coverage: 0, identity: 0, mismatches: 0, substitutions: [], insertedBases: 0, deletedBases: 0, missing5: 0, missing3: 0, target: null, notes: ['It marks a place between bases, which cannot be carried across.'] }); result.counts.lost++; continue; }
      // gather the aligned bases in sequence order
      const idx = [];
      for (const p of parts) for (let i = p[0]; i < p[1]; i++) idx.push(i);
      const mapped = idx.map(i => map[i]);
      const covered = mapped.filter(x => x >= 0).length;
      let matches = 0;
      const subs = [];
      let inserted = 0, deleted = 0;
      let prevT = -1, prevS = -1, firstOk = -1, lastOk = -1;
      idx.forEach((i, k) => {
        const t = mapped[k];
        if (t < 0) return;
        if (sSeq[i] === tAligned[t]) matches++; else if (subs.length < MAX_SUBS) subs.push({ sourcePos: i + 1, targetPos: toTarget(t) + 1, from: sSeq[i], to: reverse ? dna.COMPLEMENT[tAligned[t]] || tAligned[t] : tAligned[t] });
        if (firstOk < 0) firstOk = k;
        lastOk = k;
        if (prevT >= 0) { if (t - prevT > 1) inserted += t - prevT - 1; if (k - prevS > 1) deleted += k - prevS - 1; }
        prevT = t; prevS = k;
      });
      const mismatches = covered - matches;
      const coverage = covered / total;
      // bases missing at the two ends, counted along the annotation's own direction (a reverse-strand annotation starts at its high end)
      const lead = firstOk < 0 ? total : firstOk, trail = firstOk < 0 ? 0 : total - 1 - lastOk;
      const reading = f.strand < 0;
      const missing5 = reading ? trail : lead, missing3 = reading ? lead : trail;
      let status;
      if (coverage < o.minCoverage || covered === 0) status = 'lost';
      else if (lead > 0 || trail > 0) status = 'truncated';
      else if (mismatches > 0 || inserted > 0 || deleted > 0) status = 'mutated';
      else status = 'identical';
      const entry = { source: f, status, coverage, identity: covered ? matches / covered : 0, mismatches, substitutions: subs, insertedBases: inserted, deletedBases: deleted, missing5, missing3, target: null, notes, protein: null };
      if (status === 'lost') {
        notes.push(covered === 0 ? 'Nothing of it lines up with the other sequence.' : 'Only ' + Math.round(coverage * 100) + '% of it lines up, too little to carry across.');
      } else {
        if (missing5) notes.push(missing5 + ' base' + (missing5 === 1 ? '' : 's') + ' missing at its 5′ end.');
        if (missing3) notes.push(missing3 + ' base' + (missing3 === 1 ? '' : 's') + ' missing at its 3′ end.');
        if (mismatches) notes.push(mismatches + ' base' + (mismatches === 1 ? ' differs' : 's differ') + '.');
        if (deleted) notes.push(deleted + ' base' + (deleted === 1 ? '' : 's') + ' removed inside it.');
        if (inserted) notes.push(inserted + ' base' + (inserted === 1 ? '' : 's') + ' added inside it.');
        // where it sits in the target: each part spans the first to the last of its bases that line up
        const locs = [];
        let k0 = 0;
        for (const p of parts) {
          const len = p[1] - p[0];
          const ts = mapped.slice(k0, k0 + len).filter(x => x >= 0);
          k0 += len;
          if (!ts.length) continue;
          const lo = Math.min(...ts), hi = Math.max(...ts) + 1;
          const part = reverse ? { from: m - hi, to: m - lo } : { from: lo, to: hi };
          locs.push(Object.assign({}, part, { strand: reverse ? -(f.strand || 0) : f.strand || 0 }));
        }
        if (reverse) locs.sort((p, q) => p.from - q.from);
        const q = clone(f.qualifiers || {});
        if (status !== 'identical') delete q.translation;
        const words = { identical: 'carried across unchanged', mutated: 'carried across with changes', truncated: 'carried across but cut short' }[status];
        q.note = (q.note || []).concat(['Carried from ' + source.name + ' by alignment: ' + words + (notes.length ? ' (' + notes.join(' ') + ')' : '') + '.']);
        entry.target = { id: 0, type: f.type, name: f.name, strand: reverse ? -(f.strand || 0) : f.strand || 0, locations: locs, qualifiers: q, color: f.color };
        if (f.type === 'CDS' && !protein) {
          const probe = { seq: tSeq, molecule: 'DNA', circular: !!target.circular, features: [], primers: [] };
          const cods = rows.codonsOf(probe, entry.target);
          const srcCods = rows.codonsOf({ seq: sSeq, molecule: 'DNA' }, f);
          const srcStops = new Set();
          srcCods.forEach((c, i) => { if (c.aa === '*' && i < srcCods.length - 1) srcStops.add(i + 1); });
          const stops = [];
          cods.forEach((c, i) => { if (c.aa === '*' && i < cods.length - 1 && !srcStops.has(i + 1)) stops.push(i + 1); });
          let aaDiff = 0;
          for (let i = 0; i < Math.min(cods.length, srcCods.length); i++) if (cods[i].aa !== srcCods[i].aa) aaDiff++;
          entry.protein = { frameOk: locs.reduce((t, p) => t + p.to - p.from, 0) % 3 === total % 3, codons: cods.length, internalStops: stops, startKept: !srcCods.length || !cods.length || srcCods[0].aa !== 'M' || cods[0].aa === 'M', aaDifferences: aaDiff };
          if (!entry.protein.frameOk) notes.push('Its length changed by a number of bases that is not a multiple of 3, so the reading frame is broken.');
          if (stops.length) notes.push('The protein now stops early, at codon ' + stops[0] + '.');
          if (!entry.protein.startKept) notes.push('It no longer starts with a start codon.');
          if (status === 'mutated' && !stops.length && entry.protein.frameOk && aaDiff) notes.push(aaDiff + ' amino acid' + (aaDiff === 1 ? '' : 's') + ' differ' + (aaDiff === 1 ? 's' : '') + '.');
          else if (status === 'mutated' && !stops.length && entry.protein.frameOk && !aaDiff) notes.push('The protein is unchanged.');
        }
      }
      result.counts[status]++;
      result.features.push(entry);
    }
    return result;
  }

  function featuresToAdd(result, picks) {
    const want = picks ? new Set(picks) : null;
    return result.features.map((e, i) => (e.target && (!want || want.has(i)) ? clone(e.target) : null)).filter(Boolean);
  }

  return { transfer, featuresToAdd, columns };
});
