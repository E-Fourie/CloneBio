// Stable summaries of what the readers and digester produce, for the golden expected files. Only fields that carry meaning are kept, in sorted order,
// so adding a field to a document (not a behaviour change) does not make every expected file change.
'use strict';
const crypto = require('node:crypto');
const fmt = require('../../app/js/core/formats.js');
const digestLib = require('../../app/js/core/digest.js');

const sha = s => crypto.createHash('sha256').update(s).digest('hex');
const sortedObj = o => Object.fromEntries(Object.keys(o).sort().map(k => [k, o[k]]));

function featureSummary(f) {
  return {
    type: f.type,
    strand: f.strand,
    locations: (f.locations || []).map(l => [l.from, l.to, l.strand]),
    qualifiers: sortedObj(f.qualifiers || {}),
  };
}
function docSummary(d) {
  return { name: d.name, molecule: d.molecule, circular: !!d.circular, length: d.seq.length, seqSha256: sha(d.seq), features: d.features.map(featureSummary) };
}

// the readers' result for a file's bytes: format, one summary per record, or the message of the error
function parseSummary(fileName, bytes) {
  try {
    const r = fmt.parse(fileName, new Uint8Array(bytes));
    return { format: r.format, records: r.docs.map(docSummary) };
  } catch (e) {
    return { error: String(e && e.message) };
  }
}

function digestSummary(fileName, bytes, names, opts) {
  const doc = fmt.parse(fileName, new Uint8Array(bytes)).docs[0];
  const r = digestLib.digest(doc, names, opts);
  return { enzymes: names, cuts: r.cuts.map(c => c.pos), fragments: r.fragments.map(f => f.length), notes: r.notes, unknown: r.unknown };
}

module.exports = { sha, docSummary, parseSummary, digestSummary, featureSummary };
