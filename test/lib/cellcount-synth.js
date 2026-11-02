// Pictures for testing the cell counter: cells with a known place, in four looks, with blur, noise, uneven light, dust, debris, fibres, a counting-chamber grid,
// and cells that are broken or oddly shaped (which should not be counted). Seeded, so every run is the same.
// Pictures with a known set of cells and every kind of mess a real prep has.
const rngOf = seed => { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; };
function gauss(r) { return Math.sqrt(-2 * Math.log(r() + 1e-12)) * Math.cos(2 * Math.PI * r()); }
function boxBlur3(a, w, h, rad) {            // three box passes ~ a gaussian
  if (rad < 1) return a; let src = a;
  for (let pass = 0; pass < 3; pass++) {
    const tmp = new Float32Array(w * h), out = new Float32Array(w * h);
    for (let y = 0; y < h; y++) { let sum = 0, cnt = 0; for (let i = -rad; i <= rad; i++) { const x = Math.min(w - 1, Math.max(0, i)); sum += src[y * w + x]; cnt++; } for (let x = 0; x < w; x++) { tmp[y * w + x] = sum / cnt; const add = Math.min(w - 1, x + rad + 1), sub = Math.max(0, x - rad); sum += src[y * w + add] - src[y * w + sub]; } }
    for (let x = 0; x < w; x++) { let sum = 0, cnt = 0; for (let i = -rad; i <= rad; i++) { const y = Math.min(h - 1, Math.max(0, i)); sum += tmp[y * w + x]; cnt++; } for (let y = 0; y < h; y++) { out[y * w + x] = sum / cnt; const add = Math.min(h - 1, y + rad + 1), sub = Math.max(0, y - rad); sum += tmp[add * w + x] - tmp[sub * w + x]; } }
    src = out;
  }
  return src;
}
function make(o) {
  o = Object.assign({ w: 800, h: 600, kind: 'fluor', n: 60, rmin: 9, rmax: 14, blur: 0, noise: 4, dust: 0, debris: 0, fibers: 0, grid: false, vignette: 0, dim: 0, pairs: 0, broken: 0, odd: 0, seed: 1 }, o);
  const { w, h } = o, r = rngOf(o.seed), N = w * h;
  const R = new Float32Array(N), G = new Float32Array(N), B = new Float32Array(N), cells = [];
  const bg = o.kind === 'fluor' ? [10, 12, 14] : [188, 184, 172];
  for (let i = 0; i < N; i++) { R[i] = bg[0]; G[i] = bg[1]; B[i] = bg[2]; }
  const disc = (cx, cy, rad, f) => { const x0 = Math.max(0, Math.floor(cx - rad - 2)), x1 = Math.min(w - 1, Math.ceil(cx + rad + 2)), y0 = Math.max(0, Math.floor(cy - rad - 2)), y1 = Math.min(h - 1, Math.ceil(cy + rad + 2)); for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) { const d = Math.hypot(x - cx, y - cy); if (d <= rad + 1) f(y * w + x, d, Math.max(0, Math.min(1, rad + 0.5 - d))); } };
  // cells
  const place = [], junkCells = [];
  const free = (x, y, rad, gap) => place.every(p => Math.hypot(p.x - x, p.y - y) >= p.r + rad + gap);
  let tries = 0;
  while (place.length < o.n && tries++ < 50000) {
    const rad = o.rmin + r() * (o.rmax - o.rmin), x = 20 + r() * (w - 40), y = 20 + r() * (h - 40);
    if (free(x, y, rad, 4)) place.push({ x, y, r: rad });
  }
  for (let k = 0; k < o.pairs; k++) {        // a touching neighbour for some cells
    const p = place[k * 3 % place.length], ang = r() * 6.28, rad = o.rmin + r() * (o.rmax - o.rmin), x = p.x + Math.cos(ang) * (p.r + rad - 2), y = p.y + Math.sin(ang) * (p.r + rad - 2);
    if (x > 15 && y > 15 && x < w - 15 && y < h - 15 && free(x, y, rad, -4) ) place.push({ x, y, r: rad });
  }
  // the last `broken` + `odd` of the cells are not good ones: broken (a bite out of the edge, or a gap in a clear cell's ring) or an odd, stretched shape
  const bad = o.broken + o.odd; place.forEach((c, k) => { const j = k - (Math.min(place.length, o.n) - bad); if (j >= 0 && j < o.broken) c.broken = true; else if (j >= o.broken && j < bad) c.odd = true; });
  for (const c of place) {
    const strength = o.dim ? 1 - o.dim * r() : 1;       // some cells are dim
    if (c.broken || c.odd) junkCells.push({ x: c.x, y: c.y, r: c.r }); else cells.push({ x: c.x, y: c.y, r: c.r });
    const ang0 = r() * 6.28, bx = c.x + Math.cos(ang0) * c.r * 0.75, by = c.y + Math.sin(ang0) * c.r * 0.75;
    const rad2 = c.odd ? c.r * 1.35 : c.r;
    disc(c.x, c.y, rad2, (i, d0, a0) => {
      const px = i % w, py = (i - px) / w;
      let d = d0, a = a0;
      if (c.odd) { const dx = (px - c.x), dy = (py - c.y); const e = Math.hypot(dx * 0.55, dy * 1.3); d = e * c.r / 1.0; a = Math.max(0, Math.min(1, c.r + 0.5 - d)); if (a <= 0) return; }
      if (c.broken && o.kind !== 'clear' && Math.hypot(px - bx, py - by) < c.r * 0.62) return;      // a bite out of the cell
      let brokenRim = c.broken && o.kind === 'clear' && Math.abs(((Math.atan2(py - c.y, px - c.x) - ang0 + 9.42) % 6.28) - 3.14) < 0.95;   // a gap in the ring
      if (o.kind === 'fluor') { const v = 190 * strength * a * (1 - 0.35 * (d / c.r) ** 2); R[i] += v * 0.15; G[i] += v; B[i] += v * 0.2; }
      else if (o.kind === 'dark') { const v = 120 * strength * a; R[i] -= v; G[i] -= v; B[i] -= v; }
      else if (o.kind === 'green') { const t = a * strength; R[i] += (70 - R[i]) * t; G[i] += (150 - G[i]) * t; B[i] += (58 - B[i]) * t; }
      else if (o.kind === 'clear') { const rim = d > c.r - 3 && !brokenRim ? 1 : 0; const v = (rim * -85 + (1 - rim) * 6) * a * strength; R[i] += v; G[i] += v; B[i] += v; if (d <= c.r + 2.5 && d > c.r - 0.5 && !brokenRim) { R[i] += 22 * strength; G[i] += 22 * strength; B[i] += 22 * strength; } }
    });
  }
  // dust and debris
  for (let k = 0; k < o.dust; k++) {
    const x = r() * w, y = r() * h, rad = 1 + r() * 2.5, v = 40 + r() * 140;
    disc(x, y, rad, (i, d, a) => { if (o.kind === 'fluor') { G[i] += v * a * 0.9; R[i] += v * a * 0.4; B[i] += v * a * 0.6; } else { const dd = v * 0.6 * a; R[i] -= dd; G[i] -= dd; B[i] -= dd; } });
  }
  for (let k = 0; k < o.debris; k++) {
    const x = r() * w, y = r() * h, parts = 3 + Math.floor(r() * 3), v = 50 + r() * 110;
    for (let q = 0; q < parts; q++) { const px = x + gauss(r) * 6, py = y + gauss(r) * 6, rad = 4 + r() * 6; disc(px, py, rad, (i, d, a) => { if (o.kind === 'fluor') { G[i] += v * a * 0.8; R[i] += v * a * 0.5; B[i] += v * a * 0.3; } else { const dd = v * 0.8 * a; R[i] -= dd * 1.0; G[i] -= dd * 0.9; B[i] -= dd * 0.8; } }); }
  }
  for (let k = 0; k < o.fibers; k++) {
    const x = r() * w, y = r() * h, ang = r() * 6.28, len = 60 + r() * 120, wd = 1 + r() * 1.8, v = 70 + r() * 90;
    for (let t = 0; t < len; t += 0.7) { const px = x + Math.cos(ang) * t + Math.sin(t / 9) * 2, py = y + Math.sin(ang) * t; disc(px, py, wd, (i, d, a) => { if (o.kind === 'fluor') { G[i] += v * a * 0.6; B[i] += v * a * 0.6; R[i] += v * a * 0.4; } else { const dd = v * 0.7 * a; R[i] -= dd; G[i] -= dd; B[i] -= dd; } }); }
  }
  if (o.grid) for (let x = 60; x < w; x += 190) for (let y = 0; y < h; y++) for (let t = 0; t < 2; t++) { const i = y * w + x + t; R[i] -= 90; G[i] -= 90; B[i] -= 90; }
  if (o.grid) for (let y = 70; y < h; y += 190) for (let x = 0; x < w; x++) for (let t = 0; t < 2; t++) { const i = (y + t) * w + x; R[i] -= 90; G[i] -= 90; B[i] -= 90; }
  // optics: blur, then uneven light, then sensor noise
  const sig = Math.max(0, o.blur), rad = Math.round(sig * 0.9);
  const planes = [R, G, B].map(p => boxBlur3(p, w, h, rad));
  const data = new Uint8ClampedArray(N * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = y * w + x, dx = (x - w / 2) / (w / 2), dy = (y - h / 2) / (h / 2);
    const light = 1 - o.vignette * (dx * dx + dy * dy) / 2 + (o.kind === 'fluor' ? 0 : 0.08 * (x / w - 0.5));
    const add = o.kind === 'fluor' ? o.vignette * 25 * (1 - (dx * dx + dy * dy) / 2) : 0;
    const nz = () => gauss(r) * o.noise;
    data[i * 4] = planes[0][i] * light + add * 0.3 + nz(); data[i * 4 + 1] = planes[1][i] * light + add + nz(); data[i * 4 + 2] = planes[2][i] * light + add * 0.4 + nz(); data[i * 4 + 3] = 255;
  }
  return { img: { width: w, height: h, data }, truth: cells, junk: junkCells };
}
function score(found, truth) {
  const used = new Set(); let tp = 0;
  for (const t of truth) { let best = -1, bd = Infinity; found.forEach((f, i) => { if (used.has(i)) return; const d = Math.hypot(f.x - t.x, f.y - t.y); if (d < bd) { bd = d; best = i; } }); if (best >= 0 && bd <= Math.max(5, t.r * 0.9)) { used.add(best); tp++; } }
  const fp = found.length - tp, fn = truth.length - tp, p = found.length ? tp / found.length : 0, rc = truth.length ? tp / truth.length : 0;
  return { tp, fp, fn, p, r: rc, f1: p + rc ? 2 * p * rc / (p + rc) : 0, found: found.length, truth: truth.length };
}
module.exports = { make, score };
