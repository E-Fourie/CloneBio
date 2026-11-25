// Counting cells (or nuclei) in a picture, written for CloneBio and quick: every step runs in one pass or two over typed arrays.
//
//   const r = CloneBio.cellcount.analyse({ width, height, data /* RGBA */ }, options)
//     -> { count, cells: [{ x, y, area, d, kind? }], rejected: [{ ..., reason }], threshold, scale, live?, dead? }     x, y, area and d (diameter) in the picture's own pixels
//
// What it does, in order: picks the signal that marks a cell for the kind of picture (a colour channel, darkness, greenness, or how far each
// pixel departs from the local background for clear cells whose edge shows as a ring); takes away the uneven background; smooths a little;
// thresholds (Otsu's method, nudged by `sens`, or a number you set); fills holes; labels the blobs; drops those that are too small or too large;
// and splits touching cells at the peaks of the distance transform. A large picture is first averaged down to a working size, which is what makes
// it fast, and positions are scaled back at the end.
//
// options: mode      'fluor-blue' | 'fluor-green' | 'fluor-red' | 'fluor-gray'   bright cells on a dark field (nuclei, FDA-stained cells)
//                    'dark'    dark cells on a bright field (trypan blue, stained nuclei)
//                    'green'   green cells on a bright field (chloroplast-rich protoplasts)
//                    'clear'   clear cells on a bright field, seen by their edge
//                    'round'   round cells on a bright field, found by voting for their centres: for a photograph of a counting
//                              chamber, where cells touch, the light is uneven and grid lines cross the field (see below)
//                    'livedead' green cells are live and red ones are dead (FDA with propidium iodide); gives live, dead and cells with `kind`
//          bg        radius in pixels of the background to take away (0 = none, default 50)
//          smooth    blur radius 0-4 (default 1)
//          sens      -60..60, added to the automatic threshold (positive counts less, negative counts more)    threshold: a number to use instead
//          minArea   smallest blob, in the picture's pixels (default 30)    maxArea  largest cell (0 = no limit)
//          split     least distance between the centres of touching cells, in pixels (0 = do not split)
//          fill      fill holes in blobs (default true; always for 'clear')       maxSide  working size of the longer side (default 1600)
//          size      for 'round' only: the diameter of a cell in the picture's pixels (0 = work it out from the picture)
//          shape     'off' | 'loose' | 'normal' (default) | 'strict': how hard to be on debris, fibres, notched or lopsided blobs, broken clear cells
//                    and cells much smaller or fainter than the rest. What is left out comes back in `rejected` ({ x, y, area, d, reason }) and is not counted.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).cellcount = api;
})(typeof self !== 'undefined' ? self : this, function () {

  // ── smoothing and background ──
  // One pass of a box blur along each axis, by running sums; the window is cut at the edges.
  function boxBlur(src, w, h, r) {
    if (r <= 0) return src;
    const tmp = new Float32Array(w * h), out = new Float32Array(w * h);
    for (let y = 0; y < h; y++) {
      const row = y * w; let sum = 0, lo = 0, hi = Math.min(r, w - 1);
      for (let i = 0; i <= hi; i++) sum += src[row + i];
      for (let x = 0; x < w; x++) {
        tmp[row + x] = sum / (hi - lo + 1);
        if (x + 1 + r < w) { sum += src[row + x + 1 + r]; hi = x + 1 + r; }
        if (x - r >= 0) { sum -= src[row + x - r]; lo = x - r + 1; }
      }
    }
    for (let x = 0; x < w; x++) {
      let sum = 0, lo = 0, hi = Math.min(r, h - 1);
      for (let i = 0; i <= hi; i++) sum += tmp[i * w + x];
      for (let y = 0; y < h; y++) {
        out[y * w + x] = sum / (hi - lo + 1);
        if (y + 1 + r < h) { sum += tmp[(y + 1 + r) * w + x]; hi = y + 1 + r; }
        if (y - r >= 0) { sum -= tmp[(y - r) * w + x]; lo = y - r + 1; }
      }
    }
    return out;
  }

  // Averages blocks of f x f pixels, so a big picture is worked on at a size that is quick.
  function shrink(img, f) {
    if (f <= 1) return { w: img.width, h: img.height, data: img.data };
    const w = Math.floor(img.width / f), h = Math.floor(img.height / f), out = new Uint8ClampedArray(w * h * 4), n = f * f, src = img.data, W = img.width;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      let r = 0, g = 0, b = 0;
      for (let j = 0; j < f; j++) { let p = ((y * f + j) * W + x * f) * 4; for (let i = 0; i < f; i++, p += 4) { r += src[p]; g += src[p + 1]; b += src[p + 2]; } }
      const o = (y * w + x) * 4; out[o] = r / n; out[o + 1] = g / n; out[o + 2] = b / n; out[o + 3] = 255;
    }
    return { w, h, data: out };
  }

  // ── the signal that marks a cell ──
  function signalOf(d, w, h, mode) {
    const n = w * h, s = new Float32Array(n), p = d;
    for (let i = 0, o = 0; i < n; i++, o += 4) {
      const r = p[o], g = p[o + 1], b = p[o + 2];
      switch (mode) {
        case 'fluor-blue': s[i] = b; break;
        case 'fluor-green': s[i] = g; break;
        case 'fluor-red': s[i] = r; break;
        case 'dark': s[i] = 255 - (0.299 * r + 0.587 * g + 0.114 * b); break;
        case 'green': { const v = g - 0.5 * (r + b); s[i] = v > 0 ? v : 0; break; }
        default: s[i] = 0.299 * r + 0.587 * g + 0.114 * b;       // fluor-gray, and the start of 'clear'
      }
    }
    return s;
  }

  function otsu(u8) {
    const hist = new Float64Array(256); for (let i = 0; i < u8.length; i++) hist[u8[i]]++;
    const total = u8.length; let sumAll = 0; for (let t = 0; t < 256; t++) sumAll += t * hist[t];
    let wB = 0, sumB = 0, best = 0, bestT = 0;
    for (let t = 0; t < 256; t++) {
      wB += hist[t]; if (!wB) continue;
      const wF = total - wB; if (!wF) break;
      sumB += t * hist[t];
      const mB = sumB / wB, mF = (sumAll - sumB) / wF, between = wB * wF * (mB - mF) * (mB - mF);
      if (between > best) { best = between; bestT = t; }
    }
    return bestT;
  }

  // ── masks ──
  function fillHoles(mask, w, h) {
    const outside = new Uint8Array(w * h), stack = new Int32Array(w * h); let sp = 0;
    const push = i => { if (!mask[i] && !outside[i]) { outside[i] = 1; stack[sp++] = i; } };
    for (let x = 0; x < w; x++) { push(x); push((h - 1) * w + x); }
    for (let y = 0; y < h; y++) { push(y * w); push(y * w + w - 1); }
    while (sp) {
      const i = stack[--sp], x = i % w, y = (i - x) / w;
      if (x > 0) push(i - 1); if (x < w - 1) push(i + 1); if (y > 0) push(i - w); if (y < h - 1) push(i + w);
    }
    const out = new Uint8Array(w * h); for (let i = 0; i < out.length; i++) out[i] = mask[i] || !outside[i] ? 1 : 0;
    return out;
  }
  // 3 x 3 grow (max) or shrink (min), `times` times, as two passes of three each
  function morph(mask, w, h, times, grow) {
    let cur = mask;
    for (let t = 0; t < times; t++) {
      const tmp = new Uint8Array(w * h), out = new Uint8Array(w * h);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const i = y * w + x; let v = cur[i];
        if (x > 0) v = grow ? (v | cur[i - 1]) : (v & cur[i - 1]); else if (!grow) v = 0;
        if (x < w - 1) v = grow ? (v | cur[i + 1]) : (v & cur[i + 1]); else if (!grow) v = 0;
        tmp[i] = v;
      }
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const i = y * w + x; let v = tmp[i];
        if (y > 0) v = grow ? (v | tmp[i - w]) : (v & tmp[i - w]); else if (!grow) v = 0;
        if (y < h - 1) v = grow ? (v | tmp[i + w]) : (v & tmp[i + w]); else if (!grow) v = 0;
        out[i] = v;
      }
      cur = out;
    }
    return cur;
  }

  // Connected blobs (8 neighbours): { labels, list: [{ id, area, cx, cy, vxx, vxy, vyy }] }, ids from 1; vxx, vxy, vyy are the spread of the blob.
  function components(mask, w, h) {
    const labels = new Int32Array(w * h), stack = new Int32Array(w * h), list = [];
    for (let s = 0; s < mask.length; s++) {
      if (!mask[s] || labels[s]) continue;
      const id = list.length + 1; let sp = 0, area = 0, sx = 0, sy = 0, sxx = 0, sxy = 0, syy = 0;
      labels[s] = id; stack[sp++] = s;
      while (sp) {
        const i = stack[--sp], x = i % w, y = (i - x) / w; area++; sx += x; sy += y; sxx += x * x; sxy += x * y; syy += y * y;
        for (let dy = -1; dy <= 1; dy++) {
          const yy = y + dy; if (yy < 0 || yy >= h) continue;
          for (let dx = -1; dx <= 1; dx++) {
            const xx = x + dx; if (xx < 0 || xx >= w || (!dx && !dy)) continue;
            const j = yy * w + xx; if (mask[j] && !labels[j]) { labels[j] = id; stack[sp++] = j; }
          }
        }
      }
      const cx = sx / area, cy = sy / area;
      list.push({ id, area, cx, cy, vxx: sxx / area - cx * cx + 1 / 12, vxy: sxy / area - cx * cy, vyy: syy / area - cy * cy + 1 / 12 });
    }
    return { labels, list };
  }

  // Distance to the nearest background pixel, in pixels (a 3-4 chamfer, so within about 8% of the true distance).
  function distance(mask, w, h) {
    const INF = 1e9, d = new Float32Array(w * h);
    for (let i = 0; i < d.length; i++) d[i] = mask[i] ? INF : 0;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const i = y * w + x; if (!d[i]) continue; let v = d[i];
      if (x === 0 || y === 0) v = Math.min(v, 3); // the edge of the picture counts as background
      if (x > 0) v = Math.min(v, d[i - 1] + 3);
      if (y > 0) { v = Math.min(v, d[i - w] + 3); if (x > 0) v = Math.min(v, d[i - w - 1] + 4); if (x < w - 1) v = Math.min(v, d[i - w + 1] + 4); }
      d[i] = v;
    }
    for (let y = h - 1; y >= 0; y--) for (let x = w - 1; x >= 0; x--) {
      const i = y * w + x; if (!d[i]) continue; let v = d[i];
      if (x === w - 1 || y === h - 1) v = Math.min(v, 3);
      if (x < w - 1) v = Math.min(v, d[i + 1] + 3);
      if (y < h - 1) { v = Math.min(v, d[i + w] + 3); if (x < w - 1) v = Math.min(v, d[i + w + 1] + 4); if (x > 0) v = Math.min(v, d[i + w - 1] + 4); }
      d[i] = v;
    }
    for (let i = 0; i < d.length; i++) d[i] /= 3;
    return d;
  }

  // The largest value within r pixels along each axis (a sliding maximum, so the time does not grow with r).
  function maxFilter(src, w, h, r) {
    const tmp = new Float32Array(w * h), out = new Float32Array(w * h), q = new Int32Array(Math.max(w, h));
    const slide = (get, set, len) => {
      let head = 0, tail = 0;
      for (let i = 0; i < len + r; i++) {
        if (i < len) { const v = get(i); while (tail > head && get(q[tail - 1]) <= v) tail--; q[tail++] = i; }
        const c = i - r; if (c < 0) continue;
        while (q[head] < c - r) head++;
        set(c, get(q[head]));
      }
    };
    for (let y = 0; y < h; y++) slide(i => src[y * w + i], (i, v) => { tmp[y * w + i] = v; }, w);
    for (let x = 0; x < w; x++) slide(i => tmp[i * w + x], (i, v) => { out[i * w + x] = v; }, h);
    return out;
  }

  // ── one picture, one signal ──
  // Returns blobs as [{ x, y, area }] in working pixels.
  function findBlobs(sig, w, h, o) {
    let s = sig;
    // the background is a blur of the picture; with a dark ring round the field, only the field takes part (a blur weighted by the field)
    let fieldF = null, fieldBlur = r => null;
    if (o.field) {
      fieldF = Float32Array.from(o.field); const memo = new Map();
      fieldBlur = r => { if (!memo.has(r)) memo.set(r, boxBlur(fieldF, w, h, r)); return memo.get(r); };
      s = Float32Array.from(s); for (let i = 0; i < s.length; i++) if (!o.field[i]) s[i] = 0;
    }
    const blurBg = r => {
      if (!o.field) return boxBlur(s, w, h, r);
      const num = boxBlur(s, w, h, r), den = fieldBlur(r), out = new Float32Array(w * h);
      for (let i = 0; i < out.length; i++) out[i] = den[i] > 0.02 ? num[i] / den[i] : 0;
      return out;
    };
    if (o.mode === 'clear') {
      // a clear cell shows as an edge: how far a pixel is from its surroundings, either way, is the signal
      const bgBlur = blurBg(Math.max(4, o.bg || 12));
      const dev = new Float32Array(w * h); for (let i = 0; i < dev.length; i++) dev[i] = o.field && !o.field[i] ? 0 : Math.abs(s[i] - bgBlur[i]);
      s = dev;
    } else if (o.bg > 0) {
      const bgBlur = blurBg(o.bg), out = new Float32Array(w * h);
      for (let i = 0; i < out.length; i++) { const v = s[i] - bgBlur[i]; out[i] = v > 0 && (!o.field || o.field[i]) ? v : 0; }
      s = out;
    }
    if (o.smooth > 0) s = boxBlur(boxBlur(s, w, h, o.smooth), w, h, o.smooth);
    let lo = Infinity, hi = -Infinity; for (let i = 0; i < s.length; i++) { const v = s[i]; if (v < lo) lo = v; if (v > hi) hi = v; }
    if (!(hi > lo)) return { blobs: [], rejected: [], threshold: 0 };
    const k = 255 / (hi - lo), u8 = new Uint8Array(w * h); for (let i = 0; i < u8.length; i++) u8[i] = (s[i] - lo) * k;
    if (o.field) for (let i = 0; i < u8.length; i++) if (!o.field[i]) u8[i] = 0;
    const auto = otsu(u8);
    const at = thr => {
    let mask = new Uint8Array(w * h); for (let i = 0; i < mask.length; i++) mask[i] = u8[i] > thr ? 1 : 0;
    // thin straight lines (the grid of a counting chamber, a fibre laid across the picture) come out before blobs are joined up
    mask = stripLines(mask, w, h, o.lineRun || 40);
    const raw = mask;
    if (o.mode === 'clear') {
      // the edge ring is joined up (grown), filled, and shrunk back, which gives a solid blob for each cell
      mask = fillHoles(morph(mask, w, h, 2, true), w, h);
      mask = morph(mask, w, h, 2, false);
    } else if (o.fill !== false) mask = fillHoles(mask, w, h);
    // Opening (shrink, then grow back) takes away anything thinner than a fraction of the smallest cell: dust, fibres and the arms that join a
    // cell to debris. Whole cells come back to their size.
    const dMin = 2 * Math.sqrt(Math.max(1, o.minArea) / Math.PI), openR = o.open === undefined ? Math.max(1, Math.min(4, Math.round(dMin / 7))) : o.open;
    if (openR > 0 && o.shape !== 'off') mask = morph(morph(mask, w, h, openR, false), w, h, openR, true);
    const cc = components(mask, w, h), minA = o.minArea, maxA = o.maxArea;
    const keep = cc.list.filter(c => c.area >= minA);
    const level = LEVELS[o.shape === undefined ? 'normal' : o.shape] || null, ringy = !!level && o.mode === 'clear';
    const dist = o.split > 0 || ringy ? distance(mask, w, h) : null;

    // What each blob looks like: its brightness, its outline (for how round it is), and for clear cells how much of the ring is there.
    if (level && keep.length) {
      const need = new Array(cc.list.length + 2).fill(null), BINS = 24; for (const c of keep) need[c.id] = c;
      for (const c of keep) { c.sum = 0; c.pts = []; c.bins = ringy ? new Uint8Array(BINS) : null; c.inN = 0; c.inSum = 0; c.bandN = 0; c.bandSum = 0; }
      const lab = cc.labels;
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const i = y * w + x, id = lab[i]; if (!id) continue;
        const c = need[id]; if (!c) continue;
        c.sum += u8[i];
        if (x === 0 || y === 0 || x === w - 1 || y === h - 1 || lab[i - 1] !== id || lab[i + 1] !== id || lab[i - w] !== id || lab[i + w] !== id) c.pts.push(x, y);
        if (ringy) {
          const d = dist[i];
          if (d <= 3.2) { c.bandN++; c.bandSum += u8[i]; if (raw[i]) c.bins[Math.min(BINS - 1, Math.floor((Math.atan2(y - c.cy, x - c.cx) + Math.PI) / (2 * Math.PI) * BINS))] = 1; }
          else if (d > 4.5) { c.inN++; c.inSum += u8[i]; }
        }
      }
      for (const c of keep) {
        const tr = c.vxx + c.vyy, det = c.vxx * c.vyy - c.vxy * c.vxy, disc = Math.sqrt(Math.max(0, tr * tr / 4 - det));
        c.axis = Math.sqrt((tr / 2 + disc) / Math.max(1e-6, tr / 2 - disc));        // long axis over short axis of the best-fitting ellipse
        c.solidity = Math.min(1, c.area / hullArea(c.pts, c.area));                  // 1 for a smooth round shape, less for notches and arms
        c.mean = c.sum / c.area;
        if (ringy) { let n = 0; for (let k = 0; k < BINS; k++) n += c.bins[k]; c.ring = n / BINS; c.inner = c.inN > 12 && c.bandSum > 0 ? (c.inSum / c.inN) / (c.bandSum / c.bandN) : 0; }
        c.pts = null;
      }
    }

    // blobs that hold more than one centre are split; the others are one cell
    const entries = [];
    if (o.split > 0 && keep.length) {
      const mf = maxFilter(dist, w, h, Math.max(1, Math.round(o.split)));
      const peaks = new Uint8Array(w * h);
      for (let i = 0; i < peaks.length; i++) if (mask[i] && dist[i] >= 1.5 && dist[i] >= mf[i] - 1e-4) peaks[i] = 1;
      const pk = components(peaks, w, h), byComp = new Map();
      for (const p of pk.list) { const id = cc.labels[Math.round(p.cy) * w + Math.round(p.cx)]; if (!id) continue; p.peak = dist[Math.round(p.cy) * w + Math.round(p.cx)]; if (!byComp.has(id)) byComp.set(id, []); byComp.get(id).push(p); }
      // Two centres are two cells only if there is a real neck between them. Taking the pixels of the blob from the deepest inwards, the moment
      // two regions that each hold a centre meet is the neck: if it is nearly as thick as the smaller centre (SADDLE), it was one cell with a
      // bumpy edge, and the centres are joined into one.
      const SADDLE = 0.85;
      let lists = null;                                      // the pixels of each blob that holds several centres, gathered in one pass
      const pixelsOf = id => {
        if (!lists) { lists = new Map(); for (const [k, ms] of byComp) if (ms.length > 1) lists.set(k, []); for (let i = 0; i < mask.length; i++) { const l = lists.get(cc.labels[i]); if (l) l.push(i); } }
        return lists.get(id);
      };
      for (const [id, ms0] of byComp) {
        if (ms0.length < 2) continue;
        const pix = pixelsOf(id);
        pix.sort((p, q) => dist[q] - dist[p]);
        const local = new Map(pix.map((p, k) => [p, k])), parent = pix.map((_, k) => k), peak = new Float32Array(pix.length), rep = new Int32Array(pix.length).fill(-1), seen = new Uint8Array(pix.length);
        const find = x => { while (parent[x] !== x) { parent[x] = parent[parent[x]]; x = parent[x]; } return x; };
        const mp = ms0.map((m, k) => { const li = local.get(Math.round(m.cy) * w + Math.round(m.cx)); if (li !== undefined && m.peak > peak[li]) { peak[li] = m.peak; rep[li] = k; } return k; });
        const mparent = mp.slice(), mfind = x => { while (mparent[x] !== x) { mparent[x] = mparent[mparent[x]]; x = mparent[x]; } return x; };
        for (let k = 0; k < pix.length; k++) {
          const p = pix[k], x = p % w, y = (p - x) / w; seen[k] = 1;
          for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
            if (!dx && !dy) continue;
            const xx = x + dx, yy = y + dy; if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
            const q = local.get(yy * w + xx); if (q === undefined || !seen[q]) continue;
            const ra = find(k), rb = find(q); if (ra === rb) continue;
            if (peak[ra] > 0 && peak[rb] > 0 && dist[p] >= SADDLE * Math.min(peak[ra], peak[rb])) mparent[mfind(rep[ra])] = mfind(rep[rb]);
            const top = peak[ra] >= peak[rb] ? ra : rb, other = top === ra ? rb : ra;
            parent[other] = top;
          }
        }
        // the joined centres become one, placed at their average
        const groups = new Map();
        ms0.forEach((m, k) => { const g = mfind(k); if (!groups.has(g)) groups.set(g, []); groups.get(g).push(m); });
        byComp.set(id, [...groups.values()].map(list => ({ cx: list.reduce((t, m) => t + m.cx, 0) / list.length, cy: list.reduce((t, m) => t + m.cy, 0) / list.length })));
      }
      const many = new Set(); for (const [id, ms] of byComp) if (ms.length > 1) many.add(id);
      // pixels of the blobs that hold more than one centre go to the nearest centre
      const share = new Map(); for (const id of many) share.set(id, byComp.get(id).map(() => ({ n: 0 })));
      if (many.size) for (let i = 0; i < mask.length; i++) {
        const id = cc.labels[i]; if (!id || !many.has(id)) continue;
        const ms = byComp.get(id), x = i % w, y = (i - x) / w; let best = 0, bd = Infinity;
        for (let m = 0; m < ms.length; m++) { const dx = x - ms[m].cx, dy = y - ms[m].cy, dd = dx * dx + dy * dy; if (dd < bd) { bd = dd; best = m; } }
        share.get(id)[best].n++;
      }
      for (const c of keep) {
        if (many.has(c.id)) { const ms = byComp.get(c.id), sh = share.get(c.id); ms.forEach((m, k) => entries.push({ x: m.cx, y: m.cy, area: sh[k].n, c, multi: true })); }
        else entries.push({ x: c.cx, y: c.cy, area: c.area, c, multi: false });
      }
    } else for (const c of keep) entries.push({ x: c.cx, y: c.cy, area: c.area, c, multi: false });

    // Which of them are cells worth counting. What a prep looks like sets the measure: the middle of the single blobs is what a cell is here, and
    // anything much smaller or fainter is debris; what is long, notched or lopsided is a fibre, a fragment or a broken cell; a clear cell whose ring
    // has a gap has lost its membrane, and a solid dark blob is not a clear cell at all.
    const blobs = [], rejected = [];
    // The size and brightness of a cell in this picture: the figure that half of all the blob area lies above, so a crowd of specks does not set it.
    const typical = f => { const v = entries.map(e => ({ v: f(e), a: e.area })).sort((p, q) => p.v - q.v), total = v.reduce((t, x) => t + x.a, 0); let run = 0; for (const x of v) { run += x.a; if (run >= total / 2) return x.v; } return 0; };
    const ref = o.refArea > 0, enough = !!level && (ref || (entries.filter(e => !e.multi).length >= 4 && entries.length >= 6)), medA = ref ? o.refArea : enough ? typical(e => e.area) : 0, medM = enough && !ref ? typical(e => e.c.mean) : 0;
    // A solid dark blob is not a clear cell (which shows as a ring). How solid is "solid" depends on the picture: when the cells themselves look
    // filled in (a blurred picture) only blobs well beyond the usual count.
    const singles = entries.filter(e => !e.multi && ringy), inners = singles.map(e => e.c.inner).sort((p, q) => p - q);
    const solidAt = Math.max(1.05, singles.length >= 6 ? 1.5 * inners[inners.length >> 1] : 0), solid = c => ringy && c.inner > solidAt;
    const sizes = entries.filter(e => !e.multi).map(e => e.area).sort((p, q) => p - q), medN = ref ? o.refArea : sizes.length ? sizes[sizes.length >> 1] : 0;
    const why = e => {
      if (!level) return null;
      const c = e.c;
      if (enough && e.area < level.small * medA) return 'small';
      if (enough && e.area > level.large * medN) return 'large';        // far bigger than the usual cell: a clump, or a stain along the edge
      if (enough && c.mean < 0.3 * medM) return 'faint';
      if (!e.multi) {
        if (c.axis > level.fibre) return 'elongated';
        if (c.solidity < level.sol || c.axis > level.axis) return 'irregular';
        if (ringy) { if (c.ring < level.ring) return 'broken'; if (solid(c)) return 'debris'; }
      }
      return null;
    };
    for (const e of entries) {
      if (maxA > 0 && e.area > maxA) continue;
      const reason = why(e), cell = { x: e.x, y: e.y, area: e.area, mean: e.c.mean ? e.c.mean * (hi - lo) / 255 : 0 };      // mean: the strength of the signal, in the units it was measured in
      if (reason) { cell.reason = reason; rejected.push(cell); } else blobs.push(cell);
    }
    return { blobs, rejected, threshold: thr, auto, debug: o.debug ? entries.map(e => ({ x: e.x, y: e.y, area: e.area, multi: e.multi, sol: e.c.solidity, axis: e.c.axis, mean: e.c.mean, ring: e.c.ring, inner: e.c.inner })) : undefined };
    };
    const clamp = t => Math.max(1, Math.min(254, Math.round(t)));
    const base = typeof o.threshold === 'number' ? o.threshold : clamp(auto + (o.sens || 0));
    let best = at(base);
    // Clear cells are faint rings, and strong debris pulls the automatic threshold above them. The count is tried at two lower thresholds too, and the one
    // that gives the most whole cells (those that pass every check) is kept; a higher threshold wins a tie.
    if ((o.mode === 'clear' || o.mode === 'green') && typeof o.threshold !== 'number' && o.shape !== 'off' && o.search !== false) {
      for (const f of o.mode === 'green' ? [0.85, 0.72] : [0.82, 0.68]) { const t = clamp(base * f); if (t === base) continue; const r = at(t); if (r.blobs.length > best.blobs.length * 1.04 + 1) best = r; else if (o.mode === 'green') break; }
    }
    return best;
  }

  // How strict to be about shape: smallest solidity, longest long-to-short axis for a fibre and for a cell, and how much of a clear cell's ring must be there.
  const LEVELS = {
    off: null,
    loose: { sol: 0.8, fibre: 4.0, axis: 2.6, ring: 0.55, small: 0.25, large: 8 },
    normal: { sol: 0.88, fibre: 3.0, axis: 1.6, ring: 0.75, small: 0.35, large: 5 },
    strict: { sol: 0.93, fibre: 2.2, axis: 1.35, ring: 0.9, small: 0.45, large: 4 }
  };

  // Area of the convex hull of a blob's outline pixels, widened by half a pixel all round so it can be set against the blob's pixel count.
  function hullArea(pts, fallback) {
    const n = pts.length >> 1; if (n < 3) return fallback;
    const idx = Array.from({ length: n }, (_, i) => i).sort((a, b) => pts[2 * a] - pts[2 * b] || pts[2 * a + 1] - pts[2 * b + 1]);
    const cross = (o, a, b) => (pts[2 * a] - pts[2 * o]) * (pts[2 * b + 1] - pts[2 * o + 1]) - (pts[2 * a + 1] - pts[2 * o + 1]) * (pts[2 * b] - pts[2 * o]);
    const lower = [], upper = [];
    for (const i of idx) { while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], i) <= 0) lower.pop(); lower.push(i); }
    for (let k = idx.length - 1; k >= 0; k--) { const i = idx[k]; while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], i) <= 0) upper.pop(); upper.push(i); }
    const hull = lower.slice(0, -1).concat(upper.slice(0, -1)); let a = 0, per = 0;
    for (let k = 0; k < hull.length; k++) { const p = hull[k], q = hull[(k + 1) % hull.length]; a += pts[2 * p] * pts[2 * q + 1] - pts[2 * q] * pts[2 * p + 1]; per += Math.hypot(pts[2 * p] - pts[2 * q], pts[2 * p + 1] - pts[2 * q + 1]); }
    return Math.max(fallback, Math.abs(a) / 2 + per / 2 + 1);
  }

  // Clears runs of at least `minRun` pixels along a row or column that have nothing above and below them: a line, not a cell.
  function stripLines(mask, w, h, minRun) {
    const out = Uint8Array.from(mask), gap = 5;
    const sparse = (get, from, to) => { let n = 0; for (let k = from; k < to; k++) n += get(k); return n < 0.25 * (to - from); };
    for (let y = 0; y < h; y++) {
      const ya = Math.max(0, y - gap), yb = Math.min(h - 1, y + gap);
      for (let x = 0; x < w;) {
        if (!mask[y * w + x]) { x++; continue; }
        let e = x; while (e < w && mask[y * w + e]) e++;
        if (e - x >= minRun && sparse(k => mask[ya * w + k], x, e) && sparse(k => mask[yb * w + k], x, e)) for (let k = x; k < e; k++) out[y * w + k] = 0;
        x = e;
      }
    }
    for (let x = 0; x < w; x++) {
      const xa = Math.max(0, x - gap), xb = Math.min(w - 1, x + gap);
      for (let y = 0; y < h;) {
        if (!mask[y * w + x]) { y++; continue; }
        let e = y; while (e < h && mask[e * w + x]) e++;
        if (e - y >= minRun && sparse(k => mask[k * w + xa], y, e) && sparse(k => mask[k * w + xb], y, e)) for (let k = y; k < e; k++) out[k * w + x] = 0;
        y = e;
      }
    }
    return out;
  }

  // A picture taken down a microscope eyepiece has a dark ring round the lit field. Pixels far darker than the field are not part of it; they are
  // left out of the background and of the count, so the ring's soft edge is not read as cells. Null when the picture has no such dark part.
  function fieldMask(d, w, h) {
    const n = w * h, lum = new Float32Array(n);
    for (let i = 0, o = 0; i < n; i++, o += 4) lum[i] = 0.299 * d[o] + 0.587 * d[o + 1] + 0.114 * d[o + 2];
    const soft = boxBlur(lum, w, h, Math.max(2, Math.round(Math.min(w, h) / 120))), u8 = new Uint8Array(n);
    for (let i = 0; i < n; i++) u8[i] = Math.max(0, Math.min(255, soft[i]));
    const t = otsu(u8), cut = 0.5 * t; let hi = 0, nHi = 0;
    for (let i = 0; i < n; i++) if (u8[i] > t) { hi += u8[i]; nHi++; }
    if (!nHi || hi / nHi < 110) return null;                        // the picture is dark all over: nothing to leave out
    let mask = new Uint8Array(n), dark = 0; for (let i = 0; i < n; i++) { mask[i] = u8[i] > cut ? 1 : 0; if (!mask[i]) dark++; }
    if (dark < 0.04 * n || dark > 0.8 * n) return null;
    mask = fillHoles(mask, w, h);                                   // a dark speck inside the field belongs to it
    return morph(mask, w, h, Math.max(2, Math.round(Math.min(w, h) / 120)), false);
  }

  /* ── round cells found by their edge: for a photograph down a microscope of cells in a counting chamber ──
  //
  // Thresholding asks "is this pixel part of a cell"; where cells touch, where the light is uneven, and where a
  // chamber's grid lines cross the field, that question has no good answer and whole clumps come out as one blob.
  // This asks a different question: "is there a round edge here". Every strong edge pixel votes for the centre it
  // would have if it lay on a circle of a given size, so a round cell's whole edge votes for the same point and its
  // centre adds up, whether or not it touches its neighbours. Debris votes in all directions and adds up nowhere.
  //
  // The size of the cells is worked out from the picture, then each cell's own size is measured from its edge, and
  // a cell is kept only if enough of its edge is really there, which is what leaves out debris and grid lines. */

  // A quantile from a sample of the pixels: sorting every one of them is by far the slowest step, and a sample of
  // tens of thousands gives the same figure to well within one level.
  function sampleQuantile(arr, q) {
    const step = Math.max(1, Math.floor(arr.length / 60000)), m = Math.floor(arr.length / step);
    if (m < 1) return 0;
    const a = new Float32Array(m);
    for (let i = 0, j = 0; j < m; i += step, j++) a[j] = arr[i];
    a.sort();
    return a[Math.min(m - 1, Math.max(0, Math.floor(m * q)))];
  }

  // The slope of the picture at each pixel (a Sobel pair), and how steep it is.
  function gradients(lum, w, h) {
    const g = boxBlur(lum, w, h, 1), gx = new Float32Array(w * h), gy = new Float32Array(w * h), mag = new Float32Array(w * h);
    for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      const a = g[i - w - 1], b = g[i - w], c = g[i - w + 1], d = g[i - 1], e = g[i + 1], f = g[i + w - 1], k = g[i + w], l = g[i + w + 1];
      const sx = (c + 2 * e + l) - (a + 2 * d + f), sy = (f + 2 * k + l) - (a + 2 * b + c);
      gx[i] = sx; gy[i] = sy; mag[i] = Math.sqrt(sx * sx + sy * sy);
    }
    return { gx, gy, mag };
  }

  // The votes for a centre at one size: each steep enough pixel votes at that distance either way along its slope.
  function voteCentres(G, w, h, r, cut, skip) {
    const { gx, gy, mag } = G, acc = new Float32Array(w * h);
    for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
      const i = y * w + x, m = mag[i];
      if (m < cut || (skip && skip[i])) continue;
      const ux = gx[i] / m, uy = gy[i] / m;
      let xx = Math.round(x + r * ux), yy = Math.round(y + r * uy);
      if (xx >= 0 && yy >= 0 && xx < w && yy < h) acc[yy * w + xx] += m;
      xx = Math.round(x - r * ux); yy = Math.round(y - r * uy);
      if (xx >= 0 && yy >= 0 && xx < w && yy < h) acc[yy * w + xx] += m;
    }
    return boxBlur(acc, w, h, Math.max(1, Math.round(r * 0.16)));      // votes a pixel or two apart are the same vote
  }

  // How much a map of votes stands out: a size that matches the cells gives sharp peaks, one that does not gives a flat map.
  function standOut(acc) {
    const hi = sampleQuantile(acc, 0.9995), mid = sampleQuantile(acc, 0.5), nine = sampleQuantile(acc, 0.9);
    return hi <= mid ? 0 : (hi - mid) / (nine - mid + 1e-6);
  }

  // A first guess at the size of a cell here: the radius whose votes stand out most, looked for over the allowed range.
  function guessRadius(G, w, h, rmin, rmax, cut, skip) {
    let best = { r: rmin, p: -1 };
    for (let r = rmin; r <= rmax + 1e-9; r *= 1.25) { const p = standOut(voteCentres(G, w, h, r, cut, skip)); if (p > best.p) best = { r, p }; }
    for (const k of [0.8, 0.9, 1.1, 1.25]) {                            // a size half way between two of those steps is common
      const r = best.r * k; if (r < rmin || r > rmax) continue;
      const p = standOut(voteCentres(G, w, h, r, cut, skip)); if (p > best.p) best = { r, p };
    }
    return best.r;
  }

  // The peaks of a map, at least `sep` apart, strongest first. The grid of boxes keeps this quick when there are many.
  function topPeaks(score, w, h, sep, minScore) {
    const idx = [];
    for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) {
      const i = y * w + x, v = score[i];
      if (v < minScore) continue;
      if (v < score[i - 1] || v < score[i + 1] || v < score[i - w] || v < score[i + w] ||
          v < score[i - w - 1] || v < score[i - w + 1] || v < score[i + w - 1] || v < score[i + w + 1]) continue;
      idx.push(i);
    }
    idx.sort((a, b) => score[b] - score[a] || a - b);
    const box = Math.max(2, Math.round(sep)), gw = Math.ceil(w / box) + 2, grid = new Map(), out = [];
    for (const i of idx) {
      const x = i % w, y = (i - x) / w, bx = Math.floor(x / box), by = Math.floor(y / box);
      let clash = false;
      for (let dy = -1; dy <= 1 && !clash; dy++) for (let dx = -1; dx <= 1 && !clash; dx++) {
        const list = grid.get((by + dy) * gw + (bx + dx)); if (!list) continue;
        for (const j of list) if (Math.hypot(x - j[0], y - j[1]) < sep) { clash = true; break; }
      }
      if (clash) continue;
      const key = by * gw + bx; if (!grid.has(key)) grid.set(key, []); grid.get(key).push([x, y]);
      out.push({ x, y, score: score[i] });
    }
    return out;
  }

  // The edge of a cell, sampled all the way round at one radius. At a real edge the picture steps up from the cell to
  // the lighter background, so the step outward is what is measured: the inside of a cell is darker than the background
  // too, and darkness alone would pick a radius well inside the cell.
  function edgeRound(lum, w, h, x, y, r, n, step) {
    let on = 0, used = 0, sum = 0;
    for (let k = 0; k < n; k++) {
      const a = 2 * Math.PI * k / n, ca = Math.cos(a), sa = Math.sin(a);
      const xi = Math.round(x + 0.82 * r * ca), yi = Math.round(y + 0.82 * r * sa);
      const xo = Math.round(x + 1.22 * r * ca), yo = Math.round(y + 1.22 * r * sa);
      if (xi < 1 || yi < 1 || xi >= w - 1 || yi >= h - 1 || xo < 1 || yo < 1 || xo >= w - 1 || yo >= h - 1) continue;
      const d = lum[yo * w + xo] - lum[yi * w + xi];
      used++; sum += d; if (d > step) on++;
    }
    return used >= n * 0.6 ? { frac: on / used, mean: sum / used } : { frac: 0, mean: 0 };
  }

  // One cell's own size: the radius near the usual one whose edge is clearest the whole way round.
  function measureRadius(lum, w, h, x, y, r0, step) {
    let best = null;
    for (let r = r0 * 0.55; r <= r0 * 1.6 + 1e-9; r += Math.max(0.5, r0 * 0.06)) {
      const s = edgeRound(lum, w, h, x, y, r, 36, step), v = s.frac + s.mean / 30;
      if (!best || v > best.v) best = { v, r, frac: s.frac, mean: s.mean };
    }
    return best || { r: r0, frac: 0, mean: 0 };
  }

  // Long, thin, bright lines (a counting chamber's grid, a scratch): a bright run far longer than a cell. Their edges
  // do not vote, so a line is never read as a row of cells.
  function brightLines(lum, w, h, bg, minRun) {
    const bright = new Uint8Array(w * h), out = new Uint8Array(w * h);
    for (let i = 0; i < bright.length; i++) bright[i] = lum[i] - bg[i] > 3 ? 1 : 0;
    for (let y = 0; y < h; y++) for (let x = 0; x < w;) {
      if (!bright[y * w + x]) { x++; continue; }
      let e = x; while (e < w && bright[y * w + e]) e++;
      if (e - x >= minRun) for (let k = x; k < e; k++) out[y * w + k] = 1;
      x = e;
    }
    for (let x = 0; x < w; x++) for (let y = 0; y < h;) {
      if (!bright[y * w + x]) { y++; continue; }
      let e = y; while (e < h && bright[e * w + x]) e++;
      if (e - y >= minRun) for (let k = y; k < e; k++) out[k * w + x] = 1;
      y = e;
    }
    return out;
  }

  // How much of a cell's edge has to be there. 'off' keeps every centre the votes found; the stricter the level, the
  // more of the circle must show a real step out to the background.
  const ROUND_RING = { off: 0, loose: 0.5, normal: 0.62, strict: 0.75 };

  // Round cells in one picture (working pixels in, working pixels out): [{ x, y, r, ring, edge }], and those left out.
  function findRound(lum, w, h, o) {
    const rmin = Math.max(3, o.rmin), rmax = Math.max(rmin + 1, o.rmax);
    const bg = boxBlur(lum, w, h, Math.round(Math.max(8, rmax * 2.5)));
    let skip = o.lines === false ? null : brightLines(lum, w, h, bg, Math.round(rmax * 3));
    if (skip) skip = morph(skip, w, h, 2, true);     // the slope on either side of a line is part of the line
    const G = gradients(lum, w, h), cut = sampleQuantile(G.mag, 0.8);
    const need = ROUND_RING[o.shape === undefined ? 'normal' : o.shape] || 0;
    const step = o.edgeStep === undefined ? 3 : o.edgeStep;
    let guess;
    if (o.r > 0) guess = o.r;
    else {
      // the usual size is looked for on a coarse copy: a size is wanted here, not a position, and coarse is quick
      const q = Math.max(1, Math.round(Math.max(w, h) / 430));
      if (q === 1) guess = guessRadius(G, w, h, rmin, rmax, cut, skip);
      else {
        const cw = Math.floor(w / q), ch = Math.floor(h / q), cl = new Float32Array(cw * ch), cs = skip ? new Uint8Array(cw * ch) : null;
        for (let y = 0; y < ch; y++) for (let x = 0; x < cw; x++) {
          let s = 0, sk = 0;
          for (let j = 0; j < q; j++) for (let i = 0; i < q; i++) { const p = (y * q + j) * w + x * q + i; s += lum[p]; if (skip && skip[p]) sk = 1; }
          cl[y * cw + x] = s / (q * q); if (cs) cs[y * cw + x] = sk;
        }
        const cg = gradients(cl, cw, ch);
        guess = guessRadius(cg, cw, ch, Math.max(2, rmin / q), Math.max(3, rmax / q), sampleQuantile(cg.mag, 0.8), cs) * q;
      }
    }
    const sens = o.sens || 0;
    const oneRound = r0 => {
      const acc = voteCentres(G, w, h, r0, cut, skip);
      const minScore = sampleQuantile(acc, 0.995) * (0.35 * Math.pow(10, sens / 50));
      const kept = [], out = [];
      for (const p of topPeaks(acc, w, h, 0.5 * 2 * r0, minScore)) {
        const m = measureRadius(lum, w, h, p.x, p.y, r0, step);
        (m.frac >= need ? kept : out).push({ x: p.x, y: p.y, r: m.r, ring: m.frac, edge: m.mean, score: p.score });
      }
      return { kept, out };
    };
    // The first size is only a guess, and a guess that is out moves the count: too large and two neighbours merge into
    // one, too small and one cell is found twice. So the cells found have their own size measured, and the round is
    // repeated at that size until it stops moving.
    let r0 = guess, r = oneRound(r0);
    for (let k = 0; k < 3 && r.kept.length >= 8; k++) {
      const rs = r.kept.map(c => c.r).sort((a, b) => a - b), med = rs[rs.length >> 1];
      if (med > r0 * 0.93 && med < r0 * 1.07) break;
      r0 = med; r = oneRound(r0);
    }
    // How deep a cell's edge is in this picture, taken from the ones whose edge is there the whole way round.
    // A candidate whose edge is far shallower than that is not a cell but a patch of background, which is what the
    // closely ruled part of a counting chamber throws up: parallel lines a cell's width apart point at each other.
    const sure = r.kept.filter(c => c.ring >= 0.9).map(c => c.edge).sort((a, b) => a - b);
    const faintAt = sure.length >= 6 ? Math.max(4, 0.3 * sure[sure.length >> 1]) : 0;
    const strong = [], faint = [];
    for (const c of r.kept) (c.edge >= faintAt ? strong : faint).push(c);
    // two circles sitting almost on top of each other are one cell: the weaker one goes
    const sorted = strong.slice().sort((a, b) => b.score - a.score || a.x - b.x), keep = [];
    for (const c of sorted) { if (keep.some(k => Math.hypot(k.x - c.x, k.y - c.y) < 0.55 * (k.r + c.r))) continue; keep.push(c); }
    return { cells: keep, rejected: r.out.concat(faint.map(c => Object.assign({ faint: true }, c))), radius: r0, edgeDepth: faintAt };
  }

  // Black point, white point and gamma, as a table from every input level to its output: below the black point is black, above the white
  // point is white, and a gamma above 1 lightens the middle tones. Null when the levels change nothing.
  function levelsLut(l) {
    if (!l) return null;
    const black = Math.max(0, Math.min(254, Number(l.black) || 0)), white = Math.max(black + 1, Math.min(255, l.white == null ? 255 : Number(l.white))), gamma = Math.max(0.05, Number(l.gamma) || 1);
    if (black === 0 && white === 255 && gamma === 1) return null;
    const lut = new Uint8ClampedArray(256);
    for (let i = 0; i < 256; i++) lut[i] = Math.round(255 * Math.pow(Math.max(0, Math.min(1, (i - black) / (white - black))), 1 / gamma));
    return lut;
  }
  function applyLut(data, lut) {
    const out = new Uint8ClampedArray(data.length);
    for (let i = 0; i < data.length; i += 4) { out[i] = lut[data[i]]; out[i + 1] = lut[data[i + 1]]; out[i + 2] = lut[data[i + 2]]; out[i + 3] = data[i + 3]; }
    return out;
  }

  function analyse(img, options) {
    const o = Object.assign({ mode: 'fluor-gray', bg: 50, smooth: 1, sens: 0, minArea: 30, maxArea: 0, split: 0, fill: true, maxSide: 1600 }, options || {});
    const f = Math.max(1, Math.ceil(Math.max(img.width, img.height) / (o.maxSide || 1600)));
    const lut = levelsLut(o.levels), shrunk = shrink(img, f), small = lut ? { w: shrunk.w, h: shrunk.h, data: applyLut(shrunk.data, lut) } : shrunk, f2 = f * f;
    // sizes and radii are given in the picture's pixels; the work is done on the shrunken copy
    const brightField = o.mode === 'green' || o.mode === 'dark' || o.mode === 'clear', field = brightField && o.field !== false ? fieldMask(small.data, small.w, small.h) : null;
    const w = Object.assign({}, o, { field, bg: Math.round(o.bg / f), smooth: o.smooth > 0 ? Math.max(1, Math.round(o.smooth / f)) : 0, minArea: Math.max(2, o.minArea / f2), maxArea: o.maxArea / f2, split: o.split / f, lineRun: Math.max(12, Math.round(40 / f)) });
    const out = { width: img.width, height: img.height, scale: f, cells: [], field: !!field };
    const toCell = (b, kind) => { const c = { x: (b.x + 0.5) * f, y: (b.y + 0.5) * f, area: b.area * f2, d: 2 * Math.sqrt(b.area * f2 / Math.PI) }; if (kind) c.kind = kind; if (b.reason) c.reason = b.reason; return c; };
    if (o.mode === 'round') {
      const n = small.w * small.h, lum = new Float32Array(n), d = small.data;
      for (let i = 0, p = 0; i < n; i++, p += 4) lum[i] = 0.299 * d[p] + 0.587 * d[p + 1] + 0.114 * d[p + 2];
      // sizes are given in the picture's own pixels; the work is done on the shrunken copy
      const minD = o.minArea > 0 ? 2 * Math.sqrt(o.minArea / Math.PI) : 0, maxD = o.maxArea > 0 ? 2 * Math.sqrt(o.maxArea / Math.PI) : 0;
      const r = findRound(lum, small.w, small.h, {
        rmin: Math.max(3, (minD > 0 ? minD / 2 : 8) / f), rmax: Math.max(5, (maxD > 0 ? maxD / 2 : 70) / f),
        r: o.size > 0 ? o.size / 2 / f : 0, shape: o.shape, sens: o.sens || 0, lines: o.lines, edgeStep: o.edgeStep
      });
      const round = (c, reason) => { const cell = { x: (c.x + 0.5) * f, y: (c.y + 0.5) * f, d: 2 * c.r * f, area: Math.PI * (c.r * f) * (c.r * f), ring: c.ring, mean: c.edge }; if (reason) cell.reason = reason; return cell; };
      out.cells = r.cells.filter(c => { const d2 = 2 * c.r * f; return (!minD || d2 >= minD) && (!maxD || d2 <= maxD); }).map(c => round(c));
      out.rejected = r.rejected.map(c => round(c, c.faint ? 'faint' : 'not round'))
        .concat(r.cells.filter(c => { const d2 = 2 * c.r * f; return (minD && d2 < minD) || (maxD && d2 > maxD); }).map(c => round(c, 2 * c.r * f < minD ? 'small' : 'large')));
      out.cellSize = 2 * r.radius * f;
      out.count = out.cells.length;
      return out;
    }
    if (o.mode === 'livedead') {
      const live = findBlobs(signalOf(small.data, small.w, small.h, 'fluor-green'), small.w, small.h, Object.assign({}, w, { mode: 'fluor-green' }));
      const dead = findBlobs(signalOf(small.data, small.w, small.h, 'fluor-red'), small.w, small.h, Object.assign({}, w, { mode: 'fluor-red' }));
      out.cells = live.blobs.map(b => toCell(b, 'live')).concat(dead.blobs.map(b => toCell(b, 'dead')));
      out.rejected = live.rejected.map(b => toCell(b, 'live')).concat(dead.rejected.map(b => toCell(b, 'dead')));
      out.live = live.blobs.length; out.dead = dead.blobs.length; out.threshold = live.threshold;
    } else {
      const r = findBlobs(signalOf(small.data, small.w, small.h, o.mode === 'clear' ? 'fluor-gray' : o.mode), small.w, small.h, w);
      out.cells = r.blobs.map(b => toCell(b)); out.rejected = r.rejected.map(b => toCell(b)); out.threshold = r.threshold; out.debug = r.debug;
      // Green protoplasts that lost their colour (out of focus, or in a tinted part of the field) still show as faint dark round outlines. A second
      // look, by brightness, adds the round, cell-sized ones that are not already a cell found by colour, or one left out.
      if (o.mode === 'green' && o.pale !== false && o.shape !== 'off' && r.blobs.length >= 4) {
        const areas = r.blobs.map(b => b.area).sort((p, q) => p - q), refArea = areas[areas.length >> 1];
        const pr = findBlobs(signalOf(small.data, small.w, small.h, 'dark'), small.w, small.h, Object.assign({}, w, { mode: 'dark', refArea, shape: 'strict' }));
        const known = r.blobs.concat(r.rejected), rad = b => Math.sqrt(b.area / Math.PI);
        for (const b of pr.blobs) {
          if (b.area < 0.6 * refArea || b.area > 1.8 * refArea) continue;
          if (b.mean > 55) continue;                                    // dark and solid: debris, not a faint cell
          if (known.some(k => Math.hypot(k.x - b.x, k.y - b.y) < 0.9 * (rad(k) + rad(b)))) continue;
          if (!r.blobs.some(k => Math.hypot(k.x - b.x, k.y - b.y) < 12 * rad(b))) continue;       // far from every cell found by colour: not part of this prep
          const c = toCell(b, 'pale'); c.mean = b.mean; out.cells.push(c);
        }
      }
    }
    out.count = out.cells.length;
    return out;
  }

  return { analyse, levelsLut, applyLut, otsu, boxBlur, components, distance, fillHoles, findRound };
});
