// Raw browser-storage contents in each shape the released versions really wrote (see the notes in app/js/store/legacy-keys.js), built from
// the saving code in git history: the first release (no `space`, no counter), the release with benches that remember `dirty` and a
// counter stub, and the current one. Values are the raw strings, exactly as localStorage held them.
const F = require('../../app/js/core/formats.js');

const feature = (name, from, to) => ({ type: 'CDS', name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: { label: [name] } });
// a document as the old session stored it: the plain object, JSON-able
function doc(name, seq, opts) {
  const o = opts || {};
  return JSON.parse(JSON.stringify(F.makeDoc({ name, seq, circular: !!o.circular, features: o.features || [], primers: o.primers || [], meta: o.meta || {} })));
}
const item = (name, d, extra) => Object.assign({ k: 'doc', name, path: null, dirty: false, doc: d }, extra || {});
const session = (items, extra) => JSON.stringify(Object.assign({ items, active: 0 }, extra || {}));
const spaces = list => JSON.stringify(list);

module.exports = { feature, doc, item, session, spaces, F };
