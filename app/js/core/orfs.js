// Open reading frames: a start codon followed in frame by a stop codon, on either strand.
// With `circular: true`, ORFs that run over the origin are found too (their `from` is then greater than `to`).
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).orfs = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const STOPS = new Set(['TAA', 'TAG', 'TGA']);

  // Options: minCodons (default 100, counting the stop), starts (default ['ATG']; pass null for stop-to-stop),
  // strands (default both), circular (default false). Returns [{ from, to, strand, frame, codons, protein }] with `to` after the stop
  // codon, in top-strand coordinates, sorted by position. `frame` is 1-3 on the top strand, -1 to -3 below.
  function findOrfs(seq, opts) {
    const o = Object.assign({ minCodons: 100, starts: ['ATG'], strands: [1, -1] }, opts || {});
    const startSet = o.starts ? new Set(o.starts) : null;
    const n = seq.length, found = [];
    const wrap = x => ((x % n) + n) % n || n;
    for (const strand of o.strands) {
      const s0 = strand === 1 ? seq : dna.reverseComplement(seq);
      // on a circle the sequence is read twice, so an ORF that starts before the end can finish after it; only starts in the first copy count
      const s = o.circular ? s0 + s0 : s0, L = s.length;
      for (let frame = 0; frame < 3; frame++) {
        let open = -1;
        for (let i = frame; i + 3 <= L; i += 3) {
          if (i >= n && open < 0) break;
          const codon = s.slice(i, i + 3);
          if (open < 0 && i < n && (startSet ? startSet.has(codon) : !STOPS.has(codon))) open = i;
          if (STOPS.has(codon)) {
            if (open >= 0) {
              const codons = (i + 3 - open) / 3;
              if (codons >= o.minCodons && i + 3 - open <= n) {
                const a = strand === 1 ? open : n - (i + 3), b = strand === 1 ? i + 3 : n - open;
                found.push({
                  from: wrap(a) === n ? 0 : wrap(a), to: wrap(b), strand,
                  frame: strand * (frame + 1), codons, protein: dna.translate(s.slice(open, i + 3))
                });
              }
            }
            open = -1;
          }
        }
      }
    }
    return found.sort((a, b) => a.from - b.from || a.to - b.to);
  }

  return { findOrfs, STOPS };
});
