// Rules for keeping unsaved work as real files, written as pure functions (no files, no clock of their own, no randomness).
//
//   draftName(name, date, rand4, platform)   the file name of a draft of a new document: Name-20261111-0932-a1b2.gb
//   isEmptyDoc(doc)                          a document with nothing in it: it is never written as a draft
//   stampNew(doc, id, nowIso)                a copy of the document with an identifier and a "Created" history line, for a file the app makes
//   planRecovery(facts)                      what to do at start with a recovery draft: 'complete' | 'restore' | 'conflict' | 'restore-missing'
//   createScheduler(opts, write)             when to write: 2 seconds after the last change, at most every 10 seconds (60 for very large documents)
(function (root, factory) {
  const rules = (typeof module === 'object' && module.exports) ? require('../core/pathrules.js') : root.CloneBio.pathrules;
  const api = factory(rules);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).drafts = api;
})(typeof self !== 'undefined' ? self : this, function (rules) {
  const pad = (n, w) => String(n).padStart(w || 2, '0');

  function draftName(name, date, rand4, platform) {
    const stem = rules.sanitiseName(name || 'Untitled', { platform, max: 60 });
    const stamp = date.getFullYear() + pad(date.getMonth() + 1) + pad(date.getDate()) + '-' + pad(date.getHours()) + pad(date.getMinutes());
    return stem + '-' + stamp + '-' + String(rand4 || '0000').slice(0, 4) + '.gb';
  }

  const isEmptyDoc = doc => !doc || (!(doc.seq && doc.seq.length) && !(doc.features && doc.features.length) && !(doc.primers && doc.primers.length));

  // The identifier goes where the file format keeps it: /clonebio_id on the source feature (the writers keep source qualifiers as given).
  function stampNew(doc, id, nowIso) {
    const meta = Object.assign({}, doc.meta);
    const src = meta.source ? Object.assign({}, meta.source) : {};
    src.qualifiers = Object.assign({}, src.qualifiers, id ? { clonebio_id: [id] } : {});
    meta.source = src;
    const history = (meta.history || []).slice();
    if (!history.length) history.push({ at: nowIso, label: 'Created' });
    meta.history = history;
    return Object.assign({}, doc, { meta });
  }

  // facts: { diskHash|null, baseHash, draftHash, draftStyledHash }  (hashes of the file now, the file when the edits began, the draft)
  function planRecovery(f) {
    if (f.diskHash == null) return 'restore-missing';                       // the file is gone: the edits are all there is
    if (f.diskHash === f.draftHash || f.diskHash === f.draftStyledHash) return 'complete';       // the save finished: the draft is no longer needed
    if (f.diskHash === f.baseHash) return 'restore';                        // the file is as it was: offer the edits back
    return 'conflict';                                                      // another program changed the file in the meantime
  }

  // opts: { now(), setTimeout, clearTimeout, delay: 2000, gap: 10000, bigAfter: 20e6, bigGap: 60000 }
  function createScheduler(opts, write) {
    const o = Object.assign({ setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms), clearTimeout: id => globalThis.clearTimeout(id), delay: 2000, gap: 10000, bigAfter: 20e6, bigGap: 60000 }, opts || {});
    if (typeof o.now !== 'function') throw new Error('createScheduler needs a clock: { now }.');
    const jobs = new Map();                                                 // key -> { timer, last, size }
    function touch(key, size) {
      const j = jobs.get(key) || { timer: null, last: -Infinity, size: 0 };
      jobs.set(key, j);
      j.size = size || j.size || 0;
      if (j.timer) o.clearTimeout(j.timer);
      const gap = j.size > o.bigAfter ? o.bigGap : o.gap;
      const wait = Math.max(o.delay, j.last + gap - o.now());
      j.timer = o.setTimeout(() => { j.timer = null; j.last = o.now(); write(key); }, wait);
    }
    const cancel = key => { const j = jobs.get(key); if (j && j.timer) o.clearTimeout(j.timer); jobs.delete(key); };
    // everything waiting is written now (the window is closing)
    function flushAll() { for (const [key, j] of jobs) if (j.timer) { o.clearTimeout(j.timer); j.timer = null; j.last = o.now(); write(key); } }
    return { touch, cancel, flushAll, pending: () => [...jobs.values()].filter(j => j.timer).length };
  }

  return { draftName, isEmptyDoc, stampNew, planRecovery, createScheduler };
});
