// @ts-check
// Generic assay templates for the Plate tool (Wave 2 slice C, B17): a model, a standard series, a wavelength and a replicate count to start from.
//
//   const A = CloneBio.assays;
//   A.list()                  -> [{ id, name, ... }]      copies, safe to edit
//   A.get(id)                 -> one template (a copy)
//   A.layout(template, fmt)   -> assignments for a plate map: standards down the first column, replicates in the next columns
//   A.check(list?)            -> problems: a template marked verified without a source and a check date
//
// Every template here is UNVERIFIED. The standard series, wavelengths and replicate counts are typical values written from memory, offered so that a plate can be
// laid out quickly; they are not a kit's instructions. Replace them with the values on the sheet of the kit or the protocol the lab uses, then edit the template.
// `source` is null and `checked` is null until a person compares a template with its source; A.check() fails a template that says `verified` without both.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const plate = (typeof module === 'object' && module.exports) ? require('./plate.js') : root.CloneBio.plate;
  const api = factory(plate);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).assays = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ plate) {
  'use strict';
  /** @type {any} */
  const A = {};
  const NOTE = 'Generic starting point. The standard series, wavelength and replicates are typical values, not a kit\'s instructions: set them from the sheet for your kit or protocol.';
  const TEMPLATES = [
    { id: 'elisa', name: 'ELISA, four-parameter standard curve', model: '4pl', unit: 'pg/mL', standards: [1000, 500, 250, 125, 62.5, 31.25, 15.625], blank: true, wavelengthNm: 450, replicates: 2, status: 'UNVERIFIED', source: null, checked: null, note: NOTE + ' Many ELISA readouts also subtract a reading at a second, reference wavelength; enter the corrected readings.' },
    { id: 'bradford', name: 'Bradford protein assay, quadratic standard curve', model: 'quadratic', unit: 'ug/mL', standards: [2000, 1500, 1000, 750, 500, 250, 125, 0], blank: true, wavelengthNm: 595, replicates: 2, status: 'UNVERIFIED', source: null, checked: null, note: NOTE + ' The dye response bends at higher protein, so a quadratic is offered; check the range against the sheet.' },
    { id: 'bca', name: 'BCA protein assay, linear standard curve', model: 'linear', unit: 'ug/mL', standards: [2000, 1500, 1000, 750, 500, 250, 125, 25, 0], blank: true, wavelengthNm: 562, replicates: 2, status: 'UNVERIFIED', source: null, checked: null, note: NOTE + ' Use only the straight part of the response; drop the top standards if the line bends.' }
  ];
  const copy = (/** @type {any} */ t) => JSON.parse(JSON.stringify(t));
  A.list = function () { return TEMPLATES.map(copy); };
  A.get = function (/** @type {string} */ id) { const t = TEMPLATES.find(x => x.id === id); return t ? copy(t) : null; };
  /** @returns {{ well: string, role: string, sample: string, conc: number|null }[]} */
  A.layout = function (/** @type {any} */ t, /** @type {number} */ fmt) {
    const f = plate.FORMATS[fmt || 96];
    if (!f) throw Object.assign(new Error('A plate has 96 or 384 wells.'), { code: 'BAD_FORMAT' });
    const blocks = Math.ceil(t.standards.length / f.rows);
    if (blocks * t.replicates > f.cols) throw Object.assign(new Error('The standards and their replicates need more columns than the plate has.'), { code: 'TOO_MANY_STANDARDS' });
    const out = [];
    // concentrations run down a column and replicates sit in the next columns; a series longer than the plate is tall continues in the next block of columns
    t.standards.forEach((/** @type {number} */ c, /** @type {number} */ i) => { const r = i % f.rows, b = Math.floor(i / f.rows); for (let k = 0; k < t.replicates; k++) out.push({ well: plate.wellName(r, b * t.replicates + k, fmt || 96), role: c === 0 && t.blank ? 'blank' : 'standard', sample: c === 0 && t.blank ? 'blank' : 'standard', conc: c }); });
    return out;
  };
  /** @param {any[]} [list] @returns {string[]} */
  A.check = function (list) {
    const problems = [];
    for (const t of list || TEMPLATES) {
      const sourced = !!(t.source && String(t.source).trim() && t.checked);
      if (t.status === 'verified' ? !sourced : t.status !== 'UNVERIFIED') problems.push(t.id + ': marked ' + t.status + ' without a source and a check date');
    }
    return problems;
  };
  return A;
});
