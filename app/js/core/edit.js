// Editing a sequence: insert, delete and replace, with every feature and primer binding site moved so it
// keeps marking the same bases, plus an undo history. Documents are never changed in place; each edit
// returns a new document.
//
// Rules for an edit that replaces bases [from, to) with `L` new ones (from === to is a pure insertion):
//   - Bases typed inside a feature become part of it. Typed exactly at its start or its end, they do not.
//   - A feature after the edit moves by the change in length.
//   - A feature that straddles the edit grows or shrinks with it.
//   - A feature whose bases are all removed disappears. One whose bases are all replaced stays, now over
//     the new bases.
//   - A stale /translation note is dropped from any feature the edit touches.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const loc = (typeof module === 'object' && module.exports) ? require('./location.js') : root.CloneBio.location;
  const api = factory(dna, loc);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).edit = api;
})(typeof self !== 'undefined' ? self : this, function (dna, loc) {
  // Where a start or an end boundary lands after replacing [from, to) with L bases.
  function mapStart(a, from, to, L) {
    if (from === to) return a >= from ? a + L : a;
    return a <= from ? a : a >= to ? a + L - (to - from) : from;
  }
  function mapEnd(b, from, to, L) {
    if (from === to) return b > from ? b + L : b;
    return b <= from ? b : b >= to ? b + L - (to - from) : from + L;
  }

  // One location { from, to, strand, ... } → [location] (empty when its bases are gone). A location over the
  // origin is handled as its two pieces and joined again if they still meet at the origin. A site (from === to, a
  // position between two bases) is never deleted. Partial-end flags are kept; the uncertain-position hints (fromMax, toMin,
  // pick) travel with a part that is only moved and are dropped from one that is resized.
  function mapLocation(part, from, to, L, oldN, newN) {
    const strandOf = p => (p.strand || 0);
    const mapped = (src, m) => {
      const q = Object.assign({}, src, m);
      const moved = m.from - src.from;
      if (m.to - m.from === src.to - src.from && src.from <= src.to) {
        if (moved !== 0) { if (q.fromMax !== undefined) q.fromMax += moved; if (q.toMin !== undefined) q.toMin += moved; }
      } else loc.dropHints(q);
      return q;
    };
    if (part.from === part.to) {
      const b = part.from;
      const nb = b <= from ? b : b >= to ? b + L - (to - from) : from;
      return [Object.assign({}, part, { from: nb, to: nb, site: true })];
    }
    const one = (a, b) => {
      const a2 = mapStart(a, from, to, L), b2 = mapEnd(b, from, to, L);
      return a2 < b2 ? { from: a2, to: b2 } : null;
    };
    if (part.from < part.to) {
      const m = one(part.from, part.to);
      return m ? [mapped(part, m)] : [];
    }
    // an insertion exactly at the origin lies inside a feature that runs over it: the feature grows to hold the new bases
    if (from === to && L > 0 && (from === 0 || from === oldN)) {
      return [from === 0 ? loc.shiftPart(part, L) : Object.assign({}, part)];
    }
    const p1 = one(part.from, oldN), p2 = one(0, part.to);
    if (p1 && p2 && p1.to === newN && p2.from === 0) {
      // still one wrapped range; if the gap between its ends was removed it now covers everything
      const m = p1.from === p2.to ? { from: 0, to: newN } : { from: p1.from, to: p2.to };
      const q = Object.assign({}, part, m);
      if (m.from !== part.from || m.to !== part.to) loc.dropHints(q);
      return [q];
    }
    // cut in two: the piece at the end of the sequence keeps the start flag, the piece at the start keeps the end flag, and the
    // pieces are listed in the reading order of the part's strand
    const hi = p1 && Object.assign({}, part, p1), lo = p2 && Object.assign({}, part, p2);
    if (hi) { delete hi.openTo; delete hi.toMin; delete hi.pick; if (hi.fromMax !== undefined && (p1.from !== part.from)) delete hi.fromMax; }
    if (lo) { delete lo.openFrom; delete lo.fromMax; delete lo.pick; if (lo.toMin !== undefined && (p2.to !== part.to)) delete lo.toMin; }
    return (strandOf(part) < 0 ? [lo, hi] : [hi, lo]).filter(Boolean);
  }

  const clone = o => JSON.parse(JSON.stringify(o));

  // Replaces bases [from, to) (0 <= from <= to <= length) with `text` and returns the new document.
  function replaceRange(doc, from, to, text) {
    const oldN = doc.seq.length;
    if (from < 0 || to < from || to > oldN) throw new Error('That range is outside the sequence.');
    const L = text.length;
    const seq = doc.seq.slice(0, from) + text + doc.seq.slice(to);
    const newN = seq.length;
    const mapFeature = f => {
      const locations = [].concat(...f.locations.map(l => mapLocation(l, from, to, L, oldN, newN)));
      if (!locations.length) return null;
      const g = Object.assign({}, f, { locations, qualifiers: clone(f.qualifiers) });
      if (f.qOrder) g.qOrder = clone(f.qOrder);
      // the text of a location that is partly on another record is only right for the positions it was read at
      if (g.remote && JSON.stringify(locations) !== JSON.stringify(f.locations)) delete g.remote;
      const touched = f.locations.some(l => {
        const a = l.from, b = l.from > l.to ? oldN + l.to : l.to;
        return from < b && to > a || (from === to && from > a && from < b);
      });
      if (touched) delete g.qualifiers.translation;
      return g;
    };
    const features = doc.features.map(mapFeature).filter(Boolean);
    // what the file said beyond the features follows the edit too: dropped features, the soft-mask runs, and the date of the record
    let meta = doc.meta;
    if (meta) {
      meta = Object.assign({}, meta);
      if (meta.locus && meta.locus.date) { meta.locus = Object.assign({}, meta.locus); delete meta.locus.date; }
      if (meta.extra && meta.extra.droppedFeatures) meta.extra = Object.assign({}, meta.extra, { droppedFeatures: meta.extra.droppedFeatures.map(mapFeature).filter(Boolean) });
      if (meta.caseRuns) meta.caseRuns = meta.caseRuns.map(([a, b]) => [mapStart(a, from, to, L), mapEnd(b, from, to, L)]).filter(([a, b]) => b > a);
    }
    const primers = (doc.primers || []).map(p => Object.assign({}, p, {
      binding: [].concat(...(p.binding || []).map(l => mapLocation(l, from, to, L, oldN, newN)))
    }));
    return Object.assign({}, doc, meta ? { seq, features, primers, meta } : { seq, features, primers });
  }

  const insert = (doc, pos, text) => replaceRange(doc, pos, pos, text);
  const remove = (doc, from, to) => replaceRange(doc, from, to, '');

  // Text typed or pasted into a document, checked against its alphabet. Returns { text, rejected } where
  // `rejected` lists the characters that cannot go in (nothing is dropped silently).
  function checkInsert(doc, raw) {
    let letters = String(raw).replace(/[\s\d]/g, '').toUpperCase();
    // RNA text (U) goes into DNA as T
    if (doc.molecule !== 'protein') letters = letters.replace(/U/g, 'T');
    const ok = doc.molecule === 'protein' ? /[A-Z*]/ : /[ACGTRYSWKMBDHVN]/;
    let text = '';
    const rejected = [];
    for (const ch of letters) { if (ok.test(ch)) text += ch; else if (!rejected.includes(ch)) rejected.push(ch); }
    return { text, rejected };
  }

  // Undo history. Each state keeps the document and the selection to show when it is restored, and the selection the edit that
  // made it started from, so that undoing puts the caret where that edit happened. `label` says what the edit was, for the history list.
  function createHistory(doc, selection, limit) {
    const max = limit || 300;
    let states = [{ doc, selection: selection || null, before: null, label: 'Opened', at: Date.now() }], at = 0;
    const archived = [];     // steps that fell off the front of the list, kept so a saved record stays whole
    return {
      commit(next, sel, before, label) { states = states.slice(0, at + 1); states.push({ doc: next, selection: sel || null, before: before || null, label: label || 'Edit', at: Date.now() }); if (states.length > max) { const gone = states.shift(); if (gone.label !== 'Opened') archived.push({ at: gone.at, label: gone.label }); } at = states.length - 1; },
      undo() { if (at === 0) return null; const undone = states[at]; at--; const prev = states[at]; return { doc: prev.doc, selection: undone.before || prev.selection }; },
      redo() { if (at >= states.length - 1) return null; at++; return states[at]; },
      // jump straight to any state in the list
      goto(i) { if (i < 0 || i >= states.length) return null; at = i; return states[at]; },
      canUndo: () => at > 0,
      canRedo: () => at < states.length - 1,
      current: () => states[at],
      archive: () => archived.slice(),
      list: () => states.map((x, i) => ({ index: i, label: x.label, at: x.at, current: i === at, length: x.doc.seq.length, features: x.doc.features.length }))
    };
  }

  return { replaceRange, insert, remove, checkInsert, createHistory, mapStart, mapEnd };
});
