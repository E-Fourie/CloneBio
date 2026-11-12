// The optional folder index: one line per sequence file with what a header-only read found, so a folder is listed with names and lengths
// without opening every file again. It can always be thrown away and rebuilt. Pure: text in, text out.
//
//   first line  {"kind":"index","schema":1,"device":"<8 characters>","built":"<time>"}
//   next lines  {"rel":"plasmids/pUC19.gb","size":4210,"mtimeMs":1731230000123.5,"fp":"…","format":"genbank","name":"pUC19","len":2686,"mol":"DNA","circ":true,"id":"…","def":"…"}
//
// A line is used only if the file still has the same size and modification time. A missing, damaged, newer or other-device file is
// ignored and the index is rebuilt.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).indexcache = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const SCHEMA = 1;

  function serialise(entries, meta) {
    const lines = [JSON.stringify({ kind: 'index', schema: SCHEMA, device: meta.device, built: meta.built })];
    for (const e of entries) lines.push(JSON.stringify(e));
    return lines.join('\n') + '\n';
  }

  // -> Map(rel -> entry), or null when the text is not a usable index for this device
  function parse(text, device) {
    if (typeof text !== 'string' || !text) return null;
    const lines = text.split('\n');
    let head;
    try { head = JSON.parse(lines[0]); } catch (_) { return null; }
    if (!head || head.kind !== 'index' || head.schema !== SCHEMA || head.device !== device) return null;
    const out = new Map();
    for (let i = 1; i < lines.length; i++) {
      if (!lines[i]) continue;
      try {
        const e = JSON.parse(lines[i]);
        if (e && typeof e.rel === 'string' && Number.isFinite(e.size) && Number.isFinite(e.mtimeMs)) out.set(e.rel, e);
      } catch (_) { /* a damaged line is read again from its file */ }
    }
    return out;
  }

  const isCurrent = (entry, stat) => !!entry && entry.size === stat.size && entry.mtimeMs === stat.mtimeMs;

  return { serialise, parse, isCurrent, SCHEMA };
});
