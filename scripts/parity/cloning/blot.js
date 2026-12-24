// blot.js: measurement on stored pixel values, the edit log, linear range, normalisation and calibration.
'use strict';

module.exports = ({ write, makeRng, req, run }) => {
  const { rnd, int, pick } = makeRng(0xB107B1);
  const B = req('blot');
  const out = {};
  out.constants = { operations: B.OPERATIONS, backgrounds: B.BACKGROUNDS, conventions: B.CONVENTIONS, notes: B.CONVENTIONS.map(c => ({ key: c.key, text: B.conventionNote(c.key) })).concat([{ key: 'nope', text: B.conventionNote('nope') }]) };
  out.opClass = [].concat(...Object.values(B.OPERATIONS)).concat(['nope', '', 'constructor']).map(op => ({ op, expected: op === 'constructor' ? null : B.opClass(op) }));

  // provenance
  out.provenance = [];
  for (let i = 0; i < 8; i++) {
    const bytes = Array.from({ length: int(0, 200) }, () => int(0, 255));
    const meta = i % 3 === 0 ? undefined : { name: pick(['a.tif', '', undefined]), width: int(0, 50), height: pick([0, 20]), bitDepth: pick([0, 8, 16]), channels: pick([0, 1, 3]) };
    const p = B.provenance(bytes, meta);
    out.provenance.push({ bytes, meta: meta || null, expected: p, verify: [bytes, bytes.concat([1]), bytes.slice(1)].map(b => B.verifyOriginal(p, b)), verifyNone: B.verifyOriginal(null, bytes) });
  }
  const long = Array.from({ length: 1000 }, (_, i) => (i * 7) & 255);
  out.provenance.push({ bytes: long, meta: null, expected: B.provenance(long), verify: [B.verifyOriginal(B.provenance(long), long), false, false], verifyNone: false });

  // edit log
  out.log = [];
  const ops = ['black', 'crop', 'straighten', 'detect-lanes', 'clone', 'erase', 'nope', 'resize', 'flip', 'gamma', 'background', 'rotate90', 'local-brightness'];
  const logRuns = [];
  for (let k = 0; k < 12; k++) {
    const log = B.createEditLog(), steps = [];
    for (let j = 0; j < int(0, 8); j++) {
      const op = pick(ops), params = pick([undefined, null, { a: 1, b: [1, 2] }, 5, 'x', { u: undefined, n: NaN }]), at = pick([undefined, null, 17, '2026-01-01']);
      steps.push({ op, params: params === undefined ? null : params, at: at === undefined ? null : at, hasParams: params !== undefined, hasAt: at !== undefined, result: run(() => { const e = log.append(op, params, at); return e; }) });
    }
    out.log.push({ steps, entries: log.entries(), length: log.length, integrity: [undefined, {}, { black: 0.1, white: 0.9, gamma: 2.2, invert: true }, { white: 0.5 }, { gamma: 1 }, { gamma: 1.0000000001 }, { black: 0, white: 1 }, { invert: 1, black: 0.255 }].map(d => ({ display: d === undefined ? null : d, expected: B.integrity(log, d) })) });
  }
  out.integrityArray = B.integrity([{ cls: 'resample', op: 'straighten' }, { cls: 'resample', op: 'resize' }, { cls: 'geometry', op: 'crop' }, { cls: 'display', op: 'gamma' }, { cls: 'forbidden', op: 'clone' }], { gamma: 0.45 });
  out.integrityOne = B.integrity([{ cls: 'resample', op: 'resize' }, { cls: 'geometry', op: 'flip' }], undefined);

  // pictures
  const picture = () => {
    const w = int(8, 22), h = int(8, 22), top = pick([255, 255, 4095, 65535]);
    const raw = [];
    const base = rnd() * top * 0.2;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      let v = base + rnd() * top * 0.05;
      if (x > w / 3 && x < 2 * w / 3 && y > h / 3 && y < 2 * h / 3) v += top * (0.3 + rnd() * 0.7);
      raw.push(Math.min(top, Math.round(v + y * 0.5)));
    }
    if (rnd() < 0.25) for (let i = 0; i < raw.length; i += int(3, 9)) raw[i] = pick([0, top]);
    return { w, h, raw };
  };
  const rectIn = (w, h) => { const x0 = int(0, w - 2), y0 = int(0, h - 2); return { x0, y0, x1: int(x0 + 1, w), y1: int(y0 + 1, h) }; };
  const bgs = (w, h, rect) => pick([
    undefined, { method: 'none' }, { method: 'constant', value: int(0, 100) }, { method: 'constant' }, { method: 'ring-median' }, { method: 'ring-median', width: pick([1, 2, 5, 0, 2.5]) },
    { method: 'lane-percentile' }, { method: 'lane-percentile', percentile: pick([0, 10, 50, 100, 33.3]) }, { method: 'lane-percentile', lane: { x0: 0, x1: w, y0: 0, y1: h } },
    { method: 'edge-line' }, { method: 'edge-line', strip: pick([1, 3, 6, 0]) }, { method: 'nope' }, {}, { method: 'lane-percentile', lane: rectIn(w, h) }]);
  out.saturation = []; out.quantify = []; out.sensitivity = []; out.totalProtein = [];
  for (let i = 0; i < 14; i++) {
    const { w, h, raw } = picture();
    const rect = i % 9 === 0 ? pick([{ x0: 0, y0: 0, x1: 0, y1: 3 }, { x0: -1, y0: 0, x1: 3, y1: 3 }, { x0: 0, y0: 0, x1: w + 1, y1: 3 }, null]) : rectIn(w, h);
    const polarity = pick(['bright', 'dark', undefined]), bitDepth = pick([undefined, 0, 8, 12, 16]);
    const so = { width: w, height: h, polarity, bitDepth, level: pick([undefined, undefined, 200]), fraction: pick([undefined, 0, 0.5]) };
    if (i % 13 === 0) so.gamma = 2;
    out.saturation.push({ raw, rect, o: JSON.parse(JSON.stringify(so)), expected: run(() => B.saturation(raw, rect, so)) });
    const others = rnd() < 0.4 ? [rectIn(w, h)] : undefined;
    const o = { polarity, bitDepth, background: bgs(w, h, rect), others, lane: rnd() < 0.3 ? rectIn(w, h) : undefined, provenance: rnd() < 0.3 ? { sha256: 'ab'.repeat(32) } : undefined, log: rnd() < 0.3 ? { length: int(0, 9) } : undefined };
    if (i % 11 === 0) Object.assign(o, pick([{ black: 0.1 }, { invert: true }, { levels: [0, 1] }, { white: 1, gamma: 1 }, { display: {} }]));
    const clean = JSON.parse(JSON.stringify(o));
    out.quantify.push({ raw, w, h, rect, o: clean, expected: run(() => B.quantify(raw, w, h, rect, o)) });
    if (i % 2 === 0 && rect && rect.x1 > rect.x0 && rect.x1 <= w && rect.y1 <= h && rect.y0 >= 0 && rect.x0 >= 0) {
      const methods = Array.from({ length: int(0, 5) }, () => bgs(w, h, rect) || { method: 'none' });
      const ctx = { polarity, bitDepth, others };
      const opts = pick([undefined, {}, { limit: 0.5 }, { limit: 0 }]);
      out.sensitivity.push({ raw, w, h, rect, ctx: JSON.parse(JSON.stringify(ctx)), methods: JSON.parse(JSON.stringify(methods)), opts: opts || null, expected: run(() => B.sensitivity(raw, w, h, rect, ctx, methods, opts)) });
    }
    const lanes = Array.from({ length: int(0, 4) }, (_, k) => Object.assign({ id: pick([k + 1, 'L' + k]) }, pick([rectIn(w, h), rectIn(w, h), { x0: 0, y0: 0, x1: 0, y1: 2 }, { x0: 0, y0: 0, x1: w + 3, y1: h }])));
    const tbg = pick([undefined, { method: 'none' }, { method: 'constant', value: 12 }, { method: 'constant' }, { method: 'lane-percentile', percentile: 25 }, { method: 'lane-percentile' }, { method: 'ring-median' }]);
    const to = { polarity, bitDepth, background: tbg, provenance: rnd() < 0.3 ? { sha256: 'cd'.repeat(32) } : undefined, log: rnd() < 0.3 ? { length: 4 } : undefined };
    if (i % 17 === 0) to.black = 0.2;
    out.totalProtein.push({ raw, w, h, lanes, o: JSON.parse(JSON.stringify(to)), expected: run(() => B.totalProtein(raw, w, h, lanes, to)) });
  }

  // linear range
  out.linearRange = [];
  const series = () => {
    const n = int(0, 9), pts = [];
    let load = pick([1, 0.5, 2]);
    const slope = 0.5 + rnd() * 3, sat = int(3, 9);
    for (let k = 0; k < n; k++) {
      let s = slope * load * (1 + (rnd() - 0.5) * pick([0, 0.05, 0.4]));
      if (k >= sat) s = slope * load * 0.4;
      pts.push({ load, signal: s, saturated: rnd() < 0.15 ? true : undefined });
      load *= pick([2, 2, 1.5, 0.5]);
    }
    if (rnd() < 0.2 && pts.length) pts[int(0, pts.length - 1)].load = pick([0, -1, undefined]);
    if (rnd() < 0.2 && pts.length) pts[int(0, pts.length - 1)].signal = pick([undefined, 5]);
    pts.sort(() => rnd() - 0.5);
    return pts;
  };
  out.autoLinearRange = [];
  for (let i = 0; i < 14; i++) {
    const pts = series(), o = pick([undefined, {}, { tolerance: 0.05 }, { tolerance: 0.5 }, { tolerance: 0 }]);
    const clean = JSON.parse(JSON.stringify(pts));
    out.linearRange.push({ points: clean, o: o || null, expected: B.linearRange(pts, o) });
    out.autoLinearRange.push({ points: clean, o: o || null, expected: B.autoLinearRange(pts, o) });
  }
  out.linearRange.push({ points: null, o: null, expected: B.linearRange(null) });
  const lr = B.linearRange([{ load: 1, signal: 1 }, { load: 2, signal: 2 }, { load: 4, signal: 4.1 }, { load: 8, signal: 5 }]);
  out.flagBands = [{ results: [{ netSum: 0.5 }, { netSum: 2 }, { signal: 9 }, { netSum: 4.1, id: 'a' }, {}, { netSum: null }], range: lr.range, expected: B.flagBands([{ netSum: 0.5 }, { netSum: 2 }, { signal: 9 }, { netSum: 4.1, id: 'a' }, {}, { netSum: null }], lr.range) }, { results: [{ netSum: 1 }], range: null, expected: B.flagBands([{ netSum: 1 }], null) }];

  // normalisation
  out.normalise = [];
  for (let i = 0; i < 14; i++) {
    const lanes = Array.from({ length: int(0, 7) }, (_, k) => {
      const l = { id: pick([k + 1, 'L' + k]) };
      if (rnd() < 0.9) l.target = pick([int(0, 1000), rnd() * 500]);
      const c = rnd();
      l.control = c < 0.1 ? 0 : c < 0.15 ? -5 : c < 0.2 ? undefined : 50 + rnd() * pick([1, 100, 500]);
      if (rnd() < 0.2) l.controlFlags = pick([['saturated'], ['saturated', 'near-saturation']]);
      return l;
    });
    const o = pick([undefined, {}, { cvLimit: 0.1 }, { reference: lanes.length ? lanes[int(0, lanes.length - 1)].id : 1 }, { reference: 'nope' }, { reference: lanes.length ? String(lanes[0].id) : 'x', cvLimit: 5 }]);
    out.normalise.push({ lanes: JSON.parse(JSON.stringify(lanes)), o: o || null, expected: B.normalise(lanes, o) });
  }
  out.calibrate = [];
  for (let i = 0; i < 25; i++) {
    const blots = Array.from({ length: int(0, 4) }, (_, k) => {
      const ids = ['a', 'b', 'c', 1, 2];
      const values = Array.from({ length: int(0, 4) }, (_, j) => ({ id: ids[j], value: pick([int(0, 500) / 10, null, undefined, 0, -3]) }));
      return { id: 'blot' + k, calibratorId: pick(['a', 'b', 1, 'zz', undefined]), values };
    });
    out.calibrate.push({ blots: JSON.parse(JSON.stringify(blots)), expected: B.calibrate(blots) });
  }

  out.mapLanes = [];
  const sz = () => pick([{ w: 100, h: 80 }, { w: 200, h: 160 }, { w: 150, h: 80 }, { w: 33, h: 27 }, { w: 0, h: 5 }, undefined]);
  for (let i = 0; i < 20; i++) {
    const from = sz(), to = sz();
    const lanes = Array.from({ length: int(0, 4) }, (_, k) => ({ id: pick([k, 'x' + k]), x0: int(0, 90), x1: int(40, 140), y0: int(0, 20), y1: int(30, 100) }));
    const o = pick([undefined, {}, { dx: 3, dy: -2 }, { dx: 400 }, { dy: -90 }]);
    out.mapLanes.push({ lanes, from: from || null, to: to || null, o: o || null, expected: B.mapLanes(lanes, from, to, o) });
  }
  out.mapLanes.push({ lanes: null, from: { w: 10, h: 10 }, to: { w: 10, h: 10 }, o: null, expected: B.mapLanes(null, { w: 10, h: 10 }, { w: 10, h: 10 }) });

  out.seriesLoads = [[1, 2, 5], [0.5, 0.5, 3], [1, 1, 3], [0, 2, 3], [1, 2, 0], [1, 2, 2.5], [-1, 2, 3], [1, 0, 3], [3, 10, 1], [1, 2, 1000]].map(([a, b, c]) => ({ args: [a, b, c], expected: B.seriesLoads(a, b, c) }));
  out.measurementNote = [{ polarity: 'bright', method: 'none', originalSha256: null }, { polarity: 'dark', method: 'constant', originalSha256: 'abcdef0123456789ffff' }, { polarity: 'dark', method: 'x', originalSha256: '' }].map(r => ({ r, expected: B.measurementNote(r) }));
  write('tests/fixtures/parity-cloning-blot.json', out);
};
