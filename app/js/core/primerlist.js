// The primers a sequence carries.
//
// A primer on a sequence is a `primer_bind` feature. Its full sequence (5′ to 3′, including any tail that does
// not pair) is kept in the feature's note as "primer ACGT…"; without one, the sequence is read off the template.
// Primers that came from a file without a binding site are kept in doc.primers and listed as unbound.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primerlist = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const PRIMER_COLOR = '#7fc7e0';
  const cleanSeq = s => String(s).toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, '');

  function noteSequence(f) {
    for (const v of (f.qualifiers && f.qualifiers.note) || []) {
      const m = /^\s*(?:primer(?: sequence)?|sequence)\s*[:=]?\s*([ACGTRYSWKMBDHVNacgtrywskmbdhvn\s]+)\s*$/i.exec(v);
      if (m) return cleanSeq(m[1]);
    }
    return null;
  }

  // Primers on a document: [{ key, name, seq, from, to, strand, featureId, bound, tail }].
  function primersOf(doc) {
    const out = [];
    for (const f of doc.features) {
      if (f.type !== 'primer_bind') continue;
      const loc = f.locations[0], strand = f.strand || loc.strand || 1;
      const site = dna.sliceRange(doc.seq, { from: Math.min(...f.locations.map(l => l.from)), to: Math.max(...f.locations.map(l => l.to)) });
      const derived = strand < 0 ? dna.reverseComplement(site) : site;
      const seq = noteSequence(f) || derived;
      out.push({ key: 'f' + f.id, name: f.name || 'primer', seq, from: loc.from, to: loc.to, strand, featureId: f.id, bound: true, tail: Math.max(0, seq.length - dna.rangeLength(loc, doc.seq.length)) });
    }
    (doc.primers || []).forEach((p, i) => {
      // a file's primers that already appear as features are not listed twice
      if (out.some(o => o.name === p.name && o.seq === p.seq)) return;
      if (p.binding && p.binding.length) return;
      out.push({ key: 'p' + i, name: p.name, seq: p.seq, from: null, to: null, strand: 0, featureId: null, bound: false, tail: 0 });
    });
    return out;
  }

  // A primer_bind feature for primer `seq` named `name` at `site` ({ from, to, strand }).
  function primerFeature(name, seq, site) {
    return {
      type: 'primer_bind', name, strand: site.strand, color: PRIMER_COLOR,
      locations: [{ from: site.from, to: site.to, strand: site.strand }],
      qualifiers: { label: [name], note: ['primer ' + cleanSeq(seq)] }
    };
  }

  return { PRIMER_COLOR, primersOf, primerFeature, noteSequence, cleanSeq };
});
