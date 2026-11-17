// Sequence alignment: two sequences at a time (global, local, or "overlap" with free end gaps for reads against a
// reference), several sequences at once (a star alignment around a chosen centre), and the differences from a reference.
//
//   const A = CloneBio.align;
//   A.pairwise(a, b, { mode: 'global' | 'local' | 'overlap', molecule: 'DNA' | 'protein', match, mismatch, gapOpen, gapExtend })
//     -> { score, a, b, aFrom, aTo, bFrom, bTo, identity, matches, length, gaps }   a and b are the gapped strings
//   A.multiple(seqs, { center, mode, molecule, ... })  -> { rows: [gapped strings], center, scores }
//   A.progressive(seqs, { molecule, ... })             -> { rows }   guide tree + profile alignment, for several whole sequences
//   A.variants(refRow, readRow)                        -> [{ type, refPos, ref, alt, ... }]
//   A.consensus(rows)                                  -> { consensus, conservation[] }
//
// Gaps: a gap of k bases costs gapOpen + (k - 1) * gapExtend, the convention of EMBOSS needle and water.
// Defaults for DNA are +5 / -4 with open 10, extend 0.5; for protein BLOSUM62 with open 10, extend 0.5.
// Ranges are half-open and 0-based like the rest of CloneBio; `aFrom..aTo` is the part of `a` that is aligned.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const blosum = (typeof module === 'object' && module.exports) ? require('../data/blosum62.js') : root.CloneBioData.blosum62;
  const api = factory(dna, blosum);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).align = api;
})(typeof self !== 'undefined' ? self : this, function (dna, blosum) {
  const MAX_CELLS = 64e6;
  const NEG = -1e15;

  // ── scoring ──
  const IUPAC = dna.IUPAC;
  function dnaScorer(match, mismatch) {
    // Ambiguity codes score the average over the bases they stand for; N against anything scores 0.
    const cache = {};
    return (x, y) => {
      if (x === y && IUPAC[x] && IUPAC[x].length === 1) return match;
      const key = x + y;
      if (key in cache) return cache[key];
      const sx = IUPAC[x], sy = IUPAC[y];
      let v;
      if (!sx || !sy) v = mismatch;
      else if (x === 'N' || y === 'N') v = 0;
      else { let t = 0; for (const p of sx) for (const q of sy) t += p === q ? match : mismatch; v = t / (sx.length * sy.length); }
      return (cache[key] = v);
    };
  }
  function proteinScorer() { return (x, y) => { const r = blosum[x] || blosum.X; return r && r[y] != null ? r[y] : blosum.X.X; }; }

  function options(o) {
    const molecule = (o && o.molecule) === 'protein' ? 'protein' : 'DNA';
    return Object.assign({ mode: 'global', molecule, match: 5, mismatch: -4, gapOpen: 10, gapExtend: 0.5 }, o || {}, { molecule });
  }

  // ── pairwise (Gotoh, affine gaps) ──
  // The matrix is filled in typed arrays with the letter scores looked up from a table. Small and medium alignments fill every cell
  // (exact). Large ones are done in a band: stretches of 13 letters (5 for protein) found once in each sequence give anchor points,
  // the longest run of them in the same order is kept, and only cells near the line through them are filled. That is much faster and
  // gives the same alignment whenever the best path stays in the band; it can miss an insertion or deletion longer than BAND_SLACK
  // that has no anchor on both sides of it, or give a slightly different alignment in very repetitive or very diverged sequences.
  const EXACT_CELLS = 3e6, BAND_SLACK = 40, MAX_BAND_CELLS = 1.2e8;
  const letterOf = c => (c < 26 ? String.fromCharCode(65 + c) : c === 26 ? '*' : '?');
  const codeOf = ch => { const c = ch.charCodeAt(0); return c >= 65 && c <= 90 ? c - 65 : ch === '*' ? 26 : 27; };
  const tableCache = {};
  function scoreTable(o) {
    const key = o.molecule === 'protein' ? 'p' : 'd' + o.match + '/' + o.mismatch;
    if (tableCache[key]) return tableCache[key];
    const f = o.molecule === 'protein' ? proteinScorer() : dnaScorer(o.match, o.mismatch), t = new Float64Array(28 * 28);
    for (let x = 0; x < 28; x++) for (let y = 0; y < 28; y++) t[x * 28 + y] = f(letterOf(x), letterOf(y));
    return (tableCache[key] = t);
  }
  const toCodes = str => { const out = new Uint8Array(str.length); for (let i = 0; i < str.length; i++) out[i] = codeOf(str[i]); return out; };

  // the cells to fill: for each row i, columns lo[i]..hi[i]; or null when there are too few anchors to trust
  function makeBand(a, b, o) {
    const n = a.length, m = b.length, prot = o.molecule === 'protein';
    const K = prot ? 5 : 13;
    if (n < K * 4 || m < K * 4) return null;
    const hashes = str => {
      const out = new Map(); let h = 0, run = 0;
      for (let i = 0; i < str.length; i++) {
        let v;
        if (prot) { const c = str.charCodeAt(i); v = c >= 65 && c <= 90 ? c - 65 : -1; }
        else { const ch = str[i]; v = ch === 'A' ? 0 : ch === 'C' ? 1 : ch === 'G' ? 2 : ch === 'T' ? 3 : -1; }
        if (v < 0) { run = 0; h = 0; continue; }
        h = prot ? ((h * 32 + v) % 33554432) : ((h * 4 + v) % 67108864);
        if (++run >= K) { const p = i - K + 1; out.set(h, out.has(h) ? -1 : p); }
      }
      return out;
    };
    const hb = hashes(b), ha = hashes(a), pts = [];
    for (const [h, pa] of ha) { if (pa < 0) continue; const pb = hb.get(h); if (pb !== undefined && pb >= 0) pts.push([pa, pb]); }
    if (pts.length < 3) return null;
    pts.sort((x, y) => x[0] - y[0]);
    // the longest run of anchors whose positions increase in both sequences
    const tails = [], prev = new Int32Array(pts.length).fill(-1), at = [];
    for (let t = 0; t < pts.length; t++) {
      let lo = 0, hi = tails.length;
      while (lo < hi) { const mid = (lo + hi) >> 1; if (pts[tails[mid]][1] < pts[t][1]) lo = mid + 1; else hi = mid; }
      if (lo > 0) prev[t] = tails[lo - 1];
      tails[lo] = t;
    }
    for (let t = tails[tails.length - 1]; t >= 0; t = prev[t]) at.push(pts[t]);
    at.reverse();
    if (at.length < 3) return null;
    // the range of diagonals (column - row) each row may use
    const dlo = new Int32Array(n + 1).fill(1 << 30), dhi = new Int32Array(n + 1).fill(-(1 << 30));
    const span = (r0, r1, d0, d1) => { const lo = Math.min(d0, d1), hi = Math.max(d0, d1); for (let r = Math.max(0, r0); r <= Math.min(n, r1); r++) { if (lo < dlo[r]) dlo[r] = lo; if (hi > dhi[r]) dhi[r] = hi; } };
    const global = o.mode === 'global';
    const first = at[0], last = at[at.length - 1], dFirst = first[1] - first[0], dLast = last[1] - last[0];
    span(0, first[0], global ? 0 : dFirst, dFirst);
    for (let t = 0; t < at.length; t++) {
      const d = at[t][1] - at[t][0];
      span(at[t][0], at[t][0] + K, d, d);
      if (t + 1 < at.length) span(at[t][0] + K, at[t + 1][0], d, at[t + 1][1] - at[t + 1][0]);
    }
    span(last[0] + K, n, dLast, global ? m - n : dLast);
    const lo = new Int32Array(n + 1), hi = new Int32Array(n + 1);
    let total = 0;
    for (let r = 0; r <= n; r++) {
      let l = r + dlo[r] - BAND_SLACK, h = r + dhi[r] + BAND_SLACK;
      l = Math.max(0, Math.min(m, l)); h = Math.max(l, Math.min(m, h));
      if (global && r === n) h = m;
      lo[r] = l; hi[r] = h; total += h - l + 1;
    }
    if (total > MAX_BAND_CELLS) return null;
    return { lo, hi, total };
  }

  // Gotoh over the cells of the band (or all of them when there is none); null if the band holds no alignment
  function gotoh(a, b, o, band) {
    const n = a.length, m = b.length;
    const table = scoreTable(o), ca = toCodes(a), cb = toCodes(b);
    const open = o.gapOpen, ext = o.gapExtend;
    const mode = o.mode, local = mode === 'local', free = mode === 'overlap';
    let lo, hi, total = 0;
    if (band) { lo = band.lo; hi = band.hi; total = band.total; }
    else { lo = new Int32Array(n + 1); hi = new Int32Array(n + 1).fill(m); total = (n + 1) * (m + 1); }
    const rowOff = new Float64Array(n + 1);
    { let acc = 0; for (let r = 0; r <= n; r++) { rowOff[r] = acc - lo[r]; acc += hi[r] - lo[r] + 1; } }
    // traceback bits per cell: 0-1 where M came from (0 start, 1 M, 2 X, 3 Y); 2-3 where X came from (0 M, 1 X, 2 Y); 4-5 where Y came from
    const tb = new Uint8Array(total);
    const W = m + 1;
    let Mp = new Float64Array(W), Xp = new Float64Array(W), Yp = new Float64Array(W);
    let Mc = new Float64Array(W), Xc = new Float64Array(W), Yc = new Float64Array(W);
    Mp[0] = 0; Xp[0] = NEG; Yp[0] = NEG;
    for (let j = Math.max(1, lo[0]); j <= hi[0]; j++) {
      Mp[j] = (local || free) ? 0 : NEG; Xp[j] = NEG;
      Yp[j] = (local || free) ? NEG : -(open + (j - 1) * ext);
    }
    let best = NEG, bi = 0, bj = 0, bs = 1;
    const consider = (v, i, j, s) => { if (v > best) { best = v; bi = i; bj = j; bs = s; } };
    for (let i = 1; i <= n; i++) {
      const l = lo[i], h = hi[i], lp = lo[i - 1], hp = hi[i - 1], off = rowOff[i], aRow = ca[i - 1] * 28;
      // cells of the row above that this row can read but that were not filled are out of reach
      for (let j = Math.max(0, l - 1), e = Math.min(m, h); j <= e; j++) if (j < lp || j > hp) { Mp[j] = NEG; Xp[j] = NEG; Yp[j] = NEG; }
      if (l > 0) { Mc[l - 1] = NEG; Xc[l - 1] = NEG; Yc[l - 1] = NEG; }
      else {
        Mc[0] = (local || free) ? 0 : NEG; Yc[0] = NEG;
        Xc[0] = (local || free) ? NEG : -(open + (i - 1) * ext);
      }
      for (let j = Math.max(1, l); j <= h; j++) {
        const s = table[aRow + cb[j - 1]];
        let from = 1, pv = Mp[j - 1];
        if (Xp[j - 1] > pv) { pv = Xp[j - 1]; from = 2; }
        if (Yp[j - 1] > pv) { pv = Yp[j - 1]; from = 3; }
        if ((local || free) && (i === 1 || j === 1) && 0 >= pv) { pv = 0; from = 0; }
        if (local && pv < 0) { pv = 0; from = 0; }
        Mc[j] = pv + s;
        let xf = 0, xv = Mp[j] - open;
        if (Xp[j] - ext > xv) { xv = Xp[j] - ext; xf = 1; }
        if (Yp[j] - open > xv) { xv = Yp[j] - open; xf = 2; }
        Xc[j] = xv;
        let yf = 0, yv = Mc[j - 1] - open;
        if (Yc[j - 1] - ext > yv) { yv = Yc[j - 1] - ext; yf = 1; }
        if (Xc[j - 1] - open > yv) { yv = Xc[j - 1] - open; yf = 2; }
        Yc[j] = yv;
        tb[off + j] = from | (xf << 2) | (yf << 4);
        if (local) consider(Mc[j], i, j, 1);
        else if (free && (i === n || j === m)) consider(Mc[j], i, j, 1);
      }
      if (!local && !free && i === n && h === m) { consider(Mc[m], n, m, 1); consider(Xc[m], n, m, 2); consider(Yc[m], n, m, 3); }
      [Mp, Mc] = [Mc, Mp]; [Xp, Xc] = [Xc, Xp]; [Yp, Yc] = [Yc, Yp];
    }
    if (best <= NEG / 2) return null;
    if (!local && !free) { bi = n; bj = m; }
    let i = bi, j = bj, state = bs;
    const ra = [], rb = [];
    if (free || local) {
      for (let k = n; k > i; k--) { ra.push(a[k - 1]); rb.push('-'); }
      for (let k = m; k > j; k--) { ra.push('-'); rb.push(b[k - 1]); }
    }
    if (local) { ra.length = 0; rb.length = 0; }
    const cell = (r, c) => (c >= lo[r] && c <= hi[r] ? tb[rowOff[r] + c] : 0);
    while (i > 0 || j > 0) {
      if (state === 1) {
        if (i === 0 || j === 0) break;
        const from = cell(i, j) & 3;
        ra.push(a[i - 1]); rb.push(b[j - 1]);
        i--; j--;
        if (from === 0) { state = -1; break; }
        state = from;
      } else if (state === 2) {
        const from = (cell(i, j) >> 2) & 3;
        ra.push(a[i - 1]); rb.push('-');
        i--; state = from === 0 ? 1 : from === 1 ? 2 : 3;
      } else if (state === 3) {
        const from = (cell(i, j) >> 4) & 3;
        ra.push('-'); rb.push(b[j - 1]);
        j--; state = from === 0 ? 1 : from === 1 ? 3 : 2;
      } else break;
    }
    const aFrom = i, bFrom = j;
    if (!local) { while (i > 0) { ra.push(a[i - 1]); rb.push('-'); i--; } while (j > 0) { ra.push('-'); rb.push(b[j - 1]); j--; } }
    ra.reverse(); rb.reverse();
    const A = ra.join(''), B = rb.join('');
    const out = { score: best, a: A, b: B, aFrom: local ? aFrom : 0, aTo: local ? bi : n, bFrom: local ? bFrom : 0, bTo: local ? bj : m };
    out.length = A.length;
    out.gaps = 0; for (let k = 0; k < A.length; k++) if (A[k] === '-' || B[k] === '-') out.gaps++;
    let both = 0, matches = 0;
    for (let k = 0; k < A.length; k++) if (A[k] !== '-' && B[k] !== '-') { both++; if (A[k] === B[k]) matches++; }
    out.matches = matches; out.aligned = both;
    out.identity = both ? matches / both : 0;
    return out;
  }

  function pairwise(a, b, opts) {
    const o = options(opts);
    a = String(a).toUpperCase(); b = String(b).toUpperCase();
    const n = a.length, m = b.length;
    if (!n || !m) throw new Error('Both sequences need at least one letter.');
    const cells = (n + 1) * (m + 1);
    if (cells > (o.exactCells != null ? o.exactCells : EXACT_CELLS) && o.band !== false) {
      const band = makeBand(a, b, o);
      if (band) { const r = gotoh(a, b, o, band); if (r) { r.banded = true; return r; } }
    }
    if (cells > MAX_CELLS) throw new Error('These sequences are too long to align as whole (' + n.toLocaleString('en-US') + ' × ' + m.toLocaleString('en-US') + ') because they share too few unique stretches to line them up quickly. Align a shorter region of one of them.');
    return gotoh(a, b, o, null);
  }

  // ── the plain version: the whole matrix, one letter pair at a time. Kept as the reference the fast one is tested against. ──
  function pairwiseReference(a, b, opts) {
    const o = options(opts);
    a = String(a).toUpperCase(); b = String(b).toUpperCase();
    const n = a.length, m = b.length;
    if (!n || !m) throw new Error('Both sequences need at least one letter.');
    if ((n + 1) * (m + 1) > MAX_CELLS) throw new Error('These sequences are too long to align as whole (' + n.toLocaleString('en-US') + ' × ' + m.toLocaleString('en-US') + '). Align a shorter region of one of them.');
    const score = o.molecule === 'protein' ? proteinScorer() : dnaScorer(o.match, o.mismatch);
    const open = o.gapOpen, ext = o.gapExtend;
    const mode = o.mode, local = mode === 'local', free = mode === 'overlap';
    const W = m + 1;
    // traceback bits per cell: 0-1 where M came from (0 start, 1 M, 2 X, 3 Y); 2-3 where X came from (0 M, 1 X, 2 Y); 4-5 where Y came from
    const tb = new Uint8Array((n + 1) * W);
    let Mp = new Float64Array(W), Xp = new Float64Array(W), Yp = new Float64Array(W);
    let Mc = new Float64Array(W), Xc = new Float64Array(W), Yc = new Float64Array(W);
    // row 0
    Mp[0] = 0; Xp[0] = NEG; Yp[0] = NEG;
    for (let j = 1; j <= m; j++) {
      Mp[j] = (local || free) ? 0 : NEG; Xp[j] = NEG;
      Yp[j] = (local || free) ? NEG : -(open + (j - 1) * ext);
      tb[j] = 0;
    }
    let best = NEG, bi = 0, bj = 0, bs = 1;
    const consider = (v, i, j, s) => { if (v > best) { best = v; bi = i; bj = j; bs = s; } };
    for (let i = 1; i <= n; i++) {
      Mc[0] = (local || free) ? 0 : NEG; Yc[0] = NEG;
      Xc[0] = (local || free) ? NEG : -(open + (i - 1) * ext);
      const ai = a[i - 1];
      for (let j = 1; j <= m; j++) {
        // M: aligned pair
        const s = score(ai, b[j - 1]);
        let from = 1, pv = Mp[j - 1];
        if (Xp[j - 1] > pv) { pv = Xp[j - 1]; from = 2; }
        if (Yp[j - 1] > pv) { pv = Yp[j - 1]; from = 3; }
        if ((local || free) && (i === 1 || j === 1) && 0 >= pv) { pv = 0; from = 0; }
        if (local && pv < 0) { pv = 0; from = 0; }
        Mc[j] = pv + s;
        // X: a letter against a gap
        let xf = 0, xv = Mp[j] - open;
        if (Xp[j] - ext > xv) { xv = Xp[j] - ext; xf = 1; }
        if (Yp[j] - open > xv) { xv = Yp[j] - open; xf = 2; }
        Xc[j] = xv;
        // Y: b letter against a gap
        let yf = 0, yv = Mc[j - 1] - open;
        if (Yc[j - 1] - ext > yv) { yv = Yc[j - 1] - ext; yf = 1; }
        if (Xc[j - 1] - open > yv) { yv = Xc[j - 1] - open; yf = 2; }
        Yc[j] = yv;
        tb[i * W + j] = from | (xf << 2) | (yf << 4);
        if (local) consider(Mc[j], i, j, 1);
        else if (free && (i === n || j === m)) consider(Mc[j], i, j, 1);
      }
      if (!local && !free && i === n) { consider(Mc[m], n, m, 1); consider(Xc[m], n, m, 2); consider(Yc[m], n, m, 3); }
      [Mp, Mc] = [Mc, Mp]; [Xp, Xc] = [Xc, Xp]; [Yp, Yc] = [Yc, Yp];
    }
    if (!local && !free) { bi = n; bj = m; }
    // (for 'global' the last row was consumed above)
    // trace back
    let i = bi, j = bj, state = bs;
    const ra = [], rb = [];
    // free-end gaps after the aligned part
    if (free || local) {
      for (let k = n; k > i; k--) { ra.push(a[k - 1]); rb.push('-'); }
      for (let k = m; k > j; k--) { ra.push('-'); rb.push(b[k - 1]); }
    }
    if (local) { ra.length = 0; rb.length = 0; }
    let matches = 0, gaps = 0;
    while (i > 0 || j > 0) {
      if (state === 1) {
        if (i === 0 || j === 0) break;
        const t = tb[i * W + j], from = t & 3;
        ra.push(a[i - 1]); rb.push(b[j - 1]);
        if (a[i - 1] === b[j - 1]) matches++;
        i--; j--;
        if (from === 0) { state = -1; break; }
        state = from;
      } else if (state === 2) {
        const t = tb[i * W + j], from = (t >> 2) & 3;
        ra.push(a[i - 1]); rb.push('-'); gaps++;
        i--; state = from === 0 ? 1 : from === 1 ? 2 : 3;
      } else if (state === 3) {
        const t = tb[i * W + j], from = (t >> 4) & 3;
        ra.push('-'); rb.push(b[j - 1]); gaps++;
        j--; state = from === 0 ? 1 : from === 1 ? 3 : 2;
      } else break;
    }
    const aFrom = i, bFrom = j;
    // global with a leftover edge (a start in row 0 or column 0 reached through gaps is already handled by X / Y states)
    if (!local) { while (i > 0) { ra.push(a[i - 1]); rb.push('-'); i--; } while (j > 0) { ra.push('-'); rb.push(b[j - 1]); j--; } }
    ra.reverse(); rb.reverse();
    let A = ra.join(''), B = rb.join('');
    const out = { score: best, a: A, b: B, aFrom: local ? aFrom : 0, aTo: local ? bi : n, bFrom: local ? bFrom : 0, bTo: local ? bj : m, matches };
    out.length = A.length;
    out.gaps = 0; for (let k = 0; k < A.length; k++) if (A[k] === '-' || B[k] === '-') out.gaps++;
    // identity counts aligned columns only (both letters present)
    let both = 0; matches = 0;
    for (let k = 0; k < A.length; k++) if (A[k] !== '-' && B[k] !== '-') { both++; if (A[k] === B[k]) matches++; }
    out.matches = matches; out.aligned = both;
    out.identity = both ? matches / both : 0;
    return out;
  }


  // ── several sequences: progressive alignment ──
  // A guide tree is built from the pairwise distances (1 - identity of a global alignment) by UPGMA (average linkage). Going up the tree,
  // two groups of already aligned rows are aligned to each other as profiles: a column pair scores the mean of the pairwise scores of the
  // residues in them, and gaps (affine, as for two sequences) go into every row of a group at once. It is the classic Clustal-style
  // method without the later weightings, so for very divergent sequences a dedicated aligner may do better.
  const MAX_PROGRESSIVE = 40, PROGRESSIVE_MAX_LEN = 1500;
  function profileAlign(A, B, score, open, ext) {
    const la = A[0].length, lb = B[0].length, W = lb + 1, size = (la + 1) * W;
    const colsOf = G => { const out = []; for (let c = 0; c < G[0].length; c++) out.push(G.map(r => r[c]).filter(x => x !== '-')); return out; };
    const cA = colsOf(A), cB = colsOf(B);
    // a gap against a column that is mostly gaps already costs little: only the rows with a residue there pay (the sum-of-pairs view)
    const fA = cA.map(c => c.length / A.length), fB = cB.map(c => c.length / B.length);
    const S = (i, j) => {
      const x = cA[i], y = cB[j];
      if (!x.length || !y.length) return 0;
      let t = 0; for (const a of x) for (const b of y) t += score(a, b);
      return t / (x.length * y.length);
    };
    const M = new Float64Array(size).fill(NEG), X = new Float64Array(size).fill(NEG), Y = new Float64Array(size).fill(NEG);
    const tM = new Int8Array(size), tX = new Int8Array(size), tY = new Int8Array(size);
    M[0] = 0;
    for (let i = 1; i <= la; i++) { X[i * W] = (i === 1 ? 0 : X[(i - 1) * W]) - (i === 1 ? open : ext) * fA[i - 1]; tX[i * W] = i === 1 ? 0 : 1; }
    for (let j = 1; j <= lb; j++) { Y[j] = (j === 1 ? 0 : Y[j - 1]) - (j === 1 ? open : ext) * fB[j - 1]; tY[j] = j === 1 ? 0 : 2; }
    for (let i = 1; i <= la; i++) {
      for (let j = 1; j <= lb; j++) {
        const at = i * W + j, d = at - W - 1, u = at - W, l = at - 1;
        let b = M[d], from = 0;
        if (X[d] > b) { b = X[d]; from = 1; }
        if (Y[d] > b) { b = Y[d]; from = 2; }
        M[at] = b + S(i - 1, j - 1); tM[at] = from;
        const oa = open * fA[i - 1], ea = ext * fA[i - 1];
        let x = M[u] - oa, fx = 0;
        if (X[u] - ea > x) { x = X[u] - ea; fx = 1; }
        if (Y[u] - oa > x) { x = Y[u] - oa; fx = 2; }
        X[at] = x; tX[at] = fx;
        const ob = open * fB[j - 1], eb = ext * fB[j - 1];
        let y = M[l] - ob, fy = 0;
        if (Y[l] - eb > y) { y = Y[l] - eb; fy = 2; }
        if (X[l] - ob > y) { y = X[l] - ob; fy = 1; }
        Y[at] = y; tY[at] = fy;
      }
    }
    const end = la * W + lb;
    let state = 0, best = M[end];
    if (X[end] > best) { best = X[end]; state = 1; }
    if (Y[end] > best) { best = Y[end]; state = 2; }
    const ops = [];
    let i = la, j = lb;
    while (i > 0 || j > 0) {
      const at = i * W + j;
      if (state === 0) { ops.push(0); state = tM[at]; i--; j--; }
      else if (state === 1) { ops.push(1); state = tX[at]; i--; }
      else { ops.push(2); state = tY[at]; j--; }
    }
    ops.reverse();
    const outA = A.map(() => ''), outB = B.map(() => '');
    let ia = 0, ib = 0;
    for (const op of ops) {
      if (op !== 2) { A.forEach((r, k) => { outA[k] += r[ia]; }); ia++; } else A.forEach((r, k) => { outA[k] += '-'; });
      if (op !== 1) { B.forEach((r, k) => { outB[k] += r[ib]; }); ib++; } else B.forEach((r, k) => { outB[k] += '-'; });
    }
    return { rowsA: outA, rowsB: outB };
  }

  function progressive(seqs, opts) {
    const o = options(opts);
    const k = seqs.length;
    if (k < 2) throw new Error('Choose at least two sequences.');
    if (k > MAX_PROGRESSIVE) throw new Error('Progressive alignment is limited to ' + MAX_PROGRESSIVE + ' sequences at a time.');
    const S = seqs.map(x => String(x).toUpperCase());
    // the column-by-column profile alignment costs the square of the length: for long sequences a star alignment around the most
    // central one is used instead (flagged in the result), which is quick and fine for sequences that are mostly alike
    if (Math.max(...S.map(x => x.length)) > PROGRESSIVE_MAX_LEN) {
      const r = multiple(S, Object.assign({}, o, { mode: 'global', center: null }));
      return { rows: r.rows, center: r.center, scores: r.scores, star: true };
    }
    const dist = Array.from({ length: k }, () => new Array(k).fill(0));
    for (let a = 0; a < k; a++) for (let b = a + 1; b < k; b++) {
      const r = pairwise(S[a], S[b], Object.assign({}, o, { mode: 'global' }));
      dist[a][b] = dist[b][a] = 1 - r.identity;
    }
    // UPGMA: repeatedly join the two closest groups; each group keeps its member indices and its aligned rows
    let groups = S.map((s, i) => ({ idx: [i], rows: [s] }));
    let D = dist.map(r => r.slice());
    while (groups.length > 1) {
      let bi = 0, bj = 1, bd = Infinity;
      for (let a = 0; a < groups.length; a++) for (let b = a + 1; b < groups.length; b++) if (D[a][b] < bd) { bd = D[a][b]; bi = a; bj = b; }
      const g1 = groups[bi], g2 = groups[bj];
      const score = o.molecule === 'protein' ? proteinScorer() : dnaScorer(o.match, o.mismatch);
      const m = profileAlign(g1.rows, g2.rows, score, o.gapOpen, o.gapExtend);
      const merged = { idx: g1.idx.concat(g2.idx), rows: m.rowsA.concat(m.rowsB) };
      const n1 = g1.idx.length, n2 = g2.idx.length;
      const nd = D.map((row, x) => (x === bi || x === bj) ? 0 : (row[bi] * n1 + row[bj] * n2) / (n1 + n2));
      const keep = groups.map((_, x) => x).filter(x => x !== bi && x !== bj);
      const newD = keep.map(x => keep.map(y => D[x][y])).map((row, r) => row.concat([nd[keep[r]]]));
      newD.push(keep.map(x => nd[x]).concat([0]));
      groups = keep.map(x => groups[x]).concat([merged]);
      D = newD;
    }
    const g = groups[0], rows = new Array(k);
    g.idx.forEach((original, pos) => { rows[original] = g.rows[pos]; });
    return { rows, center: null, scores: [] };
  }

  // ── adding to an alignment: profile against profile ──
  // alignProfiles(rowsA, rowsB, opts) lines up two groups of already aligned rows. Rows inside a group keep their letters and their order,
  // gap-only columns are put in where the other group needs room, and the result is { rowsA, rowsB, rows } (rows = A then B).
  // addToAlignment(rows, newSeqs, opts) puts each new unaligned sequence onto an alignment in turn, in the order given; the existing rows
  // are never realigned among themselves. Both use the profile scoring of progressive() and the same gap costs.
  const PROFILE_MAX_CELLS = 4e6;
  function alignProfiles(rowsA, rowsB, opts) {
    const o = options(opts);
    for (const [name, g] of [['first', rowsA], ['second', rowsB]]) {
      if (!Array.isArray(g) || !g.length) throw new Error('The ' + name + ' group has no sequences.');
      if (g.some(r => typeof r !== 'string' || r.length !== g[0].length)) throw new Error('The rows of the ' + name + ' group are not all the same length, so it is not an alignment.');
    }
    const A = rowsA.map(r => r.toUpperCase()), B = rowsB.map(r => r.toUpperCase());
    if (!A[0].length || !B[0].length) throw new Error('A group with no columns cannot be aligned.');
    if ((A[0].length + 1) * (B[0].length + 1) > PROFILE_MAX_CELLS) throw new Error('These alignments are too long to join as profiles (' + A[0].length + ' by ' + B[0].length + ' columns; the limit is about ' + Math.floor(Math.sqrt(PROFILE_MAX_CELLS)) + ' by ' + Math.floor(Math.sqrt(PROFILE_MAX_CELLS)) + ').');
    const score = o.molecule === 'protein' ? proteinScorer() : dnaScorer(o.match, o.mismatch);
    const m = profileAlign(A, B, score, o.gapOpen, o.gapExtend);
    return { rowsA: m.rowsA, rowsB: m.rowsB, rows: m.rowsA.concat(m.rowsB) };
  }
  function addToAlignment(rows, newSeqs, opts) {
    let cur = rows.map(r => r.toUpperCase());
    for (const s of newSeqs) {
      const seq = String(s).toUpperCase().replace(/-/g, '');
      if (!seq) throw new Error('A sequence to add is empty.');
      cur = alignProfiles(cur, [seq], opts).rows;      // the new sequence joins the group, so the next one is aligned against it too
    }
    return { rows: cur, existing: cur.slice(0, rows.length), added: cur.slice(rows.length) };
  }

  // ── several sequences: a star alignment around the centre ──
  // Every other sequence is aligned to the centre, then the pairwise alignments are merged so that a gap put into the
  // centre by one of them is kept for all (once a gap, always a gap). It is exact for a reference with reads, and
  // a fair guide for similar sequences; it is not a full progressive or iterative method.
  function multiple(seqs, opts) {
    const o = options(opts);
    const k = seqs.length;
    if (k < 2) throw new Error('Choose at least two sequences.');
    const scores = new Array(k).fill(0);
    let center = o.center;
    if (center == null) {
      // the sequence with the highest total pairwise score against the rest (up to 12 sequences; the first otherwise)
      center = 0;
      if (k <= 12) {
        for (let i = 0; i < k; i++) for (let j = i + 1; j < k; j++) { const s = pairwise(seqs[i], seqs[j], Object.assign({}, o, { mode: o.mode === 'local' ? 'global' : o.mode })).score; scores[i] += s; scores[j] += s; }
        center = scores.indexOf(Math.max(...scores));
      }
    }
    const mode = o.mode === 'local' ? 'global' : o.mode;
    // rows[r] is sequence r's gapped string, built up as alignments are merged; cen is the centre's gapped string
    let cen = String(seqs[center]).toUpperCase();
    const rows = new Array(k).fill(null);
    rows[center] = cen;
    const others = [];
    for (let r = 0; r < k; r++) if (r !== center) others.push(r);
    for (const r of others) {
      const p = pairwise(cen.replace(/-/g, ''), seqs[r], Object.assign({}, o, { mode }));
      const pa = p.a, pb = p.b;
      // merge p (centre ungapped vs read) into the current layout (cen with its gaps)
      let newCen = '';
      const added = new Array(k).fill('');   // for existing rows: what to insert
      const existing = [...Array(k).keys()].filter(x => rows[x] !== null);
      const outRows = {}; for (const x of existing) outRows[x] = '';
      let outRead = '';
      let ci = 0, pi = 0;   // ci: position in cen (gapped), pi: position in pa
      while (ci < cen.length || pi < pa.length) {
        const cc = ci < cen.length ? cen[ci] : null, pc = pi < pa.length ? pa[pi] : null;
        if (cc === '-') { // a gap already in the layout: the read gets a gap here unless p also has one that lines up
          newCen += '-'; for (const x of existing) outRows[x] += rows[x][ci]; outRead += '-'; ci++;
        } else if (pc === '-') { // the read has letters the centre lacks: add a gap column to all existing rows
          newCen += '-'; for (const x of existing) outRows[x] += '-'; outRead += pb[pi]; pi++;
        } else if (cc !== null && pc !== null) {
          newCen += cc; for (const x of existing) outRows[x] += rows[x][ci]; outRead += pb[pi]; ci++; pi++;
        } else break;
      }
      cen = newCen;
      for (const x of existing) rows[x] = outRows[x];
      rows[r] = outRead;
    }
    return { rows, center, scores };
  }

  // ── differences ──
  // refRow and readRow are gapped strings of equal length. Positions are 1-based in each sequence's own letters.
  // Where the read does not cover the reference, or runs past its ends, is not counted as a difference.
  function variants(refRow, readRow) {
    const out = [];
    // only columns where both sequences have started and neither has ended are compared
    let first = 0, last = readRow.length - 1;
    while (first < readRow.length && (readRow[first] === '-' || refRow[first] === '-')) first++;
    while (last >= 0 && (readRow[last] === '-' || refRow[last] === '-')) last--;
    let rp = 0, qp = 0;
    for (let k = 0; k < first; k++) if (refRow[k] !== '-') rp++;
    for (let k = first; k <= last; k++) {
      const r = refRow[k], q = readRow[k];
      if (r !== '-') rp++;
      if (q !== '-') qp++;
      if (r === q) continue;
      if (r !== '-' && q !== '-') out.push({ type: 'substitution', refPos: rp, readPos: qp, ref: r, alt: q, column: k });
      else if (q === '-') {
        const prev = out[out.length - 1];
        if (prev && prev.type === 'deletion' && prev.column + prev.ref.length === k) prev.ref += r;
        else out.push({ type: 'deletion', refPos: rp, readPos: qp, ref: r, alt: '', column: k });
      } else {
        const prev = out[out.length - 1];
        if (prev && prev.type === 'insertion' && prev.column + prev.alt.length === k) prev.alt += q;
        else out.push({ type: 'insertion', refPos: rp, readPos: qp, ref: '', alt: q, column: k });
      }
    }
    return out;
  }

  // The most common letter in each column, and how much of the column agrees with it (gaps count against it).
  function consensus(rows) {
    const len = rows[0].length, cons = [], cov = [];
    for (let c = 0; c < len; c++) {
      const count = {};
      let total = 0;
      for (const r of rows) { const ch = r[c]; if (ch === '-') continue; count[ch] = (count[ch] || 0) + 1; total++; }
      let bestCh = '-', bestN = 0;
      for (const ch of Object.keys(count)) if (count[ch] > bestN) { bestN = count[ch]; bestCh = ch; }
      cons.push(bestCh);
      cov.push(rows.length ? bestN / rows.length : 0);
    }
    return { consensus: cons.join(''), conservation: cov };
  }

  const reverseComplement = dna.reverseComplement;

  // Aligns a read to a reference in either orientation and returns the better, with the orientation noted.
  function readAgainstReference(ref, read, opts) {
    const o = Object.assign({ mode: 'overlap' }, opts || {});
    const attempt = (r) => { try { return pairwise(ref, r, o); } catch (e) { return e; } };
    const fwd = attempt(read);
    if (o.molecule === 'protein') { if (fwd instanceof Error) throw fwd; return Object.assign(fwd, { reversed: false }); }
    const rev = attempt(reverseComplement(read));
    if (fwd instanceof Error && rev instanceof Error) throw fwd;
    if (fwd instanceof Error) return Object.assign(rev, { reversed: true });
    if (rev instanceof Error) return Object.assign(fwd, { reversed: false });
    return rev.score > fwd.score ? Object.assign(rev, { reversed: true }) : Object.assign(fwd, { reversed: false });
  }

  return { alignProfiles, addToAlignment, pairwise, pairwiseReference, multiple, progressive, variants, consensus, readAgainstReference, MAX_CELLS };
});
