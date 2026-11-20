// QR encoder (app/js/core/qr.js), checked three ways:
//  1. against published values: the Reed-Solomon codewords of the "HELLO WORLD" 1-Q example and the "01234567" 1-M example of ISO/IEC 18004,
//     the format-information words of the specification's table, the version-information words, and the byte capacities of its capacity table;
//  2. by a reader written in this file that shares no code with the encoder: it finds the version from the size, reads and checks both copies of
//     the format information, works out the function modules by its own geometry, reads the modules back in the zigzag order, takes the mask
//     off, takes the blocks apart, checks every block with Reed-Solomon syndromes and reads the text back;
//  3. by a second, string-based implementation of the four penalty rules, which must agree that the mask the encoder chose is a best one.
// (The vectors in 1 were written from the published tutorial and annex values; the encoder reproduces them exactly, which a wrong table or a
// wrong generator polynomial could not do.)
const test = require('node:test');
const assert = require('node:assert');
const QR = require('../app/js/core/qr.js');
const P = require('./lib/prng.js');

// ── the reader ──
const EXP = [], LOG = [];
{ let x = 1; for (let i = 0; i < 255; i++) { EXP[i] = x; LOG[x] = i; x = x * 2 >= 256 ? (x * 2) ^ 0x11d : x * 2; } }
const mul = (a, b) => (a && b ? EXP[(LOG[a] + LOG[b]) % 255] : 0);
// evaluate a polynomial (highest power first) at x
const evalPoly = (poly, x) => poly.reduce((acc, c) => mul(acc, x) ^ c, 0);
// BCH remainder by plain long division on bit strings (not the encoder's shift trick)
function bchRemainder(value, valueBits, gen, genBits) {
  let n = value << (genBits - 1);
  for (let i = valueBits + genBits - 2; i >= genBits - 1; i--) if ((n >> i) & 1) n ^= gen << (i - (genBits - 1));
  return n;
}
const formatWord = (levelBits, mask) => { const d = (levelBits << 3) | mask; return ((d << 10) | bchRemainder(d, 5, 0x537, 11)) ^ 0x5412; };
const versionWord = v => (v << 12) | bchRemainder(v, 6, 0x1f25, 13);
const LEVEL_BITS = { L: 1, M: 0, Q: 3, H: 2 };
const popcount = x => { let n = 0; while (x) { n += x & 1; x >>= 1; } return n; };

// the modules that are not data, by region
function functionMask(version) {
  const size = 17 + 4 * version, f = Array.from({ length: size }, () => Array(size).fill(false));
  const box = (r0, r1, c0, c1) => { for (let r = r0; r <= r1; r++) for (let c = c0; c <= c1; c++) f[r][c] = true; };
  box(0, 8, 0, 8); box(0, 8, size - 8, size - 1); box(size - 8, size - 1, 0, 8);     // finder, separator and format areas
  box(6, 6, 0, size - 1); box(0, size - 1, 6, 6);                                     // timing
  if (version >= 2) {
    const n = Math.floor(version / 7) + 2, step = version === 32 ? 26 : Math.ceil((size - 13) / (2 * (n - 1))) * 2;
    const centers = [6]; for (let k = n - 2; k >= 0; k--) centers.push(size - 7 - k * step);
    for (const a of centers) for (const b of centers) {
      if ((a === 6 && b === 6) || (a === 6 && b === size - 7) || (a === size - 7 && b === 6)) continue;
      box(a - 2, a + 2, b - 2, b + 2);
    }
  }
  if (version >= 7) { box(0, 5, size - 11, size - 9); box(size - 11, size - 9, 0, 5); }
  return f;
}
const MASK_FN = [(r, c) => (r + c) % 2 === 0, (r, c) => r % 2 === 0, (r, c) => c % 3 === 0, (r, c) => (r + c) % 3 === 0, (r, c) => (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0,
  (r, c) => (r * c) % 2 + (r * c) % 3 === 0, (r, c) => ((r * c) % 2 + (r * c) % 3) % 2 === 0, (r, c) => ((r + c) % 2 + (r * c) % 3) % 2 === 0];

// the structure of each version and level, written here from the specification's table 9: [ec per block, [blocks, data per block]...]
const STRUCT = {
  1: { L: [7, 1, 19], M: [10, 1, 16], Q: [13, 1, 13], H: [17, 1, 9] }, 2: { L: [10, 1, 34], M: [16, 1, 28], Q: [22, 1, 22], H: [28, 1, 16] },
  3: { L: [15, 1, 55], M: [26, 1, 44], Q: [18, 2, 17], H: [22, 2, 13] }, 4: { L: [20, 1, 80], M: [18, 2, 32], Q: [26, 2, 24], H: [16, 4, 9] },
  5: { L: [26, 1, 108], M: [24, 2, 43], Q: [18, 2, 15, 2, 16], H: [22, 2, 11, 2, 12] }, 6: { L: [18, 2, 68], M: [16, 4, 27], Q: [24, 4, 19], H: [28, 4, 15] },
  7: { L: [20, 2, 78], M: [18, 4, 31], Q: [18, 2, 14, 4, 15], H: [26, 4, 13, 1, 14] }, 8: { L: [24, 2, 97], M: [22, 2, 38, 2, 39], Q: [22, 4, 18, 2, 19], H: [26, 4, 14, 2, 15] },
  9: { L: [30, 2, 116], M: [22, 3, 36, 2, 37], Q: [20, 4, 16, 4, 17], H: [24, 4, 12, 4, 13] }, 10: { L: [18, 2, 68, 2, 69], M: [26, 4, 43, 1, 44], Q: [24, 6, 19, 2, 20], H: [28, 6, 15, 2, 16] }
};

// returns { version, ecc, mask, text, bytes, codewords: { data, ec }, problems: [] }
function read(modules) {
  const size = modules.length, problems = [];
  assert.strictEqual((size - 17) % 4, 0);
  const version = (size - 17) / 4;
  const m = (r, c) => modules[r][c];
  // both copies of the format information, bit 14 first as written in the specification table
  const bits = list => list.reduce((acc, [r, c]) => (acc << 1) | m(r, c), 0);
  const copy1 = bits([[8, 0], [8, 1], [8, 2], [8, 3], [8, 4], [8, 5], [8, 7], [8, 8], [7, 8], [5, 8], [4, 8], [3, 8], [2, 8], [1, 8], [0, 8]]);
  const copy2 = bits([[size - 1, 8], [size - 2, 8], [size - 3, 8], [size - 4, 8], [size - 5, 8], [size - 6, 8], [size - 7, 8], [8, size - 8], [8, size - 7], [8, size - 6], [8, size - 5], [8, size - 4], [8, size - 3], [8, size - 2], [8, size - 1]]);
  if (copy1 !== copy2) problems.push('the two copies of the format information differ');
  let found = null;
  for (const ecc of 'LMQH') for (let mask = 0; mask < 8; mask++) if (formatWord(LEVEL_BITS[ecc], mask) === copy1) found = { ecc, mask };
  if (!found) { problems.push('no valid format information'); return { version, problems }; }
  assert.strictEqual(m(size - 8, 8), 1, 'the always-dark module');
  if (version >= 7) {
    const v1 = [], v2 = [];
    for (let i = 17; i >= 0; i--) { const a = Math.floor(i / 3), b = size - 11 + (i % 3); v1.push(m(a, b)); v2.push(m(b, a)); }
    const w1 = v1.reduce((x, y) => (x << 1) | y, 0), w2 = v2.reduce((x, y) => (x << 1) | y, 0);
    if (w1 !== versionWord(version) || w2 !== versionWord(version)) problems.push('the version information is wrong');
  }
  // the data modules in the zigzag order, mask removed
  const fn = functionMask(version);
  const stream = [];
  let col = size - 1, up = true;
  while (col > 0) {
    if (col === 6) col--;
    for (let k = 0; k < size; k++) {
      const r = up ? size - 1 - k : k;
      for (const c of [col, col - 1]) if (!fn[r][c]) stream.push(m(r, c) ^ (MASK_FN[found.mask](r, c) ? 1 : 0));
    }
    up = !up; col -= 2;
  }
  const s = STRUCT[version][found.ecc], ecLen = s[0], groups = [];
  for (let i = 1; i < s.length; i += 2) groups.push([s[i], s[i + 1]]);
  const nBlocks = groups.reduce((a, g) => a + g[0], 0), dataTotal = groups.reduce((a, g) => a + g[0] * g[1], 0), total = dataTotal + nBlocks * ecLen;
  assert.ok(stream.length >= total * 8 && stream.length - total * 8 <= 7, 'the module count is the codewords plus at most 7 remainder bits');
  assert.ok(stream.slice(total * 8).every(b => b === 0), 'the remainder bits are zero');
  const words = []; for (let i = 0; i < total; i++) { let w = 0; for (let k = 0; k < 8; k++) w = (w << 1) | stream[i * 8 + k]; words.push(w); }
  // take the interleaving apart
  const lens = []; for (const [n, len] of groups) for (let i = 0; i < n; i++) lens.push(len);
  const blocks = lens.map(() => ({ data: [], ec: [] }));
  let at = 0;
  for (let i = 0; i < Math.max(...lens); i++) for (let b = 0; b < blocks.length; b++) if (i < lens[b]) blocks[b].data.push(words[at++]);
  for (let i = 0; i < ecLen; i++) for (let b = 0; b < blocks.length; b++) blocks[b].ec.push(words[at++]);
  assert.strictEqual(at, total);
  // a block is right when its whole codeword, read as a polynomial, is zero at 1, a, a^2, ... a^(ecLen-1)
  blocks.forEach((b, i) => { const w = b.data.concat(b.ec); for (let k = 0; k < ecLen; k++) if (evalPoly(w, EXP[k]) !== 0) { problems.push('block ' + i + ' fails the Reed-Solomon check'); break; } });
  const data = [].concat(...blocks.map(b => b.data));
  // the message: mode, count, bytes, terminator, pad codewords
  const dbits = data.map(w => w.toString(2).padStart(8, '0')).join('');
  let pos = 0;
  const take = n => { const v = parseInt(dbits.slice(pos, pos + n), 2); pos += n; return v; };
  const mode = take(4);
  let text = null, bytes = null;
  if (mode === 4) {
    const n = take(version <= 9 ? 8 : 16);
    bytes = []; for (let i = 0; i < n; i++) bytes.push(take(8));
    text = Buffer.from(bytes).toString('utf8');
    const term = dbits.slice(pos, pos + 4); if (!/^0*$/.test(term)) problems.push('the terminator is not zeros');
    pos = Math.min(dbits.length, pos + 4); if (pos % 8) pos += 8 - (pos % 8);
    for (let i = pos / 8, pad = 0xec; i < data.length; i++, pad ^= 0xec ^ 0x11) if (data[i] !== pad) { problems.push('a pad codeword is wrong'); break; }
  } else problems.push('the mode is not byte mode');
  return { version, ecc: found.ecc, mask: found.mask, text, bytes, data, ec: [].concat(...blocks.map(b => b.ec)), problems };
}

// ── a second implementation of the four penalty rules, from the specification's wording, on strings ──
function penaltyOf(modules) {
  const size = modules.length, rows = modules.map(r => r.join('')), cols = [];
  for (let c = 0; c < size; c++) cols.push(modules.map(r => r[c]).join(''));
  let n1 = 0;
  for (const line of rows.concat(cols)) for (const m of line.matchAll(/0{5,}|1{5,}/g)) n1 += m[0].length - 2;
  let n2 = 0;
  for (let r = 0; r + 1 < size; r++) for (let c = 0; c + 1 < size; c++) { const q = rows[r][c]; if (rows[r][c + 1] === q && rows[r + 1][c] === q && rows[r + 1][c + 1] === q) n2 += 3; }
  let n3 = 0;
  const overlapping = (line, pat) => { let n = 0; for (let i = line.indexOf(pat); i >= 0; i = line.indexOf(pat, i + 1)) n++; return n; };
  for (const line of rows.concat(cols)) n3 += 40 * (overlapping(line, '10111010000') + overlapping(line, '00001011101'));
  const dark = rows.join('').split('1').length - 1, pct = (dark * 100) / (size * size);
  const n4 = 10 * Math.floor(Math.abs(pct - 50) / 5);
  return n1 + n2 + n3 + n4;
}
// ── 1. published values ──
test('Reed-Solomon codewords match the published examples: "HELLO WORLD" 1-Q and "01234567" 1-M', () => {
  // data codewords 32 91 11 120 209 114 220 77 67 64 236 17 236 and their 13 codewords of error correction (the widely used tutorial worked example)
  assert.deepStrictEqual(QR.rsRemainder([32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236], 13), [168, 72, 22, 82, 217, 54, 156, 0, 46, 15, 180, 122, 16]);
  // the example of ISO/IEC 18004 annex: 01234567 in numeric mode, version 1, level M
  assert.deepStrictEqual(QR.rsRemainder([16, 32, 12, 86, 97, 128, 236, 17, 236, 17, 236, 17, 236, 17, 236, 17], 10), [165, 36, 212, 193, 237, 54, 199, 135, 44, 85]);
});

test('format information words match the specification table (mask 0 of each level), and the BCH code of the reader agrees with the encoder for all 32', () => {
  const b = x => x.toString(2).padStart(15, '0');
  assert.strictEqual(b(QR.formatBits('L', 0)), '111011111000100');
  assert.strictEqual(b(QR.formatBits('M', 0)), '101010000010010');
  assert.strictEqual(b(QR.formatBits('Q', 0)), '011010101011111');
  assert.strictEqual(b(QR.formatBits('H', 0)), '001011010001001');
  for (const e of 'LMQH') for (let k = 0; k < 8; k++) assert.strictEqual(QR.formatBits(e, k), formatWord(LEVEL_BITS[e], k), e + k);
});

test('version information words match the specification table for versions 7 to 10', () => {
  assert.deepStrictEqual([7, 8, 9, 10].map(v => QR.versionBits(v)), [0x07c94, 0x085bc, 0x09a99, 0x0a4d3]);
  for (let v = 7; v <= 10; v++) assert.strictEqual(QR.versionBits(v), versionWord(v));
});

test('byte capacities match the specification table for versions 1 to 10, and the block tables add up to the symbol size', () => {
  const published = { L: [17, 32, 53, 78, 106, 134, 154, 192, 230, 271], M: [14, 26, 42, 62, 84, 106, 122, 152, 180, 213], Q: [11, 20, 32, 46, 60, 74, 86, 108, 130, 151], H: [7, 14, 24, 34, 44, 58, 64, 84, 98, 119] };
  for (const e of 'LMQH') for (let v = 1; v <= 10; v++) {
    assert.strictEqual(QR.capacity(v, e), published[e][v - 1], 'v' + v + e);
    const t = QR.TABLE[v][e], blocks = t.slice(1).reduce((s, g) => s + g[0], 0);
    assert.strictEqual(QR.dataCodewords(v, e) + blocks * t[0], QR.totalCodewords(v), 'v' + v + e + ' codewords in the symbol');
    // the encoder's table and the reader's own copy are the same
    const s = STRUCT[v][e]; assert.deepStrictEqual([t[0]].concat(...t.slice(1)), s, 'table v' + v + e);
  }
  assert.deepStrictEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(QR.totalCodewords), [26, 44, 70, 100, 134, 172, 196, 242, 292, 346]);
});

test('the published "HELLO WORLD" 1-Q codewords placed in a symbol read back as the same codewords, for every mask', () => {
  const data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236], ec = [168, 72, 22, 82, 217, 54, 156, 0, 46, 15, 180, 122, 16];
  for (let mask = 0; mask < 8; mask++) {
    const sym = QR.fromCodewords(data.concat(ec), 1, 'Q', mask);
    assert.strictEqual(sym.size, 21);
    const r = read(sym.modules);
    assert.strictEqual(r.mask, mask);
    assert.strictEqual(r.ecc, 'Q');
    assert.deepStrictEqual(r.data, data);
    assert.deepStrictEqual(r.ec, ec);
    assert.ok(!r.problems.some(p => /Reed-Solomon|format|version/.test(p)), r.problems.join());
  }
});

// ── 2. the reader reads what the encoder wrote ──
test('every version and level reads back exactly, including the longest text each one holds', () => {
  const r = P.mulberry32(18004);
  for (const ecc of 'LMQH') for (let v = 1; v <= 10; v++) {
    const n = QR.capacity(v, ecc), len = v === 1 ? n : QR.capacity(v - 1, ecc) + 1;       // the shortest text that needs this version, and the longest that fits
    for (const k of [len, n]) {
      const text = Array.from({ length: k }, () => String.fromCharCode(33 + Math.floor(r() * 90))).join('');
      const sym = QR.encode(text, { ecc });
      assert.strictEqual(sym.version, v, 'the smallest version that holds ' + k + ' bytes at ' + ecc);
      const got = read(sym.modules);
      assert.deepStrictEqual(got.problems, [], 'v' + v + ecc);
      assert.strictEqual(got.text, text);
      assert.strictEqual(got.version, v); assert.strictEqual(got.ecc, ecc);
      assert.strictEqual(got.mask, sym.mask);
    }
  }
});

test('text of every kind reads back: empty, one letter, the accented, the non-Latin and the emoji, as UTF-8 bytes', () => {
  for (const text of ['', 'A', 'Tube 12 / pUC19', 'Zoë Müller', '日本語のラベル', 'freezer 2, box 4, B3 😀', '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73', 'a'.repeat(100)]) {
    for (const ecc of 'LMQH') {
      const got = read(QR.encode(text, { ecc }).modules);
      assert.deepStrictEqual(got.problems, [], text + ecc);
      assert.strictEqual(got.text, text);
      assert.deepStrictEqual(got.bytes, Array.from(Buffer.from(text, 'utf8')));
    }
  }
});

test('random text of random length reads back at random levels (300 symbols)', () => {
  const r = P.mulberry32(77);
  for (let i = 0; i < 300; i++) {
    const ecc = 'LMQH'[Math.floor(r() * 4)], max = Math.floor(QR.capacity(10, ecc) / 3);
    const bytes = Array.from({ length: Math.floor(r() * (max + 1)) }, () => Math.floor(r() * 256));
    const text = Buffer.from(bytes).toString('utf8');             // arbitrary bytes read as UTF-8 (invalid runs become U+FFFD, which is itself text)
    const sym = QR.encode(text, { ecc });
    const got = read(sym.modules);
    assert.deepStrictEqual(got.problems, [], 'case ' + i);
    assert.strictEqual(got.text, text);
  }
});

test('damage within the correction limit is found by the reader as a failed check, and a flipped data module is never silent', () => {
  const sym = QR.encode('Plate 7 B12', { ecc: 'M' });
  assert.deepStrictEqual(read(sym.modules).problems, []);
  const fn = functionMask(sym.version);
  let flipped = 0;
  for (let r = 0; r < sym.size && flipped < 40; r++) for (let c = 0; c < sym.size && flipped < 40; c++) {
    if (fn[r][c]) continue;
    const bad = sym.modules.map(x => x.slice()); bad[r][c] ^= 1; flipped++;
    const got = read(bad);
    assert.ok(got.problems.length > 0 || got.text !== 'Plate 7 B12', 'a flipped module at ' + r + ',' + c + ' went unnoticed');
  }
});

test('a symbol is refused when the text is too long, and the level must be one of L M Q H', () => {
  assert.throws(() => QR.encode('x'.repeat(272), { ecc: 'L' }), /too long/);
  assert.throws(() => QR.encode('x'.repeat(120), { ecc: 'H' }), /too long/);
  assert.doesNotThrow(() => QR.encode('x'.repeat(271), { ecc: 'L' }));
  assert.throws(() => QR.encode('x', { ecc: 'Z' }), /level/);
});

// ── 3. structure ──
test('function patterns: finder patterns, separators, timing, alignment patterns and the dark module are where the specification puts them', () => {
  for (let v = 1; v <= 10; v++) {
    const sym = QR.encode('x', { minVersion: v, ecc: 'L' }), m = sym.modules, n = sym.size;
    assert.strictEqual(sym.version, v);
    for (const [r0, c0] of [[0, 0], [0, n - 7], [n - 7, 0]]) for (let dr = 0; dr < 7; dr++) for (let dc = 0; dc < 7; dc++) {
      const ring = Math.max(Math.abs(dr - 3), Math.abs(dc - 3));
      assert.strictEqual(m[r0 + dr][c0 + dc], ring === 2 ? 0 : 1, 'finder v' + v);
    }
    for (let i = 8; i < n - 8; i++) { assert.strictEqual(m[6][i], i % 2 === 0 ? 1 : 0, 'row timing'); assert.strictEqual(m[i][6], i % 2 === 0 ? 1 : 0, 'column timing'); }
    for (let i = 0; i < 8; i++) { assert.strictEqual(m[7][i], 0); assert.strictEqual(m[i][7], 0); assert.strictEqual(m[7][n - 1 - i], 0); assert.strictEqual(m[n - 1 - i][7], 0) }
    assert.strictEqual(m[n - 8][8], 1);
    if (v >= 2) { const c = QR.ALIGN[v], last = c[c.length - 1]; for (let dr = -2; dr <= 2; dr++) for (let dc = -2; dc <= 2; dc++) assert.strictEqual(m[last + dr][last + dc], Math.max(Math.abs(dr), Math.abs(dc)) === 1 ? 0 : 1, 'alignment v' + v); }
  }
});

test('the mask chosen has the lowest penalty of the eight, by a second implementation of the four rules', () => {
  const r = P.mulberry32(5);
  for (let i = 0; i < 40; i++) {
    const text = Array.from({ length: 1 + Math.floor(r() * 120) }, () => String.fromCharCode(32 + Math.floor(r() * 95))).join('');
    const ecc = 'LMQH'[i % 4], sym = QR.encode(text, { ecc });
    const ref = read(sym.modules), data = ref.data, ec = ref.ec;
    // rebuild the codewords as the encoder sees them: data blocks, then ec, interleaved again (use the encoder's own function on the read-back data)
    const words = QR.interleave(data, sym.version, ecc);
    const scores = [];
    for (let k = 0; k < 8; k++) scores.push(penaltyOf(QR.fromCodewords(words, sym.version, ecc, k).modules));
    assert.strictEqual(scores[sym.mask], Math.min(...scores), 'text ' + i + ' scores ' + scores.join() + ' chosen ' + sym.mask);
    assert.ok(ec.length > 0);
    assert.strictEqual(penaltyOf(sym.modules), QR.penalty(sym.modules), 'the two penalty implementations agree');
  }
});

test('the SVG has one square of dark modules inside a quiet zone of four modules, and is safe to put in a page', () => {
  const sym = QR.encode('A1', { ecc: 'M' });
  const svg = QR.toSvg(sym, { scale: 3, title: 'a "tube" <1>' });
  assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 29 29" width="87" height="87"/);
  assert.ok(!/<1>|"tube"/.test(svg), 'the title is escaped');
  // every dark module is in the path once: count the unit cells the path draws
  const cells = [...svg.match(/d="([^"]*)"/)[1].matchAll(/M(\d+) (\d+)h(\d+)v1h-\d+z/g)].reduce((s, m) => s + Number(m[3]), 0);
  assert.strictEqual(cells, sym.modules.reduce((s, row) => s + row.reduce((a, b) => a + b, 0), 0));
  const first = svg.match(/M(\d+) (\d+)h/);
  assert.ok(Number(first[1]) >= 4 && Number(first[2]) >= 4, 'nothing is drawn in the quiet zone');
});

// ── labels (the inventory's sheet of tube labels) ──
test('a label sheet: the code of each label reads back, by the reader above, as the identifier (or the name when there is none), and words are escaped', () => {
  const I = require('../app/js/core/inventory.js');
  const ID = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73';
  const entries = [{ name: 'pUC19 <x> & "y"', identifier: ID, location: 'Freezer 2, box 4, B3' }, { name: 'no identifier here', identifier: '', location: '' }, { name: '', identifier: '' }, { name: 'Zoë 日本', identifier: '' }];
  const sheet = I.toLabelSheet(entries, { columns: 2 });
  assert.strictEqual(sheet.count, 3);
  assert.strictEqual(sheet.skipped, 1, 'an entry with no identifier and no name has nothing to put in a code');
  assert.ok(!/<x>|& "y"/.test(sheet.svg), 'names are escaped');
  assert.match(sheet.svg, /viewBox="0 0 80 50" width="80mm" height="50mm"/);
  // take each label's dark modules out of its path and read them with the reader of this file
  const paths = [...sheet.svg.matchAll(/<path d="([^"]*)" fill="#000"\/>/g)].map(m => m[1]);
  assert.strictEqual(paths.length, 3);
  const want = [ID, 'no identifier here', 'Zoë 日本'];
  paths.forEach((d, i) => {
    const sym = QR.encode(want[i], { ecc: 'Q' }), size = sym.size, modules = Array.from({ length: size }, () => Array(size).fill(0));
    for (const m of d.matchAll(/M(\d+) (\d+)h(\d+)v1h-\d+z/g)) for (let k = 0; k < Number(m[3]); k++) modules[Number(m[2]) - 4][Number(m[1]) - 4 + k] = 1;
    const got = read(modules);
    assert.deepStrictEqual(got.problems, [], 'label ' + i);
    assert.strictEqual(got.text, want[i]);
    assert.strictEqual(got.ecc, 'Q');
  });
});
