// The primers a sequence carries.
//
// A primer on a sequence is a `primer_bind` feature. Its full sequence (5′ to 3′, including any tail that does
// not pair) is kept in the feature's note as "primer ACGT…"; without one, the sequence is read off the template.
// Primers that came from a file without a binding site are kept in doc.primers and listed as unbound.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const align = (typeof module === 'object' && module.exports) ? require('./primeralign.js').align : root.CloneBio.primeralign.align;
  const api = factory(dna, align);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primerlist = api;
})(typeof self !== 'undefined' ? self : this, function (dna, align) {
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
      // a primer over the origin is written as two parts (…n and 1…); put them back together
      let locs = f.locations;
      const n = doc.seq.length, tail = locs.findIndex(l => l.to === n && l.from < n), head = locs.findIndex(l => l.from === 0 && l.to > 0);
      if (locs.length === 2 && tail >= 0 && head >= 0 && tail !== head) locs = [Object.assign({}, locs[tail], { to: locs[head].to })];
      const loc = locs[0], strand = f.strand || loc.strand || 1;
      const site = locs.length === 1 ? dna.sliceRange(doc.seq, { from: loc.from, to: loc.to }) : dna.sliceRange(doc.seq, { from: Math.min(...locs.map(l => l.from)), to: Math.max(...locs.map(l => l.to)) });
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

  // The bases a primer really pairs with: its site less any 5′ part of the stretch that does not pair (that part is drawn as the tail). Clicking a
  // primer selects these and no others. Without the primer's own letters, or for a site in several parts, the whole site is returned.
  function boundRange(doc, f) {
    if (!f || f.type !== 'primer_bind' || !f.locations.length) return null;
    const l = f.locations[0], n = doc.seq.length, whole = { from: l.from, to: l.to };
    const P = f.locations.length === 1 ? noteSequence(f) : null;
    const len = l.from <= l.to ? l.to - l.from : n - l.from + l.to;
    if (!P || len < 1 || len > 600) return whole;
    const seq = doc.seq.toUpperCase(), top = l.from < l.to ? seq.slice(l.from, l.to) : seq.slice(l.from) + seq.slice(0, l.to), fwd = f.strand >= 0;
    const trim = align(P, fwd ? top : dna.reverseComplement(top)).trim || 0;
    if (!trim || trim >= len) return whole;
    const mod = x => ((x % n) + n) % n;
    return fwd ? { from: mod(l.from + trim), to: l.to } : { from: l.from, to: mod(l.to - trim - 1) + 1 };
  }

  // A primer_bind feature for primer `seq` named `name` at `site` ({ from, to, strand }).
  function primerFeature(name, seq, site) {
    return {
      type: 'primer_bind', name, strand: site.strand, color: PRIMER_COLOR,
      locations: [{ from: site.from, to: site.to, strand: site.strand }],
      qualifiers: { label: [name], note: ['primer ' + cleanSeq(seq)] }
    };
  }

  return { PRIMER_COLOR, primersOf, primerFeature, noteSequence, cleanSeq, boundRange };
});
