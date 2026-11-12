// A sequence's identity as the files carry it: /clonebio_id (and /clonebio_parent, the sequence it was copied from) on the source feature
// of GenBank, EMBL and DDBJ files, and a comment line plus an attribute in GFF3. Pure: documents in, documents out.
//
//   read(doc)  -> { id, parent, unreadable }   the identifier (lower case) or null; `unreadable` when the file has an identifier that is not one
//   stamp(doc, { id, parent, history })        a copy of the document that carries the identifier (and parent) and any new history lines;
//                                              the live document is never changed. A source feature is made when there is none.
//   carriedBy(formatId)                        does this file format keep an identifier? (FASTA and plain text do not: they stay plain)
//   same(a, b)                                 two identifiers are the same sequence (compared in lower case)
(function (root, factory) {
  const ids = (typeof module === 'object' && module.exports) ? require('./ids.js') : root.CloneBio.ids;
  const api = factory(ids);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).docid = api;
})(typeof self !== 'undefined' ? self : this, function (ids) {
  const ID_KEY = 'clonebio_id', PARENT_KEY = 'clonebio_parent';
  const CARRIERS = new Set(['gbk', 'gp', 'embl', 'ddbj', 'gff3']);

  const first = v => (Array.isArray(v) && v.length ? String(v[0]) : null);
  function read(doc) {
    const q = doc && doc.meta && doc.meta.source && doc.meta.source.qualifiers;
    if (!q) return { id: null, parent: null, unreadable: false };
    const rawId = first(q[ID_KEY]), rawParent = first(q[PARENT_KEY]);
    const id = rawId == null ? null : ids.normalise(rawId);
    return { id, parent: rawParent == null ? null : ids.normalise(rawParent), unreadable: rawId != null && id == null };
  }

  function stamp(doc, o) {
    const opts = o || {};
    const meta = Object.assign({}, doc.meta);
    const src = meta.source ? Object.assign({}, meta.source) : {};
    const qualifiers = Object.assign({}, src.qualifiers);
    if (opts.id) qualifiers[ID_KEY] = [opts.id];
    if (opts.parent) qualifiers[PARENT_KEY] = [opts.parent];
    src.qualifiers = qualifiers;
    meta.source = src;
    if (opts.history && opts.history.length) meta.history = (meta.history || []).concat(opts.history);
    return Object.assign({}, doc, { meta });
  }

  const carriedBy = formatId => CARRIERS.has(formatId);
  const same = (a, b) => !!a && !!b && String(a).toLowerCase() === String(b).toLowerCase();

  return { ID_KEY, PARENT_KEY, read, stamp, carriedBy, same };
});
