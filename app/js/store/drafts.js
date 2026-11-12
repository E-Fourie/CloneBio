// Rules for keeping unsaved work as real files, written as pure functions (no files, no clock of their own, no randomness).
//
//   draftName(name, date, rand4, platform)   the file name of a draft of a new document: Name-20261111-0932-a1b2.gb
//   isEmptyDoc(doc)                          a document with nothing in it: it is never written as a draft
//   stampNew(doc, id, nowIso, parent)        a copy of the document with an identifier and a "Created" history line, for a file the app makes
//   planRecovery(facts)                      what to do at start with a recovery draft: 'complete' | 'restore' | 'conflict' | 'restore-missing'
//   createScheduler(opts, write)             when to write: 2 seconds after the last change, at most every 10 seconds (60 for very large documents)
(function (root, factory) {
  const node = typeof module === 'object' && module.exports;
  const api = factory(node ? require('../core/pathrules.js') : root.CloneBio.pathrules, node ? require('../core/docid.js') : root.CloneBio.docid);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).drafts = api;
})(typeof self !== 'undefined' ? self : this, function (rules, docid) {
  const pad = (n, w) => String(n).padStart(w || 2, '0');

  function draftName(name, date, rand4, platform) {
    const stem = rules.sanitiseName(name || 'Untitled', { platform, max: 60 });
    const stamp = date.getFullYear() + pad(date.getMonth() + 1) + pad(date.getDate()) + '-' + pad(date.getHours()) + pad(date.getMinutes());
    return stem + '-' + stamp + '-' + String(rand4 || '0000').slice(0, 4) + '.gb';
  }

  const isEmptyDoc = doc => !doc || (!(doc.seq && doc.seq.length) && !(doc.features && doc.features.length) && !(doc.primers && doc.primers.length));

  // A file the app makes gets its identifier here (core/docid.js puts it where the file format keeps it); `parent` is the sequence it was copied from.
  function stampNew(doc, id, nowIso, parent) {
    const stamped = docid.stamp(doc, { id, parent });
    const meta = Object.assign({}, stamped.meta);
    const history = (meta.history || []).slice();
    if (!history.length) history.push({ at: nowIso, label: 'Created' });
    meta.history = history;
    return Object.assign({}, stamped, { meta });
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
