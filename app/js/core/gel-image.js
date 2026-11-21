// Gel image analysis for the Gel Image Editor: lane and band finding on a grey image (a Uint16Array, 0..65535). Pure functions, no
// DOM, so they run under node for the tests. Written for CloneBio by its author.
//
//   A.detectLanesRobust(g, w, h, pol, N) -> { pol, lanes: [{ x, w }], y0, y1, pitch, n, note }   pol: 'bright' | 'dark' | 'auto'; N = 0 for auto
//   A.laneProfile / A.prepProfile / A.findBands   one lane's signal down its length, and the bands in it
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).gelimage = api;
})(typeof self !== 'undefined' ? self : this, function () {
'use strict';
const A = {};
const clampN = (v, a, b) => v < a ? a : (v > b ? b : v);

/* 1-D helpers */
A.gauss = function (src, sigma) {
  const n = src.length;
  if (sigma < 0.4 || n < 3) return Float32Array.from(src);
  const r = Math.ceil(sigma * 3), k = new Float32Array(2 * r + 1);
  let s = 0;
  for (let i = -r; i <= r; i++) { k[i + r] = Math.exp(-i * i / (2 * sigma * sigma)); s += k[i + r]; }
  for (let i = 0; i < k.length; i++) k[i] /= s;
  const out = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    let acc = 0;
    for (let j = -r; j <= r; j++) { let p = i + j; if (p < 0) p = 0; else if (p >= n) p = n - 1; acc += src[p] * k[j + r]; }
    out[i] = acc;
  }
  return out;
};
A.minF = function (a, R) {
  const n = a.length, o = new Float32Array(n);
  for (let i = 0; i < n; i++) { let m = Infinity; const e = Math.min(n - 1, i + R); for (let j = Math.max(0, i - R); j <= e; j++) if (a[j] < m) m = a[j]; o[i] = m; }
  return o;
};
A.maxF = function (a, R) {
  const n = a.length, o = new Float32Array(n);
  for (let i = 0; i < n; i++) { let m = -Infinity; const e = Math.min(n - 1, i + R); for (let j = Math.max(0, i - R); j <= e; j++) if (a[j] > m) m = a[j]; o[i] = m; }
  return o;
};
/* rolling-ball style baseline: opening, smoothed, never above the data */
A.baseline = function (a, R) {
  R = Math.max(1, Math.round(R));
  const op = A.maxF(A.minF(a, R), R), sm = A.gauss(op, R * 0.5), o = new Float32Array(a.length);
  for (let i = 0; i < a.length; i++) o[i] = Math.min(sm[i], a[i]);
  return o;
};
A.median = function (arr) {
  const t = Array.from(arr).sort((a, b) => a - b);
  return t.length ? t[t.length >> 1] : 0;
};
A.percentile = function (arr, q) {
  const t = Array.from(arr).sort((a, b) => a - b);
  return t.length ? t[Math.min(t.length - 1, Math.max(0, Math.floor(q * (t.length - 1))))] : 0;
};

/* image statistics (g = Uint16Array grey, 0..65535) */
A.histStats = function (g, w, h) {
  const step = Math.max(1, Math.floor(Math.sqrt(w * h / 400000)));
  const hist = new Uint32Array(4096); let n = 0;
  for (let y = 0; y < h; y += step) { const o = y * w; for (let x = 0; x < w; x += step) { hist[g[o + x] >> 4]++; n++; } }
  const q = f => { let t = f * n, c = 0; for (let i = 0; i < 4096; i++) { c += hist[i]; if (c >= t) return i * 16 + 8; } return 65535; };
  return { p001: q(0.001), p01: q(0.01), p50: q(0.5), p99: q(0.99), p999: q(0.999), p9995: q(0.9995), hist, n };
};
A.histogramPolarity = function (g, w, h) {      // the old rule (is the middle of the histogram light or dark?): only a last resort now
  const s = A.histStats(g, w, h);
  const mid = (s.p01 + s.p999) / 2;
  return s.p50 > mid ? 'dark' : 'bright';
};

/* Which way round are the bands? Bands, wells and dust are small features that stand out from their surroundings in ONE direction (bright
   on a dark gel, dark on a light one). Haze, vignetting and the picture frame are slow or flat. So: shrink the picture, subtract a blurred
   copy at three scales (what is local), ignore the flat saturated frame and a margin round its edges, and compare the most extreme
   pixels on each side (0.01% tails, in units of the typical residual). Whichever side sticks out further is the side the bands are on. The
   extremes are what bands are; the large dark or bright areas of an uneven gel are never that far out, which is what the older
   'is the middle of the histogram dark or light' test got wrong. Returns { pol: 'bright' | 'dark', conf: 0..1, score, detail }. */
A.polarityEvidence = function (g, w, h) {
  const f = Math.max(1, Math.ceil(Math.max(w, h) / 480)), sw = Math.max(16, Math.floor(w / f)), sh = Math.max(16, Math.floor(h / f)), n = sw * sh;
  const a = new Float32Array(n);
  for (let y = 0; y < sh; y++) for (let x = 0; x < sw; x++) {
    let s = 0, c = 0;
    for (let yy = y * f; yy < Math.min(h, y * f + f); yy++) for (let xx = x * f; xx < Math.min(w, x * f + f); xx++) { s += g[yy * w + xx]; c++; }
    a[y * sw + x] = c ? s / c : 0;
  }
  const blur = (src, r) => {                                  // mean over a (2r+1) square; at an edge, over what is there
    const tmp = new Float32Array(n), out = new Float32Array(n);
    for (let y = 0; y < sh; y++) { let acc = 0; const o = y * sw; for (let x = 0; x < Math.min(sw, r); x++) acc += src[o + x];
      for (let x = 0; x < sw; x++) { if (x + r < sw) acc += src[o + x + r]; if (x - r - 1 >= 0) acc -= src[o + x - r - 1]; tmp[o + x] = acc / (Math.min(sw - 1, x + r) - Math.max(0, x - r) + 1); } }
    for (let x = 0; x < sw; x++) { let acc = 0; for (let y = 0; y < Math.min(sh, r); y++) acc += tmp[y * sw + x];
      for (let y = 0; y < sh; y++) { if (y + r < sh) acc += tmp[(y + r) * sw + x]; if (y - r - 1 >= 0) acc -= tmp[(y - r - 1) * sw + x]; out[y * sw + x] = acc / (Math.min(sh - 1, y + r) - Math.max(0, y - r) + 1); } }
    return out;
  };
  const rm = Math.max(3, Math.round(0.03 * Math.max(sw, sh)));
  const bm = blur(a, rm), b2 = blur(a, 2), sq = new Float32Array(n);
  for (let i = 0; i < n; i++) { const d = a[i] - b2[i]; sq[i] = d * d; }
  const sd = blur(sq, 2), sorted = Float32Array.from(a).sort();       // texture over a small window: the frame has none, the gel always has some
  const lo = sorted[Math.floor(0.01 * (n - 1))], hi = sorted[Math.floor(0.99 * (n - 1))], range = Math.max(1, hi - lo);
  // the flat frame (saturated black or white margins), and a margin round its edges, do not count
  const flat = new Uint8Array(n);
  for (let i = 0; i < n; i++) flat[i] = (Math.sqrt(sd[i]) < 0.006 * range && (bm[i] < lo + 0.05 * range || bm[i] > hi - 0.05 * range)) ? 1 : 0;
  const tmpM = new Uint8Array(n), grown = new Uint8Array(n), gm = rm + 2;      // grown by the widest blur, so nothing near the frame's edge is counted
  for (let y = 0; y < sh; y++) for (let x = 0; x < sw; x++) { let v = 0; for (let xx = Math.max(0, x - gm); xx <= Math.min(sw - 1, x + gm) && !v; xx++) v = flat[y * sw + xx]; tmpM[y * sw + x] = v; }
  for (let x = 0; x < sw; x++) for (let y = 0; y < sh; y++) { let v = 0; for (let yy = Math.max(0, y - gm); yy <= Math.min(sh - 1, y + gm) && !v; yy++) v = tmpM[yy * sw + x]; grown[y * sw + x] = v; }
  let total = 0, used = 0; const per = [];
  for (const rr of [0.006, 0.015, 0.03]) {
    const r = Math.max(2, Math.round(rr * Math.max(sw, sh))), b = blur(a, r), res = [];
    for (let y = rm; y < sh - rm; y++) for (let x = rm; x < sw - rm; x++) { const i = y * sw + x; if (!grown[i]) res.push(a[i] - b[i]); }
    if (res.length < 400) continue;
    const srt = Float32Array.from(res).sort(), m = srt.length, q = p => srt[Math.floor(p * (m - 1))];
    const mad = 1.4826 * Float32Array.from(res, v => Math.abs(v)).sort()[m >> 1];
    if (!(mad > 1e-6)) continue;
    const t = (q(0.9999) + q(0.0001)) / mad;                  // positive: the bright extreme is further out
    per.push(+t.toFixed(1)); total += t; used++;
  }
  if (!used) return { pol: A.histogramPolarity(g, w, h), conf: 0, score: 0, detail: { fallback: true } };
  return { pol: total >= 0 ? 'bright' : 'dark', conf: Math.min(1, Math.abs(total) / 40), score: +total.toFixed(1), detail: { per } };
};

A.autoPolarity = function (g, w, h) { return A.polarityEvidence(g, w, h).pol; };

/* column profile: mean of positive signal above background */
A.colProfile = function (g, w, h, pol, bg, ya, yb, wts) {
  const stepY = Math.max(1, Math.floor((yb - ya) / 500));
  const col = new Float32Array(w); let cnt = 0;
  for (let y = ya; y < yb; y += stepY) {
    const wt = wts ? wts[y] : 1; if (!(wt > 0)) continue;
    cnt += wt; const o = y * w;
    for (let x = 0; x < w; x++) { let s = g[o + x]; if (pol === 'dark') s = 65535 - s; const d = s - bg; if (d > 0) col[x] += d * wt; }
  }
  const sc = 1 / (Math.max(1e-9, cnt) * 65535);
  for (let x = 0; x < w; x++) col[x] *= sc;
  return col;
};

A.autocorrPitch = function (x) {
  const n = x.length, hp = A.gauss(x, 1), lo = A.gauss(x, n / 8), d = new Float32Array(n);
  let mean = 0; for (let i = 0; i < n; i++) { d[i] = hp[i] - lo[i]; mean += d[i]; } mean /= n;
  let e0 = 0; for (let i = 0; i < n; i++) { d[i] -= mean; e0 += d[i] * d[i]; }
  if (e0 <= 0) return null;
  const minLag = Math.max(6, Math.round(n * 0.012)), maxLag = Math.floor(n / 2);
  const ac = new Float32Array(maxLag + 2);
  for (let lag = 1; lag <= maxLag + 1 && lag < n; lag++) { let s = 0; for (let i = 0; i + lag < n; i++) s += d[i] * d[i + lag]; ac[lag] = s / e0; }
  const acs = A.gauss(ac, 1.5);
  let best = 0; const cands = [];
  for (let l = minLag; l < maxLag; l++) if (acs[l] > acs[l - 1] && acs[l] >= acs[l + 1] && acs[l] > 0) { cands.push(l); if (acs[l] > best) best = acs[l]; }
  if (!cands.length || best < 0.05) return null;
  for (const l of cands) if (acs[l] >= 0.5 * best) return { pitch: l, score: acs[l] };
  return null;
};

/* comb fit: N evenly spaced peaks (+ low valleys between) */
A.combFit = function (sm, N, pMin, pMax, maxBins) {
  const w = sm.length, f = Math.max(1, Math.floor(w / (maxBins || 1200)));
  const b = new Float32Array(Math.ceil(w / f));
  for (let i = 0; i < b.length; i++) { let s = 0, c = 0; for (let j = i * f; j < Math.min(w, i * f + f); j++) { s += sm[j]; c++; } b[i] = s / c; }
  const bw = b.length, at = t => { const i = Math.round(t); return (i < 0 || i >= bw) ? 0 : b[i]; };
  const bMin = pMin / f, bMax = pMax / f;
  let best = -Infinity, bp = bMin, bo = 0;
  const pStep = Math.max(0.25, 0.5 / f * 1);
  for (let p = bMin; p <= bMax + 1e-6; p += pStep) {
    const oMax = bw - 1 - (N - 1) * p;
    if (oMax < -0.5) continue;
    for (let o = 0; o <= Math.max(0, oMax); o += 1) {
      let sc = 0;
      for (let k = 0; k < N; k++) { const c = o + k * p; sc += at(c); sc -= at(c + p / 2); }
      if (sc > best) { best = sc; bp = p; bo = o; }
    }
  }
  return { pitch: bp * f, first: bo * f, score: best };
};

A.localMax = function (sm, from, to) {
  let m = -Infinity, mi = from;
  for (let i = Math.max(0, from); i <= Math.min(sm.length - 1, to); i++) if (sm[i] > m) { m = sm[i]; mi = i; }
  return { i: mi, v: m };
};

/* Detect lanes. N=0 => automatic count. Returns {lanes:[{x,w}], y0,y1, pitch, n, pol, note} */
A.detectLanes = function (g, w, h, pol, N, opts) {
  opts = opts || {};
  const st = A.histStats(g, w, h);
  if (pol === 'auto' || !pol) pol = A.autoPolarity(g, w, h);
  const bg = pol === 'dark' ? 65535 - st.p50 : st.p50;
  const ya0 = opts.rows ? opts.rows[0] : Math.round(h * 0.02), yb0 = opts.rows ? opts.rows[1] : Math.round(h * 0.98);
  const out = { pol, lanes: [], y0: 0, y1: h, pitch: 0, n: 0, note: '' };

  function profiles(ya, yb, pitchGuess, useW) {
    const raw = A.colProfile(g, w, h, pol, bg, ya, yb, useW ? opts.weights : null);
    const R = Math.max(4, Math.round(pitchGuess * 0.75));
    const base = A.baseline(raw, R), c = new Float32Array(w);
    for (let i = 0; i < w; i++) c[i] = Math.max(0, raw[i] - base[i]);
    return { raw, c, sm: A.gauss(c, Math.max(1.2, pitchGuess * 0.035)) };
  }

  let pitch0, nFound = N, centres = [], pitch = 0, P;
  if (N === 1) {
    pitch0 = w / 2; P = profiles(ya0, yb0, pitch0, true);
    const m = A.localMax(P.sm, 0, w - 1); centres = [m.i]; pitch = w * 0.5;
  } else if (N >= 2) {
    pitch0 = w / N; P = profiles(ya0, yb0, pitch0, true);
    const pMaxA = (w - 1) / (N - 1);
    const fit = A.combFit(P.sm, N, Math.max(5, pMaxA * 0.35), Math.max(6, pMaxA));
    pitch = fit.pitch;
    for (let k = 0; k < N; k++) centres.push(fit.first + k * pitch);
  } else {
    // automatic count: find the pitch of an unbounded lattice with peaks on the lanes and valleys between them,
    // then keep the lattice points that sit on lane-like signal
    pitch0 = w / 6; P = profiles(ya0, yb0, pitch0, true);
    const sm = A.gauss(P.c, Math.max(1.5, w * 0.004));
    const f = Math.max(1, Math.floor(w / 1500)), bw = Math.ceil(w / f), b = new Float32Array(bw);
    for (let i = 0; i < bw; i++) { let t = 0, c = 0; for (let j = i * f; j < Math.min(w, i * f + f); j++) { t += sm[j]; c++; } b[i] = t / c; }
    const at = t => { const i = Math.round(t); return (i < 0 || i >= bw) ? 0 : b[i]; };
    const minP = Math.max(8, w * 0.012) / f, maxP = w / 2.4 / f;
    const cand = [];
    for (let p = minP; p <= maxP; p *= 1.006) {
      let bs = -Infinity, bo2 = 0;
      for (let o = 0; o < p; o += 1) {
        let sc = 0;
        for (let c = o; c < bw; c += p) sc += at(c) - at(c + p / 2);
        if (sc > bs) { bs = sc; bo2 = o; }
      }
      cand.push({ p, sc: bs, o: bo2 });
    }
    let top = -Infinity; for (const c of cand) if (c.sc > top) top = c.sc;
    // sub-harmonics (half the true pitch) score almost as well as the truth; take the largest pitch that is a local maximum and >= 80% of the best
    let pick = cand[0];
    for (let i = 1; i < cand.length - 1; i++) { const c = cand[i]; if (c.sc >= 0.8 * top && c.sc >= cand[i - 1].sc && c.sc >= cand[i + 1].sc) pick = c; }
    for (const c of cand) if (c.sc === top && pick.sc < 0.8 * top) pick = c;
    const bp = pick.p, bo = pick.o, best = pick.sc;
    pitch = bp * f;
    const first0 = bo * f;
    // lattice points across the image
    const pts = []; for (let c = first0 - Math.floor(first0 / pitch) * pitch; c < w - 1; c += pitch) pts.push(c);
    const hw = Math.max(2, Math.round(pitch * 0.2));
    const vals = pts.map(c => A.localMax(sm, Math.round(c - hw), Math.round(c + hw)).v);
    const sorted = vals.slice().sort((x, y) => y - x);
    const med = sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.25))] || 0;
    let i0 = 0, i1 = pts.length - 1;
    while (i0 < i1 && vals[i0] < 0.35 * med) i0++;
    while (i1 > i0 && vals[i1] < 0.35 * med) i1--;
    nFound = i1 - i0 + 1;
    const fit = nFound >= 2 ? A.combFit(sm, nFound, pitch * 0.92, Math.min(pitch * 1.08, (w - 1) / (nFound - 1))) : null;
    if (fit) { pitch = fit.pitch; for (let k = 0; k < nFound; k++) centres.push(fit.first + k * pitch); }
    else centres.push(pts[i0]);
    P = profiles(ya0, yb0, pitch, true);
  }
  if (!centres.length) { out.note += ' no lanes found'; return out; }

  // edge-based refinement: centre and width from where the lane profile crosses a level between valley and peak
  function edges(P, centres, pitch) {
    const sm3 = A.gauss(P.c, Math.max(1.2, pitch * 0.04));
    const pks = centres.map(c => sm3[clampN(Math.round(c), 0, w - 1)]);
    const medPk = A.median(pks);
    return centres.map((c, k) => {
      const ci = clampN(Math.round(c), 0, w - 1), hw = Math.round(pitch * 0.5);
      let pv = -1, pi = ci;
      for (let x = Math.max(0, ci - Math.round(pitch * 0.3)); x <= Math.min(w - 1, ci + Math.round(pitch * 0.3)); x++) if (sm3[x] > pv) { pv = sm3[x]; pi = x; }
      if (pv < 0.3 * medPk || medPk <= 0) return { c, w: NaN, ok: false };
      let base = Infinity;
      for (let x = Math.max(0, pi - hw); x <= Math.min(w - 1, pi + hw); x++) base = Math.min(base, sm3[x]);
      const lvl = base + 0.3 * (pv - base);
      let l = pi, r = pi;
      while (l > pi - hw && l > 0 && sm3[l] > lvl) l--;
      while (r < pi + hw && r < w - 1 && sm3[r] > lvl) r++;
      let cc = (l + r) / 2; if (Math.abs(cc - c) > pitch * 0.2) cc = c + Math.sign(cc - c) * pitch * 0.2;
      return { c: cc, w: r - l, ok: true };
    });
  }
  function rows(centres, pitch) {
    // per-lane signal along y; a row counts when ANY lane has signal (so a faint ladder lane extends the range)
    const hw = Math.max(2, Math.round(pitch * 0.2)), M = new Float32Array(h), Mean = new Float32Array(h);
    for (let y = 0; y < h; y++) {
      const o = y * w; let mx = 0, sum = 0;
      for (const c of centres) {
        let s = 0, n = 0; for (let x = Math.round(c - hw); x <= Math.round(c + hw); x++) if (x >= 0 && x < w) { let v = g[o + x]; if (pol === 'dark') v = 65535 - v; const d = v - bg; s += d > 0 ? d : 0; n++; }
        const m = n ? s / n / 65535 : 0; if (m > mx) mx = m; sum += m;
      }
      M[y] = mx; Mean[y] = sum / centres.length;
    }
    const sg = Math.max(1.5, h * 0.004), Ms = A.gauss(M, sg), Ps = A.gauss(Mean, sg), trim = Math.round(h * 0.005);
    const body = Ms.subarray(trim, h - trim), hi = A.percentile(body, 0.995), lo = A.percentile(body, 0.3);
    const thr = lo + 0.12 * (hi - lo), gap = Math.max(3, Math.round(h * 0.15));
    // runs above threshold merged across small gaps; dust-sized runs are ignored, the rest are chained outward from the strongest
    const runs = []; let cur = null; const gap1 = Math.max(3, Math.round(h * 0.06));
    for (let y = trim; y < h - trim; y++) {
      if (Ms[y] > thr) { if (cur && y - cur.e <= gap1) cur.e = y; else { cur = { s: y, e: y, tot: 0 }; runs.push(cur); } cur.tot += Ps[y]; }
    }
    if (!runs.length) return { y0: trim, y1: h - trim };
    let bi = 0; runs.forEach((r, i) => { if (r.tot > runs[bi].tot) bi = i; });
    const best = { s: runs[bi].s, e: runs[bi].e }, sig = r => r.tot >= 0.04 * runs[bi].tot && r.e - r.s >= 3;
    for (let i = bi - 1; i >= 0; i--) { if (!sig(runs[i])) continue; if (best.s - runs[i].e <= gap) best.s = runs[i].s; else break; }
    for (let i = bi + 1; i < runs.length; i++) { if (!sig(runs[i])) continue; if (runs[i].s - best.e <= gap) best.e = runs[i].e; else break; }
    const pad = Math.round((best.e - best.s) * 0.04) + 2;
    return { y0: Math.max(0, best.s - pad), y1: Math.min(h, best.e + pad) };
  }

  let ed = edges(P, centres, pitch);
  centres = ed.map(e => e.c);
  let ext = rows(centres, pitch);
  if (ext.y1 - ext.y0 > 8 && (ext.y0 > h * 0.04 || ext.y1 < h * 0.96)) {
    P = profiles(ext.y0, ext.y1, pitch);
    ed = edges(P, centres, pitch);
    centres = ed.map(e => e.c);
  }
  const wl = ed.filter(e => e.ok).map(e => e.w);
  let W = wl.length ? A.median(wl) : pitch * 0.7;
  W = clampN(W * 1.04, pitch * 0.35, pitch * 0.92);
  out.lanes = centres.map(c => ({ x: Math.round(c - W / 2), w: Math.round(W) }));
  out.y0 = ext.y0; out.y1 = ext.y1; out.pitch = pitch; out.n = centres.length;
  return out;
};


/* ---- robust pre-processing for real gels (dust, black borders, haze) ---- */
A.boxDown = function (g, w, h, f, pol) {
  const w2 = Math.floor(w / f), h2 = Math.floor(h / f), o = new Float32Array(w2 * h2), inv = 1 / (f * f * 65535);
  for (let y = 0; y < h2; y++) for (let x = 0; x < w2; x++) {
    let s = 0; for (let j = 0; j < f; j++) { const r = (y * f + j) * w + x * f; for (let i = 0; i < f; i++) s += g[r + i]; }
    s *= inv; o[y * w2 + x] = pol === 'dark' ? 1 - s : s;
  }
  return { a: o, w: w2, h: h2 };
};
A.filt = function (a, w, h, k, isMin) {
  const r = (k - 1) >> 1, tmp = new Float32Array(a.length), out = new Float32Array(a.length);
  for (let y = 0; y < h; y++) { const o = y * w; for (let x = 0; x < w; x++) { let m = isMin ? Infinity : -Infinity; const e = Math.min(w - 1, x + r); for (let i = Math.max(0, x - r); i <= e; i++) { const v = a[o + i]; if (isMin ? v < m : v > m) m = v; } tmp[o + x] = m; } }
  for (let x = 0; x < w; x++) for (let y = 0; y < h; y++) { let m = isMin ? Infinity : -Infinity; const e = Math.min(h - 1, y + r); for (let j = Math.max(0, y - r); j <= e; j++) { const v = tmp[j * w + x]; if (isMin ? v < m : v > m) m = v; } out[y * w + x] = m; }
  return out;
};
A.opening = function (a, w, h, k) { return A.filt(A.filt(a, w, h, k, true), w, h, k, false); };
A.runBox = function (prof, frac) { // longest run of values above frac*ref
  const ref = A.median(prof.subarray(Math.floor(prof.length * 0.25), Math.floor(prof.length * 0.75)));
  const thr = ref * frac; let best = [0, prof.length - 1], bl = 0, cs = -1;
  for (let i = 0; i <= prof.length; i++) {
    const on = i < prof.length && prof[i] > thr;
    if (on && cs < 0) cs = i; else if (!on && cs >= 0) { if (i - cs > bl) { bl = i - cs; best = [cs, i - 1]; } cs = -1; }
  }
  return ref > 0.003 ? best : [0, prof.length - 1];
};
A.lowpass = function (a, w, h, sigma) {
  const q = Math.max(1, Math.floor(sigma / 10)), w2 = Math.ceil(w / q), h2 = Math.ceil(h / q), d = new Float32Array(w2 * h2);
  for (let y = 0; y < h2; y++) for (let x = 0; x < w2; x++) { let s = 0, c = 0; for (let j = y * q; j < Math.min(h, y * q + q); j++) for (let i = x * q; i < Math.min(w, x * q + q); i++) { s += a[j * w + i]; c++; } d[y * w2 + x] = s / c; }
  const sg = sigma / q, tmp = new Float32Array(w2 * h2);
  for (let y = 0; y < h2; y++) tmp.set(A.gauss(d.subarray(y * w2, (y + 1) * w2), sg), y * w2);
  const col = new Float32Array(h2);
  for (let x = 0; x < w2; x++) { for (let y = 0; y < h2; y++) col[y] = tmp[y * w2 + x]; const r = A.gauss(col, sg); for (let y = 0; y < h2; y++) d[y * w2 + x] = r[y]; }
  const out = new Float32Array(w * h);
  for (let y = 0; y < h; y++) { const fy = Math.min(h2 - 1, Math.max(0, (y + 0.5) / q - 0.5)), y0 = Math.floor(fy), y1 = Math.min(h2 - 1, y0 + 1), ty = fy - y0;
    for (let x = 0; x < w; x++) { const fx = Math.min(w2 - 1, Math.max(0, (x + 0.5) / q - 0.5)), x0 = Math.floor(fx), x1 = Math.min(w2 - 1, x0 + 1), tx = fx - x0;
      out[y * w + x] = (d[y0 * w2 + x0] * (1 - tx) + d[y0 * w2 + x1] * tx) * (1 - ty) + (d[y1 * w2 + x0] * (1 - tx) + d[y1 * w2 + x1] * tx) * ty; } }
  return out;
};
A.prepare = function (g, w, h, pol) {
  const f = Math.max(1, Math.round(Math.max(w, h) / 800)), d = A.boxDown(g, w, h, f, pol), W = d.w, H = d.h;
  const ds = A.opening(d.a, W, H, f >= 2 ? 3 : 5);                       // remove dust: structures thinner than the kernel
  let x0 = 0, x1 = W - 1, y0 = 0, y1 = H - 1;
  if (pol !== 'dark') {                                                   // black imaging borders (fluorescence imagers)
    const cm = new Float32Array(W), stp = Math.max(1, H >> 7);
    for (let x = 0; x < W; x++) { const v = []; for (let y = 0; y < H; y += stp) v.push(ds[y * W + x]); cm[x] = A.median(v); }
    [x0, x1] = A.runBox(cm, 0.35);
    const rm = new Float32Array(H), sx = Math.max(1, (x1 - x0) >> 7);
    for (let y = 0; y < H; y++) { const v = []; for (let x = x0; x <= x1; x += sx) v.push(ds[y * W + x]); rm[y] = A.median(v); }
    [y0, y1] = A.runBox(rm, 0.35);
    const mx = Math.round((x1 - x0) * 0.015), my = Math.round((y1 - y0) * 0.015); x0 += mx; x1 -= mx; y0 += my; y1 -= my;
  }
  const bw = x1 - x0 + 1, bh = y1 - y0 + 1, box = new Float32Array(bw * bh);
  for (let y = 0; y < bh; y++) for (let x = 0; x < bw; x++) box[y * bw + x] = ds[(y + y0) * W + x + x0];
  const lp = A.lowpass(box, bw, bh, Math.max(20, Math.min(bw, bh) * 0.22)), t = new Uint16Array(bw * bh);
  const th = new Float32Array(bw * bh); for (let i = 0; i < th.length; i++) th[i] = Math.max(0, box[i] - lp[i]);
  const hi = Math.max(1e-4, A.percentile(th.length > 200000 ? th.filter((_, i) => i % 7 === 0) : th, 0.995));
  for (let i = 0; i < th.length; i++) t[i] = Math.min(65535, th[i] / hi * 40000);
  return { t, bw, bh, f, x0, y0 };
};
/* the first version, kept as the fallback for gels without a visible comb of lanes */
A.detectLanesLegacy = function (g, w, h, pol, N) {
  if (pol === 'auto' || !pol) pol = A.autoPolarity(g, w, h);
  const pr = A.prepare(g, w, h, pol), { t, bw, bh, f } = pr;
  // row weights: rows that carry signal count more when building the column profile (dust/haze rows count ~0)
  const rp = new Float32Array(bh); for (let y = 0; y < bh; y++) { let s = 0; for (let x = 0; x < bw; x++) s += t[y * bw + x]; rp[y] = s / bw / 65535; }
  const rs = A.gauss(rp, Math.max(1.5, bh * 0.006)), flo = A.percentile(rs, 0.4), wts = new Float32Array(bh);
  for (let y = 0; y < bh; y++) wts[y] = Math.max(0, rs[y] - flo);
  const res = A.detectLanes(t, bw, bh, 'bright', N, { weights: wts });
  res.pol = pol;
  res.lanes = res.lanes.map(l => ({ x: Math.round((l.x + pr.x0) * f), w: Math.round(l.w * f) }));
  res.y0 = Math.round((res.y0 + pr.y0) * f); res.y1 = Math.min(h, Math.round((res.y1 + pr.y0) * f)); res.pitch *= f;
  return res;
};

/* ---- bands ---- */
A.laneProfile = function (g, w, h, pol, lane) {
  const x0 = clampN(Math.round(lane.x + lane.w * 0.2), 0, w - 1), x1 = clampN(Math.round(lane.x + lane.w * 0.8), x0 + 1, w);
  const y0 = clampN(Math.round(lane.y0), 0, h - 1), y1 = clampN(Math.round(lane.y1), y0 + 1, h);
  const n = y1 - y0, raw = new Float32Array(n), cw = x1 - x0, buf = new Float32Array(cw);
  const lo = Math.floor(cw * 0.25), hi = Math.max(lo + 1, Math.ceil(cw * 0.75));
  for (let y = 0; y < n; y++) {
    const o = (y + y0) * w; for (let x = 0; x < cw; x++) buf[x] = g[o + x0 + x];
    buf.sort(); let s = 0; for (let i = lo; i < hi; i++) s += buf[i]; s /= (hi - lo);
    raw[y] = pol === 'dark' ? 1 - s / 65535 : s / 65535;
  }
  return { y0, n, raw, cw, x0, x1 };
};
A.prepProfile = function (prof, baselinePct, doBase) {
  const n = prof.n, R = Math.max(2, Math.round(n * baselinePct * 0.5));
  const base = doBase ? A.baseline(prof.raw, R) : new Float32Array(n);
  const corr = new Float32Array(n);
  for (let i = 0; i < n; i++) corr[i] = Math.max(0, prof.raw[i] - base[i]);
  prof.base = base; prof.corr = corr;
  prof.sm = A.gauss(corr, Math.max(1, n * 0.004));
  return prof;
};
A.peaks = function (c) {
  const n = c.length, res = [];
  for (let i = 1; i < n - 1; i++) {
    if (c[i] > c[i - 1] && c[i] >= c[i + 1]) {
      let j = i - 1, minL = c[i]; while (j >= 0 && c[j] <= c[i]) { if (c[j] < minL) minL = c[j]; j--; }
      let k = i + 1, minR = c[i]; while (k < n && c[k] <= c[i]) { if (c[k] < minR) minR = c[k]; k++; }
      res.push({ i, prom: c[i] - Math.max(minL, minR), base: Math.max(minL, minR) });
    }
  }
  return res;
};
A.bandStats = function (prof, y0, y1) {
  const a = clampN(Math.round(y0 - prof.y0), 0, prof.n - 1), b = clampN(Math.round(y1 - prof.y0), a + 1, prof.n);
  let area = 0, pk = 0, pi = a;
  for (let i = a; i < b; i++) { area += prof.corr[i]; if (prof.corr[i] > pk) { pk = prof.corr[i]; pi = i; } }
  return { area: area * prof.cw * 65535, peak: pk, yc: prof.y0 + pi + 0.5 };
};
/* is there a thin, lane-wide feature (a band) in these rows of this lane? F is the output of A.features */
A.thinFeatureAt = function (F, prof, y0, y1) {
  const f = F.f, xa = Math.max(0, Math.floor(prof.x0 / f)), xb = Math.min(F.W - 1, Math.ceil(prof.x1 / f)), ya = Math.max(0, Math.floor(y0 / f) - 1), yb = Math.min(F.H - 1, Math.ceil(y1 / f) + 1);
  let best = 0;
  for (let y = ya; y <= yb; y++) { let s = 0; for (let x = xa; x <= xb; x++) s += F.T[y * F.W + x]; s /= Math.max(1, xb - xa + 1); if (s > best) best = s; }
  return best >= 0.1;
};
/* Bands read from the thin-feature map: one profile per lane down its core, peaks with enough prominence, extents from where the
   profile falls to a third of the peak. Faint and thin bands that the plain profile loses in haze show up here. sens 0..100. */
A.findBandsT = function (profs, sens, F) {
  const absMin = 0.015 + 0.12 * Math.pow(1 - sens / 100, 1.5), f = F.f;
  return profs.map(prof => {
    const xa = Math.max(0, Math.floor((prof.x0 + (prof.x1 - prof.x0) * 0.1) / f)), xb = Math.min(F.W - 1, Math.ceil((prof.x1 - (prof.x1 - prof.x0) * 0.1) / f));
    const ya = Math.max(0, Math.floor(prof.y0 / f)), yb = Math.min(F.H, Math.ceil((prof.y0 + prof.n) / f));
    if (yb - ya < 6 || xb <= xa) return [];
    const n = yb - ya, tp = new Float32Array(n);
    for (let y = 0; y < n; y++) { let s = 0; for (let x = xa; x <= xb; x++) s += F.T[(y + ya) * F.W + x]; tp[y] = s / (xb - xa + 1); }
    const c = A.gauss(tp, 0.7), out = [], dif = new Float32Array(n - 1); for (let i = 0; i + 1 < n; i++) dif[i] = Math.abs(tp[i + 1] - tp[i]);
    const noise = A.median(dif) * 1.4826 / Math.SQRT2, thr = Math.max(absMin, 5 * noise);
    for (const p of A.peaks(c)) {
      if (p.prom < thr) continue;
      const lvl = p.base + 0.5 * p.prom; let l = p.i, r = p.i;
      while (l > 0 && c[l] > lvl) l--; while (r < n - 1 && c[r] > lvl) r++;
      const y0 = Math.max(prof.y0, (ya + l) * f), y1 = Math.min(prof.y0 + prof.n, (ya + r + 1) * f);
      if (y1 - y0 < 2) continue;
      const st = A.bandStats(prof, y0, y1);
      out.push({ y0, y1, yc: (ya + p.i + 0.5) * f, peak: st.peak, area: st.area });
    }
    return out;
  });
};
/* profs: array of prepared lane profiles. sens 0..100. returns array of arrays of {y0,y1,yc} */
A.findBands = function (profs, sens, ctx) {
  const frac = 0.30 * Math.pow(1 - sens / 100, 1.3) + 0.012;
  const p99 = profs.map(p => A.percentile(p.sm, 0.995)).filter(v => v > 0);
  const ref = p99.length ? A.median(p99) : 0;
  return profs.map(prof => {
    const c = prof.sm, n = prof.n;
    if (n < 12) return [];
    const med = A.median(c), mad = A.median(Array.from(c, v => Math.abs(v - med))) * 1.4826;
    const thr = Math.max(frac * ref, 5 * mad, 0.004);
    const out = [];
    for (const p of A.peaks(c)) {
      if (p.prom < thr) continue;
      const lvl = p.base + 0.2 * p.prom;
      let l = p.i, r = p.i;
      while (l > 0 && c[l] > lvl && !(c[l - 1] > c[l] && c[l] < c[p.i] * 0.6)) l--;
      while (r < n - 1 && c[r] > lvl && !(c[r + 1] > c[r] && c[r] < c[p.i] * 0.6)) r++;
      if (r - l < 3) { l = Math.max(0, p.i - 2); r = Math.min(n - 1, p.i + 2); }
      const y0 = prof.y0 + l, y1 = prof.y0 + r + 1;
      if (ctx && ctx.F && !A.thinFeatureAt(ctx.F, prof, y0, y1)) continue;       // haze, an edge or dust, not a band
      const st = A.bandStats(prof, y0, y1);
      out.push({ y0, y1, yc: prof.y0 + p.i + 0.5, peak: st.peak, area: st.area });
    }
    return out;
  });
};
/* ===== lane finding, second version =====
   Works on features of the right shape rather than raw brightness: a vertical top-hat keeps what is thinner than a band is tall
   (bands, the outlines of the wells) and drops haze, smears and the dye front; a short horizontal opening drops dust. The lanes are
   then a regular comb fitted to the column profile and, when a row of wells is visible, to the wells too (so empty lanes count). */
A.filt1 = function (a, w, h, k, isMin, vertical) {
  const r = (k - 1) >> 1, out = new Float32Array(a.length);
  if (!vertical) {
    for (let y = 0; y < h; y++) { const o = y * w; for (let x = 0; x < w; x++) { let m = isMin ? Infinity : -Infinity; const e = Math.min(w - 1, x + r); for (let i = Math.max(0, x - r); i <= e; i++) { const v = a[o + i]; if (isMin ? v < m : v > m) m = v; } out[o + x] = m; } }
  } else {
    for (let x = 0; x < w; x++) for (let y = 0; y < h; y++) { let m = isMin ? Infinity : -Infinity; const e = Math.min(h - 1, y + r); for (let j = Math.max(0, y - r); j <= e; j++) { const v = a[j * w + x]; if (isMin ? v < m : v > m) m = v; } out[y * w + x] = m; }
  }
  return out;
};
const odd = n => { n = Math.max(3, Math.round(n)); return n % 2 ? n : n + 1; };
/* features: a Float32Array 0..1 (bands, wells, dust-free) and the downsampling factor */
A.features = function (g, w, h, pol) {
  const f = Math.max(1, Math.round(Math.max(w, h) / 700)), d = A.boxDown(g, w, h, f, pol), W = d.w, H = d.h;
  const a = d.a, kv = odd(0.05 * H);
  const open = A.filt1(A.filt1(a, W, H, kv, true, true), W, H, kv, false, true);
  const T = new Float32Array(W * H); for (let i = 0; i < T.length; i++) T[i] = Math.max(0, a[i] - open[i]);
  const lh = odd(Math.max(5, 0.012 * W));
  const T2 = A.filt1(A.filt1(T, W, H, lh, true, false), W, H, lh, false, false);
  const hi = Math.max(1e-4, A.percentile(T2.length > 150000 ? T2.filter((_, i) => i % 5 === 0) : T2, 0.995));
  for (let i = 0; i < T2.length; i++) T2[i] = Math.min(1.5, T2[i] / hi);
  return { T: T2, W, H, f, a };
};
A.colSum = function (T, W, H, y0, y1) {
  const p = new Float32Array(W); y0 = Math.max(0, y0 | 0); y1 = Math.min(H, y1 | 0);
  for (let y = y0; y < y1; y++) { const o = y * W; for (let x = 0; x < W; x++) p[x] += T[o + x]; }
  const n = Math.max(1, y1 - y0); for (let x = 0; x < W; x++) p[x] /= n;
  return p;
};
/* how well a profile repeats with period near p (0..1) */
A.periodScore = function (prof, p0) {
  const n = prof.length, hp = A.gauss(prof, 1), lo = A.gauss(prof, p0 * 1.5), d = new Float32Array(n);
  let e0 = 0; for (let i = 0; i < n; i++) { d[i] = hp[i] - lo[i]; e0 += d[i] * d[i]; }
  if (e0 <= 1e-9) return { s: 0, lag: p0 };
  let best = -1, bl = p0;
  for (let l = Math.round(p0 * 0.88); l <= Math.round(p0 * 1.12); l++) { let s = 0; for (let i = 0; i + l < n; i++) s += d[i] * d[i + l]; s /= e0; if (s > best) { best = s; bl = l; } }
  return { s: best, lag: bl };
};
/* How far the lanes lean from vertical, in degrees (positive = the lane tops lean right): the angle at which the column sums of the
   thin-feature map are sharpest. Rows ya..yb only (the lane area). */
A.estimateSkew = function (F, ya, yb) {
  const W = F.W, T = F.T; ya = Math.max(0, ya | 0); yb = Math.min(F.H, yb | 0); if (yb - ya < 20) return 0;
  const mid = (ya + yb) / 2; let best = -1, ba = 0; const scores = [];
  for (let a = -4; a <= 4.001; a += 0.25) {
    const t = Math.tan(a * Math.PI / 180), col = new Float32Array(W);
    for (let y = ya; y < yb; y += 2) { const sx = -(y - mid) * t, o = y * W; for (let x = 0; x < W; x++) { const xx = Math.round(x + sx); if (xx >= 0 && xx < W) col[x] += T[o + xx]; } }
    let sc = 0; for (let x = 0; x < W; x++) sc += col[x] * col[x]; scores.push([a, sc]);
    if (sc > best) { best = sc; ba = a; }
  }
  return ba;
};
/* Where the gel ends, going down the lanes: the lowest clear step in the lanes' average brightness (the gel's edge, or the blank frame under it).
   g: grey picture w x h; cols: [{ x0, x1 }] full-resolution column spans of the lanes; from: the row to look below. Returns a row. */
A.gelBottom = function (g, w, h, cols, top, from) {
  const m = new Float32Array(h);
  for (let y = 0; y < h; y++) { let s = 0, n = 0; const o = y * w; for (const c of cols) for (let x = Math.max(0, c.x0 | 0); x < Math.min(w, c.x1 | 0); x += 2) { s += g[o + x]; n++; } m[y] = n ? s / n : 0; }
  const sm = A.gauss(m, Math.max(1.5, h * 0.004)), wd = Math.max(5, Math.round(h * 0.05)), gap = Math.max(2, Math.round(h * 0.006));
  // a step in the level: the middle values of the stretch just below against the stretch just above. Middle values (not averages), so a
  // narrow band, which comes and goes, does not count as an edge, while the gel's end, which stays changed, does.
  const med = (from0, n) => { const a = Array.from(sm.subarray(from0, from0 + n)).sort((p, q) => p - q); return a[a.length >> 1]; };
  const e = new Float32Array(h);
  for (let y = wd + gap; y < h - wd - gap; y++) e[y] = Math.abs(med(y + gap, wd) - med(y - gap - wd, wd));
  const lo = Math.max(wd + gap, Math.round(top)), seg = Array.from(e.subarray(lo, h - wd - gap)).sort((p, q) => p - q);
  if (seg.length < 8) return h - Math.round(h * 0.03);
  const med0 = seg[seg.length >> 1], range = Math.max(1, A.percentile(sm.subarray(lo), 0.99) - A.percentile(sm.subarray(lo), 0.01));
  let mx = 0; for (let y = Math.max(lo, Math.round(from)); y < h - wd - gap; y++) if (e[y] > mx) mx = e[y];
  const thr = Math.max(0.4 * mx, 6 * med0, 0.04 * range);
  let found = -1;
  for (let y = Math.max(lo, Math.round(from)); y < h - wd - gap; y++) if (e[y] >= thr && e[y] >= e[y - 1] && e[y] >= e[y + 1]) found = y;      // the lowest clear edge
  if (found >= 0) {          // the level step is a plateau of equal values: put the edge where the brightness changes fastest
    let best = found, bg = 0; for (let y = Math.max(2, found - wd); y <= Math.min(h - 3, found + wd); y++) { const d = Math.abs(sm[y + 2] - sm[y - 2]); if (d > bg) { bg = d; best = y; } }
    return Math.max(from, best - Math.round(h * 0.008));
  }
  return h - Math.round(h * 0.03);
};
A.detectLanesV2 = function (g, w, h, pol, N) {
  if (pol === 'auto' || !pol) pol = A.autoPolarity(g, w, h);
  const F = A.features(g, w, h, pol), T = F.T, W = F.W, H = F.H, f = F.f;
  const out = { pol, lanes: [], y0: 0, y1: h, pitch: 0, n: 0, note: '' };
  const prof = A.colSum(T, W, H, 0, H);
  const sm = A.gauss(prof, Math.max(1.2, W * 0.004));
  // The wells, when a row of them is visible, are the most reliable thing to read the lane spacing from: look at thin strips near the top
  // and keep the one whose profile repeats most regularly. Otherwise the spacing comes from the bands themselves.
  let wells = null, pitch0 = 0; const sh = Math.max(2, Math.round(H * 0.012));
  const minLag = Math.max(6, Math.round(W * 0.012)), maxLag = Math.round(W * 0.22);
  function repeat(strip) {                     // first strong repeat of a profile: { s: strength 0..1, lag }
    const n = strip.length, hp = A.gauss(strip, 1), lo = A.gauss(strip, W * 0.05), d = new Float32Array(n);
    let e0 = 0; for (let i = 0; i < n; i++) { d[i] = hp[i] - lo[i]; e0 += d[i] * d[i]; }
    if (e0 <= 1e-9) return { s: 0, lag: 0 };
    const ac = new Float32Array(maxLag + 2);
    for (let l = 2; l <= maxLag + 1; l++) { let t = 0; for (let i = 0; i + l < n; i++) t += d[i] * d[i + l]; ac[l] = t / e0; }
    let best = 0; for (let l = minLag; l <= maxLag; l++) if (ac[l] > best) best = ac[l];
    for (let l = minLag; l < maxLag; l++) if (ac[l] > ac[l - 1] && ac[l] >= ac[l + 1] && ac[l] >= 0.6 * best) return { s: ac[l], lag: l };
    return { s: 0, lag: 0 };
  }
  let wellsTop = -1;           // where the TOP-most strongly repeating strip ends (a row of bands lower down can repeat as well; the lanes start under the first row)
  { let best = 0, by = -1, bl = 0; const cands = [];
    for (let y = Math.round(H * 0.01); y < H * 0.4; y += Math.max(1, sh >> 1)) {
      const r = repeat(A.colSum(T, W, H, y, y + sh));
      cands.push({ y, s: r.s });
      if (r.s > best) { best = r.s; by = y; bl = r.lag; }
    }
    if (best > 0.3 && by >= 0) {
      wells = { y: by, score: best }; pitch0 = bl;
      const k = cands.findIndex(c => c.s >= Math.max(0.25, 0.4 * best)), c0 = cands[k];
      let last = c0.y; for (let j = k + 1; j < cands.length && cands[j].s >= 0.45 * c0.s; j++) last = cands[j].y;
      wellsTop = last + sh;
    } }
  if (!pitch0) {
    if (N >= 2) { const lo = A.percentile(sm, 0.02); let first = 0, last = W - 1; const thr = lo + 0.2 * (A.percentile(sm, 0.99) - lo); while (first < W - 1 && sm[first] < thr) first++; while (last > 0 && sm[last] < thr) last--; pitch0 = (last - first > W * 0.2) ? (last - first) / Math.max(1, N - 1) : W / (N + 0.5); }
    else { const ac = A.autocorrPitch(sm); pitch0 = ac ? ac.pitch : W / 8; }
  }
  if (N >= 2 && wells) { /* the caller knows the count: trust it over the wells' spacing only if they disagree wildly */ }
  // combined evidence along x
  const norm = v => { const m = Math.max(1e-6, A.percentile(v, 0.995)); const o = new Float32Array(v.length); for (let i = 0; i < v.length; i++) o[i] = v[i] / m; return o; };
  let ev = norm(sm);
  if (wells) { const ws = A.gauss(A.colSum(T, W, H, wells.y, wells.y + sh), Math.max(1.2, W * 0.004)), wn = norm(ws); ev = ev.map((v, i) => v + wn[i]); }
  // extents of the lane field
  const evs = A.gauss(ev, pitch0 * 0.6), top = A.percentile(evs, 0.98), lowv = A.percentile(evs, 0.05), thr = lowv + 0.22 * (top - lowv);
  let x0 = 0, x1 = W - 1; while (x0 < W - 1 && evs[x0] < thr) x0++; while (x1 > 0 && evs[x1] < thr) x1--;
  let n = N >= 1 ? N : Math.max(1, Math.round((x1 - x0) / pitch0));
  const evG = A.gauss(ev, Math.max(1.2, pitch0 * 0.04));
  let fit = null, centres = [], pitch = pitch0;
  if (N >= 2) {
    fit = A.combFit(evG, n, pitch0 * 0.5, pitch0 * 1.6, 1500);
    pitch = fit.pitch; for (let k = 0; k < n; k++) centres.push(fit.first + k * pitch);
  } else if (N === 1) { centres = [A.localMax(evG, 0, W - 1).i]; }
  else {
    // fit one lattice with room to spare, then drop the lattice points at either end that carry no signal
    const room = n + 1;
    fit = A.combFit(evG, room, pitch0 * 0.9, Math.min(pitch0 * 1.1, (W - 1) / Math.max(1, room - 1)), 1500);
    pitch = fit.pitch;
    const pts = [], val = [];
    for (let k = 0; k < room; k++) { const c = fit.first + k * pitch; pts.push(c); val.push(c < -pitch * 0.3 || c > W - 1 + pitch * 0.3 ? 0 : A.localMax(evG, Math.round(c - pitch * 0.22), Math.round(c + pitch * 0.22)).v); }
    const ref = A.percentile(val, 0.75), keep = val.map(v => v >= 0.3 * ref);
    let i0 = 0, i1 = room - 1; while (i0 < i1 && !keep[i0]) i0++; while (i1 > i0 && !keep[i1]) i1--;
    for (let k = i0; k <= i1; k++) centres.push(pts[k]);
    n = centres.length;
  }
  const Wd = Math.max(3, pitch * 0.72);
  // vertical extent: below the wells, down to the last rows with band-like signal in the lanes. A row that is "on" across nearly the whole
  // width is the edge of the gel (or a ruler), not bands, so it never counts.
  const hw = Math.max(1, Math.round(pitch * 0.2)), rowSig = new Float32Array(H), edge = new Uint8Array(H);
  const xa = Math.max(0, Math.round(x0 - pitch)), xb = Math.min(W - 1, Math.round(x1 + pitch));
  for (let y = 0; y < H; y++) {
    let s = 0, on = 0; for (let x = xa; x <= xb; x++) if (T[y * W + x] > 0.18) on++;
    edge[y] = on > 0.88 * (xb - xa + 1) ? 1 : 0;
    for (const c of centres) for (let x = Math.round(c - hw); x <= Math.round(c + hw); x++) if (x >= 0 && x < W) s += T[y * W + x];
    rowSig[y] = edge[y] ? 0 : s / (centres.length * (2 * hw + 1));
  }
  const rs = A.gauss(rowSig, Math.max(1, H * 0.004));
  let ya = wells ? Math.round(wells.y + sh * 2.8) : 0, yb = H - 1;
  const rmax = A.percentile(rs.subarray(Math.min(ya, H - 2)), 0.995), rthr = Math.max(0.1 * rmax, 0.015);       // the wells do not set the scale
  if (!wells) { while (ya < H - 1 && rs[ya] < rthr) ya++; }
  { // rows with signal, chained downward from the first one: a long empty stretch ends the lanes (below it is the gel's edge or noise)
    const gapMax = Math.round(H * 0.15); let first = ya; while (first < H - 1 && rs[first] < rthr) first++;
    let last = first;
    for (let y = first; y < H; y++) { if (rs[y] >= rthr) last = y; else if (y - last > gapMax) break; }
    yb = Math.max(last, ya + 2);
  }
  const pad = Math.round(H * 0.025);
  out.lanes = centres.map(c => ({ x: Math.round((c - Wd / 2) * f), w: Math.round(Wd * f) }));
  let yTop = ya - (wells ? 0 : pad);
  if (wellsTop >= 0) yTop = Math.min(yTop, Math.round(wellsTop + sh * 0.8));
  out.y0 = Math.max(0, Math.round(yTop * f)); out.y1 = Math.min(h, Math.round((yb + pad) * f)); out.pitch = pitch * f; out.n = n;
  // the lanes run the whole length of the gel, not only as far as the last band that stood out
  try {
    const cols = centres.map(c => ({ x0: (c - hw * 0.7) * f, x1: (c + hw * 0.7) * f }));
    out.y1 = Math.max(out.y1, Math.min(h, Math.round(A.gelBottom(g, w, h, cols, out.y0, out.y1))));
  } catch (_) { /* keep the shorter lanes */ }
  out.angle = A.estimateSkew(F, ya, yb);
  out.note = wells ? 'wells found' : 'no wells seen';
  out.wells = wells ? { y: Math.round(wells.y * f), score: wells.score } : null;
  return out;
};

/* the lane finder the tool uses: the feature-based comb fit, and the older profile fit when that finds fewer than two lanes */
A.detectLanesRobust = function (g, w, h, pol, N) {
  if (pol === 'auto' || !pol) pol = A.autoPolarity(g, w, h);
  const r = A.detectLanesV2(g, w, h, pol, N);
  if (r.n >= 2 && N !== 1) return r;
  const l = A.detectLanesLegacy(g, w, h, pol, N);
  if (l.n >= r.n) { l.note = (l.note || '') + ' (profile fit)'; return l; }
  return r;
};

/* ---------- size standards: working out how big a band is from the markers beside it ---------- */
// Protein standards, in kDa from the top of the gel down, as the makers print them. Check them against the sheet for your lot, or choose Custom.
A.PROTEIN_LADDERS = [
  { id: 'thermo-pagerul-prestained', name: 'Thermo PageRuler Prestained (10–180 kDa)', sizes: [180, 130, 100, 70, 55, 40, 35, 25, 15, 10], source: 'Thermo Scientific PageRuler Prestained Protein Ladder product information, Pub. No. MAN0011772 Rev. C.00 (catalog 26616, 26617, 26618): ten proteins, 10 to 180 kDa; sizes are the apparent weights the sheet prints for Tris-Glycine gels (other gel and buffer systems print different apparent weights, e.g. 140 and 115 on Bis-Tris); compared on 2026-11-18' },
  { id: 'thermo-pagerul-plus', name: 'Thermo PageRuler Plus Prestained (10–250 kDa)', sizes: [250, 130, 100, 70, 55, 35, 25, 15, 10], source: 'Thermo Scientific PageRuler Plus Prestained Protein Ladder product information, Pub. No. MAN0011773 Rev. C.01 (catalog 26619, 26620, 26621): nine proteins, 10 to 250 kDa, reference bands at about 70 and 25 kDa (orange) and 10 kDa (green); sizes are the apparent weights the sheet prints for Tris-Glycine gels (other systems print different apparent weights, e.g. 185 and 115 on Bis-Tris); compared on 2026-11-18' },
  { id: 'biorad-precision-plus', name: 'Bio-Rad Precision Plus (10–250 kDa)', sizes: [250, 150, 100, 75, 50, 37, 25, 20, 15, 10], source: 'Bio-Rad Precision Plus Protein Dual Color Standards instruction manual, bulletin 4110025 Rev C (catalog 161-0374), compared on 2026-11-21: ten bands 10, 15, 20, 25, 37, 50, 75, 100, 150 and 250 kD. Other versions of Precision Plus were not read' },
  { id: 'neb-color-prestained', name: 'NEB Color Prestained Broad Range (10–250 kDa)', sizes: [250, 180, 130, 95, 72, 55, 43, 34, 26, 17, 10], source: 'NEB Color Prestained Protein Standard, Broad Range (10-250 kDa) P7719, product page and its gel figure (neb.com), compared on 2026-11-21: 11 bands 250, 180, 130, 95, 72 (orange reference), 55, 43, 34, 26 (green reference), 17, 10. This replaces the older 11-245 kDa product' },
  { id: 'novex-sharp', name: 'Invitrogen Novex Sharp (3.5–260 kDa)', sizes: [260, 160, 110, 80, 60, 50, 40, 30, 20, 15, 10, 3.5], source: 'Invitrogen Novex Sharp Protein Standard user guide, Pub. No. MAN0005693 (LC5800.pps) Rev. date 25 May 2012 (catalog LC5800): 12 bands, 3.5 to 260 kDa, same estimates in NuPAGE, Tris-Glycine and Tricine gels (the 3.5 kDa band shows only on NuPAGE with MES buffer); compared on 2026-11-18' }
];
// Size from position. `markers` is [{ rf, size }] (rf = how far down the lane, 0..1); `rfs` are the positions to size. Between two markers the log of the size
// is taken to fall in a straight line with distance, which is how gels behave; past the end markers the last stretch is carried on and the answer is
// flagged `outside`. Returns [{ size, outside }] in the same order, or null when there are fewer than two usable markers.
A.sizeFromMarkers = function (markers, rfs) {
  const m = (markers || []).filter(x => x && isFinite(x.rf) && x.size > 0).map(x => ({ rf: x.rf, ls: Math.log(x.size) })).sort((a, b) => a.rf - b.rf);
  // two markers at the same place cannot define a slope
  const pts = m.filter((x, i) => i === 0 || x.rf - m[i - 1].rf > 1e-6);
  if (pts.length < 2) return null;
  return rfs.map(rf => {
    let i = 0;
    while (i < pts.length - 2 && rf > pts[i + 1].rf) i++;
    const a = pts[i], b = pts[i + 1], t = (rf - a.rf) / (b.rf - a.rf);
    return { size: Math.exp(a.ls + t * (b.ls - a.ls)), outside: rf < pts[0].rf - 1e-9 || rf > pts[pts.length - 1].rf + 1e-9 };
  });
};
// "250, 150 100" -> [250, 150, 100], largest first
A.parseSizes = function (text) { return String(text || '').split(/[\s,;]+/).map(Number).filter(n => n > 0 && isFinite(n)).sort((a, b) => b - a); };


return A;
});
