// @ts-check
// QR Code encoder for the labels of tubes and plates: byte mode, versions 1 to 10, error correction levels L, M, Q and H.
// Written from the symbology specification (ISO/IEC 18004: Reed-Solomon over GF(256) with the polynomial 0x11D, the block structure of
// table 9, the format and version information with their BCH codes, the eight masks and the four penalty rules). Pure functions.
//
//   encode(text, { ecc: 'M', minVersion: 1 }) -> { version, size, ecc, mask, modules: number[][] }   modules[row][col] is 1 for a dark module
//   capacity(version, ecc) -> bytes of text that fit (byte mode)
//   toSvg(symbol, { border: 4, scale: 4, dark, light }) -> SVG text (a label, with the quiet zone of 4 modules the specification asks for)
//   rsRemainder(data, eccLength) -> the Reed-Solomon codewords of a block (exported so a test can check it against published values)
//   formatBits(ecc, mask), versionBits(version), TABLE, dataCodewords(version, ecc), totalCodewords(version)
//
// A symbol made here is checked in test/qr.test.js by a separate reader written there (it reads the modules back, removes the mask, takes the
// blocks apart and checks every Reed-Solomon block), and the tables and codes are checked against published values.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).qr = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  const MAX_VERSION = 10;

  // ── tables (ISO/IEC 18004 table 9): per version, per level: [codewords of error correction per block, [blocks, data codewords per block], ...] ──
  const TABLE = {
    1: { L: [7, [1, 19]], M: [10, [1, 16]], Q: [13, [1, 13]], H: [17, [1, 9]] },
    2: { L: [10, [1, 34]], M: [16, [1, 28]], Q: [22, [1, 22]], H: [28, [1, 16]] },
    3: { L: [15, [1, 55]], M: [26, [1, 44]], Q: [18, [2, 17]], H: [22, [2, 13]] },
    4: { L: [20, [1, 80]], M: [18, [2, 32]], Q: [26, [2, 24]], H: [16, [4, 9]] },
    5: { L: [26, [1, 108]], M: [24, [2, 43]], Q: [18, [2, 15], [2, 16]], H: [22, [2, 11], [2, 12]] },
    6: { L: [18, [2, 68]], M: [16, [4, 27]], Q: [24, [4, 19]], H: [28, [4, 15]] },
    7: { L: [20, [2, 78]], M: [18, [4, 31]], Q: [18, [2, 14], [4, 15]], H: [26, [4, 13], [1, 14]] },
    8: { L: [24, [2, 97]], M: [22, [2, 38], [2, 39]], Q: [22, [4, 18], [2, 19]], H: [26, [4, 14], [2, 15]] },
    9: { L: [30, [2, 116]], M: [22, [3, 36], [2, 37]], Q: [20, [4, 16], [4, 17]], H: [24, [4, 12], [4, 13]] },
    10: { L: [18, [2, 68], [2, 69]], M: [26, [4, 43], [1, 44]], Q: [24, [6, 19], [2, 20]], H: [28, [6, 15], [2, 16]] }
  };
  // the two bits that name the level in the format information
  const ECC_BITS = { L: 1, M: 0, Q: 3, H: 2 };
  const ALIGN = { 1: [], 2: [6, 18], 3: [6, 22], 4: [6, 26], 5: [6, 30], 6: [6, 34], 7: [6, 22, 38], 8: [6, 24, 42], 9: [6, 26, 46], 10: [6, 28, 50] };

  const sizeOf = (/** @type {number} */ v) => 17 + 4 * v;
  /** @param {number} v @param {string} ecc */
  function blocksOf(v, ecc) { const t = TABLE[v][ecc]; return { ecLen: t[0], groups: t.slice(1) }; }
  /** @param {number} v @param {string} ecc */
  function dataCodewords(v, ecc) { return blocksOf(v, ecc).groups.reduce((/** @type {number} */ s, /** @type {number[]} */ g) => s + g[0] * g[1], 0); }
  /** the codewords a symbol of this version holds, from its geometry (not from the table above) */
  function totalCodewords(/** @type {number} */ v) {
    const a = Math.floor(v / 7) + 2;
    let n = (16 * v + 128) * v + 64;
    if (v >= 2) n -= (25 * a - 10) * a - 55;
    if (v >= 7) n -= 36;
    return Math.floor(n / 8);
  }
  /** bytes of text that fit in byte mode: 4 bits of mode, 8 or 16 of count, then 8 per byte */
  function capacity(/** @type {number} */ v, /** @type {string} */ ecc) {
    const bits = dataCodewords(v, ecc) * 8 - 4 - (v <= 9 ? 8 : 16);
    return Math.floor(bits / 8);
  }

  // ── Reed-Solomon over GF(256), polynomial x^8 + x^4 + x^3 + x^2 + 1 ──
  const EXP = new Uint8Array(512), LOG = new Uint8Array(256);
  { let x = 1; for (let i = 0; i < 255; i++) { EXP[i] = x; LOG[x] = i; x <<= 1; if (x & 0x100) x ^= 0x11d; } for (let i = 255; i < 512; i++) EXP[i] = EXP[i - 255]; }
  const gmul = (/** @type {number} */ a, /** @type {number} */ b) => (a === 0 || b === 0 ? 0 : EXP[LOG[a] + LOG[b]]);
  /** the generator polynomial of the given degree, highest power first without the leading 1: product of (x - a^i), i = 0 .. degree - 1 */
  function generator(/** @type {number} */ degree) {
    let g = [1];
    for (let i = 0; i < degree; i++) {
      const next = new Array(g.length + 1).fill(0);
      for (let j = 0; j < g.length; j++) { next[j] ^= g[j]; next[j + 1] ^= gmul(g[j], EXP[i]); }
      g = next;
    }
    return g.slice(1);
  }
  /** the error correction codewords of one block of data codewords */
  function rsRemainder(/** @type {ArrayLike<number>} */ data, /** @type {number} */ eccLength) {
    const g = generator(eccLength), rem = new Array(eccLength).fill(0);
    for (let i = 0; i < data.length; i++) {
      const f = data[i] ^ rem.shift(); rem.push(0);
      if (f) for (let j = 0; j < eccLength; j++) rem[j] ^= gmul(g[j], f);
    }
    return rem;
  }

  // ── format and version information ──
  /** 15 bits: 5 data bits (level, mask) and 10 of BCH(15,5) with the generator 0x537, XOR 0x5412 */
  function formatBits(/** @type {string} */ ecc, /** @type {number} */ mask) {
    const data = (ECC_BITS[ecc] << 3) | mask;
    let rem = data;
    for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
    return ((data << 10) | (rem & 0x3ff)) ^ 0x5412;
  }
  /** 18 bits for versions 7 and up: 6 bits of version and 12 of BCH(18,6) with the generator 0x1F25 */
  function versionBits(/** @type {number} */ v) {
    let rem = v;
    for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
    return (v << 12) | (rem & 0xfff);
  }

  // ── the matrix ──
  /** @param {number} version */
  function emptyMatrix(version) {
    const size = sizeOf(version);
    const modules = Array.from({ length: size }, () => new Array(size).fill(0));
    const fn = Array.from({ length: size }, () => new Array(size).fill(false));       // true for a module that is not data
    const set = (/** @type {number} */ r, /** @type {number} */ c, /** @type {number} */ dark) => { modules[r][c] = dark; fn[r][c] = true; };
    // timing patterns
    for (let i = 0; i < size; i++) { set(6, i, i % 2 === 0 ? 1 : 0); set(i, 6, i % 2 === 0 ? 1 : 0); }
    // finder patterns with their separators (the 8 x 8 corner blocks)
    for (const [r0, c0] of [[0, 0], [0, size - 7], [size - 7, 0]]) {
      for (let dr = -1; dr <= 7; dr++) for (let dc = -1; dc <= 7; dc++) {
        const r = r0 + dr, c = c0 + dc;
        if (r < 0 || c < 0 || r >= size || c >= size) continue;
        const ring = Math.max(Math.abs(dr - 3), Math.abs(dc - 3));
        set(r, c, ring === 4 ? 0 : (ring === 2 ? 0 : 1));
      }
    }
    // alignment patterns (not where they would touch a finder pattern)
    const pos = ALIGN[version];
    for (let i = 0; i < pos.length; i++) for (let j = 0; j < pos.length; j++) {
      if ((i === 0 && j === 0) || (i === 0 && j === pos.length - 1) || (i === pos.length - 1 && j === 0)) continue;
      for (let dr = -2; dr <= 2; dr++) for (let dc = -2; dc <= 2; dc++) set(pos[i] + dr, pos[j] + dc, Math.max(Math.abs(dr), Math.abs(dc)) === 1 ? 0 : 1);
    }
    // the format areas (filled later) and the one dark module
    for (let i = 0; i < 9; i++) { if (i !== 6) { fn[8][i] = true; fn[i][8] = true; } }
    for (let i = 0; i < 8; i++) { fn[8][size - 1 - i] = true; fn[size - 1 - i][8] = true; }
    set(size - 8, 8, 1);
    // the version areas (filled later)
    if (version >= 7) for (let i = 0; i < 6; i++) for (let j = 0; j < 3; j++) { fn[i][size - 11 + j] = true; fn[size - 11 + j][i] = true; }
    return { size, modules, fn };
  }
  const bit = (/** @type {number} */ x, /** @type {number} */ i) => (x >>> i) & 1;
  /** @param {{ size: number, modules: number[][] }} m */
  function drawFormat(m, /** @type {string} */ ecc, /** @type {number} */ mask) {
    const { size, modules } = m, f = formatBits(ecc, mask);
    // first copy: around the top left finder pattern
    for (let i = 0; i <= 5; i++) modules[i][8] = bit(f, i);
    modules[7][8] = bit(f, 6); modules[8][8] = bit(f, 7); modules[8][7] = bit(f, 8);
    for (let i = 9; i < 15; i++) modules[8][14 - i] = bit(f, i);
    // second copy: under the top right and beside the bottom left finder patterns
    for (let i = 0; i < 8; i++) modules[8][size - 1 - i] = bit(f, i);
    for (let i = 8; i < 15; i++) modules[size - 15 + i][8] = bit(f, i);
    modules[size - 8][8] = 1;
  }
  /** @param {{ size: number, modules: number[][] }} m */
  function drawVersion(m, /** @type {number} */ version) {
    if (version < 7) return;
    const v = versionBits(version), { size, modules } = m;
    for (let i = 0; i < 18; i++) { const b = bit(v, i), a = size - 11 + (i % 3), c = Math.floor(i / 3); modules[c][a] = b; modules[a][c] = b; }
  }
  /** the data modules in the zigzag order of the specification, two columns at a time from the right, skipping the timing column */
  function* dataPositions(/** @type {number} */ size, /** @type {boolean[][]} */ fn) {
    let upward = true;
    for (let right = size - 1; right >= 1; right -= 2) {
      if (right === 6) right = 5;
      for (let k = 0; k < size; k++) {
        const r = upward ? size - 1 - k : k;
        for (let dc = 0; dc < 2; dc++) { const c = right - dc; if (!fn[r][c]) yield [r, c]; }
      }
      upward = !upward;
    }
  }
  const MASKS = [
    (/** @type {number} */ r, /** @type {number} */ c) => (r + c) % 2 === 0,
    (r, c) => r % 2 === 0,
    (r, c) => c % 3 === 0,
    (r, c) => (r + c) % 3 === 0,
    (r, c) => (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0,
    (r, c) => ((r * c) % 2) + ((r * c) % 3) === 0,
    (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2 === 0,
    (r, c) => (((r + c) % 2) + ((r * c) % 3)) % 2 === 0
  ];

  // ── the four penalty rules used to choose a mask (ISO/IEC 18004, section 7.8.3) ──
  /** @param {number[][]} m */
  function penalty(m) {
    const size = m.length;
    let p = 0;
    // rule 1: five or more in a row or column of one colour: 3 + (length - 5)
    for (let a = 0; a < size; a++) for (const get of [(/** @type {number} */ i) => m[a][i], (/** @type {number} */ i) => m[i][a]]) {
      let run = 1;
      for (let i = 1; i <= size; i++) {
        if (i < size && get(i) === get(i - 1)) run++;
        else { if (run >= 5) p += 3 + (run - 5); run = 1; }
      }
    }
    // rule 2: every 2 x 2 block of one colour: 3
    for (let r = 0; r + 1 < size; r++) for (let c = 0; c + 1 < size; c++) if (m[r][c] === m[r][c + 1] && m[r][c] === m[r + 1][c] && m[r][c] === m[r + 1][c + 1]) p += 3;
    // rule 3: 1:1:3:1:1 with four light modules on one side: 40
    const P1 = [1, 0, 1, 1, 1, 0, 1, 0, 0, 0, 0], P2 = [0, 0, 0, 0, 1, 0, 1, 1, 1, 0, 1];
    for (let a = 0; a < size; a++) for (let i = 0; i + 11 <= size; i++) {
      let h1 = true, h2 = true, v1 = true, v2 = true;
      for (let k = 0; k < 11; k++) {
        if (m[a][i + k] !== P1[k]) h1 = false;
        if (m[a][i + k] !== P2[k]) h2 = false;
        if (m[i + k][a] !== P1[k]) v1 = false;
        if (m[i + k][a] !== P2[k]) v2 = false;
      }
      p += 40 * ((h1 ? 1 : 0) + (h2 ? 1 : 0) + (v1 ? 1 : 0) + (v2 ? 1 : 0));
    }
    // rule 4: the share of dark modules: 10 for every full 5 percent away from 50
    let dark = 0; for (const row of m) for (const x of row) dark += x;
    p += 10 * Math.floor(Math.abs(dark * 20 - size * size * 10) / (size * size));
    return p;
  }

  // ── encoding ──
  /** @param {string} text @returns {number[]} */
  function utf8(text) {
    if (typeof TextEncoder !== 'undefined') return Array.from(new TextEncoder().encode(text));
    const out = [];
    for (const ch of text) { const c = /** @type {number} */ (ch.codePointAt(0)); if (c < 0x80) out.push(c); else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63)); else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63)); else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63)); }
    return out;
  }
  /** the data codewords of a byte-mode message: mode 0100, the count, the bytes, the terminator, padding to the byte and the pad codewords 0xEC 0x11 */
  function dataStream(/** @type {number[]} */ bytes, /** @type {number} */ version, /** @type {string} */ ecc) {
    const bits = [];
    const put = (/** @type {number} */ v, /** @type {number} */ n) => { for (let i = n - 1; i >= 0; i--) bits.push((v >>> i) & 1); };
    put(4, 4); put(bytes.length, version <= 9 ? 8 : 16);
    for (const b of bytes) put(b, 8);
    const cap = dataCodewords(version, ecc) * 8;
    put(0, Math.min(4, cap - bits.length));
    while (bits.length % 8) bits.push(0);
    const out = [];
    for (let i = 0; i < bits.length; i += 8) { let b = 0; for (let k = 0; k < 8; k++) b = (b << 1) | bits[i + k]; out.push(b); }
    for (let pad = 0xec; out.length < cap / 8; pad ^= 0xec ^ 0x11) out.push(pad);
    return out;
  }
  /** the data codewords split into blocks, a Reed-Solomon block for each, and everything interleaved */
  function interleave(/** @type {number[]} */ data, /** @type {number} */ version, /** @type {string} */ ecc) {
    const { ecLen, groups } = blocksOf(version, ecc);
    const blocks = [];
    let at = 0;
    for (const [count, len] of groups) for (let i = 0; i < count; i++) { blocks.push(data.slice(at, at + len)); at += len; }
    const ecs = blocks.map(b => rsRemainder(b, ecLen));
    const out = [];
    const longest = Math.max(...blocks.map(b => b.length));
    for (let i = 0; i < longest; i++) for (const b of blocks) if (i < b.length) out.push(b[i]);
    for (let i = 0; i < ecLen; i++) for (const e of ecs) out.push(e[i]);
    return out;
  }
  /** a symbol from its final codewords, with the mask chosen by the penalty rules unless one is given */
  /** @param {number[]} words @param {number} version @param {string} ecc @param {number} [forced] */
  function fromCodewords(words, version, ecc, forced) {
    const base = emptyMatrix(version);
    const positions = Array.from(dataPositions(base.size, base.fn));
    const rawBits = positions.length;                  // the remainder bits at the end are zero
    for (let i = 0; i < rawBits; i++) { const [r, c] = positions[i]; base.modules[r][c] = i < words.length * 8 ? bit(words[i >> 3], 7 - (i & 7)) : 0; }
    let best = null;
    for (let mask = 0; mask < 8; mask++) {
      if (forced !== undefined && mask !== forced) continue;
      const m = { size: base.size, modules: base.modules.map(r => r.slice()) };
      for (const [r, c] of positions) if (MASKS[mask](r, c)) m.modules[r][c] ^= 1;
      drawFormat(m, ecc, mask); drawVersion(m, version);
      const score = penalty(m.modules);
      if (!best || score < best.score) best = { score, mask, modules: m.modules };
    }
    return { version, size: base.size, ecc, mask: best.mask, modules: best.modules };
  }

  /**
   * @param {string} text what the symbol says (stored as UTF-8 bytes)
   * @param {{ ecc?: string, minVersion?: number }} [opts]
   */
  function encode(text, opts) {
    const o = opts || {}, ecc = o.ecc || 'M';
    if (!['L', 'M', 'Q', 'H'].includes(ecc)) throw new Error('The error correction level must be L, M, Q or H.');
    const bytes = utf8(String(text));
    let version = Math.max(1, o.minVersion || 1);
    while (version <= MAX_VERSION && capacity(version, ecc) < bytes.length) version++;
    if (version > MAX_VERSION) throw new Error('That is too long for a label code: at most ' + capacity(MAX_VERSION, ecc) + ' bytes at level ' + ecc + ' (this is ' + bytes.length + ').');
    const words = interleave(dataStream(bytes, version, ecc), version, ecc);
    return fromCodewords(words, version, ecc);
  }

  /** the dark modules as one SVG path in module units, with `border` modules of quiet zone on the top and left (so the path fits a box of size + 2 * border) */
  function svgPath(/** @type {{ size: number, modules: number[][] }} */ sym, /** @type {number} */ border) {
    let d = '';
    for (let r = 0; r < sym.size; r++) {
      let c = 0;
      while (c < sym.size) {
        if (!sym.modules[r][c]) { c++; continue; }
        let e = c; while (e < sym.size && sym.modules[r][e]) e++;
        d += 'M' + (c + border) + ' ' + (r + border) + 'h' + (e - c) + 'v1h-' + (e - c) + 'z';
        c = e;
      }
    }
    return d;
  }
  const esc = (/** @type {string} */ s) => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c] || c));
  /**
   * An SVG of the symbol: one path of dark squares on a light square with the quiet zone round it. The size is `scale` units a module.
   * @param {{ size: number, modules: number[][] }} sym @param {{ border?: number, scale?: number, dark?: string, light?: string, title?: string }} [opts]
   */
  function toSvg(sym, opts) {
    const o = opts || {}, border = o.border === undefined ? 4 : o.border, scale = o.scale || 4, dark = o.dark || '#000000', light = o.light || '#ffffff';
    const n = sym.size + 2 * border;
    const d = svgPath(sym, border);
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ' + n + ' ' + n + '" width="' + n * scale + '" height="' + n * scale + '" shape-rendering="crispEdges" role="img"' + (o.title ? ' aria-label="' + esc(o.title) + '"' : '') + '>' +
      '<rect width="' + n + '" height="' + n + '" fill="' + esc(light) + '"/><path d="' + d + '" fill="' + esc(dark) + '"/></svg>';
  }

  return { MAX_VERSION, TABLE, encode, capacity, toSvg, svgPath, rsRemainder, formatBits, versionBits, dataCodewords, totalCodewords, dataStream, interleave, fromCodewords, penalty, MASKS, ALIGN };
});
