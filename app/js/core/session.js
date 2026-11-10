// Choosing what fits in the saved session.
//
// The open items are kept for the next start in a small store that has a size limit. When the open
// documents together are too big, something has to be left out. This decides what, in a way that never
// throws away the only copy of someone's work without saying so:
//   1. items that are not documents (they are tiny) always stay;
//   2. documents that exist only here (never saved to a file, or with unsaved edits) come next;
//   3. documents that are saved and unchanged come last, because their file still has them.
// Within a group, smaller documents are kept first so that as many as possible fit.
//
//   pack(items, opts) -> { json, keptIndexes, dropped: [{ index, name, size, onlyCopy }], size }
//     items   [{ k: 'doc' | 'gel' | ..., name, path?, dirty?, ... }] in tab order
//     opts    { cap, extra }   cap is the largest allowed size of the saved text (default 4,000,000);
//                              extra is an object whose fields are added to the saved text (active tab, space)
//   keptIndexes lists the indexes of `items` that were kept, in their original order.
//   `dropped` lists what was left out; onlyCopy is true when the item's file does not hold its content
//   (so leaving it out loses work unless the person saves it).
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).session = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const DEFAULT_CAP = 4e6;

  // a document is the only copy when it was never saved to a file or has edits the file does not have
  const onlyCopy = it => it.k === 'doc' && (!it.path || !!it.dirty);

  function pack(items, opts) {
    const o = Object.assign({ cap: DEFAULT_CAP, extra: {} }, opts || {});
    const sizes = items.map(it => JSON.stringify(it).length + 1);
    // room for the wrapper that carries the active tab and the active space
    const wrapper = JSON.stringify(Object.assign({ items: [], active: -1 }, o.extra)).length + 16;
    let used = wrapper;
    const keep = new Set();
    const add = i => { keep.add(i); used += sizes[i]; };
    const order = group => items.map((_, i) => i).filter(group).sort((a, b) => sizes[a] - sizes[b] || a - b);

    // tiny items always stay, even if the total is then over the cap (they are a few hundred characters each)
    for (const i of order(i => items[i].k !== 'doc')) add(i);
    for (const group of [i => onlyCopy(items[i]), i => items[i].k === 'doc' && !onlyCopy(items[i])]) {
      for (const i of order(group)) if (used + sizes[i] <= o.cap) add(i);
    }

    const keptIndexes = items.map((_, i) => i).filter(i => keep.has(i));
    const dropped = items.map((it, i) => ({ index: i, name: it.name || 'Untitled', size: sizes[i], onlyCopy: onlyCopy(it) })).filter(d => !keep.has(d.index));
    return { keptIndexes, dropped, size: used };
  }

  // The text to store, with `active` given as an index into the original item list (-1 for none).
  function serialise(items, packed, active, extra) {
    const kept = packed.keptIndexes.map(i => items[i]);
    const pos = packed.keptIndexes.indexOf(active);
    return JSON.stringify(Object.assign({ items: kept, active: pos }, extra || {}));
  }

  // What to tell the person, or '' when nothing needs saying. Documents that are saved and unchanged are
  // left out quietly: their files still hold them.
  function warning(dropped) {
    const lost = dropped.filter(d => d.onlyCopy);
    if (!lost.length) return '';
    const names = lost.slice(0, 3).map(d => '"' + d.name + '"').join(', ') + (lost.length > 3 ? ' and ' + (lost.length - 3) + ' more' : '');
    return (lost.length === 1 ? 'The open document ' : 'These open documents: ') + names + (lost.length === 1 ? ' is' : ' are') +
      ' too big to keep for the next start. Save ' + (lost.length === 1 ? 'it' : 'them') + ' to a file so nothing is lost.';
  }

  return { pack, serialise, warning, DEFAULT_CAP, onlyCopy };
});
