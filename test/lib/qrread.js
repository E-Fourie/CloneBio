// A QR reader that shares no code with the encoder (app/js/core/qr.js): used by test/qr.test.js and the real-window checks in test/e2e.
const assert = require('node:assert');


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


module.exports = { read, formatWord, versionWord, functionMask, STRUCT, LEVEL_BITS };
