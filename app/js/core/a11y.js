// @ts-check
// Accessibility helpers that need no window (Wave 1 spec 07, S17): a colour palette that stays readable for the common kinds of colour-blindness,
// the order in which the keyboard walks through annotations, and a sentence that says what an annotation is, so that nothing is told by colour alone.
//
//   a11y.PALETTES                       [{ id, name, note }]   'standard' keeps the colours in the file; 'safe' is the colour-blind-safe set
//   a11y.paletteColour(id, type) -> '#rrggbb' | null           the fill for an annotation type, or null to keep the file's own colour
//   a11y.recolour(doc, id) -> doc                              a copy for drawing; the document itself is never changed
//   a11y.inkOn(fill) -> '#1b2430' | '#ffffff' | '#000000'                  text colour with at least 4.5:1 contrast against the fill
//   a11y.contrast(a, b) -> ratio (1..21), WCAG 2.x relative luminance
//   a11y.simulate(hex, 'protan' | 'deutan' | 'tritan') -> '#rrggbb'     the colour as seen with that deficiency
//   a11y.deltaE(a, b) -> CIE76 distance between two colours
//   a11y.minSeparation(colours, kind) -> the smallest distance between any two of the colours as seen with the deficiency ('none' for normal sight)
//   a11y.orderFeatures(doc) -> [feature]       reading order: by first base, then last base, then name
//   a11y.neighbour(doc, id, dir) -> feature | null     the next (dir 1) or previous (dir -1) annotation; wraps round; the first one when id is not found
//   a11y.moveIndex(index, key, count, page) -> index   Arrow keys, Home, End, PageUp and PageDown for a list
//   a11y.describeFeature(f, n, molecule) -> text       "gene lacZ, CDS, bases 1,001 to 1,500, forward strand, 500 bases"
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).a11y = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const PALETTES = [
    { id: 'standard', name: 'Standard', note: 'The colours stored in the file, or the usual colour for each kind of annotation.' },
    { id: 'safe', name: 'Colour-blind safe', note: 'Eight colours chosen so that they stay apart for red-green and blue-yellow colour blindness. Names and arrows still say what each annotation is.' }
  ];
  // The Okabe-Ito set (Okabe M, Ito K. 2002, "Color Universal Design", published at jfly.uni-koeln.de/color), the usual reference palette for colour-blind-safe figures.
  const SAFE = { orange: '#e69f00', sky: '#56b4e9', green: '#009e73', yellow: '#f0e442', blue: '#0072b2', vermilion: '#d55e00', purple: '#cc79a7', grey: '#bbbbbb' };
  const SAFE_BY_TYPE = {
    CDS: SAFE.sky, gene: SAFE.green, promoter: SAFE.orange, terminator: SAFE.vermilion, rep_origin: SAFE.blue, primer_bind: SAFE.yellow,
    regulatory: SAFE.purple, protein_bind: SAFE.purple, RBS: SAFE.yellow, polyA_signal: SAFE.vermilion, sig_peptide: SAFE.green, misc_recomb: SAFE.blue,
    enhancer: SAFE.orange, mRNA: SAFE.green, tag: SAFE.purple, misc_feature: SAFE.grey
  };
  const paletteColour = (id, type) => (id === 'safe' ? SAFE_BY_TYPE[type] || SAFE.grey : null);
  const SAFE_COLOURS = Object.values(SAFE);
  function recolour(doc, id) {
    if (!doc || id !== 'safe') return doc;
    return Object.assign({}, doc, { features: (doc.features || []).map(f => Object.assign({}, f, { color: paletteColour(id, f.type) })) });
  }

  const hex = h => { const m = /^#([0-9a-f]{6})$/i.exec(String(h)); if (!m) throw new Error('Not a colour: ' + h); const v = parseInt(m[1], 16); return [v >> 16, (v >> 8) & 255, v & 255]; };
  const toHex = rgb => '#' + rgb.map(x => Math.max(0, Math.min(255, Math.round(x))).toString(16).padStart(2, '0')).join('');
  const lin = c => { c /= 255; return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
  const delin = c => 255 * (c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(Math.max(0, c), 1 / 2.4) - 0.055);
  const luminance = h => { const [r, g, b] = hex(h); return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b); };
  function contrast(a, b) { const x = luminance(a), y = luminance(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); }
  function inkOn(fill) {
    let f; try { f = toHex(hex(fill)); } catch (_) { return '#1b2430'; }
    if (contrast(f, '#1b2430') >= 4.5) return '#1b2430';
    return contrast(f, '#ffffff') >= contrast(f, '#000000') ? '#ffffff' : '#000000';
  }

  // Machado GM, Oliveira MM, Fernandes LA (2009) "A physiologically-based model for simulation of color vision deficiency", IEEE Trans Vis Comput Graph 15(6):1291-1298; severity 1.0, applied to linear RGB.
  const CVD = {
    protan: [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
    deutan: [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
    tritan: [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]]
  };
  function simulate(h, kind) {
    const m = CVD[kind];
    if (!m) return toHex(hex(h));
    const v = hex(h).map(lin);
    return toHex(m.map(row => delin(Math.max(0, Math.min(1, row[0] * v[0] + row[1] * v[1] + row[2] * v[2])))));
  }
  function lab(h) {
    const [r, g, b] = hex(h).map(lin);
    const X = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047, Y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b, Z = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883;
    const f = t => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116);
    return [116 * f(Y) - 16, 500 * (f(X) - f(Y)), 200 * (f(Y) - f(Z))];
  }
  function deltaE(a, b) { const p = lab(a), q = lab(b); return Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]); }
  function minSeparation(colours, kind) {
    const seen = colours.map(c => (kind && kind !== 'none' ? simulate(c, kind) : toHex(hex(c))));
    let min = Infinity;
    for (let i = 0; i < seen.length; i++) for (let j = i + 1; j < seen.length; j++) min = Math.min(min, deltaE(seen[i], seen[j]));
    return min;
  }

  const startOf = f => Math.min(...f.locations.map(l => l.from));
  const endOf = f => Math.max(...f.locations.map(l => (l.to === 0 ? Infinity : l.to)));
  function orderFeatures(doc) {
    return (doc.features || []).filter(f => f.type !== 'source' && f.locations && f.locations.length)
      .map((f, i) => ({ f, i, s: startOf(f), e: endOf(f) }))
      .sort((a, b) => a.s - b.s || a.e - b.e || String(a.f.name).localeCompare(String(b.f.name)) || a.i - b.i).map(x => x.f);
  }
  function neighbour(doc, id, dir) {
    const list = orderFeatures(doc);
    if (!list.length) return null;
    const at = list.findIndex(f => f.id === id);
    if (at < 0) return dir < 0 ? list[list.length - 1] : list[0];
    return list[(at + (dir < 0 ? -1 : 1) + list.length) % list.length];
  }
  function moveIndex(index, key, count, page) {
    if (!(count > 0)) return -1;
    const step = page > 0 ? page : 10;
    const to = key === 'ArrowDown' || key === 'ArrowRight' ? index + 1 : key === 'ArrowUp' || key === 'ArrowLeft' ? index - 1 : key === 'Home' ? 0 : key === 'End' ? count - 1 : key === 'PageDown' ? index + step : key === 'PageUp' ? index - step : index;
    return Math.max(0, Math.min(count - 1, to));
  }
  const num = v => Number(v).toLocaleString('en-US');
  function describeFeature(f, n, molecule) {
    const unit = molecule === 'protein' ? 'residues' : 'bases';
    const parts = f.locations.map(l => (l.from > l.to ? num(l.from + 1) + ' to ' + num(n) + ' and 1 to ' + num(l.to) : num(l.from + 1) + ' to ' + num(l.to === 0 ? n : l.to)));
    const len = f.locations.reduce((t, l) => t + dna.rangeLength(l, n), 0);
    return [f.type + ' ' + f.name, unit + ' ' + parts.join(', '), f.strand > 0 ? 'forward strand' : f.strand < 0 ? 'reverse strand' : 'no direction', num(len) + ' ' + unit].join(', ');
  }

  return { PALETTES, SAFE_COLOURS, paletteColour, recolour, inkOn, contrast, simulate, deltaE, minSeparation, orderFeatures, neighbour, moveIndex, describeFeature };
});
