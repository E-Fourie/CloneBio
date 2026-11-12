// Measured workloads for the performance budgets (Wave 0 spec 03, section 6). Inputs come from the seeded generator and are built in
// `setup` (not timed); `run` does the work that is timed. Nothing here is committed data.
'use strict';
const P = require('../lib/prng.js');
const fmt = require('../../app/js/core/formats.js');
const layout = require('../../app/js/core/layout.js');
const enz = require('../../app/js/core/enzymes.js');
const digest = require('../../app/js/core/digest.js');
const align = require('../../app/js/core/align.js');
const dna = require('../../app/js/core/dna.js');
const cellcount = require('../../app/js/core/cellcount.js');

function picture(w, h, fill) {
  const data = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const c = fill(x, y), o = (y * w + x) * 4; data[o] = c[0]; data[o + 1] = c[1]; data[o + 2] = c[2]; data[o + 3] = 255; }
  return { width: w, height: h, data };
}
function centres(n, w, h, gap, margin, seed) {
  const r = P.mulberry32(seed), out = [];
  let tries = 0;
  while (out.length < n && tries++ < 20000) { const x = margin + r() * (w - 2 * margin), y = margin + r() * (h - 2 * margin); if (out.every(c => Math.hypot(c[0] - x, c[1] - y) >= gap)) out.push([x, y]); }
  return out;
}

const W = {};

W['parse-genbank-10mb'] = {
  setup: () => P.syntheticGenBank(7, 10000000, 2000),
  run: text => fmt.parseGenBank(text)[0].features.length,
  check: n => n === 2000,
};
W['write-genbank-10mb'] = {
  setup: () => fmt.parseGenBank(P.syntheticGenBank(7, 10000000, 2000))[0],
  run: doc => fmt.writeGenBank(doc, { date: new Date(2026, 0, 1) }).length,
  check: n => n > 10000000,
};
W['lanes-1000-features'] = {
  setup: () => { const r = P.mulberry32(3); return Array.from({ length: 1000 }, () => { const from = P.int(r, 0, 99000); return { parts: [{ from, to: from + P.int(r, 50, 1500) }] }; }); },
  run: items => layout.assignLanes(items, 100000).length,
  check: n => n === 1000,
};
W['digest-100kb-all-enz'] = {
  setup: () => ({ doc: { seq: P.dnaString(P.mulberry32(5), 100000), circular: true, features: [] }, names: enz.catalog.map(e => e.name) }),
  run: s => digest.digest(s.doc, s.names).fragments.length,
  check: n => n > 100,
};
W['align-12kb-banded'] = {
  setup: () => { const r = P.mulberry32(33), a = P.dnaString(r, 12000), b = P.mutate(r, a, 0.01); return { a, b }; },
  run: s => align.pairwise(s.a, s.b, { mode: 'global' }),
  check: x => x.banded && x.identity > 0.9,
};
W['align-read-vs-12kb'] = {
  setup: () => { const r = P.mulberry32(21), ref = P.dnaString(r, 12000), read = P.mutate(r, ref.slice(4000, 4900), 0.03); return { ref, read, rc: dna.reverseComplement(read) }; },
  run: s => [align.readAgainstReference(s.ref, s.read), align.readAgainstReference(s.ref, s.rc)],
  check: ([f, v]) => f.reversed === false && v.reversed === true && f.identity > 0.9 && v.identity > 0.9,
};
W['align-1kb-exact'] = {
  setup: () => { const r = P.mulberry32(9), a = P.dnaString(r, 1000), b = P.mutate(r, a, 0.05); return { a, b }; },
  run: s => align.pairwise(s.a, s.b, { mode: 'global', band: false }),
  check: x => x.identity > 0.8,
};
W['progressive-4x1500'] = {
  setup: () => { const r = P.mulberry32(17); return Array.from({ length: 4 }, () => P.dnaString(r, 1500)); },
  run: seqs => align.progressive(seqs),
  check: p => p.rows.length === 4,
};
W['cellcount-2400x1800'] = {
  setup: () => {
    const cs = centres(300, 2400, 1800, 40, 25, 14);
    return picture(2400, 1800, (x, y) => { let v = 20; for (const [cx, cy] of cs) if (Math.abs(x - cx) < 12 && Math.abs(y - cy) < 12 && Math.hypot(x - cx, y - cy) < 11) v = 200; return [v, v, v]; });
  },
  run: img => cellcount.analyse(img, { mode: 'fluor-gray', minArea: 60 }),
  check: res => res.count === 300,
};

W['conflict-names-5000'] = {
  setup: () => { const names = []; for (let i = 0; i < 5000; i++) names.push('seq' + i + '.gb'); names.push('seq7 (conflicted copy).gb', 'seq9-DESKTOP-QQQ1.gb', 'seq12 (1).gb'); return names; },
  run: names => require('../../app/js/store/conflictnames.js').findConflicts(names).size,
  check: n => n === 3,
};

module.exports = W;
