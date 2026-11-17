// Synthesis feasibility: does a sequence sit inside a profile's limits (length, GC, homopolymers, repeats), and how to split a long one
// into fragments that do.
//
//   check(seq, profile, { enzymes })   -> { ok, issues: [{ severity, code, message, from, to }], stats, profile, basis, basisText }
//   split(seq, profile, { overlap })   -> { fragments: [{ index, from, to, seq, length, overlapNext, issues }], overlap, notes, basis, basisText }
//   join(fragments)                    -> the sequence the fragments make when joined on their overlaps
//   withLimits(profile, { name: number }) -> a copy with those limits replaced (status UNVERIFIED, source 'edited by the person')
//
// The limits come from app/js/data/synthesis-profiles.js. They are UNVERIFIED generic starting values, not any supplier's limits, and every
// result says so (`basis`). Coordinates are 0-based and half-open. Pure: no clock, no network, nothing logged.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const data = (typeof module === 'object' && module.exports) ? require('../data/synthesis-profiles.js') : root.CloneBioData.synthesisProfiles;
  const api = factory(load('dna'), load('enzymes'), load('diagnostic'), load('domesticate'), data);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).synthesis = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, diag, dom, data) {
  const rc = dna.reverseComplement;
  const PROFILES = data.profiles;
  const profileOf = p => (p && typeof p === 'object' ? p : PROFILES.find(x => x.id === p));
  const val = (p, k) => (p.limits[k] ? p.limits[k].value : undefined);
  const gcOf = s => (s.length ? 100 * (s.match(/[GC]/g) || []).length / s.length : 0);
  const BASIS = 'unverified-generic';
  const basisTextOf = p => p.basisText || 'UNVERIFIED generic starting values, not a supplier\'s limits.';
  const RANK = { high: 0, medium: 1, low: 2 };

  function withLimits(profileIn, changes) {
    const p = JSON.parse(JSON.stringify(profileOf(profileIn)));
    for (const k of Object.keys(changes || {})) {
      const v = Number(changes[k]);
      if (!p.limits[k] || !Number.isFinite(v)) continue;
      if (p.limits[k].value !== v) Object.assign(p.limits[k], { value: v, status: 'UNVERIFIED', source: 'edited by the person', dateChecked: null });
    }
    return p;
  }

  function runs(s, minLen) {
    const out = [];
    for (let i = 0; i < s.length;) { let j = i; while (j < s.length && s[j] === s[i]) j++; if (j - i >= minLen) out.push({ from: i, to: j, base: s[i] }); i = j; }
    return out;
  }

  function check(seqIn, profileIn, opts) {
    const p = profileOf(profileIn);
    if (!p) throw new Error('Unknown profile: ' + profileIn);
    const o = Object.assign({ enzymes: [], maxIssues: 30 }, opts || {});
    const s = String(seqIn).toUpperCase().replace(/\s+/g, '');
    const n = s.length, issues = [];
    const add = (severity, code, message, from, to) => { if (issues.length < 2000) issues.push({ severity, code, message, from, to }); };
    const meta = { profile: { id: p.id, label: p.label }, basis: BASIS, basisText: basisTextOf(p) };
    if (!n) return Object.assign({ ok: false, issues: [{ severity: 'high', code: 'empty', message: 'There is no sequence to check.', from: 0, to: 0 }], stats: { length: 0 } }, meta);
    const bad = (s.match(/[^ACGT]/g) || []).length;
    if (bad) add('high', 'ambiguous', bad + ' base' + (bad === 1 ? ' is' : 's are') + ' not A, C, G or T. A synthesis order needs plain bases unless the supplier says otherwise.', 0, n);
    const minL = val(p, 'minLength'), maxL = val(p, 'maxLength');
    if (minL != null && n < minL) add('high', 'too-short', 'The length is ' + n + ', under the minimum of ' + minL + ' ' + p.limits.minLength.unit + ' in this profile.', 0, n);
    if (maxL != null && n > maxL) add('high', 'too-long', 'The length is ' + n + ', over the maximum of ' + maxL + ' ' + p.limits.maxLength.unit + ' in this profile. Use Split into fragments.', 0, n);
    const gc = gcOf(s);
    if (val(p, 'gcMin') != null && gc < val(p, 'gcMin')) add('medium', 'gc-low', 'GC is ' + gc.toFixed(1) + '%, under the limit of ' + val(p, 'gcMin') + '%.', 0, n);
    if (val(p, 'gcMax') != null && gc > val(p, 'gcMax')) add('medium', 'gc-high', 'GC is ' + gc.toFixed(1) + '%, over the limit of ' + val(p, 'gcMax') + '%.', 0, n);
    // GC inside windows: each stretch of consecutive bad windows is reported once
    const W = val(p, 'windowSize'), wLo = val(p, 'windowGcMin'), wHi = val(p, 'windowGcMax');
    let wMin = null, wMax = null;
    if (W && n >= W) {
      const step = Math.max(1, Math.floor(W / 2));
      let open = null;
      const close = () => {
        if (!open) return;
        add('medium', open.kind === 'low' ? 'window-gc-low' : 'window-gc-high', 'GC is ' + open.worst.toFixed(0) + '% in the ' + W + ' base window at ' + (open.from + 1) + ' to ' + open.to + ' (limit ' + (open.kind === 'low' ? wLo + '% at the lowest' : wHi + '% at the highest') + ').', open.from, open.to);
        open = null;
      };
      for (let i = 0; i + W <= n; i += step) {
        const g = gcOf(s.slice(i, i + W));
        if (wMin === null || g < wMin) wMin = g;
        if (wMax === null || g > wMax) wMax = g;
        const kind = wLo != null && g < wLo ? 'low' : wHi != null && g > wHi ? 'high' : null;
        if (kind && open && open.kind === kind) { open.to = i + W; open.worst = kind === 'low' ? Math.min(open.worst, g) : Math.max(open.worst, g); }
        else { close(); if (kind) open = { kind, from: i, to: i + W, worst: g }; }
      }
      close();
    }
    const hmax = val(p, 'homopolymerMax');
    if (hmax != null) for (const r of runs(s, hmax + 1)) add('medium', 'homopolymer', 'A run of ' + (r.to - r.from) + ' ' + r.base + ' at ' + (r.from + 1) + ' to ' + r.to + ' is longer than the limit of ' + hmax + '.', r.from, r.to);
    const longest = runs(s, 1).reduce((m, r) => Math.max(m, r.to - r.from), 0);
    const rmin = val(p, 'repeatMin');
    if (rmin && n >= 2 * rmin) {
      for (const r of diag.repeats(s, false, rmin, 5)) add('medium', 'repeat', 'A ' + r.length + ' base ' + (r.inverted ? 'inverted ' : '') + 'repeat at ' + (r.a + 1) + ' and ' + (r.b + 1) + ' (stretches of ' + rmin + ' or more are reported).', r.a, r.a + r.length);
    }
    const names = (o.enzymes || []).filter(nm => enz.byName[nm]);
    if (names.length) for (const x of dom.listSites(s, false, names.map(nm => enz.byName[nm]))) add('low', 'site', x.enzyme + ' site at ' + (x.from + 1) + ' to ' + (x.from + x.length) + '. The domestication assistant can remove it silently from a coding sequence.', x.from, x.from + x.length);
    issues.sort((a, b) => RANK[a.severity] - RANK[b.severity] || a.from - b.from);
    const ok = !issues.some(i => i.severity !== 'low');
    if (issues.length > o.maxIssues) issues.length = o.maxIssues;
    return Object.assign({ ok, issues, stats: { length: n, gc, longestRun: longest, windowGcMin: wMin, windowGcMax: wMax } }, meta);
  }

  // How good is a stretch as the shared overlap of two fragments? Lower is better.
  function overlapScore(s, p, O, prof) {
    const ov = s.slice(p, p + O), gc = gcOf(ov);
    let pen = Math.abs(gc - 50) / 10;
    const hm = val(prof, 'homopolymerMax');
    for (const r of runs(ov, 5)) pen += (r.to - r.from - 4) * 3 + (hm != null && r.to - r.from > hm ? 20 : 0);
    const lo = val(prof, 'windowGcMin'), hi = val(prof, 'windowGcMax');
    if ((lo != null && gc < lo) || (hi != null && gc > hi)) pen += 10;
    const again = (needle, skip) => { let c = 0, i = s.indexOf(needle); while (i >= 0) { if (i !== skip) c++; i = s.indexOf(needle, i + 1); } return c; };
    pen += 20 * (again(ov, p) + again(rc(ov), -1));
    return pen;
  }

  // Splits into n = ceil((L - O) / (M - O)) fragments of about equal length, each sharing O bases with the next. The start of every shared
  // stretch is moved inside a window around the even position to the best-scoring place, keeping every fragment inside the length limits.
  function split(seqIn, profileIn, opts) {
    const p = profileOf(profileIn);
    if (!p) throw new Error('Unknown profile: ' + profileIn);
    const s = String(seqIn).toUpperCase().replace(/\s+/g, ''), L = s.length;
    const o = Object.assign({ overlap: val(p, 'overlap') || 30, window: 40 }, opts || {});
    const M = val(p, 'maxLength'), Mn = val(p, 'minLength') || 0, O = o.overlap;
    const notes = [];
    const finish = frs => ({ fragments: frs, notes, overlap: O, basis: BASIS, basisText: basisTextOf(p) });
    const mk = (index, from, to, overlapNext) => ({ index, from, to, seq: s.slice(from, to), length: to - from, overlapNext, issues: check(s.slice(from, to), p, { maxIssues: 10 }).issues });
    if (!L) return finish([]);
    if (!(M > O)) { notes.push('The maximum length must be larger than the overlap.'); return finish([]); }
    if (L <= M) { notes.push('The sequence fits in one fragment: no split is needed.'); return finish([mk(0, 0, L, 0)]); }
    const n = Math.ceil((L - O) / (M - O)), T = (L + (n - 1) * O) / n;
    const joints = [];
    const minStep = Math.max(Mn - O, 1);
    for (let k = 0; k < n - 1; k++) {
      const ideal = Math.round((k + 1) * (T - O)), prev = k ? joints[k - 1] : 0, left = n - 2 - k;
      const lo = Math.max(ideal - o.window, prev + minStep, L - M - left * (M - O));
      const hi = Math.min(ideal + o.window, prev + M - O, L - Math.max(Mn, O + 1) - left * minStep);
      let a = lo, b = hi;
      if (a > b) { notes.push('Joint ' + (k + 1) + ' could not be moved inside the length limits; it is at the even position.'); a = b = Math.max(prev + 1, Math.min(ideal, L - O - 1)); }
      let best = null;
      for (let q = a; q <= b; q++) {
        const sc = overlapScore(s, q, O, p) + 0.01 * Math.abs(q - ideal);
        if (!best || sc < best.sc) best = { q, sc };
      }
      joints.push(best.q);
    }
    const frs = [];
    for (let k = 0; k < n; k++) frs.push(mk(k, k ? joints[k - 1] : 0, k < n - 1 ? joints[k] + O : L, k < n - 1 ? O : 0));
    notes.push(n + ' fragments, each sharing ' + O + ' bases with the next. Join them with an assembly method that uses overlaps.');
    for (const f of frs) {
      if (f.length > M) notes.push('Fragment ' + (f.index + 1) + ' is ' + f.length + ' long, over the maximum of ' + M + '.');
      if (f.length < Mn) notes.push('Fragment ' + (f.index + 1) + ' is ' + f.length + ' long, under the minimum of ' + Mn + '.');
    }
    return finish(frs);
  }

  // The sequence the fragments make when joined on their overlaps.
  function join(frs) {
    let out = '';
    frs.forEach((f, i) => { out += i ? f.seq.slice(frs[i - 1].overlapNext) : f.seq; });
    return out;
  }

  return { PROFILES, profileOf, withLimits, check, split, join, BASIS };
});
