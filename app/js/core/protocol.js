// @ts-check
// Simple protocol cards with amounts worked out from the open construct (Wave 2 slice C, L4). Pure functions.
//
//   const P = CloneBio.protocol;
//   P.CARDS                              the cards: { id, title, inputs: [{ key, label, type, unit }], steps: ['text with {fields}'], status: 'VERIFIED' }
//   P.context(doc, inputs)               -> the values a card can use: name, bp, ng_per_pmol, and the inputs given
//   P.render(card, context)              -> { title, lines, text }   throws an Error with code MISSING_FIELD naming any field that has no value
//
// A card holds only the arithmetic and a plain reminder; times, temperatures, buffers and volumes are for the person to take from their own enzyme or kit
// sheet. Every card says so (a generic starting point). Checked 2026-11-18, see the SOURCES below: the statements the cards make agree with the makers' texts, and each
// card's status says so. A field is never given a default: a card that needs a number the person has not
// typed refuses, and says which. Mass of double-stranded DNA uses calc's average of 650 g/mol per base pair, an approximation. The number of molecules uses
// the Avogadro constant, 6.02214076e23 per mole (the exact value fixed in the SI).
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('calc'), load('digest'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).protocol = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ calc, /** @type {any} */ digest) {
  'use strict';
  /** @type {any} */
  const P = {};
  const REMINDER = 'Generic starting point: set times, temperatures and volumes from your own enzyme or kit sheet.';
  P.REMINDER = REMINDER;
  P.AVOGADRO = 6.02214076e23;
  // What each card was compared with (read in full 2026-11-18). The cards only claim: (a) the amount of double-stranded DNA is mass over 650 g/mol per base pair;
  // (b) a ligation is set up by an insert-to-vector molar ratio; (c) enzyme amount, buffer, volume, temperature and time come from the maker's sheet; (d) number of
  // molecules = moles x Avogadro constant. Nothing else is stated, and no number is a default. The fragment sizes come from this program's own digest.
  P.SOURCES = {
    digest: 'Promega, How to Use Restriction Enzymes: A Resource Guide (https://www.promega.com/resources/guides/nucleic-acid-analysis/restriction-enzyme-resource/): its table "Based on 650 Daltons per base pair" gives 0.5 pmol per microgram for a 3,000 bp plasmid (this program: 0.51), 2.2 pmol for 700 bp (2.20), 0.0317 pmol for 48,502 bp lambda (0.0317); units needed depend on the substrate and incubation, and buffer and temperature (37 C for most, a few differ) are enzyme specific. NEB protocol pages returned 403 and were not used.',
    ligation: 'Invitrogen T4 DNA Ligase, Cat. No. 15224-017, manual Doc. Rev. 052002 (https://assets.thermofisher.com/TFS-Assets/LSG/manuals/t4dnaligase_1U_man.pdf): "Insert: Vector Molar Ratio 3:1" with buffer, enzyme units, temperature and time listed by the maker (cohesive ends 23-26 C 1 h; blunt 14 C 16-24 h). The maker counts ends in fmol; for a linear molecule with two ends the molar ratio is the same. The ratio is the person\'s to choose: the card gives none.',
    template: 'Promega restriction enzyme guide (as for the digest card) for 650 Da per base pair; Avogadro constant 6.02214076e23 per mole, exact, CODATA 2022 (https://physics.nist.gov/cgi-bin/cuu/Value?na). The card states no amount of template for any PCR.'
  };
  P.CARDS = [
    { id: 'digest', title: 'Restriction digest of {name}', status: 'VERIFIED',
      inputs: [{ key: 'enzymes', label: 'Enzymes (comma separated)', type: 'text' }, { key: 'ng', label: 'DNA to cut', type: 'number', unit: 'ng' }],
      steps: ['Cut {name} ({bp} bp) with {enzymes}.', 'DNA to cut: {ng} ng, which is {pmol_from_ng} pmol of this construct.', 'Expected fragments (from the sequence as it is now): {fragments}.', 'Enzyme amounts, buffer, volume, temperature and time: from the enzyme sheet.', REMINDER] },
    { id: 'ligation', title: 'Ligation into {name}', status: 'VERIFIED',
      inputs: [{ key: 'vector_ng', label: 'Cut vector', type: 'number', unit: 'ng' }, { key: 'ratio', label: 'Insert to vector, molar ratio', type: 'number', unit: 'to 1' }, { key: 'insert_bp', label: 'Insert length', type: 'number', unit: 'bp' }],
      steps: ['Vector {name}: {vector_ng} ng of {bp} bp is {vector_pmol} pmol.', 'Insert of {insert_bp} bp at a molar ratio of {ratio} to 1 needs {insert_pmol} pmol, which is {insert_ng} ng.', 'Ligase, buffer, volume, temperature and time: from the ligase sheet.', REMINDER] },
    { id: 'template', title: 'Template amount of {name}', status: 'VERIFIED',
      inputs: [{ key: 'ng', label: 'DNA', type: 'number', unit: 'ng' }],
      steps: ['{ng} ng of {name} ({bp} bp) is {pmol_from_ng} pmol, or {copies} molecules of the double-stranded construct.', 'One picomole of this construct weighs {ng_per_pmol} ng.', REMINDER] }
  ];

  const fmt = (/** @type {number} */ v) => { if (!Number.isFinite(v)) return String(v); const s = Number(v.toPrecision(4)); return Math.abs(s) >= 1e6 || (Math.abs(s) < 1e-3 && s !== 0) ? s.toExponential(3) : String(s); };
  /** @param {any} doc @param {any} [inputs] @returns {any} */
  P.context = function (doc, inputs) {
    if (!doc || typeof doc.seq !== 'string' || !doc.seq.length) throw Object.assign(new Error('A card needs a sequence to work from.'), { code: 'NO_SEQUENCE' });
    if (doc.molecule === 'protein') throw Object.assign(new Error('The cards work on DNA.'), { code: 'NOT_DNA' });
    const ctx = Object.assign({}, inputs || {}, { name: doc.name || 'this sequence', bp: doc.seq.length, ng_per_pmol: calc.dsDnaNg(1, doc.seq.length) });
    if (typeof ctx.enzymes === 'string' && ctx.enzymes.trim()) {
      const names = ctx.enzymes.split(',').map((/** @type {string} */ s) => s.trim()).filter(Boolean), r = digest.digest(doc, names);
      if (r.unknown.length) throw Object.assign(new Error('Unknown enzyme: ' + r.unknown.join(', ') + '.'), { code: 'UNKNOWN_ENZYME' });
      ctx.fragments = r.fragments.some((/** @type {any} */ f) => f.uncut) ? 'none: these enzymes do not cut (' + doc.seq.length + ' bp stays whole)' : r.fragments.map((/** @type {any} */ f) => f.length).sort((/** @type {number} */ a, /** @type {number} */ b) => b - a).join(', ') + ' bp';
    }
    return ctx;
  };

  /** @param {any} card @param {any} ctx @returns {{ title: string, lines: string[], text: string }} */
  P.render = function (card, ctx) {
    const v = /** @type {any} */ (Object.assign({}, ctx));
    const num = (/** @type {string} */ k) => { const x = Number(v[k]); return v[k] !== undefined && v[k] !== '' && v[k] !== null && Number.isFinite(x) && x > 0 ? x : undefined; };
    // derived fields exist only when what they need was typed
    if (num('ng') !== undefined && num('bp') !== undefined) { v.pmol_from_ng = fmt(calc.dsDnaPmol(num('ng') || 0, num('bp') || 1)); v.copies = fmt(calc.dsDnaPmol(num('ng') || 0, num('bp') || 1) * 1e-12 * P.AVOGADRO); }
    if (num('vector_ng') !== undefined && num('bp') !== undefined) v.vector_pmol = fmt(calc.dsDnaPmol(num('vector_ng') || 0, num('bp') || 1));
    if (num('vector_ng') !== undefined && num('bp') !== undefined && num('ratio') !== undefined && num('insert_bp') !== undefined) {
      const pm = calc.dsDnaPmol(num('vector_ng') || 0, num('bp') || 1) * (num('ratio') || 0); v.insert_pmol = fmt(pm); v.insert_ng = fmt(calc.dsDnaNg(pm, num('insert_bp') || 1));
    }
    if (typeof v.ng_per_pmol === 'number') v.ng_per_pmol = fmt(v.ng_per_pmol);
    const fill = (/** @type {string} */ s) => s.replace(/\{([a-z_]+)\}/g, (_, k) => {
      if (v[k] === undefined || v[k] === null || v[k] === '') throw Object.assign(new Error('The card needs "' + k + '" and it has no value.'), { code: 'MISSING_FIELD', field: k });
      return String(v[k]);
    });
    const title = fill(card.title), lines = card.steps.map(fill);
    return { title, lines, text: title + '\n' + lines.map((/** @type {string} */ l, /** @type {number} */ i) => (i + 1) + '. ' + l).join('\n') };
  };
  return P;
});
