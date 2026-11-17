// @ts-check
// Compare two sequences, with their features (Wave 2 slice A, S15).
//
//   const C = CloneBio.compare;
//   C.compare(a, b, opts) -> {
//     diff,                   the whole of core/docdiff.js diff(a, b): features added, removed, moved, changed; primers; document fields
//     identity,               bases the two sequences share in order / the longer length (0 to 1)
//     common, lengthA, lengthB,
//     segments: [{ kind: 'same' | 'change', aFrom, aTo, bFrom, bTo, a, b }]   in order, covering both sequences (a, b hold the bases of a change)
//     rows: { a, b, marks }   gapped text of both sequences with a mark line ('|' same, '.' replaced, ' ' gap), for a text view
//     features: [{ kind, a, b, text }]   the feature differences as plain lines
//   }
//
// The sequence differences come from docdiff.seqEdits (a greedy, bounded search for where the sequences meet again); it is not an optimal
// alignment, and when the two are too different to follow it reports one block between the common start and the common end (`coarse`).
// Feature pairing, "moved" against "changed" and the carrying of positions through the edits are docdiff's and are not repeated here.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('docdiff'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).compare = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ docdiff) {
  const MAX_ROW = 2000000;

  const locText = (/** @type {any} */ f) => (f.locations || []).map((/** @type {any} */ l) => (l.from + 1) + '..' + l.to).join(', ');
  const featText = (/** @type {any} */ f) => (f ? (f.name || '(no name)') + ' (' + f.type + ', ' + locText(f) + (f.strand === -1 ? ', minus strand' : '') + ')' : '');

  function compare(a, b, opts) {
    const o = Object.assign({ maxText: 40 }, opts || {});
    const diff = docdiff.diff(a, b, o);
    const sa = String(a.seq), sb = String(b.seq);
    const { edits, coarse } = docdiff.seqEdits(sa, sb);
    /** @type {any[]} */ const segments = [];
    let ia = 0, ib = 0, common = 0;
    const rowA = [], rowB = [], marks = [];
    let rowLen = 0, rowsCut = false;
    const push = (/** @type {string} */ x, /** @type {string} */ y, /** @type {string} */ m) => { if (rowLen > MAX_ROW) { rowsCut = true; return; } rowA.push(x); rowB.push(y); marks.push(m); rowLen += x.length; };
    for (const e of edits) {
      if (e.at > ia) {
        const n = e.at - ia;
        segments.push({ kind: 'same', aFrom: ia, aTo: e.at, bFrom: ib, bTo: ib + n });
        push(sa.slice(ia, e.at), sb.slice(ib, ib + n), '|'.repeat(n));
        common += n; ib += n; ia = e.at;
      }
      const del = String(e.del), ins = String(e.ins);
      segments.push({ kind: 'change', aFrom: ia, aTo: ia + del.length, bFrom: ib, bTo: ib + ins.length, a: del, b: ins });
      const w = Math.max(del.length, ins.length);
      push(del.padEnd(w, '-'), ins.padEnd(w, '-'), Array.from({ length: w }, (_, k) => (k < del.length && k < ins.length ? '.' : ' ')).join(''));
      ia += del.length; ib += ins.length;
    }
    if (ia < sa.length) {
      const n = sa.length - ia;
      segments.push({ kind: 'same', aFrom: ia, aTo: sa.length, bFrom: ib, bTo: ib + n });
      push(sa.slice(ia), sb.slice(ib, ib + n), '|'.repeat(n));
      common += n;
    }
    const longest = Math.max(sa.length, sb.length);
    const features = diff.features.filter((/** @type {any} */ f) => f.kind !== 'unchanged').map((/** @type {any} */ f) => ({
      kind: f.kind, a: f.a, b: f.b,
      text: f.kind === 'added' ? 'Only in the second: ' + featText(f.b) : f.kind === 'removed' ? 'Only in the first: ' + featText(f.a)
        : f.kind === 'moved' ? featText(f.a) + ' sits ' + Math.abs(f.by) + (Math.abs(f.by) === 1 ? ' base' : ' bases') + (f.by > 0 ? ' further along' : ' earlier') + ' in the second'
          : featText(f.a) + ' differs: ' + f.changes.join(', ')
    }));
    return { diff, identity: longest ? common / longest : 1, common, lengthA: sa.length, lengthB: sb.length, coarse: !!coarse, segments, rows: { a: rowA.join(''), b: rowB.join(''), marks: marks.join(''), cut: rowsCut }, features };
  }

  // Wraps the gapped rows into blocks of `width` columns for a text view: [{ at, a, marks, b }] (at = first base of `a` shown, 1-based).
  function blocks(rows, width) {
    const w = Math.max(10, width | 0 || 60), out = [];
    let at = 1;
    for (let i = 0; i < rows.a.length; i += w) {
      const a = rows.a.slice(i, i + w);
      out.push({ at, a, marks: rows.marks.slice(i, i + w), b: rows.b.slice(i, i + w) });
      at += a.replace(/-/g, '').length;
    }
    return out;
  }

  return { compare, blocks };
});
