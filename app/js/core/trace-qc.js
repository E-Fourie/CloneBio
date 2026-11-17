// Trace quality work on a Sanger read (Wave 1 spec 05, Q2 and Q3): the trimming window, dye blobs, and mixed peaks.
//
//   const Q = CloneBio.traceqc;
//   Q.trim(trace, { minQ, window, from, to, maskBlobs })  -> { auto: {from,to}, from, to, manual, blobs: [{from,to}], minQ, window }
//   Q.applyTrim(trace, trim)  -> { bases, quality, peaks, from, to, masked }   the window's bases, blob bases turned into N with quality 0
//   Q.findBlobs(trace, opts)  -> [{ from, to }]   runs of wide, weak peaks (unincorporated dye), half-open base ranges
//   Q.mixedPeaks(trace, opts) -> { calls: [{ index, scan, called, set, code, ratio, heights, quality }], regions: [{from,to}], spacing }
//   Q.withAmbiguity(trace, mixed, { from, to }) -> the called bases with the ambiguity code at each mixed position
//   Q.createEditor(trace)  -> { set, remove, insert, undo, current, original, diff, log, logText }   base-call edits with a recorded change log (Wave 2 slice C, Q6)
//
// A trace is what CloneBio.abif.parse returns: bases, quality, peaks (one scan position per base) and traces {A,C,G,T}.
// Positions are 0-based base indexes; a range is half-open. Screens show 1-based numbers.
//
// Every threshold here is a CloneBio default chosen to be useful on ordinary capillary reads and is shown in the report; none of them is a
// published constant. They are adjustable by the caller.
(function (root, factory) {
  const abif = (typeof module === 'object' && module.exports) ? require('./abif.js') : root.CloneBio.abif;
  const api = factory(abif);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).traceqc = api;
})(typeof self !== 'undefined' ? self : this, function (abif) {
  const CH = 'ACGT';
  // IUPAC nucleotide code for a set of bases (IUPAC-IUB 1970 nomenclature).
  const CODE_OF = { A: 'A', C: 'C', G: 'G', T: 'T', AG: 'R', CT: 'Y', CG: 'S', AT: 'W', GT: 'K', AC: 'M', CGT: 'B', AGT: 'D', ACT: 'H', ACG: 'V', ACGT: 'N' };
  const codeFor = set => CODE_OF[[...new Set(set)].sort().join('')] || 'N';

  const median = a => { if (!a.length) return 0; const s = a.slice().sort((x, y) => x - y), m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; };

  // Typical distance in scan points between neighbouring base calls.
  function spacingOf(trace) {
    const p = trace.peaks, d = [];
    for (let i = 1; i < p.length; i++) if (p[i] > p[i - 1]) d.push(p[i] - p[i - 1]);
    return d.length ? median(d) : 10;
  }

  // The reliable stretch chosen automatically (abif.goodRegion) unless the caller gives its own window; a window is clamped to the read.
  function trim(trace, opts) {
    const o = opts || {}, n = trace.bases.length;
    const minQ = o.minQ == null ? 20 : o.minQ, window = o.window == null ? 10 : o.window;
    const auto = abif.goodRegion(trace.quality, minQ, window);
    let from = auto.from, to = auto.to, manual = false;
    if (Number.isFinite(o.from) || Number.isFinite(o.to)) {
      manual = true;
      from = Number.isFinite(o.from) ? o.from : auto.from;
      to = Number.isFinite(o.to) ? o.to : auto.to;
      from = Math.max(0, Math.min(n, Math.round(from))); to = Math.max(0, Math.min(n, Math.round(to)));
      if (to < from) to = from;
    }
    const blobs = o.maskBlobs === false ? [] : findBlobs(trace, o.blob);
    return { auto, from, to, manual, blobs, minQ, window };
  }

  // Bases and quality of the window, with blob bases hidden as N (quality 0) so they cannot vote or be reported as variants.
  function applyTrim(trace, t) {
    const bases = [], quality = [], peaks = [];
    let masked = 0;
    for (let i = t.from; i < t.to; i++) {
      const blob = t.blobs.some(b => i >= b.from && i < b.to);
      bases.push(blob ? 'N' : trace.bases[i]); quality.push(blob ? 0 : trace.quality[i]); peaks.push(trace.peaks[i]);
      if (blob) masked++;
    }
    return { bases: bases.join(''), quality, peaks, from: t.from, to: t.to, masked };
  }

  // Highest fluorescence of a channel within `hw` scan points of `p`, and where.
  function maxNear(d, p, hw) {
    let best = -Infinity, at = p;
    for (let i = Math.max(0, p - hw); i <= Math.min(d.length - 1, p + hw); i++) if (d[i] > best) { best = d[i]; at = i; }
    return { h: best === -Infinity ? 0 : best, at };
  }

  // Width of the peak at half its height, in scan points, looking no further than `limit` either way.
  function halfWidth(d, at, limit) {
    const half = d[at] / 2;
    let l = at, r = at;
    while (l > 0 && at - l < limit && d[l - 1] >= half) l--;
    while (r < d.length - 1 && r - at < limit && d[r + 1] >= half) r++;
    return r - l + 1;
  }

  // Dye blobs: a run of base calls whose peaks are much broader than the read's usual peak spacing and whose quality is low. opts:
  //   wide (default 1.6) width at half height as a multiple of the base spacing; maxQ (default 25) quality below which a wide peak counts;
  //   gap (default 2) runs this close together join; pad (default 1) bases added on each side.
  function findBlobs(trace, opts) {
    const o = Object.assign({ wide: 1.6, maxQ: 25, gap: 2, pad: 1 }, opts || {});
    const sp = spacingOf(trace), hw = Math.max(1, Math.floor(sp / 4)), limit = Math.ceil(sp * 4), n = trace.bases.length;
    const hit = new Array(n).fill(false);
    for (let k = 0; k < n; k++) {
      const p = trace.peaks[k], ch = CH.includes(trace.bases[k]) ? trace.bases[k] : null;
      let best = null;
      for (const c of ch ? [ch] : CH) { const m = maxNear(trace.traces[c], p, hw); if (!best || m.h > best.h) best = Object.assign({ c }, m); }
      if (!best || best.h <= 0) continue;
      const w = halfWidth(trace.traces[best.c], best.at, limit);
      if (w > o.wide * sp && (trace.quality[k] || 0) < o.maxQ) hit[k] = true;
    }
    const runs = [];
    for (let k = 0; k < n; k++) {
      if (!hit[k]) continue;
      const last = runs[runs.length - 1];
      if (last && k - last.to <= o.gap) last.to = k + 1; else runs.push({ from: k, to: k + 1 });
    }
    return runs.map(r => ({ from: Math.max(0, r.from - o.pad), to: Math.min(n, r.to + o.pad) }));
  }

  // True when channel data `d` at `at` is not lower than anything within `r` scan points: a real peak, not the side of a neighbour.
  function isPeak(d, at, r) {
    for (let j = Math.max(0, at - r); j <= Math.min(d.length - 1, at + r); j++) if (d[j] > d[at]) return false;
    return true;
  }

  // Mixed peaks: at each base the height of every channel near the peak position is read. A channel that has its own peak there and reaches
  // `ratio` (default 0.25) of the tallest one, and at least `minHeight` (default 50), is part of the call; two or more channels make a mixed position and
  // the IUPAC code of those bases is given. `region` (default 5 flagged in 10 bases) joins mixed positions into stretches, which usually mean a
  // second template, an insertion or deletion in one copy, or a poor read, rather than single changes.
  function mixedPeaks(trace, opts) {
    const o = Object.assign({ ratio: 0.25, minHeight: 50, regionWindow: 10, regionCount: 5 }, opts || {});
    const sp = spacingOf(trace), hw = Math.max(1, Math.floor(sp / 4)), wide = Math.max(2, Math.floor(sp / 2)), n = trace.bases.length;
    const calls = [], flagged = new Array(n).fill(false);
    for (let k = 0; k < n; k++) {
      const p = trace.peaks[k], heights = {}, at = {};
      for (const c of CH) { const m = maxNear(trace.traces[c], p, hw); heights[c] = m.h; at[c] = m.at; }
      const top = Math.max(heights.A, heights.C, heights.G, heights.T);
      if (!(top >= o.minHeight)) continue;
      const set = CH.split('').filter(c => heights[c] >= o.ratio * top && heights[c] >= o.minHeight && isPeak(trace.traces[c], at[c], wide));
      if (set.length < 2) continue;
      const order = set.slice().sort((a, b) => heights[b] - heights[a]);
      flagged[k] = true;
      calls.push({ index: k, scan: p, called: trace.bases[k], set: order, code: codeFor(order), ratio: heights[order[1]] / heights[order[0]], heights, quality: trace.quality[k] || 0 });
    }
    const regions = [];
    const w = o.regionWindow;
    const inRegion = new Array(n).fill(false);
    for (let i = 0; i + w <= n; i++) {
      let c = 0;
      for (let j = i; j < i + w; j++) if (flagged[j]) c++;
      if (c >= o.regionCount) for (let j = i; j < i + w; j++) inRegion[j] = true;
    }
    for (let k = 0; k < n; k++) if (inRegion[k]) { const l = regions[regions.length - 1]; if (l && l.to === k) l.to = k + 1; else regions.push({ from: k, to: k + 1 }); }
    return { calls, regions, spacing: sp, thresholds: { ratio: o.ratio, minHeight: o.minHeight, regionWindow: w, regionCount: o.regionCount } };
  }

  // The called bases of a window with each mixed position written as its ambiguity code.
  function withAmbiguity(trace, mixed, range) {
    const from = range && range.from != null ? range.from : 0, to = range && range.to != null ? range.to : trace.bases.length;
    const at = new Map(mixed.calls.map(c => [c.index, c.code]));
    let s = '';
    for (let i = from; i < to; i++) s += at.get(i) || trace.bases[i];
    return s;
  }


  // ── editing base calls, with every change recorded (Wave 2 slice C, Q6) ──
  // The trace that is given is never changed; the editor keeps its own copy of the called bases, their quality and their scan positions. The four
  // channels of peaks are not touched, so an edit never claims a peak that is not there: a changed base gets quality 0 and is marked as edited, an
  // inserted base is placed between its neighbours. The log is append-only: entries are frozen, numbered from 1, and undo adds an entry of its own.
  // The time stamp of an entry is given by the caller (this module reads no clock).
  function createEditor(trace) {
    if (!trace || typeof trace.bases !== 'string') throw Object.assign(new Error('The editor needs a trace with called bases.'), { code: 'NOT_A_TRACE' });
    const orig = { bases: trace.bases, quality: Array.from(trace.quality || []), peaks: Array.from(trace.peaks || []) };
    if (orig.quality.length !== orig.bases.length || orig.peaks.length !== orig.bases.length) throw Object.assign(new Error('The called bases, qualities and peak positions must be the same length.'), { code: 'NOT_A_TRACE' });
    let bases = orig.bases.split(''), quality = orig.quality.slice(), peaks = orig.peaks.slice(), edited = bases.map(() => false), from = bases.map((_, i) => i);   // from: the original index of each working base, or -1 for an inserted one
    const log = [], stack = [], sp = spacingOf({ peaks: orig.peaks });
    const bad = (code, msg) => { throw Object.assign(new Error(msg), { code }); };
    const base1 = b => { const u = String(b || '').toUpperCase(); if (!/^[ACGTN]$/.test(u)) bad('BAD_BASE', 'A base is A, C, G, T or N.'); return u; };
    const at1 = (i, max) => { if (!Number.isInteger(i) || i < 0 || i >= max) bad('BAD_INDEX', 'Base ' + (i + 1) + ' is not in the read (1 to ' + max + ').'); return i; };
    const snap = () => ({ bases: bases.slice(), quality: quality.slice(), peaks: peaks.slice(), edited: edited.slice(), from: from.slice() });
    const restore = st => { bases = st.bases; quality = st.quality; peaks = st.peaks; edited = st.edited; from = st.from; };
    const add = (op, index, was, now, q, reason, when, extra) => { const e = Object.freeze(Object.assign({ n: log.length + 1, op, index: index + 1, was, now, qualityBefore: q, reason: reason == null ? '' : String(reason), at: when === undefined ? null : when }, extra || {})); log.push(e); return e; };
    return {
      set(index, base, reason, when) {
        at1(index, bases.length); const b = base1(base);
        if (bases[index] === b) bad('NO_CHANGE', 'Base ' + (index + 1) + ' is already ' + b + '.');
        stack.push({ st: snap(), n: log.length + 1 });
        const q = quality[index], was = bases[index]; bases[index] = b; quality[index] = 0; edited[index] = true;
        return add('set', index, was, b, q, reason, when);
      },
      remove(index, reason, when) {
        at1(index, bases.length); stack.push({ st: snap(), n: log.length + 1 });
        const was = bases[index], q = quality[index]; bases.splice(index, 1); quality.splice(index, 1); peaks.splice(index, 1); edited.splice(index, 1); from.splice(index, 1);
        return add('remove', index, was, '', q, reason, when);
      },
      insert(index, base, reason, when) {
        if (!Number.isInteger(index) || index < 0 || index > bases.length) bad('BAD_INDEX', 'There is no place ' + (index + 1) + ' to insert before.');
        const b = base1(base); stack.push({ st: snap(), n: log.length + 1 });
        const left = index > 0 ? peaks[index - 1] : null, right = index < bases.length ? peaks[index] : null;
        const pos = left !== null && right !== null ? Math.round((left + right) / 2) : left !== null ? left + sp : right !== null ? Math.max(0, right - sp) : 0;
        bases.splice(index, 0, b); quality.splice(index, 0, 0); peaks.splice(index, 0, pos); edited.splice(index, 0, true); from.splice(index, 0, -1);
        return add('insert', index, '', b, 0, reason, when);
      },
      // takes back the last change that is still in force; the history keeps both lines
      undo(when) {
        const last = stack.pop(); if (!last) bad('NOTHING_TO_UNDO', 'There is no change to undo.');
        restore(last.st); return add('undo', 0, '', '', 0, 'undid change ' + last.n, when, { undoes: last.n });
      },
      current() { return { length: trace.length, bases: bases.join(''), quality: quality.slice(), peaks: peaks.slice(), edited: edited.slice(), origIndex: from.slice(), traces: trace.traces }; },
      original() { return { bases: orig.bases, quality: orig.quality.slice(), peaks: orig.peaks.slice() }; },
      diff() {
        const out = [], seen = new Set(from.filter(i => i >= 0));
        bases.forEach((b, i) => { if (from[i] < 0) out.push({ kind: 'inserted', index: i, was: '', now: b }); else if (b !== orig.bases[from[i]]) out.push({ kind: 'changed', index: i, was: orig.bases[from[i]], now: b }); });
        for (let i = 0; i < orig.bases.length; i++) if (!seen.has(i)) out.push({ kind: 'removed', index: i, was: orig.bases[i], now: '' });
        return out;
      },
      log() { return log.slice(); },
      get canUndo() { return stack.length > 0; },
      logText() {
        const head = ['Change log for the base calls of this read', 'Read as called: ' + orig.bases.length + ' bases. Now: ' + bases.length + ' bases. Changes recorded: ' + log.filter(e => e.op !== 'undo').length + ' (' + log.filter(e => e.op === 'undo').length + ' undone).',
          'An edited base has quality 0; the four trace channels are the instrument\'s own and are not changed.'];
        return head.concat(log.map(e => e.n + '. ' + (e.op === 'set' ? 'base ' + e.index + ' ' + e.was + ' -> ' + e.now + ' (quality was ' + e.qualityBefore + ')' : e.op === 'remove' ? 'removed base ' + e.index + ' (' + e.was + ', quality ' + e.qualityBefore + ')' : e.op === 'insert' ? 'inserted ' + e.now + ' before base ' + e.index : 'undo of change ' + e.undoes) + (e.reason && e.op !== 'undo' ? '; reason: ' + e.reason : '') + (e.at ? ' [' + e.at + ']' : ''))).join('\n');
      }
    };
  }

  return { CODE_OF, codeFor, spacingOf, trim, applyTrim, findBlobs, mixedPeaks, withAmbiguity, createEditor };
});
