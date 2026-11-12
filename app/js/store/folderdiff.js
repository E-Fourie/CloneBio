// Working out what changed in a folder, and which "removed" and "added" files are really one file that was moved or renamed.
// Pure: listings are given in, results come out.
//
//   diffDir(before, after) -> { added, removed, changed }
//     before, after   [{ name, size, mtimeMs, kind }] for one folder
//   matchRenames(removed, added) -> { renamed: [{ from, to }], removed, added }
//     the entries carry what is known about each file: `id` (from its header, when it has one) and `fp` (a fingerprint of its start and size)
//   A removed and an added file are one renamed file when they share an identifier that is unique among both lists, or, when they have
//   none, a fingerprint that is unique among both lists. Two identical copies are never guessed at: they stay removed plus added.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).folderdiff = api;
})(typeof self !== 'undefined' ? self : this, function () {
  function diffDir(before, after) {
    const prev = new Map(before.map(e => [e.name, e]));
    const added = [], changed = [], seen = new Set();
    for (const e of after) {
      seen.add(e.name);
      const p = prev.get(e.name);
      if (!p) added.push(e);
      else if (p.kind !== e.kind || p.size !== e.size || p.mtimeMs !== e.mtimeMs) changed.push(e);
    }
    const removed = before.filter(e => !seen.has(e.name));
    return { added, removed, changed };
  }

  const uniqueBy = (list, key) => {
    const count = new Map();
    for (const e of list) { const k = key(e); if (k) count.set(k, (count.get(k) || 0) + 1); }
    return k => count.get(k) === 1;
  };

  function matchRenames(removed, added) {
    const renamed = [], usedR = new Set(), usedA = new Set();
    const pass = key => {
      const uR = uniqueBy(removed.filter(e => !usedR.has(e)), key), uA = uniqueBy(added.filter(e => !usedA.has(e)), key);
      for (const r of removed) {
        if (usedR.has(r)) continue;
        const k = key(r);
        if (!k || !uR(k)) continue;
        const a = added.find(x => !usedA.has(x) && key(x) === k);
        if (a && uA(k)) { renamed.push({ from: r, to: a }); usedR.add(r); usedA.add(a); }
      }
    };
    pass(e => (e.id ? 'id:' + String(e.id).toLowerCase() : null));
    // a file with an identifier is matched by it alone; the fingerprint is for files that have none
    pass(e => (!e.id && e.fp ? 'fp:' + e.fp : null));
    return { renamed, removed: removed.filter(e => !usedR.has(e)), added: added.filter(e => !usedA.has(e)) };
  }

  return { diffDir, matchRenames };
});
