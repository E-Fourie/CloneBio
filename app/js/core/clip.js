// What a copy carries. On the clipboard the text is only DNA letters, so it pastes anywhere. Alongside it CloneBio
// keeps the annotations that lay inside the copied stretch, positioned relative to its start, so that pasting
// into another sequence brings them too. A reverse complement copy turns the annotations round with it.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('layout'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).clip = api;
})(typeof self !== 'undefined' ? self : this, function (dna, layout) {
  const MIME = 'application/x-clonebio-dna';

  // Copy bases `range` ({ from, to }, from > to runs over the origin) of `doc`. Returns { v, text, features, name }.
  function extract(doc, range, opts) {
    const reverse = !!(opts && opts.reverse), n = doc.seq.length;
    const pieces = layout.intervals(range, n);
    const total = pieces.reduce((t, p) => t + (p[1] - p[0]), 0);
    const recs = new Map();
    let offset = 0;
    for (const [a, b] of pieces) {
      for (const f of doc.features) {
        for (const l of f.locations) {
          for (const [x, y] of (l.from > l.to ? [[l.from, n], [0, l.to]] : [[l.from, l.to]])) {
            const lo = Math.max(x, a), hi = Math.min(y, b);
            if (hi <= lo) continue;
            let rec = recs.get(f);
            if (!rec) { rec = { f, locs: [], covered: 0, whole: f.locations.reduce((t, q) => t + dna.rangeLength(q, n), 0) }; recs.set(f, rec); }
            rec.locs.push({ from: offset + (lo - a), to: offset + (hi - a), strand: l.strand });
            rec.covered += hi - lo;
          }
        }
      }
      offset += b - a;
    }
    const features = [];
    for (const { f, locs, covered, whole } of recs.values()) {
      // a minus strand join is kept in the order it is read (last part first), a plus strand one first part first
      const inOrder = ls => ls.sort((p, q) => ((ls[0].strand || 0) < 0 ? q.from - p.from : p.from - q.from));
      let locations = inOrder(locs);
      if (reverse) locations = inOrder(locations.map(l => ({ from: total - l.to, to: total - l.from, strand: -l.strand })));
      const qualifiers = JSON.parse(JSON.stringify(f.qualifiers || {}));
      if (covered < whole) qualifiers.note = (qualifiers.note || []).concat(['partial: the original annotation continues beyond the copied stretch']);
      features.push({ type: f.type, name: f.name, strand: reverse ? -(f.strand || 0) : f.strand, locations, qualifiers, color: f.color });
    }
    const raw = dna.sliceRange(doc.seq, range);
    return { v: 1, text: reverse && doc.molecule === 'DNA' ? dna.reverseComplement(raw) : raw, features, name: doc.name, reverse };
  }

  // The annotations of a copy placed `offset` bases along a document, ready to add to its feature list.
  function place(features, offset) {
    return features.map(f => Object.assign({}, f, { id: undefined, locations: f.locations.map(l => Object.assign({}, l, { from: l.from + offset, to: l.to + offset })), qualifiers: JSON.parse(JSON.stringify(f.qualifiers || {})) }));
  }

  return { MIME, extract, place };
});
