// @ts-check
// Sequence logos and conservation from an alignment (Wave 2 slice A, Q14).
//
//   const L = CloneBio.logo;
//   L.columns(rows, { molecule, correction: true, from, to }) -> [{ column, n, bits, identity, letters: [{ ch, freq, bits }] }]
//   L.conservation(rows, opts)       -> { bits[], identity[], mean }       the same figures, as plain arrays
//   L.logoScene(rows, opts)          -> scene for core/scene.js (SVG or PDF); letters are text
//
// Information content of a column is R = log2(s) - (H + e), where s is the alphabet size (4 or 20), H = -sum f log2 f over the letters seen
// in the column, and e = (s - 1) / (2 ln2 n) is the small-sample correction for n sequences (Schneider TD, Stephens RM (1990) Nucleic
// Acids Res 18:6097-6100; Schneider et al. 1986, J Mol Biol 188:415-431). Pass correction: false for R = log2(s) - H. A letter is drawn
// f x R tall. Gaps are left out of the frequencies, and a column that is mostly gaps is scaled down by the share of rows that have a letter,
// so it cannot look as conserved as one that every row fills. R is never shown below 0. `identity` is the share of all rows (gaps
// counted against) that carry the commonest letter.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('scene'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).logo = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ scene) {
  const LN2 = Math.LN2;
  // Letters are coloured by kind, and each is also a printed letter, so colour is never the only cue.
  const DNA_COL = { A: '#2e8b57', C: '#2b6cb0', G: '#c77d0a', T: '#c0392b', U: '#c0392b' };
  const AA_COL = { D: '#c0392b', E: '#c0392b', K: '#2b6cb0', R: '#2b6cb0', H: '#2b6cb0', S: '#2e8b57', T: '#2e8b57', N: '#2e8b57', Q: '#2e8b57', C: '#2e8b57', Y: '#2e8b57', G: '#444444', P: '#444444', A: '#111111', V: '#111111', L: '#111111', I: '#111111', M: '#111111', F: '#111111', W: '#111111' };

  function columns(rows, opts) {
    const o = Object.assign({ molecule: 'DNA', correction: true }, opts || {});
    if (!Array.isArray(rows) || !rows.length) throw new Error('A logo needs an alignment with at least one sequence.');
    const len = rows[0].length;
    if (!len || rows.some((/** @type {string} */ r) => r.length !== len)) throw new Error('The sequences are not an alignment (the rows differ in length).');
    const from = o.from == null ? 0 : o.from, to = o.to == null ? len : o.to;
    if (!(from >= 0 && to <= len && from < to)) throw new Error('The columns to draw must lie inside the alignment (0 to ' + len + ').');
    const s = o.molecule === 'protein' ? 20 : 4;
    const valid = o.molecule === 'protein' ? 'ACDEFGHIKLMNPQRSTVWY' : 'ACGT';
    const R = rows.map((/** @type {string} */ r) => r.toUpperCase().replace(/U/g, o.molecule === 'protein' ? 'U' : 'T'));
    const out = [];
    for (let c = from; c < to; c++) {
      /** @type {Record<string, number>} */ const count = {};
      let n = 0, top = 0;
      for (const r of R) { const ch = r[c]; if (valid.includes(ch)) { count[ch] = (count[ch] || 0) + 1; n++; if (count[ch] > top) top = count[ch]; } }
      if (!n) { out.push({ column: c, n: 0, bits: 0, identity: 0, letters: [] }); continue; }
      let H = 0;
      for (const ch of Object.keys(count)) { const f = count[ch] / n; H -= f * Math.log2(f); }
      const e = o.correction ? (s - 1) / (2 * LN2 * n) : 0;
      const occupancy = n / R.length;
      const bits = Math.max(0, Math.log2(s) - (H + e)) * occupancy;
      const letters = Object.keys(count).map(ch => ({ ch, freq: count[ch] / n, bits: (count[ch] / n) * bits })).sort((a, b) => a.bits - b.bits || (a.ch < b.ch ? -1 : 1));
      out.push({ column: c, n, bits, identity: top / R.length, letters });
    }
    return out;
  }

  function conservation(rows, opts) {
    const cols = columns(rows, opts);
    const bits = cols.map(c => c.bits), identity = cols.map(c => c.identity);
    return { bits, identity, mean: bits.reduce((a, b) => a + b, 0) / bits.length };
  }

  function logoScene(rows, opts) {
    const o = Object.assign({ cw: 18, bitHeight: 40, margin: 30, title: 'Sequence logo', molecule: 'DNA' }, opts || {});
    const cols = columns(rows, o);
    const maxBits = Math.log2(o.molecule === 'protein' ? 20 : 4);
    const top = o.margin, plotH = maxBits * o.bitHeight, base = top + plotH;
    const width = o.margin * 2 + cols.length * o.cw, height = base + o.margin + 14;
    /** @type {any[]} */ const items = [];
    const ink = '#222222';
    items.push({ t: 'line', x1: o.margin, y1: top, x2: o.margin, y2: base, stroke: ink, sw: 1 });
    items.push({ t: 'line', x1: o.margin, y1: base, x2: width - o.margin / 2, y2: base, stroke: ink, sw: 1 });
    for (let b = 0; b <= maxBits + 1e-9; b += 1) {
      items.push({ t: 'line', x1: o.margin - 4, y1: base - b * o.bitHeight, x2: o.margin, y2: base - b * o.bitHeight, stroke: ink, sw: 1 });
      items.push({ t: 'text', x: o.margin - 7, y: base - b * o.bitHeight + 4, s: String(b), size: 10, anchor: 'end', fill: ink, font: 'sans' });
    }
    items.push({ t: 'text', x: 10, y: top + plotH / 2, s: 'bits', size: 11, anchor: 'middle', fill: ink, font: 'sans', rotate: -90 });
    const CAP = 0.718;                                              // cap height of the sans face, as a share of its size
    cols.forEach((c, k) => {
      const x = o.margin + k * o.cw + o.cw / 2;
      let y = base;
      for (const l of c.letters) {
        const h = l.bits * o.bitHeight;
        if (h >= 1) {
          const size = h / CAP, natural = scene.textWidth(l.ch, size, 'sans', true) || size * 0.6;
          const col = (o.molecule === 'protein' ? AA_COL : DNA_COL)[/** @type {'A'} */ (l.ch)] || '#444444';
          items.push({ t: 'text', x, y, s: l.ch, size, anchor: 'middle', fill: col, font: 'sans', bold: true, sx: (o.cw - 2) / natural, title: l.ch + ': ' + (Math.round(l.bits * 1000) / 1000) + ' bits in column ' + (c.column + 1) });
        }
        y -= h;
      }
      if (k === 0 || (c.column + 1) % 10 === 0) items.push({ t: 'text', x, y: base + 13, s: String(c.column + 1), size: 9, anchor: 'middle', fill: ink, font: 'sans' });
    });
    return { width, height, title: o.title, description: 'A sequence logo of ' + rows.length + ' aligned sequences over ' + cols.length + ' columns. Each letter is as tall as the information it carries, in bits.', items };
  }

  return { columns, conservation, logoScene };
});
