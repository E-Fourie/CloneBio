// @ts-check
// What a sequence change does to a coding feature (Wave 2 slice A, S13).
//
//   const V = CloneBio.variant;
//   V.effect(doc, feature, { pos, ref, alt }, { table })
//     -> { consequence, so, region, cdsPos, aaPos, refCodon, altCodon, refAa, altAa, hgvs, refMatches, notes[], protein, newProtein }
//   V.effectsOnDoc(doc, variant, opts)  -> [{ feature, effect }]      one per CDS feature the change touches
//   V.fromVcf(records, chrom)           -> { variants: [{ pos, ref, alt, id, source }], skipped: [{ record, why }] }   VCF -> 0-based changes
//
// A change is { pos, ref, alt } with pos 0-based on the record, ref the bases there now and alt the bases that replace them (either may be
// empty for a pure insertion or deletion; a VCF-style anchor base is trimmed first). The coding sequence is read through gencode.js
// (joins, strands, codon_start, transl_table), the change is made on the coding sequence, and the old and new proteins are compared.
//
// Consequence names (the Sequence Ontology terms; each identifier below was compared with the `so-simple.obo` release dated 2026-08-07 of the
// Sequence Ontology project on 2026-11-18, term id against term name, and all nine match; `SO_STATUS` says so):
//   synonymous_variant, missense_variant, stop_gained, stop_lost, start_lost, frameshift_variant, inframe_insertion, inframe_deletion,
//   inframe_indel (a replacement of a different length that keeps the frame).
// Order of precedence for one change: start_lost, frameshift_variant, stop_gained, stop_lost, then the others. Where a change cannot be
// classified from one exon (it touches or spans a join, or lies partly outside the feature) `consequence` says so ('spans_junction',
// 'intron', 'outside', 'partly_outside') and no protein change is claimed.
// Protein change text follows the HGVS recommendations for proteins (den Dunnen JT et al. 2016, Hum Mutat 37:564-569): p.Ala3Val,
// p.Trp5Ter, p.Ala3= for a silent change, p.Ala3fs for a frameshift, p.Met1? for a lost start.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('gencode'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).variant = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ dna, /** @type {any} */ G) {
  const SO = {
    synonymous_variant: 'SO:0001819', missense_variant: 'SO:0001583', stop_gained: 'SO:0001587', stop_lost: 'SO:0001578', start_lost: 'SO:0002012',
    frameshift_variant: 'SO:0001589', inframe_insertion: 'SO:0001821', inframe_deletion: 'SO:0001822', inframe_indel: 'SO:0001820'
  };
  const SO_STATUS = 'verified 2026-11-18 against so-simple.obo (data-version 2026-08-07)';

  const aa3 = (/** @type {string} */ a) => (a === '*' ? 'Ter' : dna.AA3[a] || a);

  // Removes the bases the two alleles share at the start, then at the end.
  function trim(/** @type {{pos:number, ref:string, alt:string}} */ v) {
    let { pos, ref, alt } = v;
    ref = String(ref || '').toUpperCase(); alt = String(alt || '').toUpperCase();
    let a = 0;
    while (a < ref.length && a < alt.length && ref[a] === alt[a]) a++;
    ref = ref.slice(a); alt = alt.slice(a); pos += a;
    let b = 0;
    while (b < ref.length && b < alt.length && ref[ref.length - 1 - b] === alt[alt.length - 1 - b]) b++;
    if (b) { ref = ref.slice(0, ref.length - b); alt = alt.slice(0, alt.length - b); }
    return { pos, ref, alt };
  }

  function effect(doc, f, variant, opts) {
    const o = opts || {};
    const notes = [];
    const base = { consequence: '', so: null, region: 'cds', cdsPos: null, aaPos: null, refCodon: null, altCodon: null, refAa: null, altAa: null, hgvs: null, refMatches: true, notes, protein: '', newProtein: '' };
    const v0 = { pos: variant.pos, ref: String(variant.ref || '').toUpperCase(), alt: String(variant.alt || '').toUpperCase() };
    if (!/^[ACGTN]*$/.test(v0.ref) || !/^[ACGTN]*$/.test(v0.alt)) throw new Error('A change is written with the bases A, C, G, T and N only.');
    if (!Number.isInteger(v0.pos) || v0.pos < 0 || v0.pos + v0.ref.length > doc.seq.length) throw new Error('The change lies outside the sequence.');
    const actual = doc.seq.slice(v0.pos, v0.pos + v0.ref.length).toUpperCase();
    if (v0.ref && actual !== v0.ref) { base.refMatches = false; notes.push('The bases written as "now" (' + v0.ref + ') are not the bases in the sequence at that place (' + actual + ').'); }
    const v = trim(v0);
    if (!v.ref && !v.alt) { notes.push('The change leaves the sequence as it was.'); return Object.assign(base, { consequence: 'synonymous_variant', so: SO.synonymous_variant, region: 'none' }); }

    const t = G.translateCds(doc, f, { table: o.table });
    const cds = t.cds, cs = t.codonStart;
    base.protein = t.protein;
    const parts = cds.parts;
    // which part holds the whole change
    const len = v.ref.length;
    const inPart = parts.find((/** @type {any} */ p) => (len ? v.pos >= p.from && v.pos + len <= p.to : v.pos > p.from && v.pos < p.to));
    if (!inPart) {
      const overlaps = parts.some((/** @type {any} */ p) => (len ? v.pos < p.to && v.pos + len > p.from : v.pos === p.from || v.pos === p.to));
      if (overlaps) { notes.push('The change touches the edge of a part of the feature or spans a join, so its effect on the protein is not worked out here.'); return Object.assign(base, { region: 'junction', consequence: 'spans_junction' }); }
      const lo = Math.min(...parts.map((/** @type {any} */ p) => p.from)), hi = Math.max(...parts.map((/** @type {any} */ p) => p.to));
      const between = v.pos >= lo && v.pos <= hi;
      notes.push(between ? 'The change lies between two parts of the feature (an intron).' : 'The change lies outside the feature.');
      return Object.assign(base, { region: between ? 'intron' : 'outside', consequence: between ? 'intron' : 'outside' });
    }
    // the change on the coding strand
    const minus = inPart.strand === -1;
    const at = minus ? inPart.offset + (inPart.to - (v.pos + len)) : inPart.offset + (v.pos - inPart.from);
    const refC = minus ? dna.reverseComplement(v.ref) : v.ref, altC = minus ? dna.reverseComplement(v.alt) : v.alt;
    const edited = cds.seq.slice(0, at) + altC + cds.seq.slice(at + refC.length);
    base.cdsPos = at - (cs - 1) + 1;
    if (at < cs - 1) { notes.push('The change is in the bases before codon_start, which are not translated.'); return Object.assign(base, { region: 'before_start', consequence: 'outside', cdsPos: null }); }
    const codingNew = edited.slice(cs - 1), codingOld = t.dna;
    const newProtein = G.translate(codingNew, { table: t.table });
    base.newProtein = newProtein;
    const shift = altC.length - refC.length;
    const codonIndex = Math.floor((at - (cs - 1)) / 3);
    base.aaPos = codonIndex + 1;
    const oldCodon = codingOld.slice(codonIndex * 3, codonIndex * 3 + 3), newCodon = codingNew.slice(codonIndex * 3, codonIndex * 3 + 3);
    base.refCodon = oldCodon.length === 3 ? oldCodon : null; base.altCodon = newCodon.length === 3 ? newCodon : null;
    const oldAa = t.protein[codonIndex] || null, newAa = newProtein[codonIndex] || null;
    base.refAa = oldAa; base.altAa = newAa;
    // the first residue that differs, and whether an early stop appears
    let first = 0;
    while (first < t.protein.length && first < newProtein.length && t.protein[first] === newProtein[first]) first++;
    const oldStop = t.protein.indexOf('*'), newStop = newProtein.indexOf('*');
    // an in-frame insertion or deletion moves the old stop by shift/3 codons; a stop earlier than that place is a new one
    const expectedStop = oldStop >= 0 && shift % 3 === 0 ? oldStop + shift / 3 : oldStop;
    const gainedStop = newStop >= 0 && (expectedStop < 0 || newStop < expectedStop);
    let c;
    const startTouched = codonIndex === 0 && t.startOk && !G.isStart(newCodon, t.table);
    if (startTouched) c = 'start_lost';
    else if (shift % 3 !== 0) c = 'frameshift_variant';
    else if (gainedStop) c = 'stop_gained';
    else if (shift === 0 && oldStop >= 0 && codonIndex === oldStop && newProtein[oldStop] !== '*') c = 'stop_lost';
    else if (shift === 0) c = t.protein === newProtein ? 'synonymous_variant' : 'missense_variant';
    else c = refC.length === 0 ? 'inframe_insertion' : altC.length === 0 ? 'inframe_deletion' : 'inframe_indel';
    base.consequence = c; base.so = SO[c] || null;
    const p = aa3(oldAa || '?') + (codonIndex + 1);
    if (c === 'synonymous_variant') base.hgvs = 'p.' + p + '=';
    else if (c === 'missense_variant') base.hgvs = 'p.' + p + aa3(newAa || '?');
    else if (c === 'stop_gained') base.hgvs = shift === 0 ? 'p.' + p + 'Ter' : 'p.' + aa3(t.protein[first] || '?') + (first + 1) + 'fs';
    else if (c === 'start_lost') base.hgvs = 'p.Met1?';
    else if (c === 'frameshift_variant') base.hgvs = 'p.' + aa3(t.protein[first] || '?') + (first + 1) + 'fs';
    else if (c === 'stop_lost') base.hgvs = 'p.Ter' + (codonIndex + 1) + aa3(newAa || '?') + 'ext';
    else base.hgvs = 'p.' + aa3(t.protein[first] || '?') + (first + 1) + '(in-frame change)';
    if (c === 'frameshift_variant' && newStop >= 0) notes.push('The new reading frame ends at a stop after ' + newStop + ' residues (the original protein has ' + (oldStop >= 0 ? oldStop : t.protein.length) + ').');
    if (inPart.offset && t.splitCodons.includes(codonIndex)) notes.push('This codon is split across a join in the feature.');
    return base;
  }

  function effectsOnDoc(doc, variant, opts) {
    const out = [];
    for (const f of doc.features) {
      if (f.type !== 'CDS') continue;
      const e = effect(doc, f, variant, opts);
      if (e.consequence === 'outside') continue;
      out.push({ feature: f, effect: e });
    }
    return out;
  }

  // VCF records -> changes on a record (0-based). Records on other sequences, symbolic and breakend alleles and '*' are listed in `skipped`.
  function fromVcf(records, chrom) {
    const variants = [], skipped = [];
    for (const r of records) {
      if (chrom && r.chrom !== chrom) { skipped.push({ record: r, why: 'another sequence (' + r.chrom + ')' }); continue; }
      for (const a of r.alt) {
        if (a.kind !== 'sequence') { skipped.push({ record: r, why: 'the allele ' + a.text + ' is not a base string' }); continue; }
        variants.push({ pos: r.pos - 1, ref: r.ref, alt: a.text, id: r.id.join(';') || null, source: 'vcf' });
      }
    }
    return { variants, skipped };
  }

  return { effect, effectsOnDoc, fromVcf, trim, SO, SO_STATUS };
});
