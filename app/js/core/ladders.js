// Size-marker ladders and band identification (spec W1-06, B7).
//
// A ladder is { id, name, unit: 'bp' | 'kDa', sizes: [largest first], verified: boolean, source: string | null, note? }.
// RULE: no size in this program is presented as checked against a maker's sheet unless the entry says where it was checked. `verified: true` needs a
// non-empty `source`; the test suite fails when that is broken. A built-in list is verified only when its gel.js / gel-image.js entry carries a `source` naming the sheet it was
// compared with and the date; the others were typed in earlier from the makers' printed sheets and have not been re-checked. Typed-in lists are marked `entered by the user`.
//
//   ladders.library()                          the built-in lists, all UNVERIFIED unless a source is recorded
//   ladders.fromUser(name, text, unit)         { ladder } or { error }
//   ladders.problems(entry)                    what is wrong with an entry (empty when it is fine)
//   ladders.assign(positions, sizes, opts)     which ladder sizes are the marker bands seen: { best, candidates, ambiguous } or { error }
//   ladders.nearest(size, sizes)               { size, percent } the closest ladder size and how far off
(function (root, factory) {
  const isNode = typeof module === 'object' && module.exports;
  const gel = isNode ? require('./gel.js') : (root.CloneBio && root.CloneBio.gel);
  const gi = isNode ? require('./gel-image.js') : (root.CloneBio && root.CloneBio.gelimage);
  const api = factory(gel, gi);
  if (isNode) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).ladders = api;
})(typeof self !== 'undefined' ? self : this, function (gel, gi) {
  'use strict';
  const L = {};
  const UNVERIFIED_NOTE = 'Not checked against a source: typed in from the maker\'s sheet in an earlier version and not looked at since. Compare with the sheet for your lot, or enter your own sizes.';

  L.problems = function (e) {
    const p = [];
    if (!e || typeof e !== 'object') return ['not an entry'];
    if (!e.id || typeof e.id !== 'string') p.push('no id');
    if (!e.name) p.push('no name');
    if (e.unit !== 'bp' && e.unit !== 'kDa') p.push('unit must be bp or kDa');
    if (!Array.isArray(e.sizes) || e.sizes.length < 2 || e.sizes.some(v => !(v > 0) || !isFinite(v))) p.push('needs two or more positive sizes');
    else {
      for (let i = 1; i < e.sizes.length; i++) { if (e.sizes[i] === e.sizes[i - 1]) p.push('repeated size ' + e.sizes[i]); else if (e.sizes[i] > e.sizes[i - 1]) { p.push('sizes must run largest first'); break; } }
    }
    if (typeof e.verified !== 'boolean') p.push('verified must be true or false');
    if (e.verified === true && !(typeof e.source === 'string' && e.source.trim())) p.push('marked verified with no source: say where the sizes were checked');
    return p;
  };

  L.library = function () {
    const out = [];
    if (gel && gel.LADDERS) for (const l of gel.LADDERS) out.push({ id: l.id, name: l.name, unit: 'bp', sizes: l.bands.slice().sort((a, b) => b - a), verified: !!l.source, source: l.source || null, note: l.source ? 'Checked against the maker\'s sheet: ' + l.source : UNVERIFIED_NOTE });
    if (gi && gi.PROTEIN_LADDERS) for (const l of gi.PROTEIN_LADDERS) out.push({ id: l.id, name: l.name, unit: 'kDa', sizes: l.sizes.slice().sort((a, b) => b - a), verified: !!l.source, source: l.source || null, note: l.source ? 'Checked against the maker\'s sheet: ' + l.source : UNVERIFIED_NOTE });
    return out;
  };

  L.fromUser = function (name, text, unit) {
    const nums = String(text || '').split(/[\s,;]+/).filter(Boolean).map(Number);
    if (nums.some(n => !(n > 0) || !isFinite(n))) return { error: 'Every size must be a positive number.' };
    const sizes = nums.slice().sort((a, b) => b - a);
    if (sizes.length < 2) return { error: 'Enter at least two sizes.' };
    for (let i = 1; i < sizes.length; i++) if (sizes[i] === sizes[i - 1]) return { error: 'The size ' + sizes[i] + ' is entered twice.' };
    const u = unit === 'kDa' ? 'kDa' : 'bp';
    const e = { id: 'user-' + String(name || 'ladder').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, ''), name: String(name || 'My ladder'), unit: u, sizes, verified: false, source: 'entered by the user' };
    const pr = L.problems(e); if (pr.length) return { error: pr.join('; ') };
    return { ladder: e };
  };

  L.nearest = function (size, sizes) {
    let best = null;
    for (const s of sizes) if (best === null || Math.abs(Math.log(size / s)) < Math.abs(Math.log(size / best))) best = s;
    return best === null ? null : { size: best, percent: (size / best - 1) * 100 };
  };

  // least squares line of ln size on position; returns { slope, rms } (rms of the residuals in ln units)
  function lineFit(pos, sizes) {
    const n = pos.length; let sx = 0, sy = 0, sxx = 0, sxy = 0;
    const ls = sizes.map(Math.log);
    for (let i = 0; i < n; i++) { sx += pos[i]; sy += ls[i]; sxx += pos[i] * pos[i]; sxy += pos[i] * ls[i]; }
    const d = n * sxx - sx * sx; if (!d) return null;
    const slope = (n * sxy - sx * sy) / d, ic = (sy - slope * sx) / n; let ss = 0;
    for (let i = 0; i < n; i++) { const r = ls[i] - (ic + slope * pos[i]); ss += r * r; }
    return { slope, rms: Math.sqrt(ss / n) };
  }

  // positions: how far down the lane each marker band ran (any order); sizes: the ladder's sizes (any order).
  L.assign = function (positions, sizes, opts) {
    opts = opts || {};
    const pos = (positions || []).filter(isFinite).slice().sort((a, b) => a - b), all = (sizes || []).filter(v => v > 0).slice().sort((a, b) => b - a);
    const n = pos.length, m = all.length;
    if (n < 2) return { error: 'At least two marker bands are needed.' };
    if (pos.some((p, i) => i && p - pos[i - 1] < 1e-9)) return { error: 'Two marker bands are at the same position.' };
    if (n > m) return { error: 'The lane shows ' + n + ' bands but the ladder has only ' + m + ' sizes: remove bands that are not marker bands, or choose another ladder.' };
    // every order-preserving choice of n sizes out of m, the largest at the top
    let count = 1; for (let i = 1; i <= n; i++) count = count * (m - n + i) / i;
    const cap = opts.maxCombinations || 300000;
    if (count > cap) return { error: 'Too many ways to match ' + n + ' bands to ' + m + ' sizes (' + Math.round(count) + '): mark the first marker band and the last one.' };
    const cands = [], idx = new Array(n);
    (function rec(k, start) {
      if (k === n) {
        const sz = idx.map(i => all[i]), f = lineFit(pos, sz);
        if (f && f.slope < 0) cands.push({ indices: idx.slice(), sizes: sz, rms: f.rms, percent: f.rms * 100 });
        return;
      }
      for (let i = start; i <= m - (n - k); i++) { idx[k] = i; rec(k + 1, i + 1); }
    })(0, 0);
    if (!cands.length) return { error: 'No order of the ladder sizes runs bigger-at-the-top with these positions: check which end of the lane is the top.' };
    cands.sort((a, b) => (a.rms - b.rms) || (a.indices[0] - b.indices[0]) || (a.indices[n - 1] - b.indices[n - 1]));
    const top = cands.slice(0, 3), ambiguous = top.length > 1 && (top[0].rms === 0 ? top[1].rms < 1e-6 : top[1].rms < 2 * top[0].rms);
    // with two bands every pair fits perfectly: say so rather than pretend to have chosen
    return { best: top[0], candidates: top, ambiguous: n === 2 ? m > 2 : ambiguous, bandsMatched: n, ladderSizes: m, note: n === 2 && m > 2 ? 'Two bands fit any two sizes: mark a third marker band to decide.' : null };
  };

  return L;
});
