// Has a file changed on disk since CloneBio last read or wrote it? Pure: what was seen, what is there now, and a verdict.
//
//   verdict(baseline, now) -> 'same' | 'touched' | 'changed' | 'missing' | 'unknown'
//     baseline   { size, mtimeMs, sha256 } as stamped when the file was read or saved (null: nothing to compare with -> 'unknown')
//     now        { size, mtimeMs, sha256? } from the file as it is, or null when it is gone
//   'same'      size and modification time are unchanged (nothing is read)
//   'touched'   the time or size moved but the bytes are the same (a sync tool re-stamping a file): nothing to tell the person
//   'changed'   the bytes differ
//   'missing'   the file is gone
//   'unknown'   cannot say yet: the bytes are needed (`now.sha256` absent) or there is no baseline; `needsHash(baseline, now)` says which
// Events from the file system are hints and can be missed (a network share, a sleeping computer), so this runs again when the window
// regains focus and again at Save.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).diskstamp = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const sameStat = (b, n) => b.size === n.size && b.mtimeMs === n.mtimeMs;
  function needsHash(baseline, now) { return !!baseline && !!now && !sameStat(baseline, now) && !now.sha256; }
  function verdict(baseline, now) {
    if (!now) return baseline ? 'missing' : 'unknown';
    if (!baseline) return 'unknown';
    if (sameStat(baseline, now)) return 'same';
    if (!now.sha256) return 'unknown';
    return now.sha256 === baseline.sha256 ? 'touched' : 'changed';
  }
  return { verdict, needsHash };
});
