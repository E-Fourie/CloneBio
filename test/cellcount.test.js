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

test('a large picture is counted, and positions are in its own pixels (the speed is a budget in test/perf)', () => {
  const W = 2400, H = 1800, cs = centres(300, W, H, 40, 25, 14);
  const img = picture(W, H, (x, y) => { let v = 20; for (const [cx, cy] of cs) if (Math.abs(x - cx) < 12 && Math.abs(y - cy) < 12 && Math.hypot(x - cx, y - cy) < 11) v = 200; return [v, v, v]; });
  const res = C.analyse(img, { mode: 'fluor-gray', minArea: 60 });
  assert.strictEqual(res.count, 300); assert.ok(res.scale >= 2);
  assert.ok(res.cells.every(c => cs.some(([x, y]) => Math.hypot(c.x - x, c.y - y) < 4)), 'positions are in full-size pixels');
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

// A photograph of a counting chamber, in the way these go wrong: cells that touch, bright grid lines across the
// field, light that falls off to one corner, and debris. Each cell is a disc with a darker rim, as it looks down a
// microscope. `mode: 'round'` is the way of counting meant for this.
function chamber(W, H, cells, opt) {
  const o = Object.assign({ grid: 110, debris: [], seed: 31, rim: 55, inside: 18 }, opt || {});
  const r = rng(o.seed);
  return picture(W, H, (x, y) => {
    let v = 182 - 26 * (x / W) - 16 * (y / H) + noise(r) * 2.5;                       // the field, dimmer to one corner
    if (o.grid && (Math.abs((x % o.grid) - o.grid / 2) < 1.6 || Math.abs((y % o.grid) - o.grid / 2) < 1.6)) v += 46;   // the bright grid
    for (const [cx, cy, rad] of cells) {
      const d = Math.hypot(x - cx, y - cy);
      if (d > rad + 1) continue;
      v -= d > rad - 3.5 ? o.rim : o.inside - 10 * Math.cos(d * 0.9);                  // a dark rim, a mottled inside
    }
    for (const [dx, dy, dr] of o.debris) if (Math.hypot(x - dx, y - dy) < dr) v -= 60;  // a dark speck
    return [clamp(v), clamp(v), clamp(v + 6)];
  });
}

test('round cells on a bright field are counted one by one, even where they touch', () => {
  const rad = 17, cs = centres(26, 700, 520, 2.3 * rad, 30, 41).map(([x, y]) => [x, y, rad]);
  const touching = [[180, 430, rad], [180 + 1.9 * rad, 430, rad]];                      // a touching pair, well away from the rest
  const all = cs.filter(c => touching.every(t => Math.hypot(c[0] - t[0], c[1] - t[1]) > 4 * rad)).concat(touching);
  const res = C.analyse(chamber(700, 520, all), { mode: 'round', maxSide: 900 });
  assert.strictEqual(res.count, all.length, 'every cell, counted once');
  const near = c => all.some(([x, y]) => Math.hypot(c.x - x, c.y - y) < rad * 0.5);
  assert.ok(res.cells.every(near), 'each count sits on a cell');
  for (const t of touching) assert.ok(res.cells.some(c => Math.hypot(c.x - t[0], c.y - t[1]) < rad * 0.5), 'the touching pair is two cells');
});

test('round cells: the size of a cell is worked out from the picture, and can be given instead', () => {
  const rad = 21, cs = centres(18, 640, 480, 2.4 * rad, 34, 42).map(([x, y]) => [x, y, rad]);
  const img = chamber(640, 480, cs);
  const res = C.analyse(img, { mode: 'round', maxSide: 900 });
  assert.strictEqual(res.count, cs.length);
  assert.ok(Math.abs(res.cellSize - 2 * rad) <= 0.45 * rad, 'the size it worked out is about right: ' + res.cellSize.toFixed(1) + ' for ' + 2 * rad);
  const ds = res.cells.map(c => c.d).sort((a, b) => a - b), med = ds[ds.length >> 1];
  assert.ok(Math.abs(med - 2 * rad) <= 0.3 * rad, 'each cell is measured at about its own size: ' + med.toFixed(1));
  assert.strictEqual(C.analyse(img, { mode: 'round', size: 2 * rad, maxSide: 900 }).count, cs.length, 'the same count when the size is given');
});

test('round cells: grid lines and debris are not counted, and what was left out says why', () => {
  const rad = 18, cs = centres(14, 640, 480, 2.4 * rad, 40, 43).map(([x, y]) => [x, y, rad]);
  const debris = centres(10, 640, 480, 30, 30, 44).filter(p => cs.every(c => Math.hypot(c[0] - p[0], c[1] - p[1]) > 2.4 * rad)).map(([x, y]) => [x, y, 5]);
  const res = C.analyse(chamber(640, 480, cs, { debris, grid: 90 }), { mode: 'round', maxSide: 900 });
  assert.strictEqual(res.count, cs.length, 'the cells, and neither the grid nor the specks');
  assert.ok(res.cells.every(c => cs.some(([x, y]) => Math.hypot(c.x - x, c.y - y) < rad * 0.5)));
  assert.ok((res.rejected || []).every(c => ['not round', 'small', 'large'].includes(c.reason)), 'everything left out says why');
});

test('round cells: a cell on a grid line is still counted, and the count holds when the picture is dim or noisy', () => {
  const rad = 19, grid = 100;
  const cs = centres(12, 600, 460, 2.5 * rad, 36, 45).map(([x, y]) => [Math.round(x / grid) * grid + grid / 2, y, rad])   // every cell sits on a line
    .filter((c, i, a) => a.every((o, j) => j >= i || Math.hypot(o[0] - c[0], o[1] - c[1]) > 2.5 * rad));
  assert.ok(cs.length >= 8);
  assert.strictEqual(C.analyse(chamber(600, 460, cs, { grid }), { mode: 'round', maxSide: 900 }).count, cs.length, 'cells lying on the grid');
  assert.strictEqual(C.analyse(chamber(600, 460, cs, { grid, rim: 30, inside: 10 }), { mode: 'round', maxSide: 900 }).count, cs.length, 'a dim picture');
});

test('round cells: a patch of background between close grid lines is not a cell', () => {
  // the finely ruled part of a counting chamber: lines about a cell's width apart, whose edges point at each other
  const rad = 16, cs = centres(9, 600, 460, 2.6 * rad, 44, 46).filter(([x]) => x > 300).map(([x, y]) => [x, y, rad]);
  const img = picture(600, 460, (x, y) => {
    let v = 180 - 18 * (x / 600);
    if (x < 300 && Math.abs((x % 34) - 17) < 1.5) v += 44;              // close lines, on the left half only
    if (Math.abs((y % 150) - 75) < 1.5) v += 40;
    for (const [cx, cy, r] of cs) { const d = Math.hypot(x - cx, y - cy); if (d <= r + 1) v -= d > r - 3.5 ? 55 : 14; }
    return [clamp(v), clamp(v), clamp(v)];
  });
  const res = C.analyse(img, { mode: 'round', maxSide: 900 });
  assert.strictEqual(res.count, cs.length, 'the cells on the right, and nothing between the lines on the left');
  assert.ok(res.cells.every(c => c.x > 280), 'nothing is counted in the ruled part');
});
