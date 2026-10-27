// Finds known features (promoters, origins, resistance genes, ...) in a sequence by matching a library of feature sequences.
//
//   const F = CloneBio.featuredetect;
//   F.detect(doc, library, { minIdentity: 0.95 }) -> [{ name, type, from, to, strand, identity, mismatches, length, existing }]
//   F.detectProteins(doc, proteins)                -> coding sequences found by their protein, whatever codons they use
//   F.learn(docs, { minLength, maxLength })       -> library entries made from the annotations of sequences you already have
//   F.merge(a, b)                                 -> two libraries as one, without duplicates
//
// A library entry is { name, type, seq, source? }, its sequence written in the feature's own direction. A match is the
// whole entry found on either strand with a few substitutions (no insertions or deletions), at or above `minIdentity`.
// `from`/`to` are 0-based and half-open like the rest of CloneBio (from > to when a circular match crosses the origin) and
// `strand` is 1 when the entry matches the top strand as written, -1 when its reverse complement does.
// `existing` is true when the sequence already carries a feature of the same type over the same place.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).featuredetect = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const rc = dna.reverseComplement;
  const SKIP_TYPES = new Set(['source', 'gene', 'misc_binding', 'old_sequence', 'misc_difference', 'variation', 'primer_bind', 'mat_peptide', 'prim_transcript', 'mRNA', 'exon', 'intron']);

  // Every start where `pattern` matches `text` with at most `maxMis` substitutions, found by looking for exact copies of the
  // pieces the pattern splits into (if there are at most k mismatches, one of k + 1 pieces must match exactly).
  function approximate(text, pattern, maxMis) {
    const L = pattern.length, pieces = maxMis + 1, size = Math.floor(L / pieces), found = new Map();
    for (let p = 0; p < pieces; p++) {
      const a = p * size, b = p === pieces - 1 ? L : a + size, piece = pattern.slice(a, b);
      for (let at = text.indexOf(piece); at >= 0; at = text.indexOf(piece, at + 1)) {
        const start = at - a;
        if (start < 0 || start + L > text.length || found.has(start)) continue;
        let mis = 0;
        for (let i = 0; i < L && mis <= maxMis; i++) if (text[start + i] !== pattern[i]) mis++;
        if (mis <= maxMis) found.set(start, mis);
      }
    }
    return found;
  }

  function overlap(a1, a2, b1, b2) { return Math.max(0, Math.min(a2, b2) - Math.max(a1, b1)); }

  function detect(doc, library, opts) {
    const o = Object.assign({ minIdentity: 0.95 }, opts || {});
    const seq = doc.seq.toUpperCase(), n = seq.length, circular = !!doc.circular;
    const hits = [];
    for (const entry of library) {
      const e = String(entry.seq).toUpperCase(), L = e.length;
      if (L < 17 || L > n) continue;
      const maxMis = Math.min(Math.floor(L * (1 - o.minIdentity)), 12);
      // on a circular sequence a match may run over the origin, so the start is repeated after the end
      const text = circular ? seq + seq.slice(0, L - 1) : seq;
      for (const [strand, pattern] of [[1, e], [-1, rc(e)]]) {
        for (const [start, mis] of approximate(text, pattern, maxMis)) {
          if (start >= n) continue;
          const end = start + L;
          hits.push({ name: entry.name, type: entry.type, from: start, to: end > n ? end - n : end, strand, length: L, mismatches: mis, identity: (L - mis) / L, source: entry.source, existing: false });
          if (e === rc(e)) break;
        }
        if (e === rc(e)) break;
      }
    }
    // when hits overlap, keep the longer entry, then the closer match; a hit lying inside a better one is dropped
    hits.sort((a, b) => b.length - a.length || a.mismatches - b.mismatches);
    const kept = [];
    const span = h => (h.to > h.from ? [[h.from, h.to]] : [[h.from, n], [0, h.to]]);
    for (const h of hits) {
      const mine = span(h);
      const covered = kept.some(k => k.type === h.type && span(k).some(([k1, k2]) => mine.every(([m1, m2]) => overlap(m1, m2, k1, k2) >= 0.9 * (m2 - m1))));
      const same = kept.some(k => k.name === h.name && k.from === h.from && k.to === h.to);
      if (!covered && !same) kept.push(h);
    }
    // note the ones the sequence already has
    for (const h of kept) {
      const mine = span(h);
      h.existing = (doc.features || []).some(f => f.type === h.type && f.locations.some(l => {
        const theirs = l.from <= l.to ? [[l.from, l.to]] : [[l.from, n], [0, l.to]];
        return mine.some(([m1, m2]) => theirs.some(([t1, t2]) => overlap(m1, m2, t1, t2) >= 0.8 * h.length));
      }));
    }
    kept.sort((a, b) => a.from - b.from);
    return kept;
  }

  // The features of the given sequences as library entries: each in its own direction, once per distinct sequence.
  function learn(docs, opts) {
    const o = Object.assign({ minLength: 18, maxLength: 6000 }, opts || {});
    const out = new Map();
    for (const doc of docs) {
      if (!doc || doc.molecule === 'protein') continue;
      for (const f of doc.features || []) {
        if (SKIP_TYPES.has(f.type) || !f.name || f.name === f.type) continue;
        let seq = '';
        for (const l of f.locations) seq += l.from <= l.to ? doc.seq.slice(l.from, l.to) : doc.seq.slice(l.from) + doc.seq.slice(0, l.to);
        if (f.strand < 0) seq = rc(seq);
        seq = seq.toUpperCase();
        if (seq.length < o.minLength || seq.length > o.maxLength || !/^[ACGT]+$/.test(seq)) continue;
        const key = seq < rc(seq) ? seq : rc(seq);
        if (!out.has(key)) out.set(key, { name: f.name.slice(0, 60), type: f.type, seq, source: 'my sequences' });
      }
    }
    return [...out.values()];
  }

  function merge(a, b) {
    const seen = new Set(), out = [];
    for (const e of a.concat(b)) {
      const s = String(e.seq).toUpperCase(), key = s < rc(s) ? s : rc(s);
      if (!seen.has(key)) { seen.add(key); out.push(e); }
    }
    return out;
  }

  // ── by protein ──
  // Every reading frame on both strands is translated and compared with reference proteins, so a coding sequence is found whether it uses
  // the original codons or those of another organism. Short exact pieces (4 amino acids) of the reference find the places to look, then the
  // whole reference is compared along that line, letter against letter; a match must cover most of the reference and be mostly identical.
  // Insertions or deletions inside the protein, and genes that run over the origin of a circular sequence, are not followed.
  function translateFrame(seq, frame) {
    let out = '';
    for (let i = frame; i + 3 <= seq.length; i += 3) out += dna.codonToAa(seq.slice(i, i + 3));
    return out;
  }
  const KMER = 4;

  function detectProteins(doc, proteins, opts) {
    const o = Object.assign({ minIdentity: 0.8, minCoverage: 0.7 }, opts || {});
    const seq = doc.seq.toUpperCase(), n = seq.length, hits = [];
    const frames = [];
    for (const strand of [1, -1]) {
      const s = strand > 0 ? seq : rc(seq);
      for (let f = 0; f < 3; f++) frames.push({ strand, frame: f, aa: translateFrame(s, f) });
    }
    for (const P of proteins) {
      const L = P.seq.length, seeds = new Map();
      for (let p = 0; p + KMER <= L; p++) { const k = P.seq.slice(p, p + KMER); (seeds.get(k) || seeds.set(k, []).get(k)).push(p); }
      for (const fr of frames) {
        const T = fr.aa, votes = new Map();
        for (let j = 0; j + KMER <= T.length; j++) {
          const at = seeds.get(T.slice(j, j + KMER));
          if (at) for (const p of at) votes.set(j - p, (votes.get(j - p) || 0) + 1);
        }
        let best = null;
        for (const [diag, v] of votes) {
          if (v < 5) continue;
          const from = Math.max(0, -diag), to = Math.min(L, T.length - diag);
          if (to - from < o.minCoverage * L) continue;
          let same = 0, stops = 0;
          for (let p = from; p < to; p++) { if (T[p + diag] === P.seq[p]) same++; else if (T[p + diag] === '*') stops++; }
          const identity = same / (to - from);
          if (identity < o.minIdentity || stops > 0.02 * (to - from)) continue;
          if (!best || same > best.same) best = { diag, from, to, same, identity };
        }
        if (!best) continue;
        // where it is on the top strand
        // a stop codon straight after the end of the protein belongs to the coding sequence
        const stop = best.to === L && T[best.to + best.diag] === '*' ? 3 : 0;
        const i0 = fr.frame + 3 * (best.from + best.diag), i1 = fr.frame + 3 * (best.to + best.diag) + stop;
        const start = fr.strand > 0 ? i0 : n - i1, end = fr.strand > 0 ? i1 : n - i0;
        // the active-site residues of a nuclease decide whether it is the working, nicking or dead version
        let name = P.name;
        if (P.catalytic) {
          const changes = [];
          for (const [pos, wt] of P.catalytic.sites) {
            const p = pos - 1;
            if (p >= best.from && p < best.to && T[p + best.diag] !== wt) changes.push(wt + pos + T[p + best.diag]);
          }
          if (changes.length) name = (changes.length === P.catalytic.sites.length ? P.catalytic.dead : P.catalytic.nickase) + ' (' + changes.join(', ') + ')';
          else name = P.catalytic.label || P.name;
        }
        hits.push({ name, type: 'CDS', from: start, to: end, strand: fr.strand, length: end - start, mismatches: (best.to - best.from) - best.same, identity: best.identity, protein: true, accession: P.accession, existing: false });
      }
    }
    // a protein that is found in one frame only is kept once; the commoner reading wins when two overlap
    hits.sort((a, b) => b.identity - a.identity);
    const kept = hits.filter((h, i) => !hits.slice(0, i).some(k => k.name === h.name && Math.min(k.to, h.to) - Math.max(k.from, h.from) > 0.5 * h.length));
    for (const h of kept) h.existing = (doc.features || []).some(f => f.type === 'CDS' && f.locations.some(l => l.from <= l.to && overlap(h.from, h.to, l.from, l.to) >= 0.8 * h.length));
    return kept.sort((a, b) => a.from - b.from);
  }

  // Short peptide tags and protease sites: the exact peptide in any of the six frames (stop codons never match).
  function detectTags(doc, tags) {
    const seq = doc.seq.toUpperCase(), n = seq.length, circular = !!doc.circular, hits = [];
    for (const strand of [1, -1]) {
      const base = strand > 0 ? seq : rc(seq);
      const text = circular ? base + base.slice(0, 3 * 30) : base;
      for (let f = 0; f < 3; f++) {
        const aa = translateFrame(text, f);
        for (const t of tags) {
          for (let j = aa.indexOf(t.seq); j >= 0; j = aa.indexOf(t.seq, j + 1)) {
            const p0 = f + 3 * j, p1 = p0 + 3 * t.seq.length;
            if (p0 >= n || p1 > text.length) continue;
            const from = strand > 0 ? p0 : ((n - p1) % n + n) % n, to = strand > 0 ? p1 % n || n : ((n - p0) % n + n) % n || n;
            hits.push({ name: t.name, type: 'CDS', from, to: to === from ? n : to, strand, length: 3 * t.seq.length, mismatches: 0, identity: 1, protein: true, tag: true, existing: false });
          }
        }
      }
    }
    // an exact duplicate (a palindromic read, or the wrapped copy at the origin) is kept once
    const seen = new Set();
    return hits.filter(h => { const k = h.name + ':' + h.from + ':' + h.to + ':' + h.strand; if (seen.has(k)) return false; seen.add(k); return true; })
      .map(h => Object.assign(h, { existing: (doc.features || []).some(f => f.locations.some(l => l.from <= l.to && h.from <= h.to && overlap(h.from, h.to, l.from, l.to) >= 0.8 * h.length && /tag|site|signal|FLAG|HA|Myc|His/i.test(f.name || ''))) }))
      .sort((a, b) => a.from - b.from);
  }

  return { detect, detectProteins, detectTags, learn, merge, approximate };
});
