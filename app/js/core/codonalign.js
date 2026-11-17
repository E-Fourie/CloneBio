// @ts-check
// Codon-aware alignment of coding sequences (Wave 2 slice A, Q13).
//
//   const K = CloneBio.codonalign;
//   K.codonAlign(seqs, { table, keepStops, gapOpen, gapExtend }) -> { rows, proteinRows, codons, notes[], table }
//   K.thread(proteinRows, codingSeqs)  -> DNA rows: each amino-acid column becomes its codon, each gap becomes three
//
// The coding sequences are translated (any genetic code of gencode.js), the translations are aligned as proteins with the existing
// progressive alignment (BLOSUM62 scores), and each column is then written back as the codon that gave it, so every gap in the DNA
// alignment is a whole number of codons and no codon is ever split. A sequence whose length is not a multiple of 3 loses its last bases
// (said in `notes`); one final stop codon is dropped unless `keepStops` is set (a stop elsewhere stays and is noted).
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('align'), load('gencode'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).codonalign = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ A, /** @type {any} */ G) {
  function thread(proteinRows, codingSeqs) {
    return proteinRows.map((/** @type {string} */ row, /** @type {number} */ r) => {
      let out = '', k = 0;
      for (const ch of row) {
        if (ch === '-') out += '---';
        else { out += codingSeqs[r].slice(k * 3, k * 3 + 3); k++; }
      }
      if (k * 3 !== codingSeqs[r].length) throw new Error('The protein row and its coding sequence do not match.');
      return out;
    });
  }

  function codonAlign(seqs, opts) {
    const o = Object.assign({ table: 1, keepStops: false }, opts || {});
    if (!Array.isArray(seqs) || seqs.length < 2) throw new Error('Choose at least two coding sequences.');
    G.get(o.table);
    const notes = [];
    const coding = seqs.map((s, i) => {
      let d = String(s).toUpperCase().replace(/U/g, 'T').replace(/[^A-Z]/g, '');
      if (!d) throw new Error('Sequence ' + (i + 1) + ' is empty.');
      if (d.length % 3) { notes.push('Sequence ' + (i + 1) + ' is ' + d.length + ' bases, not a whole number of codons; its last ' + (d.length % 3) + ' base' + (d.length % 3 === 1 ? ' was' : 's were') + ' left out.'); d = d.slice(0, d.length - (d.length % 3)); }
      if (!o.keepStops && d.length >= 3 && G.isStop(d.slice(-3), o.table)) d = d.slice(0, -3);
      if (!d) throw new Error('Sequence ' + (i + 1) + ' is only a stop codon.');
      return d;
    });
    const prot = coding.map(d => G.translate(d, { table: o.table }));
    prot.forEach((p, i) => { if (p.slice(0, -1).includes('*') || (o.keepStops && p.indexOf('*') >= 0 && p.indexOf('*') < p.length - 1)) notes.push('Sequence ' + (i + 1) + ' has a stop codon inside it.'); });
    const ao = { molecule: 'protein' };
    if (o.gapOpen != null) ao.gapOpen = o.gapOpen;
    if (o.gapExtend != null) ao.gapExtend = o.gapExtend;
    const al = A.progressive(prot, ao);
    const rows = thread(al.rows, coding);
    if (al.star) notes.push('The sequences are long, so a star alignment around the most central one was used.');
    return { rows, proteinRows: al.rows, codons: al.rows[0].length, notes, table: o.table };
  }

  return { codonAlign, thread };
});
