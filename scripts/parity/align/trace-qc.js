'use strict';
// trace-qc: trimming, blobs, mixed peaks, ambiguity text and the editor with its log, over synthetic traces (test/helpers/synthtrace.js).
const path = require('node:path');
module.exports = function ({ run, write, makeRng, core, root }) {
  const Q = require(path.join(core, 'trace-qc.js'));
  const { make } = require(path.join(root, 'test', 'helpers', 'synthtrace.js'));
  const { rnd, int, pick, randSeq } = makeRng(0x7ace);
  const runE = f => { try { return { out: f() }; } catch (e) { return { err: e.message, code: e.code }; } };
  const out = { trim: [], blobs: [], mixed: [], edit: [], traces: [] };

  const traces = [];
  const mk = (bases, o) => { const t = make(bases, o); traces.push(t); return t; };
  mk('', {}); mk('A', {}); mk('ACGT', { spacing: 4, sigma: 1 }); mk('ACGTNACGTACGTTGCATGCAAGCTT', { height: 30 });
  for (let i = 0; i < 18; i++) {
    const n = int(6, 40), bases = randSeq(n, i % 5 === 0 ? 'ACGTN' : 'ACGT'), o = { spacing: pick([6, 8, 10, 12]), sigma: pick([1, 2, 3]), height: pick([60, 200, 1000]) };
    const quality = Array.from({ length: n }, (_, k) => (k < 5 || k > n - 5 ? int(0, 15) : int(10, 50)));
    if (i % 2) o.quality = quality;
    const second = {}; for (let k = 0; k < n; k++) if (rnd() < 0.15) second[k] = [pick('ACGT'.split('')), pick([0.1, 0.25, 0.3, 0.5, 0.9])];
    if (i % 3 !== 0) o.second = second;
    if (i % 4 === 1) { const a = int(0, n - 3); o.blobs = [[a, Math.min(n, a + int(1, 5))]]; if (!o.quality) o.quality = new Array(n).fill(15); }
    mk(bases, o);
  }
  const tr = (t, o) => out.trim.push(Object.assign({ ti: traces.indexOf(t), opts: o }, runE(() => Q.trim(t, o))));
  for (const t of traces) {
    tr(t, undefined); tr(t, { minQ: 30, window: 5 }); tr(t, { from: 2, to: 9999 }); tr(t, { from: 30, to: 10 }); tr(t, { from: -5 }); tr(t, { to: 3.5 }); tr(t, { maskBlobs: false }); tr(t, { minQ: 0, window: 0 });
    const r = Q.trim(t, { from: 1, to: t.bases.length - 1 });
    out.trim.push({ ti: traces.indexOf(t), fn: 'apply', trim: r, out: Q.applyTrim(t, r) });
    const r2 = Q.trim(t); out.trim.push({ ti: traces.indexOf(t), fn: 'apply', trim: r2, out: Q.applyTrim(t, r2) });
    const custom = { from: -1, to: t.bases.length + 2, blobs: [{ from: 1, to: 3 }] }; out.trim.push(Object.assign({ ti: traces.indexOf(t), fn: 'apply', trim: custom }, runE(() => Q.applyTrim(t, custom))));
  }
  for (const t of traces) {
    out.blobs.push(Object.assign({ ti: traces.indexOf(t) }, runE(() => Q.findBlobs(t))));
    out.blobs.push(Object.assign({ ti: traces.indexOf(t), opts: { wide: 1.2, maxQ: 45, gap: 4, pad: 0 } }, runE(() => Q.findBlobs(t, { wide: 1.2, maxQ: 45, gap: 4, pad: 0 }))));
    out.mixed.push(Object.assign({ ti: traces.indexOf(t) }, runE(() => Q.mixedPeaks(t))));
    out.mixed.push(Object.assign({ ti: traces.indexOf(t), opts: { ratio: 0.1, minHeight: 10, regionWindow: 4, regionCount: 2 } }, runE(() => Q.mixedPeaks(t, { ratio: 0.1, minHeight: 10, regionWindow: 4, regionCount: 2 }))));
    const m = Q.mixedPeaks(t, { ratio: 0.1, minHeight: 10 });
    for (const rg of [undefined, { from: 1, to: 5 }, { from: 0, to: t.bases.length + 2 }]) out.mixed.push({ ti: traces.indexOf(t), fn: 'amb', mixed: m, range: rg, out: Q.withAmbiguity(t, m, rg) });
  }
  for (const set of [['A', 'G'], ['G', 'A'], ['C', 'T', 'C'], ['G', 'T', 'A', 'C'], ['A'], [], ['X', 'A']]) out.mixed.push({ fn: 'code', set, out: Q.codeFor(set) });

  // the editor: a random series of operations on each trace, recording each result or error
  for (const t of traces) {
    if (!t.bases.length && rnd() < 2) { /* keep the empty read too */ }
    const ed = Q.createEditor(t), steps = [], n0 = t.bases.length;
    for (let s = 0; s < 14; s++) {
      const op = pick(['set', 'set', 'remove', 'insert', 'undo']), len = ed.current().bases.length;
      const idx = pick([int(0, Math.max(0, len)), -1, len, len + 3, 1.5, 0]), base = pick(['A', 'c', 'N', 'X', '', 'AC', 'T', 'G']);
      const reason = pick([undefined, 'because', '']), when = pick([undefined, '2026-01-01T00:00:00Z', null]);
      const args = op === 'set' ? [idx, base, reason, when] : op === 'remove' ? [idx, reason, when] : op === 'insert' ? [idx, base, reason, when] : [when];
      const r = runE(() => ed[op](...args));
      const cur = ed.current(); delete cur.traces; steps.push({ op, args, res: r, current: cur, canUndo: ed.canUndo, diff: ed.diff() });
    }
    out.edit.push({ ti: traces.indexOf(t), steps, original: ed.original(), log: ed.log(), logText: ed.logText() });
  }
  out.edit.push({ bad: { bases: 'AC', quality: [1], peaks: [1, 2] }, err: runE(() => Q.createEditor({ bases: 'AC', quality: [1], peaks: [1, 2] })).err });
  out.traces = traces;
  for (const k of Object.keys(out)) write('tests/fixtures/parity-align-trace-' + k + '.json', out[k]);
};
