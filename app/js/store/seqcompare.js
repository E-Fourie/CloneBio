// Putting two versions of a sequence file side by side so a person can choose between them (a file and its sync-conflict copy).
// Pure: two parsed documents in, a plain summary out. Nothing is merged automatically.
//
//   compareDocs(a, b) -> {
//     identical,                 same sequence, same shape, same annotations
//     sameSequence, sameShape,   the residues (case ignored) and circular or linear
//     lengthA, lengthB,
//     firstDifference,           0-based index of the first residue that differs, or -1 (also set when one is a prefix of the other)
//     onlyA, onlyB,              annotations present in one version only: [{ type, label, start, end }]
//     changedNote                true when only the descriptive text (name, definition, molecule) differs
//   }
//   describe(cmp, labels) -> text lines for a window, plain English
//   Annotations are compared by type, place, strand and label, not by their numbering or colour.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).seqcompare = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const LABEL_KEYS = ['name', 'label', 'gene', 'product'];
  const labelOf = f => {
    for (const k of LABEL_KEYS) if (typeof f[k] === 'string' && f[k]) return f[k];
    const q = f.qualifiers;
    if (q) for (const k of ['label', 'gene', 'product']) if (q[k] && q[k][0]) return String(q[k][0]);
    return '';
  };
  // a feature's places: its `locations` ({ from, to, strand }, as the readers make them), or a plain start and end
  const placesOf = f => (Array.isArray(f.locations) && f.locations.length ? f.locations.map(l => [l.from, l.to, l.strand === -1 ? '-' : '+'].join(',')).join(';') : [f.start, f.end, f.strand === -1 || f.strand === '-' ? '-' : '+'].join(','));
  const keyOf = f => [f.type || '', placesOf(f), f.strand === -1 ? '-' : '+', labelOf(f)].join('|');
  const spanOf = f => { const L = Array.isArray(f.locations) && f.locations.length ? f.locations : [{ from: f.start, to: f.end }]; return [Math.min(...L.map(l => l.from)), Math.max(...L.map(l => l.to))]; };
  const brief = f => { const [start, end] = spanOf(f); return { type: f.type || '', label: labelOf(f), start, end }; };

  // the features of `x` that `y` does not have, counting repeats
  function missingFrom(x, y) {
    const count = new Map();
    for (const f of y) { const k = keyOf(f); count.set(k, (count.get(k) || 0) + 1); }
    const out = [];
    for (const f of x) { const k = keyOf(f), c = count.get(k) || 0; if (c > 0) count.set(k, c - 1); else out.push(brief(f)); }
    return out;
  }

  function compareDocs(a, b) {
    const sa = String((a && a.seq) || '').toLowerCase(), sb = String((b && b.seq) || '').toLowerCase();
    const sameSequence = sa === sb, sameShape = !!(a && a.circular) === !!(b && b.circular);
    let firstDifference = -1;
    if (!sameSequence) { const n = Math.min(sa.length, sb.length); let i = 0; while (i < n && sa.charCodeAt(i) === sb.charCodeAt(i)) i++; firstDifference = i; }
    const fa = (a && a.features) || [], fb = (b && b.features) || [];
    const onlyA = missingFrom(fa, fb), onlyB = missingFrom(fb, fa);
    const identical = sameSequence && sameShape && !onlyA.length && !onlyB.length;
    const note = d => JSON.stringify([(d && d.name) || '', (d && d.meta && d.meta.definition) || '', (d && d.molecule) || '']);
    return { identical, sameSequence, sameShape, lengthA: sa.length, lengthB: sb.length, firstDifference, onlyA, onlyB, changedNote: identical && note(a) !== note(b) };
  }

  const plural = (n, w) => n + ' ' + w + (n === 1 ? '' : 's');
  const showFeature = f => (f.label ? f.label + ' ' : '') + '(' + (f.type || 'feature') + (Number.isFinite(f.start) ? ' ' + f.start + '..' + f.end : '') + ')';
  function describe(cmp, labels) {
    const A = (labels && labels.a) || 'the original', B = (labels && labels.b) || 'the other copy';
    const out = [];
    if (cmp.identical) {
      out.push('The sequence and its annotations are the same in both files.');
      if (cmp.changedNote) out.push('Only the name or description text differs.');
      return out;
    }
    if (cmp.sameSequence) out.push('The sequence is the same in both files (' + plural(cmp.lengthA, 'base') + ').');
    else out.push('The sequences differ: ' + A + ' has ' + plural(cmp.lengthA, 'base') + ', ' + B + ' has ' + plural(cmp.lengthB, 'base') + ', and they first differ at position ' + (cmp.firstDifference + 1) + '.');
    if (!cmp.sameShape) out.push('One is circular and the other is linear.');
    const list = (who, fs) => { if (fs.length) out.push('Only in ' + who + ': ' + fs.slice(0, 5).map(showFeature).join(', ') + (fs.length > 5 ? ' and ' + (fs.length - 5) + ' more' : '') + '.'); };
    list(A, cmp.onlyA); list(B, cmp.onlyB);
    return out;
  }

  return { compareDocs, describe };
});
