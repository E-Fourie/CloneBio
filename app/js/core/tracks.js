// Aligned reads drawn under a reference: turns an alignment of a read to the reference (two gapped rows) into one cell per reference base.
//
//   T.fromRows(refRow, readRow) -> { cells, ins, covered: [from, to), matches, mismatches, deletions, insertions }
//     cells[i]  is the read's base at reference base i, '-' where the read lacks it (inside the read), ' ' where the read does not reach
//     ins       the reference positions just before which the read has extra bases (an insertion)
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).tracks = api;
})(typeof self !== 'undefined' ? self : this, function () {
  function fromRows(refRow, readRow) {
    const L = refRow.length;
    let first = 0, last = L - 1;
    while (first < L && readRow[first] === '-') first++;
    while (last >= 0 && readRow[last] === '-') last--;
    const cells = [], ins = [];
    let from = -1, to = -1, matches = 0, mismatches = 0, deletions = 0, insertions = 0;
    let ref = 0;
    for (let k = 0; k < L; k++) {
      const r = refRow[k], q = readRow[k];
      const inside = k >= first && k <= last;
      if (r !== '-') {
        if (!inside) cells.push(' ');
        else {
          cells.push(q);
          if (from < 0) from = ref;
          to = ref + 1;
          if (q === '-') deletions++; else if (q === r) matches++; else mismatches++;
        }
        ref++;
      } else if (inside && q !== '-') { ins.push(ref); insertions++; }
    }
    return { cells: cells.join(''), ins, covered: [Math.max(0, from), Math.max(0, to)], matches, mismatches, deletions, insertions };
  }
  return { fromRows };
});
