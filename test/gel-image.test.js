const test = require('node:test');
const assert = require('node:assert');
const A = require('../app/js/core/gel-image.js');

// a small synthetic gel: N lanes, a row of wells, bands at known rows, optionally tilted and/or inverted (dark bands on white)
function gel({ N = 12, w = 640, h = 420, pitch = 46, x0 = 40, bands = null, tilt = 0, invert = false, seed = 5 } = {}) {
  let sd = seed; const rnd = () => { sd = (sd * 1664525 + 1013904223) >>> 0; return sd / 4294967296; };
  const f = new Float32Array(w * h).fill(0.08);
  const ladder = [90, 130, 170, 215, 260, 300];
  const truth = [];
  for (let l = 0; l < N; l++) {
    const cx = x0 + l * pitch, lw = pitch * 0.62, mine = bands ? bands[l] : (l === 0 ? ladder : (l % 3 === 0 ? [] : [140 + (l % 4) * 30, 250]));
    truth.push({ cx, bands: mine });
    for (let y = 0; y < h; y++) for (let x = Math.floor(cx - lw / 2 - 6); x <= Math.ceil(cx + lw / 2 + 6); x++) {
      const xs = x - (y - h / 2) * Math.tan(tilt * Math.PI / 180) * -1;      // positive tilt: the lane tops lean right
      const e = 1 / (1 + Math.exp((Math.abs(xs - cx) - lw / 2) / 1.2)); let v = 0;
      if (y > 24 && y < 36) v += 0.5 * e;                                      // the well
      for (const by of mine) { const dy = y - by; v += 0.55 * e * Math.exp(-dy * dy / 10); }
      if (x >= 0 && x < w) f[y * w + x] += v;
    }
  }
  const g = new Uint16Array(w * h);
  for (let i = 0; i < g.length; i++) { let v = Math.min(1, Math.max(0, f[i] + (rnd() - 0.5) * 0.03)); if (invert) v = 1 - v; g[i] = Math.round(v * 65535); }
  return { g, w, h, truth };
}

test('lanes of a gel with a row of wells are found, count and positions', () => {
  const s = gel(), r = A.detectLanesRobust(s.g, s.w, s.h, 'auto', 0);
  assert.equal(r.pol, 'bright');
  assert.equal(r.n, 12);
  r.lanes.forEach((l, i) => assert.ok(Math.abs(l.x + l.w / 2 - s.truth[i].cx) < 6, 'lane ' + i + ' at ' + (l.x + l.w / 2) + ' expected ' + s.truth[i].cx));
  assert.ok(r.y0 > 30 && r.y0 < 80, 'lanes start below the wells: ' + r.y0);
  assert.ok(r.y1 > 300 && r.y1 <= 420, 'and end after the last band, running on down the gel: ' + r.y1);
});

test('the same gel shown dark on white gives the same lanes', () => {
  const s = gel({ invert: true }), r = A.detectLanesRobust(s.g, s.w, s.h, 'auto', 0);
  assert.equal(r.pol, 'dark');
  assert.equal(r.n, 12);
});

test('a given lane count is respected', () => {
  const s = gel({ N: 8 }), r = A.detectLanesRobust(s.g, s.w, s.h, 'auto', 8);
  assert.equal(r.n, 8);
});

test('bands are found in the lanes, near where they are', () => {
  const s = gel(), r = A.detectLanesRobust(s.g, s.w, s.h, 'bright', 0), F = A.features(s.g, s.w, s.h, 'bright');
  const profs = r.lanes.map(l => A.prepProfile(A.laneProfile(s.g, s.w, s.h, 'bright', { x: l.x, w: l.w, y0: r.y0, y1: r.y1 }), 0.08, true));
  const bands = A.findBandsT(profs, 50, F);
  assert.equal(bands[0].length, 6);                                           // the ladder lane
  bands[0].forEach((b, i) => assert.ok(Math.abs(b.yc - [90, 130, 170, 215, 260, 300][i]) < 5));
  assert.equal(bands[3].length, 0);                                           // an empty lane
  assert.equal(bands[1].length, 2);
});

test('lean of the lanes is measured, positive when the tops lean right', () => {
  const lean = A.detectLanesRobust, s = gel({ tilt: 3 });
  const r = lean(s.g, s.w, s.h, 'auto', 0);
  assert.ok(Math.abs(r.angle - 3) <= 1, 'angle ' + r.angle);
  const s2 = gel({ tilt: -3 }), r2 = lean(s2.g, s2.w, s2.h, 'auto', 0);
  assert.ok(Math.abs(r2.angle + 3) <= 1, 'angle ' + r2.angle);
});

test('pure helpers: baseline stays under the data, peaks report prominence', () => {
  const a = Float32Array.from({ length: 200 }, (_, i) => 0.2 + (i === 100 ? 1 : 0) + (i > 60 && i < 140 ? 0.1 : 0));
  const b = A.baseline(a, 10);
  for (let i = 0; i < a.length; i++) assert.ok(b[i] <= a[i] + 1e-6);
  const p = A.peaks(A.gauss(a, 1)).sort((x, y) => y.prom - x.prom)[0];
  assert.ok(Math.abs(p.i - 100) <= 1 && p.prom > 0.3);
  assert.equal(A.median([3, 1, 2]), 2);
});

// ---- which way round are the bands? (Auto polarity) ----
// the gel() picture above has light bands on dark; `inv` flips it. Extras make it harder the way real photographs are.
function harder(s, { haze = false, frame = null, smear = false, noise = 0 } = {}) {
  const { g, w, h } = s, out = new Uint16Array(g.length); let sd = 99; const rnd = () => { sd = (sd * 1664525 + 1013904223) >>> 0; return sd / 4294967296; };
  const base = Float32Array.from(g, v => v / 65535);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let v = base[y * w + x];
    if (haze) { const dx = (x - w / 2) / w, dy = (y - h / 2) / h; v += 0.12 * Math.exp(-(dx * dx + dy * dy) * 6) - 0.1 * (y / h); }          // a glow in the middle, darker towards the bottom
    if (smear) { const dx = (x - w * 0.6) / 60, dy = (y - h * 0.7) / 40; v += 0.35 * Math.exp(-(dx * dx + dy * dy)); }                         // a big soft blob in the band direction
    if (noise) v += (rnd() - 0.5) * noise;
    out[y * w + x] = Math.round(Math.min(1, Math.max(0, v)) * 65535);
  }
  if (frame !== null) for (let y = 0; y < h; y++) { for (let x = 0; x < w * 0.08; x++) out[y * w + x] = frame; for (let x = Math.floor(w * 0.9); x < w; x++) out[y * w + x] = frame; }   // flat black or white margins
  return { g: out, w, h };
}
const flip = s => ({ g: Uint16Array.from(s.g, v => 65535 - v), w: s.w, h: s.h });

test('Auto polarity: light bands on dark and dark bands on light, plain', () => {
  const s = gel({ N: 12 });
  assert.equal(A.polarityEvidence(s.g, s.w, s.h).pol, 'bright');
  const f = flip(s); assert.equal(A.polarityEvidence(f.g, f.w, f.h).pol, 'dark');
});

test('Auto polarity: haze, vignetting, noise and a big smear do not fool it, either way round', () => {
  for (const opts of [{ haze: true }, { haze: true, noise: 0.05 }, { smear: true }, { haze: true, smear: true, noise: 0.04 }]) {
    const s = harder(gel({ N: 12, seed: 3 }), opts);
    assert.equal(A.polarityEvidence(s.g, s.w, s.h).pol, 'bright', JSON.stringify(opts));
    const f = flip(s); assert.equal(A.polarityEvidence(f.g, f.w, f.h).pol, 'dark', 'inverted ' + JSON.stringify(opts));
  }
});

test('Auto polarity: a saturated black or white frame round the gel does not count', () => {
  // dark bands on a light gel with black margins used to look like "a dark picture", i.e. light bands
  const dark = flip(gel({ N: 12, w: 800, x0: 110 })), framedBlack = harder(dark, { frame: 0, noise: 0.04 }), framedWhite = harder(dark, { frame: 65535, noise: 0.04 });
  { const e = A.polarityEvidence(framedBlack.g, framedBlack.w, framedBlack.h); assert.equal(e.pol, 'dark', JSON.stringify(e)); }
  { const e = A.polarityEvidence(framedWhite.g, framedWhite.w, framedWhite.h); assert.equal(e.pol, 'dark', JSON.stringify(e)); }
  const bright = gel({ N: 12, w: 800, x0: 110 }), b1 = harder(bright, { frame: 65535, noise: 0.04 }), b2 = harder(bright, { frame: 0, noise: 0.04 });
  assert.equal(A.polarityEvidence(b1.g, b1.w, b1.h).pol, 'bright');
  assert.equal(A.polarityEvidence(b2.g, b2.w, b2.h).pol, 'bright');
});

test('Auto polarity: lanes found with Auto are the lanes found when the right polarity is named', () => {
  for (const s of [gel({ N: 12 }), flip(gel({ N: 12 })), harder(flip(gel({ N: 12, seed: 8 })), { haze: true, noise: 0.03 })]) {
    const a = A.detectLanesRobust(s.g, s.w, s.h, 'auto', 0), b = A.detectLanesRobust(s.g, s.w, s.h, a.pol, 0);
    assert.equal(a.n, b.n);
    assert.ok(a.n >= 11);
  }
});

test('Auto polarity: a blank picture gives an answer and zero confidence rather than an error', () => {
  const g = new Uint16Array(200 * 150).fill(30000), r = A.polarityEvidence(g, 200, 150);
  assert.ok(r.pol === 'bright' || r.pol === 'dark');
  assert.ok(r.conf <= 0.1);
});

test('lanes run down to the end of the gel, not just to the last band', () => {
  // the same gel, with a dark frame under it from row 340 down: the lanes should stop where the gel does
  const s = gel({ h: 420 });
  for (let y = 340; y < s.h; y++) for (let x = 0; x < s.w; x++) s.g[y * s.w + x] = 1500;
  const r = A.detectLanesRobust(s.g, s.w, s.h, 'bright', 0);
  assert.ok(r.y1 >= 315 && r.y1 <= 345, 'ends at the gel edge: ' + r.y1);
  assert.ok(r.y0 > 30 && r.y0 < 80, 'and starts under the wells: ' + r.y0);
});

test('sizes from markers: log-linear between markers, flagged outside them', () => {
  const kd = [100, 50, 25, 10];                                  // a ladder that runs evenly in log size
  const markers = kd.map((size, i) => ({ rf: 0.1 + i * 0.2, size }));
  const r = A.sizeFromMarkers(markers, [0.1, 0.2, 0.3, 0.05, 0.9]);
  assert.ok(Math.abs(r[0].size - 100) < 1e-9 && !r[0].outside);
  assert.ok(Math.abs(r[2].size - 50) < 1e-9);                    // a marker is read back as itself
  assert.ok(r[1].size < 100 && r[1].size > 50);                  // between 100 and 50
  assert.ok(Math.abs(r[1].size - Math.sqrt(100 * 50)) < 1e-9);    // halfway in log
  assert.ok(r[3].outside && r[3].size > 100 && r[4].outside && r[4].size < 10);
  assert.strictEqual(A.sizeFromMarkers([{ rf: 0.3, size: 10 }], [0.3]), null);
  assert.deepStrictEqual(A.parseSizes('25, 100 50;oops 10'), [100, 50, 25, 10]);
  assert.ok(A.PROTEIN_LADDERS.every(l => l.sizes.every((v, i, a) => !i || v < a[i - 1])));
});
