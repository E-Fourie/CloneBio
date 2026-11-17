// @ts-check
// Genetic codes and intron-aware translation (Wave 2 slice A, S18).
//
//   const G = CloneBio.gencode;
//   G.list()                          -> [{ id, name, status, ... }]  the NCBI tables 1-6, 9-16, 21-25 (status says if checked)
//   G.codonAa(codon, tableId)         -> one letter; ambiguity codes give X unless every reading agrees
//   G.translate(seq, { table, frame, toStop }) -> protein letters
//   G.isStart(codon, tableId), G.isStop(codon, tableId)
//   G.cdsSequence(doc, feature)       -> { seq, parts: [{ from, to, strand, offset, length }] }   the coding bases in reading order
//   G.cdsToGenomic(cds, offset)       -> { pos, strand }                  where base `offset` of the coding sequence sits on the record
//   G.translateCds(doc, feature, { table }) -> { protein, dna, table, codonStart, partial, stopInside, startOk, splitCodons[], notes[] }
//
// A coding feature may be a join of parts (exons). The coding sequence is the parts joined in the order the feature lists them (reading
// order, see location.js), each part read from its own strand; codon_start (1 to 3) skips that many bases at the start and transl_table
// picks the code. A codon whose three bases lie in two parts is translated like any other and listed in `splitCodons`.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const data = (typeof module === 'object' && module.exports) ? require('../data/genetic-codes.js') : root.CloneBioData.geneticCodes;
  const api = factory(load('dna'), load('location'), data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).gencode = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ dna, /** @type {any} */ loc, /** @type {any[]} */ tables) {
  const ORDER = 'TCAG';
  const index = (/** @type {string} */ c) => {
    const a = ORDER.indexOf(c[0]), b = ORDER.indexOf(c[1]), d = ORDER.indexOf(c[2]);
    return a < 0 || b < 0 || d < 0 ? -1 : a * 16 + b * 4 + d;
  };
  const byId = new Map(tables.map(t => [t.id, t]));
  const list = () => tables.map(t => ({ id: t.id, name: t.name, status: t.status, checkedOn: t.checkedOn, source: t.source }));
  const get = (/** @type {number} */ id) => { const t = byId.get(Number(id == null ? 1 : id)); if (!t) throw new Error('There is no genetic code table ' + id + ' here. Tables 1 to 6, 9 to 16 and 21 to 25 are available.'); return t; };

  const clean = (/** @type {string} */ codon) => String(codon).toUpperCase().replace(/U/g, 'T');

  function codonAa(codon, tableId) {
    const t = get(tableId), c = clean(codon);
    if (c.length !== 3) return 'X';
    const i = index(c);
    if (i >= 0) return t.aas[i];
    const opts = c.split('').map(ch => dna.IUPAC[ch]);
    if (opts.some(o => !o)) return 'X';
    let found = null;
    for (const a of opts[0]) for (const b of opts[1]) for (const d of opts[2]) {
      const aa = t.aas[index(a + b + d)];
      if (found === null) found = aa; else if (found !== aa) return 'X';
    }
    return found || 'X';
  }
  const isStop = (codon, tableId) => codonAa(codon, tableId) === '*';
  function isStart(codon, tableId) { const i = index(clean(codon)); return i >= 0 && get(tableId).starts[i] === 'M'; }

  function translate(seq, opts) {
    const o = Object.assign({ table: 1, frame: 0, toStop: false }, opts || {});
    get(o.table);
    const s = String(seq);
    let out = '';
    for (let i = o.frame; i + 3 <= s.length; i += 3) {
      const aa = codonAa(s.slice(i, i + 3), o.table);
      if (aa === '*' && o.toStop) break;
      out += aa;
    }
    return out;
  }

  // The coding bases: each physical part in reading order, from its own strand.
  function cdsSequence(doc, f) {
    const n = doc.seq.length;
    const phys = loc.physicalParts(f.locations || [], n);
    let seq = '';
    const parts = [];
    for (const p of phys) {
      const strand = p.strand === -1 || (p.strand == null && f.strand === -1) ? -1 : 1;
      const raw = doc.seq.slice(p.from, p.to);
      const piece = strand === -1 ? dna.reverseComplement(raw) : raw;
      parts.push({ from: p.from, to: p.to, strand, offset: seq.length, length: piece.length });
      seq += piece;
    }
    return { seq, parts };
  }

  // Where base `offset` (0-based, along the coding sequence) lies on the record.
  function cdsToGenomic(cds, offset) {
    for (const p of cds.parts) {
      if (offset >= p.offset && offset < p.offset + p.length) {
        const k = offset - p.offset;
        return { pos: p.strand === -1 ? p.to - 1 - k : p.from + k, strand: p.strand };
      }
    }
    return null;
  }

  const qual = (f, k) => (f.qualifiers && f.qualifiers[k] && f.qualifiers[k][0]) || null;

  function translateCds(doc, f, opts) {
    const o = opts || {};
    const tq = qual(f, 'transl_table');
    const table = o.table != null ? Number(o.table) : (tq && byId.has(Number(tq)) ? Number(tq) : 1);
    get(table);
    const notes = [];
    if (o.table == null && tq && !byId.has(Number(tq))) notes.push('The feature asks for genetic code table ' + tq + ', which is not available here; the standard code was used.');
    const cds = cdsSequence(doc, f);
    const cs = Math.min(3, Math.max(1, parseInt(qual(f, 'codon_start') || '1', 10) || 1));
    const coding = cds.seq.slice(cs - 1);
    const protein = translate(coding, { table });
    const stopInside = protein.slice(0, -1).includes('*');
    const startOk = coding.length >= 3 && isStart(coding.slice(0, 3), table);
    const splitCodons = [];
    for (const p of cds.parts.slice(1)) {
      const within = (p.offset - (cs - 1)) % 3;
      if (p.offset >= cs - 1 && within !== 0) splitCodons.push(Math.floor((p.offset - (cs - 1)) / 3));
    }
    const partial = coding.length % 3 !== 0;
    if (partial) notes.push('The coding sequence is ' + coding.length + ' bases after codon_start, not a whole number of codons; the last ' + (coding.length % 3) + ' are left out.');
    if (stopInside) notes.push('A stop codon appears before the end of the feature.');
    return { protein, dna: coding, table, codonStart: cs, partial, stopInside, startOk, splitCodons, notes, cds };
  }

  return { list, get, codonAa, isStart, isStop, translate, cdsSequence, cdsToGenomic, translateCds };
});
