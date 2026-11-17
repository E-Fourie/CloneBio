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
  const docid = (typeof module === 'object' && module.exports) ? require('./docid.js') : root.CloneBio.docid;
  const api = factory(docid);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).inventory = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ docid) {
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
  return I;
});
