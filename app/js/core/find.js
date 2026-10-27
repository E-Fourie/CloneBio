// Finding a short sequence inside a longer one.
//
// DNA: the query may use ambiguity codes (N matches any base, R is A or G, and so on) and is searched on
// both strands unless told otherwise; a circular sequence is searched across its origin. Protein: plain
// letters, with X matching any residue. Matches may overlap. Each result is { from, to, strand } with
// the positions described in dna.js; a match over the origin has from > to.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).find = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  function cleanQuery(molecule, text) {
    const letters = String(text).replace(/[\s\d]/g, '').toUpperCase();
    return molecule === 'protein' ? letters.replace(/[^A-Z*]/g, '') : letters.replace(/U/g, 'T').replace(/[^ACGTRYSWKMBDHVN]/g, '');
  }

  function scanFor(seq, circular, query, strand, out, isProtein, maxMis) {
    const n = seq.length, m = query.length;
    if (!m || m > n) return;
    const last = circular ? n : n - m + 1;
    const simple = isProtein ? !/X/.test(query) : /^[ACGT]+$/.test(query) && /^[ACGT]+$/.test(seq);
    for (let i = 0; i < last; i++) {
      let mis = 0;
      for (let k = 0; k < m; k++) {
        const b = seq[(i + k) % n], q = query[k];
        const ok = isProtein ? (q === 'X' || b === q) : (simple ? b === q : dna.matchesCode(b, q));
        if (!ok && ++mis > maxMis) break;
      }
      if (mis <= maxMis) out.push({ from: i, to: i + m > n ? i + m - n : i + m, strand, mismatches: mis });
    }
  }

  // All matches of `query` in the document's sequence, in order along the sequence. With `mismatches` set, a match may differ
  // from the query in up to that many places (substitutions only), so similar sequences are found too.
  function findAll(doc, query, opts) {
    const o = Object.assign({ bothStrands: true, mismatches: 0 }, opts || {});
    const maxMis = Math.max(0, Math.min(Math.floor(o.mismatches) || 0, Math.floor(String(query).length / 2)));
    const isProtein = doc.molecule === 'protein';
    const q = cleanQuery(doc.molecule, query);
    const out = [];
    if (!q) return out;
    scanFor(doc.seq, doc.circular, q, 1, out, isProtein, maxMis);
    if (!isProtein && o.bothStrands) {
      const rc = dna.reverseComplement(q);
      if (rc !== q || /[RYSWKMBDHVN]/.test(q)) {
        const rev = [];
        scanFor(doc.seq, doc.circular, rc, -1, rev, false, maxMis);
        // a site that reads the same on both strands is reported once
        const seen = new Set(out.map(h => h.from + ':' + h.to));
        for (const h of rev) if (!seen.has(h.from + ':' + h.to)) out.push(h);
      }
    }
    return out.sort((a, b) => a.from - b.from || b.strand - a.strand);
  }

  return { findAll, cleanQuery };
});
