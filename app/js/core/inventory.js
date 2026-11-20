// @ts-check
// An inventory over the person's own sequence files (Wave 2 slice C, L5): what each file holds and where its tube is kept. Pure functions.
//
//   const I = CloneBio.inventory;
//   I.entry(doc, { file, rel })          -> { file, name, length, molecule, topology, identifier, location, featureTypes: { CDS: 2 }, featureNames: [], notes }
//   I.filter(entries, { text, feature, location })   -> a new list
//   I.toCsv(entries)                     -> CSV with every field quoted and spreadsheet formulas neutralised
//
// There is no database: the entries are made from files that were just read, and the only thing kept is what the files already carry. A location (for
// example "Freezer 2, box 4, B3") is the qualifier /clonebio_location on the source feature (kept in the record's source, meta.source), set with the ordinary feature editor, so it stays in the file
// and travels with it. A person's own words in a note or a name never run as a formula in a spreadsheet: a leading =, +, - or @ is neutralised in the CSV.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const node = typeof module === 'object' && module.exports;
  const docid = node ? require('./docid.js') : root.CloneBio.docid;
  const api = factory(docid, node ? require('./qr.js') : root.CloneBio.qr);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).inventory = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ docid, /** @type {any} */ qr) {
  'use strict';
  /** @type {any} */
  const I = {};
  I.LOCATION_KEY = 'clonebio_location';
  const first = (/** @type {any} */ q, /** @type {string} */ k) => { const v = q && q[k]; return Array.isArray(v) ? (v.length ? String(v[0]) : '') : v === undefined || v === null ? '' : String(v); };

  /** @param {any} doc @param {any} [meta] @returns {any} */
  I.entry = function (doc, meta) {
    if (!doc || typeof doc.seq !== 'string') throw Object.assign(new Error('An inventory entry is made from a document.'), { code: 'NOT_A_DOCUMENT' });
    const feats = doc.features || [], srcFeature = feats.find((/** @type {any} */ f) => f.type === 'source'), srcQ = (doc.meta && doc.meta.source && doc.meta.source.qualifiers) || (srcFeature && srcFeature.qualifiers) || {}, types = /** @type {any} */ ({}), names = /** @type {string[]} */ ([]);
    for (const f of feats) {
      if (f.type === 'source') continue;
      types[f.type] = (types[f.type] || 0) + 1;
      const n = f.name || first(f.qualifiers, 'label') || first(f.qualifiers, 'gene') || first(f.qualifiers, 'product');
      if (n && !names.includes(n)) names.push(n);
    }
    let identifier = '';
    try { const id = docid.read(doc); identifier = (id && id.id) || ''; } catch (_) { identifier = ''; }
    const m = doc.meta || {}, notes = [m.definition && m.definition !== '.' ? m.definition : '', m.comment || ''].filter(Boolean).join(' | ');
    return { file: (meta && (meta.rel || meta.file)) || '', name: doc.name || '', length: doc.seq.length, molecule: doc.molecule === 'protein' ? 'protein' : 'DNA', topology: doc.molecule === 'protein' ? '' : doc.circular ? 'circular' : 'linear',
      identifier, location: first(srcQ, I.LOCATION_KEY), featureTypes: types, featureNames: names, notes };
  };

  /** @param {any[]} entries @param {{ text?: string, feature?: string, location?: string }} [q] @returns {any[]} */
  I.filter = function (entries, q) {
    q = q || {};
    const t = String(q.text || '').trim().toLowerCase(), f = String(q.feature || '').trim().toLowerCase(), l = String(q.location || '').trim().toLowerCase();
    return (entries || []).filter(e => {
      if (t && ![e.name, e.file, e.notes, e.location, e.identifier, e.featureNames.join(' ')].some((/** @type {string} */ s) => String(s || '').toLowerCase().includes(t))) return false;
      if (f && !(Object.keys(e.featureTypes).some(k => k.toLowerCase() === f) || e.featureNames.some((/** @type {string} */ n) => n.toLowerCase().includes(f)))) return false;
      if (l && !String(e.location || '').toLowerCase().includes(l)) return false;
      return true;
    });
  };

  const cell = (/** @type {any} */ v) => { let t = v === null || v === undefined ? '' : String(v); if (/^[=+\-@\t\r]/.test(t) && !/^-?\d+(\.\d+)?$/.test(t)) t = "'" + t; return '"' + t.replace(/"/g, '""') + '"'; };
  I.CSV_COLUMNS = ['file', 'name', 'length', 'molecule', 'topology', 'identifier', 'location', 'features', 'feature_names', 'notes'];
  I.toCsv = function (/** @type {any[]} */ entries) {
    const rows = [I.CSV_COLUMNS.map(cell).join(',')];
    for (const e of entries || []) rows.push([e.file, e.name, e.length, e.molecule, e.topology, e.identifier, e.location, Object.keys(e.featureTypes).sort().map(k => k + ' x' + e.featureTypes[k]).join('; '), e.featureNames.join('; '), e.notes].map(cell).join(','));
    return rows.join('\n') + '\n';
  };

  // ── labels for tubes: a code that holds the sequence's identifier (its name when it has none), with the name and place in words ──
  // What the code says: the identifier the file carries, else the name. It is read with a phone or a scanner and looked up here; nothing else is in it.
  /** @param {any} e @returns {string} */
  I.labelPayload = e => String((e && e.identifier) || (e && e.name) || '');
  const xml = (/** @type {string} */ s) => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c] || c));
  const clip = (/** @type {string} */ s, /** @type {number} */ n) => { const a = Array.from(String(s)); return a.length > n ? a.slice(0, n - 1).join('') + '\u2026' : a.join(''); };
  /**
   * A sheet of labels as one SVG, in millimetres: `columns` labels across, each `w` by `h`, a code on the left (error correction level Q, so a smudge
   * or a scratch in the freezer does not stop it reading) and up to three lines of words on the right. Entries with nothing to put in a code are left out.
   * @param {any[]} entries @param {{ columns?: number, w?: number, h?: number, ecc?: string }} [o] @returns {{ svg: string, count: number, skipped: number }}
   */
  I.toLabelSheet = function (entries, o) {
    const opt = o || {}, cols = Math.max(1, opt.columns || 4), w = opt.w || 40, h = opt.h || 25, ecc = opt.ecc || 'Q';
    const items = [];
    let skipped = 0;
    for (const e of entries || []) { const payload = I.labelPayload(e); if (!payload) { skipped++; continue; } try { items.push({ e, sym: qr.encode(payload, { ecc }) }); } catch (_) { skipped++; } }
    const rows = Math.max(1, Math.ceil(items.length / cols)), width = cols * w, height = rows * h, pad = 1.5, box = h - 2 * pad;
    const parts = [];
    items.forEach((it, i) => {
      const x = (i % cols) * w, y = Math.floor(i / cols) * h, n = it.sym.size + 8, s = box / n;
      const lines = [clip(it.e.name || it.e.file || '', 20), clip(it.e.location || '', 24), it.e.identifier ? clip(it.e.identifier.slice(0, 8), 8) : ''].filter(Boolean);
      parts.push('<g transform="translate(' + x + ' ' + y + ')"><rect x="0.1" y="0.1" width="' + (w - 0.2) + '" height="' + (h - 0.2) + '" fill="#fff" stroke="#999" stroke-width="0.15"/>' +
        '<g transform="translate(' + pad + ' ' + pad + ') scale(' + s.toFixed(5) + ')"><rect width="' + n + '" height="' + n + '" fill="#fff"/><path d="' + qr.svgPath(it.sym, 4) + '" fill="#000"/></g>' +
        lines.map((t, k) => '<text x="' + (pad + box + 1.5) + '" y="' + (6 + k * 4.5) + '" font-family="sans-serif" font-size="' + (k === 0 ? 3.4 : 2.8) + '"' + (k === 0 ? ' font-weight="bold"' : '') + ' fill="#000">' + xml(t) + '</text>').join('') + '</g>');
    });
    return { svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ' + width + ' ' + height + '" width="' + width + 'mm" height="' + height + 'mm">' + parts.join('') + '</svg>', count: items.length, skipped };
  };
  return I;
});
