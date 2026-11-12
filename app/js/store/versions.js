// Versions of a sequence, as pure rules (Wave 1 spec 01): when an edit is destructive enough to deserve an automatic snapshot of what it is
// about to change, how snapshots are named and thinned, and what a stored version looks like to the page.
//
//   isDestructive(before, after, opts) -> { destructive, reasons[] }   reasons: 'removes N bases', 'replaces N bases', 'removes a feature', ...
//   snapshotId(iso, sha256) -> name        sortable by time, safe on every system: 20261112T093200123Z-<12 hex>
//   parseSnapshotId(id) -> { iso, sha12 } | null
//   planPrune(entries, nowMs, opts) -> [id] the automatic snapshots to remove: older than `days` beyond the newest `keepNewest`, and the oldest
//                                          beyond `max`; the newest `keepNewest` are never removed
//   summarise(doc) -> { length, features, name }   what the version list shows without opening the version
// A version is written as GenBank by the page (core/formats.js) and read back with the same reader; nothing here touches a disk or a clock.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).versions = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const DEFAULTS = { minBases: 50, fraction: 0.1, keepNewest: 5, max: 40, days: 30 };

  // An edit is destructive when what it takes away would be tiresome to type or draw again: a long stretch of bases, a tenth of the
  // sequence, or any annotation or primer that is gone afterwards. Adding things, and small edits, never trigger a snapshot.
  function isDestructive(before, after, opts) {
    const o = Object.assign({}, DEFAULTS, opts);
    const reasons = [];
    const sa = before.seq || '', sb = after.seq || '';
    if (sa !== sb) {
      const max = Math.min(sa.length, sb.length);
      let p = 0; while (p < max && sa.charCodeAt(p) === sb.charCodeAt(p)) p++;
      let s = 0; while (s < max - p && sa.charCodeAt(sa.length - 1 - s) === sb.charCodeAt(sb.length - 1 - s)) s++;
      const removed = sa.length - p - s, added = sb.length - p - s;
      const big = removed >= o.minBases || (sa.length > 0 && removed / sa.length >= o.fraction && removed >= 10);
      if (big) reasons.push(added > 0 ? 'replaces ' + removed + ' bases' : 'removes ' + removed + ' bases');
    }
    const key = f => (f.type || '') + '|' + (f.name || '');
    const left = new Map();
    for (const f of after.features || []) left.set(key(f), (left.get(key(f)) || 0) + 1);
    let lost = 0;
    for (const f of before.features || []) { const n = left.get(key(f)) || 0; if (n > 0) left.set(key(f), n - 1); else lost++; }
    if (lost) reasons.push(lost === 1 ? 'removes a feature' : 'removes ' + lost + ' features');
    const pa = new Set((after.primers || []).map(p => p.name));
    const lostPrimers = (before.primers || []).filter(p => !pa.has(p.name)).length;
    if (lostPrimers) reasons.push(lostPrimers === 1 ? 'removes a primer' : 'removes ' + lostPrimers + ' primers');
    return { destructive: reasons.length > 0, reasons };
  }

  const pad = (n, w) => String(n).padStart(w, '0');
  function snapshotId(iso, sha256) {
    const d = new Date(iso);
    if (isNaN(d.getTime()) || !/^[0-9a-f]{12,}$/.test(String(sha256))) throw new Error('A snapshot needs a time and a content hash.');
    return d.getUTCFullYear() + pad(d.getUTCMonth() + 1, 2) + pad(d.getUTCDate(), 2) + 'T' + pad(d.getUTCHours(), 2) + pad(d.getUTCMinutes(), 2) + pad(d.getUTCSeconds(), 2) + pad(d.getUTCMilliseconds(), 3) + 'Z-' + String(sha256).slice(0, 12);
  }
  function parseSnapshotId(id) {
    const m = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(\d{3})Z-([0-9a-f]{12})$/.exec(String(id));
    if (!m) return null;
    return { iso: m[1] + '-' + m[2] + '-' + m[3] + 'T' + m[4] + ':' + m[5] + ':' + m[6] + '.' + m[7] + 'Z', sha12: m[8] };
  }

  // entries: [{ id }] with ids from snapshotId. Returns the ids to delete.
  function planPrune(entries, nowMs, opts) {
    const o = Object.assign({}, DEFAULTS, opts);
    const sorted = entries.map(e => ({ id: e.id, t: (parseSnapshotId(e.id) ? Date.parse(parseSnapshotId(e.id).iso) : null) })).filter(e => e.t !== null).sort((a, b) => b.t - a.t);
    const out = [];
    sorted.forEach((e, i) => {
      if (i < o.keepNewest) return;
      if (i >= o.max || nowMs - e.t > o.days * 86400000) out.push(e.id);
    });
    return out;
  }

  const summarise = doc => ({ length: (doc.seq || '').length, features: (doc.features || []).length, name: doc.name || '' });

  return { DEFAULTS, isDestructive, snapshotId, parseSnapshotId, planPrune, summarise };
});
