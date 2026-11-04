const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/cellcount.js');

// Pictures made from scratch, with a known number of cells: seeded noise, uneven light, and cells in a few looks.
const rng = seed => { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; };
function picture(w, h, fill) { const data = new Uint8ClampedArray(w * h * 4); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const c = fill(x, y), o = (y * w + x) * 4; data[o] = c[0]; data[o + 1] = c[1]; data[o + 2] = c[2]; data[o + 3] = 255; } return { width: w, height: h, data }; }
// non-overlapping centres, at least `gap` apart and `margin` from the edges
function centres(n, w, h, gap, margin, seed) {
  const r = rng(seed), out = []; let tries = 0;
  while (out.length < n && tries++ < 20000) { const x = margin + r() * (w - 2 * margin), y = margin + r() * (h - 2 * margin); if (out.every(c => Math.hypot(c[0] - x, c[1] - y) >= gap)) out.push([x, y]); }
  return out;
}
const noise = r => (r() - 0.5) * 2;
const clamp = v => Math.max(0, Math.min(255, v));

test('bright cells on a dark field are counted, whatever the uneven background', () => {
  const cs = centres(40, 600, 450, 40, 25, 1), r = rng(2);
  const img = picture(600, 450, (x, y) => {
    let v = 20 + 25 * (x / 600) + noise(r) * 6;                        // a dark field that grows brighter to one side, with noise
    for (const [cx, cy] of cs) { const d = Math.hypot(x - cx, y - cy); if (d < 11) v += 180 * Math.exp(-(d * d) / 150) + 30; }
    return [0, 0, clamp(v)];
  });
  const res = C.analyse(img, { mode: 'fluor-blue', minArea: 30 });
  assert.strictEqual(res.count, 40);
  const near = c => cs.some(([x, y]) => Math.hypot(c.x - x, c.y - y) < 3);
  assert.ok(res.cells.every(near), 'each count sits on a cell');
});

test('touching cells are one blob until they are split, then two', () => {
  const pairs = centres(12, 600, 450, 70, 40, 3).map(([x, y]) => [[x - 8, y], [x + 8, y]]);
  const img = picture(600, 450, (x, y) => { let v = 15; for (const p of pairs) for (const [cx, cy] of p) if (Math.hypot(x - cx, y - cy) < 11) v = 210; return [v, v, v]; });
  assert.strictEqual(C.analyse(img, { mode: 'fluor-gray', split: 0, shape: 'off' }).count, 12);
  // left joined with the shape check on, a pair is a lopsided blob and is left out rather than counted as one cell
  assert.strictEqual(C.analyse(img, { mode: 'fluor-gray', split: 0 }).count, 0);
  const split = C.analyse(img, { mode: 'fluor-gray', split: 6 }).count;
  assert.ok(Math.abs(split - 24) <= 1, 'split into pairs: ' + split);
  // single round cells are not cut in two by the same setting
  const single = picture(600, 450, (x, y) => { let v = 15; for (const [cx, cy] of centres(30, 600, 450, 45, 30, 4)) if (Math.hypot(x - cx, y - cy) < 12) v = 210; return [v, v, v]; });
  assert.strictEqual(C.analyse(single, { mode: 'fluor-gray', split: 6 }).count, 30);
});

test('dark cells on a bright field, with uneven light', () => {
  const cs = centres(35, 600, 450, 38, 25, 5), r = rng(6);
  const img = picture(600, 450, (x, y) => { let v = 200 - 40 * (y / 450) + noise(r) * 5; for (const [cx, cy] of cs) if (Math.hypot(x - cx, y - cy) < 10) v -= 110; v = clamp(v); return [v, v, v]; });
  assert.strictEqual(C.analyse(img, { mode: 'dark', bg: 40 }).count, 35);
});

test('green cells on a bright field are told from grey debris and a coloured background', () => {
  const cs = centres(25, 600, 450, 45, 28, 7), junk = centres(15, 600, 450, 30, 20, 8), r = rng(9);
  const img = picture(600, 450, (x, y) => {
    let c = [190 + noise(r) * 4 - 25 * (x / 600), 185 + noise(r) * 4, 170 + noise(r) * 4];
    for (const [cx, cy] of junk) if (Math.hypot(x - cx, y - cy) < 7 && !cs.some(([a, b]) => Math.hypot(a - cx, b - cy) < 40)) c = [90, 90, 90];
    for (const [cx, cy] of cs) if (Math.hypot(x - cx, y - cy) < 12) c = [70, 160, 60];
    return c;
  });
  assert.strictEqual(C.analyse(img, { mode: 'green', bg: 40 }).count, 25);
});

test('clear cells on a bright field are counted from their edge', () => {
  const cs = centres(20, 600, 450, 50, 30, 10), r = rng(11);
  const img = picture(600, 450, (x, y) => {
    let v = 150 + noise(r) * 3;
    for (const [cx, cy] of cs) { const d = Math.hypot(x - cx, y - cy); if (d < 15) v = d > 12 ? 70 : 160; else if (d < 18) v = 185; }   // a dark rim, a bright halo outside it, a clear middle
    return [v, v, v];
  });
  const res = C.analyse(img, { mode: 'clear', bg: 30, minArea: 60 });
  assert.ok(Math.abs(res.count - 20) <= 1, 'counted ' + res.count);
});

test('live and dead cells are counted in the green and red channels', () => {
  const live = centres(15, 600, 450, 45, 28, 12), dead = centres(5, 600, 450, 45, 28, 13).filter(d => live.every(l => Math.hypot(l[0] - d[0], l[1] - d[1]) > 40));
  const img = picture(600, 450, (x, y) => { const c = [8, 10, 8]; for (const [cx, cy] of live) if (Math.hypot(x - cx, y - cy) < 11) c[1] = 220; for (const [cx, cy] of dead) if (Math.hypot(x - cx, y - cy) < 11) c[0] = 220; return c; });
  const res = C.analyse(img, { mode: 'livedead' });
  assert.strictEqual(res.live, 15); assert.strictEqual(res.dead, dead.length);
  assert.strictEqual(res.cells.filter(c => c.kind === 'live').length, 15);
});

test('a large picture is counted quickly, and positions are in its own pixels', () => {
  const W = 2400, H = 1800, cs = centres(300, W, H, 40, 25, 14);
  const img = picture(W, H, (x, y) => { let v = 20; for (const [cx, cy] of cs) if (Math.abs(x - cx) < 12 && Math.abs(y - cy) < 12 && Math.hypot(x - cx, y - cy) < 11) v = 200; return [v, v, v]; });
  const t0 = Date.now(), res = C.analyse(img, { mode: 'fluor-gray', minArea: 60 }), ms = Date.now() - t0;
  assert.strictEqual(res.count, 300); assert.ok(res.scale >= 2);
  assert.ok(res.cells.every(c => cs.some(([x, y]) => Math.hypot(c.x - x, c.y - y) < 4)), 'positions are in full-size pixels');
  assert.ok(ms < 4000, 'took ' + ms + ' ms');
});

test('a picture with no cells has a count of zero, and a plain one does not crash', () => {
  const flat = picture(200, 150, () => [30, 30, 30]);
  assert.strictEqual(C.analyse(flat, { mode: 'fluor-gray' }).count, 0);
  assert.strictEqual(C.analyse(flat, { mode: 'clear' }).count, 0);
  assert.strictEqual(C.analyse(picture(5, 5, () => [0, 0, 0]), { mode: 'dark' }).count, 0);
});

test('black point, white point and gamma change the picture the way they say, and counting follows them', () => {
  assert.strictEqual(C.levelsLut({ black: 0, white: 255, gamma: 1 }), null);
  const lut = C.levelsLut({ black: 50, white: 150, gamma: 1 });
  assert.deepStrictEqual([lut[0], lut[50], lut[100], lut[150], lut[255]], [0, 0, 128, 255, 255]);
  const lighter = C.levelsLut({ black: 0, white: 255, gamma: 2 }), darker = C.levelsLut({ black: 0, white: 255, gamma: 0.5 });
  assert.ok(lighter[128] > 128 && darker[128] < 128, 'gamma above 1 lightens the middle tones');
  // a haze brighter than the cells' own glow hides them; raising the black point removes the haze
  const cs = centres(20, 400, 300, 40, 25, 7), r = rng(8);
  const img = picture(400, 300, (x, y) => {
    let v = 70 + noise(r) * 3;
    for (const [cx, cy] of cs) { const d = Math.hypot(x - cx, y - cy); if (d < 10) v += 40 * Math.exp(-(d * d) / 60); }
    return [0, 0, v];
  });
  const res = C.analyse(img, { mode: 'fluor-blue', minArea: 30, levels: { black: 65, white: 130, gamma: 1 } });
  assert.strictEqual(res.count, 20);
});

test('a picture down an eyepiece: the dark ring round the field is not counted as cells, and the cells inside are', () => {
  const W = 500, H = 500, cx = 250, cy = 250, R = 200, r = rng(11), cs = centres(30, W, H, 34, 20, 5).filter(([x, y]) => Math.hypot(x - cx, y - cy) < R - 40);
  const img = picture(W, H, (x, y) => {
    const d = Math.hypot(x - cx, y - cy), k = Math.max(0, Math.min(1, (d - (R - 6)) / 12));          // 0 inside the field, 1 in the ring, a soft rim between
    let c = [205 + noise(r) * 3, 198 + noise(r) * 3, 160 + noise(r) * 3];
    if (x < 120) c = [c[0] - 60, c[1] - 110, c[2] - 20];                                                // a purple patch of the field
    for (const [px, py] of cs) { const q = Math.hypot(x - px, y - py); if (q < 11) c = [175, 205, 70]; }
    return [c[0] * (1 - k) + 30 * k, c[1] * (1 - k) + 25 * k, c[2] * (1 - k) + 45 * k];
  });
  const res = C.analyse(img, { mode: 'green', minArea: Math.PI * 49, bg: 60, split: 8 });
  assert.ok(res.field, 'the field is found');
  assert.strictEqual(res.count, cs.length);
});

test('green cells are counted by colour, and faint colourless round ones are added by a second look that can be switched off', () => {
  const W = 500, H = 400, green = centres(25, W, H, 36, 20, 21), pale = centres(10, W, H, 36, 20, 22).filter(p => green.every(g => Math.hypot(g[0] - p[0], g[1] - p[1]) > 40)), r = rng(23);
  const img = picture(W, H, (x, y) => {
    let c = [205 + noise(r) * 2, 198 + noise(r) * 2, 165 + noise(r) * 2];
    for (const [px, py] of green) { const q = Math.hypot(x - px, y - py); if (q < 11) c = [170, 205, 70]; }
    for (const [px, py] of pale) { const q = Math.hypot(x - px, y - py); if (q < 11) c = [170, 163, 132]; }      // darker than the field, no green in it
    return c;
  });
  const base = { mode: 'green', minArea: Math.PI * 49, bg: 60, split: 8 };
  assert.strictEqual(C.analyse(img, Object.assign({ pale: false }, base)).count, green.length);
  const res = C.analyse(img, base);
  assert.strictEqual(res.count, green.length + pale.length);
  assert.strictEqual(res.cells.filter(c => c.kind === 'pale').length, pale.length);
});
