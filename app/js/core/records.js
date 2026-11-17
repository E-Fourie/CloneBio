// @ts-check
// Files with many records, and windows onto long sequences (Wave 2 slice A, S14).
//
//   const Rc = CloneBio.records;
//   Rc.scan(text)                       -> { format, records: [{ index, name, length, start, end }], truncated }   one pass, no parsing of features
//   Rc.read(text, entry, fileName)      -> doc    parses only that record (its slice of the text)
//   Rc.windowOf(doc, from, to)          -> doc    the bases from..to (0-based, half open) with the features that touch them, cut to the window
//   Rc.windowList(length, size)         -> [{ from, to }]   consecutive windows that cover a sequence
//
// scan reads GenBank (LOCUS), EMBL (ID) and FASTA (>) files by their record-start lines. `start` and `end` are offsets into the text; `length`
// is the number of bases the record says it has (GenBank, EMBL) or that its lines hold (FASTA). Opening one record never parses another.
// A window is a new document: its name says where it came from, its features are cut at the window edges (a cut end is marked in a
// qualifier so that nothing reads it as a whole feature), and `meta.window` records the source name, offsets and full length.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('formats'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).records = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ formats) {
  const MAX_RECORDS = 1000000;

  function scan(/** @type {string} */ text) {
    const t = String(text);
    const len = t.length;
    const first = t.slice(0, 5000);
    const format = /^\s*LOCUS\b/m.test(first) ? 'genbank' : /^ID {3}\S/m.test(first) ? 'embl' : /^\s*>/.test(first) ? 'fasta' : null;
    if (!format) return { format: null, records: [], truncated: false };
    /** @type {any[]} */ const records = [];
    let truncated = false, p = 0, cur = null, fastaLen = 0;
    const close = (/** @type {number} */ at) => { if (cur) { cur.end = at; if (format === 'fasta') cur.length = fastaLen; records.push(cur); cur = null; } };
    while (p < len) {
      let q = t.indexOf('\n', p);
      if (q < 0) q = len;
      const line = t.slice(p, Math.min(q, p + 300));
      if (format === 'genbank' && line.startsWith('LOCUS')) {
        close(p);
        if (records.length >= MAX_RECORDS) { truncated = true; cur = null; break; }
        const f = line.trim().split(/\s+/);
        const n = Number(f[2]);
        cur = { index: records.length, name: f[1] || 'Untitled', length: Number.isFinite(n) ? n : 0, start: p, end: len };
      } else if (format === 'embl' && line.startsWith('ID   ')) {
        close(p);
        if (records.length >= MAX_RECORDS) { truncated = true; cur = null; break; }
        const f = line.slice(5).split(';').map(x => x.trim());
        const m = /(\d+) (BP|AA)\b/i.exec(line);
        cur = { index: records.length, name: f[0] || 'Untitled', length: m ? Number(m[1]) : 0, start: p, end: len };
      } else if (format === 'fasta' && line[0] === '>') {
        close(p);
        if (records.length >= MAX_RECORDS) { truncated = true; cur = null; break; }
        fastaLen = 0;
        cur = { index: records.length, name: line.slice(1).trim().split(/\s+/)[0] || 'Untitled', length: 0, start: p, end: len };
      } else if (format === 'fasta' && cur && line[0] !== ';') {
        for (let i = p; i < q; i++) { const c = t.charCodeAt(i); if (c > 32) fastaLen++; }
      }
      p = q + 1;
    }
    close(len);
    return { format, records, truncated };
  }

  function read(/** @type {string} */ text, /** @type {any} */ entry, /** @type {string} */ fileName) {
    const slice = String(text).slice(entry.start, entry.end);
    const r = formats.parse(fileName || 'record.gb', new TextEncoder().encode(slice));
    if (!r.docs.length) throw new Error('That record could not be read.');
    return r.docs[0];
  }

  function windowOf(/** @type {any} */ doc, /** @type {number} */ from, /** @type {number} */ to) {
    const n = doc.seq.length;
    if (!Number.isInteger(from) || !Number.isInteger(to) || from < 0 || to > n || from >= to) throw new Error('The window must lie inside the sequence (0 to ' + n + ') and hold at least one base.');
    const feats = [];
    for (const f of doc.features || []) {
      const parts = [];
      let cutLeft = false, cutRight = false;
      for (const l of f.locations || []) {
        // a part over the origin is two pieces for this purpose
        const pieces = l.from > l.to ? [{ from: l.from, to: n }, { from: 0, to: l.to }] : [{ from: l.from, to: l.to }];
        for (const pc of pieces) {
          const a = Math.max(pc.from, from), b = Math.min(pc.to, to);
          if (a >= b && !(pc.from === pc.to && pc.from >= from && pc.from <= to)) continue;
          if (pc.from < from) cutLeft = true;
          if (pc.to > to) cutRight = true;
          parts.push(Object.assign({}, l, { from: Math.max(pc.from, from) - from, to: Math.min(pc.to, to) - from, strand: l.strand }));
        }
      }
      if (!parts.length) continue;
      const q = Object.assign({}, f.qualifiers || {});
      if (cutLeft || cutRight) q.note = (q.note || []).concat(['Cut by a window onto ' + (doc.name || 'the sequence') + ' (' + (from + 1) + '..' + to + ')' + (cutLeft ? ': starts before the window' : '') + (cutRight ? (cutLeft ? ' and' : ':') + ' ends after it' : '')]);
      const fixed = parts.map((/** @type {any} */ p) => { const c = Object.assign({}, p); delete c.openFrom; delete c.openTo; return c; });
      if (cutLeft) { const i = f.strand === -1 ? fixed.length - 1 : 0; fixed[i].openFrom = true; }
      if (cutRight) { const i = f.strand === -1 ? 0 : fixed.length - 1; fixed[i].openTo = true; }
      const nf = Object.assign({}, f, { locations: fixed, qualifiers: q });
      delete nf.remote;
      feats.push(nf);
    }
    const primers = (doc.primers || []).filter((/** @type {any} */ p) => p.from != null && p.to != null && p.from >= from && p.to <= to).map((/** @type {any} */ p) => Object.assign({}, p, { from: p.from - from, to: p.to - from }));
    const meta = Object.assign({}, doc.meta || {}, { window: { source: doc.name || '', from, to, length: n } });
    return { name: (doc.name || 'Untitled') + ' [' + (from + 1) + '..' + to + ']', molecule: doc.molecule, seq: doc.seq.slice(from, to), circular: false, features: feats, primers, meta };
  }

  function windowList(/** @type {number} */ length, /** @type {number} */ size) {
    if (!(size > 0) || !Number.isInteger(size)) throw new Error('A window size is a whole number of bases above zero.');
    const out = [];
    for (let a = 0; a < length; a += size) out.push({ from: a, to: Math.min(length, a + size) });
    return out;
  }

  return { scan, read, windowOf, windowList, MAX_RECORDS };
});
