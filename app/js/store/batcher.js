// Gathers a burst of "something changed here" hints into one pass. A folder watcher can report hundreds of events when a sync tool
// writes many files; they are collected, and one pass runs after things have been quiet for `delay`, or at the latest `maxWait` after the
// first one. If more than `overflow` events arrive in one window, the pass is told to do a full rescan instead of trusting the hints.
// Timers and the clock are given, so tests run instantly.
//
//   const b = createBatcher({ delay: 300, maxWait: 2000, overflow: 2000, setTimeout, clearTimeout, now }, ({ items, events, overflow }) => {...});
//   b.add('plasmids/old');   b.addMany([...]);   b.flushNow();   b.cancel();
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).batcher = api;
})(typeof self !== 'undefined' ? self : this, function () {
  function createBatcher(opts, onFlush) {
    const o = Object.assign({ delay: 300, maxWait: 2000, overflow: 2000, setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms), clearTimeout: id => globalThis.clearTimeout(id) }, opts || {});
    if (typeof o.now !== 'function') throw new Error('createBatcher needs a clock: { now }.');
    let items = new Set(), events = 0, first = 0, timer = null;
    function run() {
      o.clearTimeout(timer); timer = null;
      if (!events) return;
      const batch = { items, events, overflow: events > o.overflow };
      items = new Set(); events = 0; first = 0;
      onFlush(batch);
    }
    function add(item) {
      const now = o.now();
      if (!events) first = now;
      events++;
      if (items.size < o.overflow + 1) items.add(item);          // the set never needs to be bigger than the overflow limit
      if (timer) o.clearTimeout(timer);
      const wait = Math.max(0, Math.min(o.delay, first + o.maxWait - now));
      timer = o.setTimeout(run, wait);
    }
    return { add, addMany: list => list.forEach(add), flushNow: run, cancel() { if (timer) o.clearTimeout(timer); timer = null; items = new Set(); events = 0; first = 0; }, get pending() { return events; } };
  }
  return { createBatcher };
});
