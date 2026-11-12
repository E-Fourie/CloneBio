// What a copy carries. On the clipboard the text is only DNA letters, so it pastes anywhere. Alongside it CloneBio
// keeps the annotations that lay inside the copied stretch, positioned relative to its start, so that pasting
// into another sequence brings them too. A reverse complement copy turns the annotations round with it.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('layout'), load('location'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).clip = api;
})(typeof self !== 'undefined' ? self : this, function (dna, layout, loc) {
  const MIME = 'application/x-clonebio-dna';

  // Copy bases `range` ({ from, to }, from > to runs over the origin) of `doc`. Returns { v, text, features, name }.
  // A feature keeps its parts in the order it reads them; a part cut by the edge of the copy becomes a partial end.
  function extract(doc, range, opts) {
    const reverse = !!(opts && opts.reverse), n = doc.seq.length;
    const pieces = layout.intervals(range, n);
    const offsets = [];
    let total = 0;
    for (const [a, b] of pieces) { offsets.push(total); total += b - a; }
    const found = [];
    doc.features.forEach((f, fi) => {
      const locs = [];
      let covered = 0, whole = 0, first = Infinity;
      for (const part of f.locations) {
        if (loc.isSite(part)) {
          // a site is kept when it lies between the first and last base of the copy, ends included
          const cands = doc.circular && part.from === 0 ? [0, n] : doc.circular && part.from === n ? [n, 0] : [part.from];
          let k = -1, at = 0;
          for (const b of cands) { k = pieces.findIndex(([x, y]) => x <= b && b <= y); if (k >= 0) { at = offsets[k] + (b - pieces[k][0]); break; } }
          if (k >= 0) { locs.push(Object.assign({}, part, { from: at, to: at, site: true })); first = Math.min(first, k); }
          continue;
        }
        whole += dna.rangeLength(part, n);
        const phys = loc.physicalParts([part], n);
        for (const ph of phys) {
          const hits = [];
          pieces.forEach(([a, b], k) => { const lo = Math.max(ph.from, a), hi = Math.min(ph.to, b); if (hi > lo) hits.push({ lo, hi, k, at: offsets[k] + (lo - a) }); });
          // the pieces of one part come in the order the feature reads them
          hits.sort((p, q) => ((part.strand || 0) < 0 ? q.lo - p.lo : p.lo - q.lo));
          for (const h of hits) { locs.push(loc.cutPart(ph, h.lo, h.hi, h.at)); covered += h.hi - h.lo; first = Math.min(first, h.k); }
        }
      }
      if (locs.length) found.push({ f, locs, covered, whole, first, fi });
    });
    // features are listed by where in the copy they first appear
    found.sort((p, q) => p.first - q.first || p.fi - q.fi);
    const features = found.map(({ f, locs, covered, whole }) => {
      const locations = reverse ? locs.map(l => loc.flipPart(l, total)) : locs;
      const qualifiers = JSON.parse(JSON.stringify(f.qualifiers || {}));
      if (covered < whole) qualifiers.note = (qualifiers.note || []).concat(['partial: the original annotation continues beyond the copied stretch']);
      const out = { type: f.type, name: f.name, strand: reverse ? (f.strand ? -f.strand : 0) : f.strand, locations, qualifiers, color: f.color };
      if (f.locOp) out.locOp = f.locOp;
      if (f.qOrder) out.qOrder = JSON.parse(JSON.stringify(f.qOrder));
      return out;
    });
    const raw = dna.sliceRange(doc.seq, range);
    return { v: 1, text: reverse && doc.molecule === 'DNA' ? dna.reverseComplement(raw) : raw, features, name: doc.name, reverse };
  }

  // The annotations of a copy placed `offset` bases along a document, ready to add to its feature list.
  function place(features, offset) {
    return features.map(f => {
      const g = Object.assign({}, f, { id: undefined, locations: f.locations.map(l => loc.shiftPart(l, offset)), qualifiers: JSON.parse(JSON.stringify(f.qualifiers || {})) });
      if (f.qOrder) g.qOrder = JSON.parse(JSON.stringify(f.qOrder));
      return g;
    });
  }

  return { MIME, extract, place };
});
