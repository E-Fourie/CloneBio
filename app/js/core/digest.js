// @ts-check
// Virtual restriction digests: which fragments an enzyme mix makes from a sequence, with what ends,
// and which cut sites deserve a second look because of methylation.
//
//   const r = CloneBio.digest.digest(doc, ['EcoRI', 'HindIII'], { partial: false });
//   r.fragments   [{ from, to, length, leftEnzyme, rightEnzyme, leftEnd, rightEnd }] in order along the sequence
//   r.cuts        every cut: { pos, enzyme, site, flags }
//   r.perEnzyme   [{ name, sites }]
//   r.unknown     names that are not in the enzyme list
//   r.notes       things to tell the user
//
// A fragment's length is counted along the top strand between cuts, the way sizes are read from a gel.
// `from` and `to` are boundaries as in dna.js; a fragment over the origin of a circular sequence has from > to.
(/** @param {{ CloneBio?: any, CloneBioData?: any }} root @param {Function} factory */ function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const enz = (typeof module === 'object' && module.exports) ? require('./enzymes.js') : root.CloneBio.enzymes;
  const meth = (typeof module === 'object' && module.exports) ? require('./methylation.js') : root.CloneBio.methylation;
  const api = factory(dna, enz, meth);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).digest = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, meth) {
  const MAX_PARTIAL_CUTS = 14;

  // Positions where `motif` (an IUPAC pattern) starts in seq, counting across the origin when circular.
  function motifStarts(seq, circular, motif) {
    const n = seq.length, L = motif.length, out = [];
    const last = circular ? n : n - L + 1;
    for (let i = 0; i < last; i++) {
      let ok = true;
      for (let k = 0; k < L; k++) if (!dna.matchesCode(seq[(i + k) % n], motif[k])) { ok = false; break; }
      if (ok) out.push(i);
    }
    return out;
  }

  // Does recognition site [from, to) overlap any motif start in `starts` (each motif being `len` long)?
  function overlaps(site, starts, len, n) {
    const a = site.from, b = site.to > site.from ? site.to : site.to + n;   // end as a count past `a`
    for (const s of starts) {
      for (const shift of [0, n]) {
        const x = s + shift;
        if (x < b && x + len > a) return true;
        if (x - n < b && x - n + len > a) return true;
      }
    }
    return false;
  }

  // Describes a sticky or blunt end made at `site`.
  function endOf(seq, site, enzyme) {
    const o = enz.overhangOf(enzyme);
    if (o === 0) return { kind: 'blunt', nt: 0, bases: '' };
    return { kind: o > 0 ? "5'" : "3'", nt: Math.abs(o), bases: enz.overhangSequence(seq, site) };
  }

  function digest(doc, names, opts) {
    // dam / dcm: whose methylation to assume (a dam+ dcm+ strain by default); skipBlocked: leave blocked sites uncut
    const o = Object.assign({ partial: false, dam: true, dcm: true, skipBlocked: false }, opts || {});
    const seq = doc.seq, n = seq.length, circular = !!doc.circular;
    /** @type {any[]} */ const perEnzyme = [];
    const unknown = [], notes = [], cuts = [];
    const marks = meth.methylated(seq, circular);
    const seen = new Set();
    for (const name of names) {
      if (seen.has(name)) continue;
      seen.add(name);
      const e = enz.byName[name];
      if (!e) { unknown.push(name); continue; }
      const sites = enz.findSites(seq, circular, e);
      perEnzyme.push({ name, sites: sites.length, site: e.site, modDependent: enz.isModDependent(name) });
      if (enz.isModDependent(name)) notes.push(name + ' cuts only methylated DNA, so it may not cut DNA that is not methylated (for example a PCR product).');
      let skipped = 0;
      for (const s of sites) {
        const flags = meth.blocked(seq, circular, s, name, o, marks);
        if (flags.length && o.skipBlocked) { skipped++; continue; }
        cuts.push({ pos: s.cutTop, enzyme: name, site: s, flags });
      }
      if (skipped) { perEnzyme[perEnzyme.length - 1].blocked = skipped; notes.push(name + ' is blocked by Dam/Dcm methylation at ' + skipped + ' site' + (skipped === 1 ? '' : 's') + ', which are left uncut here. Switch this off in Settings to cut them (for example for DNA from a dam- / dcm- strain or a PCR product).'); }
    }
    if (cuts.some(c => c.flags.length)) notes.push('Sites marked with Dam or Dcm are blocked by that methylation in DNA from a dam+ / dcm+ strain, but are cut here. Check the supplier\'s notes.');

    // One cut per position along the top strand; two enzymes cutting in the same place count once.
    cuts.sort((a, b) => a.pos - b.pos || a.enzyme.localeCompare(b.enzyme));
    const points = [];
    for (const c of cuts) {
      const prev = points[points.length - 1];
      if (prev && prev.pos === c.pos) { prev.enzymes.push(c.enzyme); prev.flags = [...new Set(prev.flags.concat(c.flags))]; } else points.push({ pos: c.pos, enzymes: [c.enzyme], site: c.site, flags: c.flags.slice() });
    }
    const label = p => p.enzymes.join(' / ');
    const endAt = p => endOf(seq, p.site, enz.byName[p.enzymes[0]]);
    const frag = (a, b, left, right) => ({
      from: a, to: b, length: b > a ? b - a : n - a + b,
      leftEnzyme: left ? label(left) : null, rightEnzyme: right ? label(right) : null,
      leftEnd: left ? endAt(left) : null, rightEnd: right ? endAt(right) : null
    });

    let partial = o.partial;
    if (partial && points.length > MAX_PARTIAL_CUTS) {
      notes.push('A partial digest with more than ' + MAX_PARTIAL_CUTS + ' cuts has too many possible fragments to list; showing the complete digest instead.');
      partial = false;
    }
    const first = points[0], last = points[points.length - 1];
    let fragments = [];
    if (points.length === 0) {
      fragments = [{ from: 0, to: n, length: n, leftEnzyme: null, rightEnzyme: null, leftEnd: null, rightEnd: null, uncut: true }];
    } else if (!partial) {
      for (let i = 0; i + 1 < points.length; i++) fragments.push(frag(points[i].pos, points[i + 1].pos, points[i], points[i + 1]));
      if (circular) {
        // one cut makes a single linear piece as long as the whole circle
        fragments.push(Object.assign(frag(last.pos, first.pos, last, first), points.length === 1 ? { length: n } : {}));
      } else {
        if (first.pos > 0) fragments.unshift(frag(0, first.pos, null, first));
        if (last.pos < n) fragments.push(frag(last.pos, n, last, null));
      }
    } else if (circular) {
      // every arc between two different cuts, and the whole circle opened at any one cut
      for (let i = 0; i < points.length; i++) for (let j = 0; j < points.length; j++) if (i !== j) fragments.push(frag(points[i].pos, points[j].pos, points[i], points[j]));
      fragments.push(Object.assign(frag(first.pos, first.pos, first, first), { length: n, linearised: true }));
    } else {
      // every piece between two cuts or the molecule's own ends, except the whole uncut molecule
      const ends = /** @type {any[]} */ ([{ pos: 0, end: true }]).concat(points, [{ pos: n, end: true }]);
      for (let i = 0; i < ends.length; i++) for (let j = i + 1; j < ends.length; j++) {
        if (i === 0 && j === ends.length - 1) continue;
        const a = ends[i], b = ends[j];
        if (b.pos <= a.pos) continue;
        fragments.push(frag(a.pos, b.pos, a.end ? null : a, b.end ? null : b));
      }
    }
    if (partial) notes.push('Partial digest: every piece that can form if some of the sites are left uncut.');
    fragments.forEach((f, i) => { f.id = i + 1; });
    return { fragments, cuts: points, perEnzyme, unknown, notes, circular, partial };
  }

  return { digest, motifStarts, MAX_PARTIAL_CUTS };
});
