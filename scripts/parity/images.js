// Parity fixtures for the images group: imagecal, cellstats, cellcount (+ its worker's logic), gel-image.
// Pictures are seeded and synthetic (blobs, lanes with bands, noise, chamber grids), written as base64 bytes.
// Output: crates/clonebio-core/tests/fixtures/parity-images-{imagecal,cellstats,cellcount,gel}.json
'use strict';
const path = require('node:path');

module.exports = ({ write, makeRng, core }) => {
  const IC = require(path.join(core, 'imagecal.js'));
  const CS = require(path.join(core, 'cellstats.js'));
  const CC = require(path.join(core, 'cellcount.js'));
  const GI = require(path.join(core, 'gel-image.js'));

  // run a function: { ok: value } or { threw: message, code? }. Typed arrays become plain arrays, undefined keys drop out.
  const plain = v => v === undefined ? null : JSON.parse(JSON.stringify(v, (k, x) => ArrayBuffer.isView(x) ? Array.from(x) : x));
  const run = fn => { try { const v = fn(); return { ok: v === undefined ? null : plain(v) }; } catch (e) { return { threw: String(e && e.message), code: e && e.code }; } };
  const b64 = bytes => Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');

  /* ======================= imagecal ======================= */
  {
    const r = makeRng(0x1a9e);
    const u32 = n => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
    const u16 = n => [(n >> 8) & 255, n & 255];
    const asc = s => Array.from(s).map(c => c.charCodeAt(0));
    const chunk = (type, data) => [...u32(data.length), ...asc(type), ...data, 0, 0, 0, 0];
    const pngWith = (x, y, unit, opts = {}) => new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, ...chunk('IHDR', [0, 0, 0, 4, 0, 0, 0, 4, 8, 2, 0, 0, 0]),
      ...(opts.noPhys ? [] : chunk('pHYs', [...u32(x), ...u32(y), unit])), ...(opts.beforeIdat === false ? [] : chunk('IDAT', [1, 2, 3])), ...chunk('IEND', [])]);
    const jpegWith = (units, x, y, opts = {}) => new Uint8Array([0xff, 0xd8, ...(opts.exif ? [0xff, 0xe1, 0, 8, 1, 2, 3, 4, 5, 6] : []), 0xff, 0xe0, ...u16(opts.len || 16), ...asc('JFIF'), 0, 1, 2, units, ...u16(x), ...u16(y), 0, 0, ...(opts.noScan ? [] : [0xff, 0xda, 0, 2])]);
    const tiffWith = (le, entries, opts = {}) => {
      const w16 = n => le ? [n & 255, (n >> 8) & 255] : u16(n), w32 = n => le ? [n & 255, (n >>> 8) & 255, (n >>> 16) & 255, (n >>> 24) & 255] : u32(n);
      const head = [le ? 0x49 : 0x4d, le ? 0x49 : 0x4d, ...w16(opts.magic === undefined ? 42 : opts.magic), ...w32(opts.ifd === undefined ? 8 : opts.ifd)];
      const n = entries.length, dataStart = 8 + 2 + n * 12 + 4, extra = [];
      const ents = entries.map(e => {
        if (e.rational) { const off = opts.badOffset ? 100000 : dataStart + extra.length; extra.push(...w32(e.rational[0]), ...w32(e.rational[1])); return [...w16(e.tag), ...w16(e.type === undefined ? 5 : e.type), ...w32(1), ...w32(off)]; }
        return [...w16(e.tag), ...w16(e.type === undefined ? 3 : e.type), ...w32(1), ...w16(e.value), 0, 0];
      });
      return new Uint8Array([...head, ...w16(opts.count === undefined ? n : opts.count), ...ents.flat(), 0, 0, 0, 0, ...extra]);
    };
    const bases = [];
    for (const [x, y, u] of [[2835, 2835, 1], [3937, 11811, 1], [1, 1, 1], [0, 2835, 1], [2835, 0, 1], [2835, 2835, 0], [4294967295, 7, 1]]) bases.push(pngWith(x, y, u));
    bases.push(pngWith(0, 0, 0, { noPhys: true }), pngWith(100, 100, 1, { beforeIdat: false }));
    for (const [u, x, y] of [[1, 72, 72], [1, 300, 600], [2, 118, 118], [2, 1, 2], [0, 1, 1], [3, 5, 5], [1, 0, 72], [2, 72, 0]]) bases.push(jpegWith(u, x, y), jpegWith(u, x, y, { exif: true }));
    bases.push(jpegWith(1, 72, 72, { len: 8 }), jpegWith(1, 72, 72, { noScan: true }));
    for (const le of [true, false]) {
      const e = (tag, rational) => ({ tag, rational });
      bases.push(tiffWith(le, [e(282, [72, 1]), e(283, [72, 1]), { tag: 296, value: 2 }]));
      bases.push(tiffWith(le, [e(282, [300, 1]), e(283, [600, 2]), { tag: 296, value: 3 }]));
      bases.push(tiffWith(le, [e(282, [72, 1]), e(283, [72, 1])]));
      bases.push(tiffWith(le, [e(282, [72, 1]), e(283, [72, 1]), { tag: 296, value: 1 }]));
      bases.push(tiffWith(le, [e(282, [72, 1]), { tag: 296, value: 4 }]));
      bases.push(tiffWith(le, [e(283, [72, 1]), { tag: 296, value: 2 }]));
      bases.push(tiffWith(le, [e(282, [5, 0]), e(283, [72, 1])]));
      bases.push(tiffWith(le, [{ tag: 282, type: 3, value: 7 }, e(283, [72, 1])]));
      bases.push(tiffWith(le, [e(282, [72, 1])], { badOffset: true }), tiffWith(le, [e(282, [72, 1])], { count: 40 }), tiffWith(le, [e(282, [72, 1])], { ifd: 100000 }), tiffWith(le, [e(282, [72, 1])], { magic: 43 }));
      bases.push(tiffWith(le, [e(282, [1, 3]), e(283, [2, 3]), { tag: 296, value: 2 }]));
    }
    const cases = [];
    const add = b => cases.push({ hex: Buffer.from(b).toString('hex'), expected: plain(IC.readCalibration(b)) });
    for (const b of bases) add(b);
    for (let i = 0; i < 260; i++) {
      const b = Uint8Array.from(r.pick(bases)), m = r.int(0, 3);
      if (m === 0) add(b.slice(0, r.int(0, b.length)));
      else if (m === 1) { const c = Uint8Array.from(b); c[r.int(0, c.length - 1)] = r.int(0, 255); add(c); }
      else if (m === 2) { const c = Uint8Array.from(b); for (let k = r.int(1, 4); k > 0; k--) c[r.int(0, c.length - 1)] = r.pick([0, 255, 1, 2, 42]); add(c); }
      else add(Uint8Array.from({ length: r.int(0, 40) }, () => r.int(0, 255)));
    }
    add(new Uint8Array([])); add(new Uint8Array([0xff, 0xd8])); add(new Uint8Array([0x49, 0x49, 42, 0, 8, 0, 0, 0]));
    const known = [];
    for (const px of [-1, 0, 1, 37.5, 1000, 1e9]) for (const len of [-1, 0, 0.5, 100, 2.5e5]) for (const unit of ['nm', 'um', 'mm', 'cm', 'm', 'km', '', 'µm', 'UM']) known.push({ pixels: px, length: len, unit, expected: plain(IC.fromKnownLength(px, len, unit)) });
    const bars = [];
    for (let i = 0; i < 250; i++) { const um = Math.pow(10, r.rnd() * 8 - 5) * (r.rnd() < 0.3 ? r.pick([1, 2, 5, 0.5]) : 1), mw = r.rnd() < 0.3 ? r.int(1, 3000) : r.rnd() * 3000; bars.push({ um, maxW: mw, expected: plain(IC.scaleBar(um, mw)) }); }
    for (const [um, mw] of [[0, 100], [-1, 100], [1, 0], [1, -5], [0.01, 100], [1, 100], [0.5, 200], [1e-9, 1], [1, 1], [1e6, 1e6], [0.001, 1000], [0.2, 5000], [25, 40]]) bars.push({ um, maxW: mw, expected: plain(IC.scaleBar(um, mw)) });
    const zp = [];
    for (let i = 0; i < 60; i++) {
      const n = r.int(0, 30), k = r.int(1, 5), planes = Array.from({ length: k }, () => Array.from({ length: n }, () => r.rnd() < 0.2 ? r.int(0, 5) : +(r.rnd() * 1000 - 100).toFixed(r.int(0, 6))));
      const mode = r.pick(['max', 'mean', 'sum', 'sum', 'median', '']);
      zp.push({ planes, mode, expected: run(() => IC.zProject(planes, mode)) });
    }
    zp.push({ planes: [], mode: 'max', expected: run(() => IC.zProject([], 'max')) }, { planes: [[1, 2], [3]], mode: 'sum', expected: run(() => IC.zProject([[1, 2], [3]], 'sum')) });
    const roi = [];
    for (let i = 0; i < 160; i++) {
      const w = r.int(1, 14), h = r.int(1, 12), raw = Array.from({ length: w * h + (i % 17 === 0 ? -1 : r.int(0, 3)) }, () => r.int(0, 65535));
      const mk = () => {
        const t = r.int(0, 9);
        if (t < 4) { const x0 = r.int(-3, w), y0 = r.int(-3, h); return { type: 'rect', x0: x0 + (t === 3 ? 0.5 : 0), y0, x1: x0 + r.int(-1, w + 2), y1: y0 + r.int(-1, h + 2), name: r.rnd() < 0.5 ? 'R' + r.int(0, 9) : undefined }; }
        if (t < 8) return { type: 'ellipse', cx: r.rnd() * (w + 4) - 2, cy: r.rnd() * (h + 4) - 2, rx: r.rnd() * 7 - 0.5, ry: r.rnd() * 6 - 0.5, name: r.rnd() < 0.3 ? '' : undefined };
        return r.pick([{ type: 'poly' }, { type: 'rect' }, { type: 'ellipse', cx: 1, cy: 1, rx: 0, ry: 2 }]);
      };
      const rois = Array.from({ length: r.int(0, 4) }, mk);
      const ww = i % 23 === 0 ? 0 : w;
      roi.push({ raw, w: ww, h, rois, expected: run(() => IC.roiStats(raw, ww, h, rois)) });
    }
    write('tests/fixtures/parity-images-imagecal.json', { calibration: cases, known, bars, zproject: zp, roi });
  }

  /* ======================= cellstats ======================= */
  {
    const r = makeRng(0xce11);
    const out = {};
    out.chambers = plain(CS.chambers); out.conventions = plain(CS.CONVENTIONS); out.methods = plain(CS.METHODS); out.countable = plain(CS.COUNTABLE_RANGE);
    out.chamberById = ['neubauer', 'neubauer-s', 'fuchs', 'custom', 'nope', ''].map(id => ({ id, expected: plain(CS.chamber(id)) }));
    out.volumes = [[1, 0.1], [0.25, 0.1], [1, 0.2], [0.3, 0.17]].map(([s, d]) => ({ s, d, expected: CS.squareVolumeUl(s, d) }));
    out.lowCountHalfWidth = CS.LOW_COUNT_HALF_WIDTH;
    out.special = [];
    for (const a of [0.1, 0.5, 1, 1.5, 2, 5, 10, 33.5, 100, 400]) for (const x of [-1, 0, 0.01, 0.5, 1, 2, 5, 9.99, 10, 30, 100, 350, 1000]) out.special.push({ a, x, p: CS._gammaP(a, x), q: CS._gammaQ(a, x), lg: CS.lnGamma(a), cdf: CS.poissonCdf(Math.round(a), x), up: CS.poissonUpper(Math.round(a), x), chi: CS.chi2Upper(x, Math.max(1, Math.round(a))) });
    out.special.push({ a: 0.3, x: 1, p: CS._gammaP(0.3, 1), q: CS._gammaQ(0.3, 1), lg: CS.lnGamma(0.3), cdf: CS.poissonCdf(-1, 1), up: CS.poissonUpper(0, 1), chi: CS.chi2Upper(0, 4) });
    out.normalQuantile = [0.5, 0.9, 0.95, 0.975, 0.99, 0.999, 0.025, 0.001, 0.2].map(p => ({ p, expected: CS.normalQuantile(p) }));
    out.poisson = [];
    for (const k of [0, 1, 2, 3, 5, 9, 10, 20, 47, 100, 250, 1000, 5000, 20000]) for (const level of [undefined, 0.5, 0.8, 0.9, 0.99, 0.999, 0.6827]) out.poisson.push({ k, level, expected: run(() => CS.poissonInterval(k, level)) });
    for (const [k, level] of [[-1], [1.5], [3, 0], [3, 1], [3, 2], [3, -0.5]]) out.poisson.push({ k, level, expected: run(() => CS.poissonInterval(k, level)) });
    const field = () => { const t = r.int(0, 12); return t === 0 ? undefined : t === 1 ? null : t === 2 ? '' : t === 3 ? String(r.int(0, 30)) : t === 4 ? 'abc' : t === 5 ? -1 : t === 6 ? 0 : t === 7 ? 1.5 : r.int(0, 3000); };
    out.concentration = [];
    const addC = inp => out.concentration.push({ inp: plain(inp), nul: inp === null, expected: run(() => CS.concentration(inp)) });
    for (let i = 0; i < 240; i++) {
      const good = i % 3 !== 0, ch = r.pick(['neubauer', 'neubauer-s', 'fuchs', 'custom', 'nope', undefined, '']);
      const inp = good ? { count: r.pick([0, 1, 4, 9, 20, 99, 100, 400, r.int(0, 5000)]), squares: r.pick([1, 2, 4, 5, 16, 0.5, 3]), dilution: r.pick([1, 2, 5, 10, 1.5, 100]), chamber: ch } : { count: field(), squares: field(), dilution: field(), chamber: ch };
      if (r.rnd() < 0.3) inp.depthMm = r.pick([0.1, 0.2, 0, -1, '', null, '0.1', 'x']);
      if (r.rnd() < 0.3) inp.sideMm = r.pick([1, 0.25, 0, -1, '', null, '0.5', 'x']);
      if (ch === 'custom' && r.rnd() < 0.6) { inp.depthMm = 0.1; inp.sideMm = r.pick([1, 0.2, 0.05]); }
      if (r.rnd() < 0.2) inp.level = r.pick([0.9, 0.99, 0.5, 0, 1.2, 0.95]);
      addC(inp);
    }
    addC(null); addC({});
    out.dispersion = [];
    for (let i = 0; i < 80; i++) {
      const n = r.int(0, 10), counts = Array.from({ length: n }, () => r.rnd() < 0.08 ? r.pick([-1, null, 1e999]) : r.pick([0, 1, 5, 10, 15, 20, r.int(0, 100), r.int(30, 50)]));
      const o = r.rnd() < 0.3 ? { alpha: r.pick([0.1, 0.01, 0.5]) } : undefined;
      out.dispersion.push({ counts: plain(counts), o, expected: run(() => CS.dispersion(counts, o)) });
    }
    for (const [c, o] of [[[5, 10, 15]], [[0, 10, 20]], [[10, 10, 10]], [[7]], [[0, 0, 0]], [[5, 10, 15], { alpha: 0.1 }], [[40, 41, 39, 42, 38, 40]], [[1e-7, 2e-7]], [[100000, 100100]]]) out.dispersion.push({ counts: c, o, expected: run(() => CS.dispersion(c, o)) });
    out.aggregate = [];
    for (let i = 0; i < 70; i++) {
      const items = Array.from({ length: r.int(0, 6) }, (_, k) => { const t = r.int(0, 9); return t === 0 ? null : t === 1 ? { name: 'p' + k } : t === 2 ? { name: 'p' + k, count: 'x' } : t === 3 ? { count: r.int(0, 50), stale: true } : t === 4 ? { name: '', count: -2 } : t === 5 ? { name: 'n' + k, count: null } : { name: 'p' + k, count: r.pick([0, 3, 12, 18, 24, r.int(0, 200)]), stale: r.rnd() < 0.3 }; });
      const agg = CS.aggregate(items), inp = r.rnd() < 0.8 ? { squares: r.pick([1, 4, 16, '2', 0, undefined]), dilution: r.pick([1, 2, 10]), chamber: r.pick(['neubauer', 'fuchs', 'neubauer-s']) } : undefined;
      out.aggregate.push({ items: plain(items), expected: plain(agg), inp, mean: run(() => CS.concentrationOfMean(agg, inp)) });
    }
    out.aggregate.push({ items: undefined, expected: plain(CS.aggregate(undefined)), inp: undefined, mean: run(() => CS.concentrationOfMean(CS.aggregate(undefined), undefined)) });
    { const items = [{ name: 'a', count: 2.5 }, { name: 'b', count: 2.5 }], agg = CS.aggregate(items); out.aggregate.push({ items, expected: plain(agg), inp: { squares: 1, dilution: 1, chamber: 'neubauer' }, mean: run(() => CS.concentrationOfMean(agg, { squares: 1, dilution: 1, chamber: 'neubauer' })) }); }
    out.wilson = [];
    for (const [k, n, level] of [[0, 1], [1, 1], [0, 10], [5, 10], [10, 10], [37, 100], [99, 100], [1, 1000], [250, 1000, 0.99], [3, 10, 0.5], [3, 10, 0.999], [-1, 5], [6, 5], [1.5, 5], [2, 0], [4, 8, 0.9]]) out.wilson.push({ k, n, level, expected: run(() => CS.wilson(k, n, level)) });
    out.viability = [];
    for (let i = 0; i < 90; i++) {
      const inp = { live: r.pick([0, 3, 10, 80, 250, '12', 'x', -1, 1.5, undefined, null]), dead: r.pick([0, 1, 5, 20, '3', undefined, null, -2]) };
      if (r.rnd() < 0.6) Object.assign(inp, { chamber: r.pick(['neubauer', 'neubauer-s', 'fuchs', 'custom', 'nope', '']), squares: r.pick([1, 4, 0, undefined]), dilution: r.pick([1, 2, 0.5, undefined]) });
      if (r.rnd() < 0.2) inp.level = r.pick([0.9, 0.99, 1.5]);
      if (r.rnd() < 0.1) { inp.depthMm = 0.1; inp.sideMm = 0.5; }
      out.viability.push({ inp: plain(inp), expected: run(() => CS.viability(inp)) });
    }
    out.cfu = [];
    for (let i = 0; i < 70; i++) {
      const colonies = r.rnd() < 0.1 ? r.pick([[], 'x', undefined, [1.5], [-1], ['a']]) : Array.from({ length: r.int(1, 5) }, () => r.pick([0, 12, 30, 45, 120, 300, 301, 29, r.int(0, 500), '40']));
      const inp = { colonies, volumePlatedMl: r.pick([0.1, 1, 0.05, 0, -1, '0.1', undefined]), dilutionFactor: r.pick([1, 10, 1e4, 1e6, 0.5, undefined, '100']) };
      if (r.rnd() < 0.2) inp.range = { lo: r.pick([15, 25, 30]), hi: r.pick([250, 300]) };
      if (r.rnd() < 0.15) inp.level = r.pick([0.9, 0.99, 2]);
      out.cfu.push({ inp: plain(inp), expected: run(() => CS.cfu(inp)) });
    }
    out.cfu.push({ inp: {}, expected: run(() => CS.cfu({})) }, { inp: null, expected: run(() => CS.cfu(undefined)) });
    out.confluence = [[50, 100], [0, 10], [10, 10], [11, 10], [-1, 10], [5, 0], ['7', '70'], [undefined, 5], [5, undefined], [1, 3], [null, 5]].map(([c, t]) => ({ c, t, expected: run(() => CS.confluence({ coveredPixels: c, totalPixels: t })) }));
    out.sizes = [];
    for (let i = 0; i < 30; i++) {
      const d = Array.from({ length: r.pick([0, 1, 2, 3, 7, 20]) }, () => r.rnd() < 0.1 ? r.pick([0, -3, null, 1e999]) : +(r.rnd() * r.pick([5, 40, 120]) + 0.1).toFixed(r.int(0, 4)));
      const o = r.rnd() < 0.7 ? { umPerPixel: r.pick([0.5, 1.3, 0.25, 0, -1, undefined]), binWidth: r.pick([undefined, 2, 10, 0.5, 0, -1, 7.5]) } : undefined;
      out.sizes.push({ d: plain(d), o, expected: run(() => CS.sizeDistribution(d, o)) });
    }
    for (const d of [[3, 3, 3], [1e-5, 2e-5], [1000, 20000]]) out.sizes.push({ d, o: undefined, expected: run(() => CS.sizeDistribution(d)) });
    out.format = [];
    const fm = x => ({ x, exp2: x.toExponential(2), prec2: x.toPrecision(2), fix2: x.toFixed(2), str: String(x), prec1: x.toPrecision(1), exp0: x.toExponential(0), fix0: x.toFixed(0), fix1: x.toFixed(1), round: Math.round(x) });
    for (let i = 0; i < 120; i++) out.format.push(fm(r.rnd() < 0.5 ? Math.pow(10, r.rnd() * 20 - 8) * r.rnd() : r.int(0, 100000) / r.pick([1, 4, 8, 100, 1000])));
    for (const x of [0, 0.5, 1.5, 2.5, -0.5, -2.5, 0.125, 1.125, 1e21, 1e-7, 123456789012345680000, 0.000001, 1e-6 * 1.5, 1.7976931348623157e308, 0.1 + 0.2, 100, 1e5, 25, 0.05, 9.995, 99.5, 0.996, 0.49999999999999994, 4503599627370497.5]) out.format.push(fm(x));
    out.numbers = ['', ' ', '12', ' 12 ', '1e3', '0x1f', '0b11', '0o7', '-5', '+5', '.5', '5.', 'abc', '1_0', 'Infinity', '-Infinity', 'inf', 'nan', '1e', '0x', '12px', '  7 ﻿', '1 2', '5\u00856'].map(s => ({ s, expected: Number(s) }));
    write('tests/fixtures/parity-images-cellstats.json', plain(out));
  }

  /* ======================= pictures ======================= */
  const rngSeed = seed => { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; };
  const clamp = v => Math.max(0, Math.min(255, v));
  const picture = (w, h, fill) => { const data = new Uint8ClampedArray(w * h * 4); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const c = fill(x, y), o = (y * w + x) * 4; data[o] = c[0]; data[o + 1] = c[1]; data[o + 2] = c[2]; data[o + 3] = 255; } return { width: w, height: h, data }; };
  const centres = (n, w, h, gap, margin, seed) => { const rr = rngSeed(seed), out = []; let tries = 0; while (out.length < n && tries++ < 20000) { const x = margin + rr() * (w - 2 * margin), y = margin + rr() * (h - 2 * margin); if (out.every(c => Math.hypot(c[0] - x, c[1] - y) >= gap)) out.push([x, y]); } return out; };
  const noise = rr => (rr() - 0.5) * 2;
  // pack a picture compactly: one byte per pixel when it is grey, otherwise RGB (alpha is always 255)
  const pack = img => {
    const n = img.width * img.height, d = img.data; let grey = true;
    for (let i = 0; i < n && grey; i++) if (d[4 * i] !== d[4 * i + 1] || d[4 * i] !== d[4 * i + 2]) grey = false;
    const ch = grey ? 1 : 3, bytes = new Uint8Array(n * ch);
    for (let i = 0; i < n; i++) { if (grey) bytes[i] = d[4 * i]; else { bytes[3 * i] = d[4 * i]; bytes[3 * i + 1] = d[4 * i + 1]; bytes[3 * i + 2] = d[4 * i + 2]; } }
    return { w: img.width, h: img.height, ch, b64: b64(bytes) };
  };

  /* ======================= cellcount ======================= */
  {
    const r = makeRng(0xce11c0);
    const imgs = {}, cases = [];
    const put = (id, img) => { imgs[id] = pack(img); };
    const W = 96, H = 72;
    // bright cells on a dark, uneven field (blue channel)
    { const cs = centres(7, W, H, 22, 12, 1), rr = rngSeed(2); put('blue', picture(W, H, (x, y) => { let v = 20 + 25 * (x / W) + noise(rr) * 6; for (const [cx, cy] of cs) { const d = Math.hypot(x - cx, y - cy); if (d < 8) v += 180 * Math.exp(-(d * d) / 80) + 30; } return [3, 5, clamp(v)]; })); }
    // touching pairs, grey, and single cells
    { const pairs = centres(3, W, H, 40, 16, 3).map(([x, y]) => [[x - 5, y], [x + 5, y]]), singles = centres(4, W, H, 30, 12, 4).filter(s => pairs.every(p => Math.hypot(s[0] - p[0][0] - 5, s[1] - p[0][1]) > 24)); put('pairs', picture(W, H, (x, y) => { let v = 15; for (const p of pairs) for (const [cx, cy] of p) if (Math.hypot(x - cx, y - cy) < 7) v = 210; for (const [cx, cy] of singles) if (Math.hypot(x - cx, y - cy) < 7) v = 200; return [v, v, v]; })); }
    // dark cells on a bright field with a gradient
    { const cs = centres(8, W, H, 20, 10, 5), rr = rngSeed(6); put('dark', picture(W, H, (x, y) => { let v = 200 - 40 * (y / H) + noise(rr) * 5; for (const [cx, cy] of cs) if (Math.hypot(x - cx, y - cy) < 6) v -= 110; v = clamp(v); return [v, v, v]; })); }
    // green cells, grey debris, a coloured background
    { const cs = centres(6, W, H, 24, 14, 7), junk = centres(6, W, H, 20, 8, 8), rr = rngSeed(9); put('green', picture(W, H, (x, y) => { let c = [190 + noise(rr) * 4 - 25 * (x / W), 185 + noise(rr) * 4, 170 + noise(rr) * 4]; for (const [cx, cy] of junk) if (Math.hypot(x - cx, y - cy) < 4 && !cs.some(([a, b]) => Math.hypot(a - cx, b - cy) < 22)) c = [90, 90, 90]; for (const [cx, cy] of cs) if (Math.hypot(x - cx, y - cy) < 7) c = [70, 160, 60]; return c; })); }
    // clear cells: a dark rim, a bright halo, a clear middle
    { const cs = centres(6, W, H, 26, 14, 10), rr = rngSeed(11); put('clear', picture(W, H, (x, y) => { let v = 150 + noise(rr) * 3; for (const [cx, cy] of cs) { const d = Math.hypot(x - cx, y - cy); if (d < 9) v = d > 7 ? 70 : 160; else if (d < 11) v = 185; } return [v, v, v]; })); }
    // live and dead
    { const live = centres(7, W, H, 24, 12, 12), dead = centres(3, W, H, 24, 12, 13).filter(d => live.every(l => Math.hypot(l[0] - d[0], l[1] - d[1]) > 24)); put('livedead', picture(W, H, (x, y) => { const c = [8, 10, 8]; for (const [cx, cy] of live) if (Math.hypot(x - cx, y - cy) < 6) c[1] = 220; for (const [cx, cy] of dead) if (Math.hypot(x - cx, y - cy) < 6) c[0] = 220; return c; })); }
    // a dim haze over blue cells (for levels)
    { const cs = centres(8, W, H, 22, 12, 14), rr = rngSeed(15); put('haze', picture(W, H, (x, y) => { let v = 70 + noise(rr) * 3; for (const [cx, cy] of cs) { const d = Math.hypot(x - cx, y - cy); if (d < 8) v += 40 * Math.exp(-(d * d) / 40); } return [0, 0, v]; })); }
    // a picture down an eyepiece: a dark ring round the lit field, a purple patch, green cells inside
    { const Wd = 100, Hd = 100, cx = 50, cy = 50, R = 42, rr = rngSeed(16), cs = centres(7, Wd, Hd, 20, 8, 17).filter(([x, y]) => Math.hypot(x - cx, y - cy) < R - 14); put('eyepiece', picture(Wd, Hd, (x, y) => { const d = Math.hypot(x - cx, y - cy), k = Math.max(0, Math.min(1, (d - (R - 3)) / 6)); let c = [205 + noise(rr) * 3, 198 + noise(rr) * 3, 160 + noise(rr) * 3]; if (x < 30) c = [c[0] - 60, c[1] - 110, c[2] - 20]; for (const [px, py] of cs) if (Math.hypot(x - px, y - py) < 6) c = [175, 205, 70]; return [c[0] * (1 - k) + 30 * k, c[1] * (1 - k) + 25 * k, c[2] * (1 - k) + 45 * k]; })); }
    // green cells plus faint colourless round ones
    { const green = centres(7, W, H, 24, 12, 21), pale = centres(5, W, H, 24, 12, 22).filter(p => green.every(g => Math.hypot(g[0] - p[0], g[1] - p[1]) > 26)), rr = rngSeed(23); put('pale', picture(W, H, (x, y) => { let c = [205 + noise(rr) * 2, 198 + noise(rr) * 2, 165 + noise(rr) * 2]; for (const [px, py] of green) if (Math.hypot(x - px, y - py) < 6) c = [170, 205, 70]; for (const [px, py] of pale) if (Math.hypot(x - px, y - py) < 6) c = [170, 163, 132]; return c; })); }
    // chamber photographs: dark-rimmed discs, bright grid lines, an uneven field, debris
    const chamber = (Wc, Hc, cells, opt) => { const o = Object.assign({ grid: 60, debris: [], seed: 31, rim: 55, inside: 18 }, opt || {}), rr = rngSeed(o.seed); return picture(Wc, Hc, (x, y) => { let v = 182 - 26 * (x / Wc) - 16 * (y / Hc) + noise(rr) * 2.5; if (o.grid && (Math.abs((x % o.grid) - o.grid / 2) < 1.2 || Math.abs((y % o.grid) - o.grid / 2) < 1.2)) v += 46; for (const [cx, cy, rad] of cells) { const d = Math.hypot(x - cx, y - cy); if (d > rad + 1) continue; v -= d > rad - 2.5 ? o.rim : o.inside - 10 * Math.cos(d * 0.9); } for (const [dx, dy, dr] of o.debris) if (Math.hypot(x - dx, y - dy) < dr) v -= 60; return [clamp(v), clamp(v), clamp(v + 6)]; }); };
    { const rad = 9, cs = centres(9, 200, 150, 2.3 * rad, 18, 41).map(([x, y]) => [x, y, rad]), touching = [[50, 125, rad], [50 + 1.9 * rad, 125, rad]], all = cs.filter(c => touching.every(t => Math.hypot(c[0] - t[0], c[1] - t[1]) > 4 * rad)).concat(touching); put('chamber', chamber(200, 150, all)); }
    { const rad = 9, cs = centres(8, 200, 150, 2.4 * rad, 22, 43).map(([x, y]) => [x, y, rad]), debris = centres(6, 200, 150, 20, 16, 44).filter(p => cs.every(c => Math.hypot(c[0] - p[0], c[1] - p[1]) > 2.4 * rad)).map(([x, y]) => [x, y, 3]); put('chamber-debris', chamber(200, 150, cs, { debris, grid: 50 })); }
    { const rad = 8, grid = 50, cs = centres(8, 200, 150, 2.5 * rad, 18, 45).map(([x, y]) => [Math.round(x / grid) * grid + grid / 2, y, rad]).filter((c, i, a) => a.every((o, j) => j >= i || Math.hypot(o[0] - c[0], o[1] - c[1]) > 2.5 * rad)); put('chamber-dim', chamber(200, 150, cs, { grid, rim: 30, inside: 10 })); }
    { const rad = 8, cs = centres(6, 200, 150, 2.6 * rad, 22, 46).filter(([x]) => x > 100).map(([x, y]) => [x, y, rad]); put('chamber-ruled', picture(200, 150, (x, y) => { let v = 180 - 18 * (x / 200); if (x < 100 && Math.abs((x % 14) - 7) < 1) v += 44; if (Math.abs((y % 60) - 30) < 1) v += 40; for (const [cx, cy, rr_] of cs) { const d = Math.hypot(x - cx, y - cy); if (d <= rr_ + 1) v -= d > rr_ - 2.5 ? 55 : 14; } return [clamp(v), clamp(v), clamp(v)]; })); }
    // degenerate and noise pictures
    put('flat', picture(40, 30, () => [100, 100, 100]));
    put('black', picture(24, 18, () => [0, 0, 0]));
    { const rr = rngSeed(61); put('noise', picture(64, 48, () => { const v = clamp(100 + noise(rr) * 60); return [v, v, v]; })); }
    put('tiny3', picture(3, 3, (x, y) => { const v = 40 * (x + y); return [v, v, v]; }));
    put('one', picture(1, 1, () => [200, 100, 50]));
    { const rr = rngSeed(62); put('rgbnoise', picture(48, 36, () => [clamp(rr() * 255), clamp(rr() * 255), clamp(rr() * 255)])); }

    const toImg = id => { const p = imgs[id], n = p.w * p.h, src = Buffer.from(p.b64, 'base64'), data = new Uint8ClampedArray(n * 4); for (let i = 0; i < n; i++) { if (p.ch === 1) { data[4 * i] = data[4 * i + 1] = data[4 * i + 2] = src[i]; } else { data[4 * i] = src[3 * i]; data[4 * i + 1] = src[3 * i + 1]; data[4 * i + 2] = src[3 * i + 2]; } data[4 * i + 3] = 255; } return { width: p.w, height: p.h, data }; };
    const add = (id, options) => cases.push({ img: id, options: plain(options), expected: run(() => CC.analyse(toImg(id), options)) });
    for (const m of ['fluor-blue', 'fluor-gray', 'fluor-green', 'fluor-red']) add('blue', { mode: m });
    for (const o of [{ minArea: 10 }, { minArea: 60 }, { sens: 20 }, { sens: -30 }, { bg: 0 }, { bg: 20 }, { smooth: 0 }, { smooth: 3 }, { threshold: 90 }, { threshold: 5.5 }, { shape: 'off' }, { shape: 'strict' }, { shape: 'loose' }, { shape: 'bogus' }, { maxArea: 100 }, { fill: false }, { open: 0 }, { open: 2 }, { open: 1.5 }, { split: 4 }, { maxSide: 60 }, { maxSide: 40, split: 6 }, { debug: true }, { debug: true, shape: 'off' }, { maxSide: 0 }, { bg: 30.6, smooth: 2.4, maxSide: 50 }]) add('blue', Object.assign({ mode: 'fluor-blue' }, o));
    for (const o of [{ split: 0, shape: 'off' }, { split: 0 }, { split: 3 }, { split: 6 }, { split: 6, shape: 'off' }, { split: 10 }, { split: 6, debug: true }, { split: 6, minArea: 5 }, { split: 5, maxSide: 64 }, { split: 6, shape: 'strict' }, { split: 6, shape: 'loose', maxArea: 120 }]) add('pairs', Object.assign({ mode: 'fluor-gray' }, o));
    for (const o of [{ bg: 40 }, { bg: 40, field: false }, { bg: 20, sens: 10 }, { bg: 40, shape: 'strict' }, { bg: 0 }, { bg: 40, split: 5 }, { bg: 40, minArea: 12 }, { bg: 40, debug: true }]) add('dark', Object.assign({ mode: 'dark' }, o));
    for (const o of [{ bg: 40 }, { bg: 40, pale: false }, { bg: 40, search: false }, { bg: 40, shape: 'off' }, { bg: 40, shape: 'strict' }, { bg: 20, sens: -15 }, { bg: 40, split: 5 }, { bg: 40, minArea: 8, debug: true }, { bg: 40, threshold: 25 }]) add('green', Object.assign({ mode: 'green' }, o));
    for (const o of [{ bg: 30, minArea: 60 }, { bg: 30, minArea: 20 }, { bg: 0 }, { bg: 30, minArea: 40, shape: 'strict' }, { bg: 30, minArea: 40, shape: 'loose' }, { bg: 30, minArea: 40, shape: 'off' }, { bg: 30, minArea: 40, search: false }, { bg: 30, minArea: 40, split: 5 }, { bg: 30, minArea: 40, debug: true }, { bg: 30, minArea: 40, sens: 25 }, { bg: 30, minArea: 40, field: false }, { bg: 30, minArea: 40, threshold: 40 }]) add('clear', Object.assign({ mode: 'clear' }, o));
    for (const o of [{}, { minArea: 12 }, { sens: 15 }, { shape: 'off' }, { split: 4 }, { maxSide: 64 }, { debug: true }]) add('livedead', Object.assign({ mode: 'livedead' }, o));
    for (const levels of [{ black: 65, white: 130, gamma: 1 }, { black: 65, white: 130 }, { black: 30 }, { gamma: 2 }, { gamma: 0.5, white: 200 }, { black: 0, white: 255, gamma: 1 }, {}, { black: 300, white: 10, gamma: -1 }, { white: null }, { black: '40' }]) add('haze', { mode: 'fluor-blue', minArea: 20, levels });
    add('haze', { mode: 'fluor-blue', minArea: 20 });
    for (const o of [{ minArea: 100, bg: 20, split: 5 }, { minArea: 100, bg: 20, field: false }, { minArea: 100, bg: 20, maxSide: 64 }, { minArea: 100, bg: 20, shape: 'off' }, { minArea: 100, bg: 20, debug: true }]) add('eyepiece', Object.assign({ mode: 'green' }, o));
    add('eyepiece', { mode: 'dark', bg: 20, minArea: 50 }); add('eyepiece', { mode: 'clear', bg: 15, minArea: 50 });
    for (const o of [{ bg: 40, minArea: 100, split: 5 }, { bg: 40, minArea: 100, split: 5, pale: false }, { bg: 40, minArea: 100, shape: 'off' }, { bg: 40, minArea: 100, split: 5, sens: -10 }, { bg: 40, minArea: 100, split: 5, debug: true }]) add('pale', Object.assign({ mode: 'green' }, o));
    // round cells in a chamber photograph
    const roundOpts = [{}, { size: 18 }, { shape: 'off' }, { shape: 'loose' }, { shape: 'strict' }, { lines: false }, { sens: 20 }, { sens: -20 }, { edgeStep: 6 }, { maxSide: 120 }, { minArea: 60, maxArea: 400 }, { minArea: 200 }, { maxArea: 150, minArea: 0 }, { size: 30, maxSide: 120 }];
    for (const o of roundOpts) add('chamber', Object.assign({ mode: 'round' }, o));
    for (const id of ['chamber-debris', 'chamber-dim', 'chamber-ruled']) for (const o of [{}, { size: 18 }, { shape: 'off' }, { lines: false }, { maxSide: 120 }]) add(id, Object.assign({ mode: 'round' }, o));
    // degenerate pictures, every mode
    for (const id of ['flat', 'black', 'noise', 'tiny3', 'one', 'rgbnoise']) for (const mode of ['fluor-gray', 'dark', 'green', 'clear', 'livedead', 'round', 'bogus']) add(id, { mode, minArea: 4 });
    add('noise', { mode: 'fluor-gray', minArea: 2, smooth: 0, bg: 0, shape: 'off' }); add('noise', { mode: 'dark', minArea: 2, split: 2 }); add('noise', { mode: 'clear', minArea: 3, debug: true });
    add('blue', {}); add('blue', undefined);

    // the building blocks
    const bb = {};
    const mkF = (w, h) => Array.from({ length: w * h }, () => r.rnd() < 0.15 ? 0 : +(r.rnd() * 255).toFixed(r.int(0, 3)));
    bb.boxBlur = [];
    for (const [w, h, rad] of [[7, 5, 1], [7, 5, 2], [8, 3, 9], [1, 1, 1], [20, 14, 3], [5, 12, 0], [5, 12, -2], [30, 2, 4], [2, 30, 1]]) { const src = mkF(w, h); bb.boxBlur.push({ w, h, r: rad, src, expected: plain(CC.boxBlur(Float32Array.from(src), w, h, rad)) }); }
    const mkM = (w, h, p) => Array.from({ length: w * h }, () => r.rnd() < p ? 1 : 0);
    bb.masks = [];
    const maskCase = (w, h, mask) => { const m = Uint8Array.from(mask), cc = CC.components(m, w, h); bb.masks.push({ w, h, mask, fill: plain(CC.fillHoles(m, w, h)), dist: plain(CC.distance(m, w, h)), comps: plain({ labels: cc.labels, list: cc.list }) }); };
    for (let i = 0; i < 14; i++) { const w = r.int(2, 26), h = r.int(2, 22); maskCase(w, h, mkM(w, h, r.pick([0.2, 0.5, 0.7, 0.9]))); }
    for (const [w, h] of [[1, 1], [1, 5], [5, 1]]) maskCase(w, h, mkM(w, h, 0.7));
    bb.otsu = [];
    for (let i = 0; i < 20; i++) { const n = r.pick([0, 1, 2, 10, 200, 1000]), a = Array.from({ length: n }, () => r.rnd() < 0.5 ? r.int(0, 80) : r.int(150, 255)); bb.otsu.push({ a, expected: CC.otsu(Uint8Array.from(a)) }); }
    bb.otsu.push({ a: [7, 7, 7], expected: CC.otsu(Uint8Array.from([7, 7, 7])) });
    bb.lut = [];
    for (const l of [undefined, null, {}, { black: 10 }, { black: 10, white: 200, gamma: 2 }, { gamma: 0.3 }, { black: 254, white: 255 }, { black: -5, white: 300, gamma: 1 }, { white: 100 }, { gamma: 1 }, { black: 'x', gamma: 'y' }, { black: 50.5, white: 60.2, gamma: 1.7 }]) { const lut = CC.levelsLut(l), data = Uint8ClampedArray.from({ length: 24 }, (_, i) => (i * 37) & 255); bb.lut.push({ l: plain(l), lut: lut ? plain(lut) : null, data: Array.from(data), applied: lut ? plain(CC.applyLut(data, lut)) : null }); }
    bb.round = [];
    for (const id of ['chamber', 'chamber-debris', 'chamber-ruled']) {
      const im = toImg(id), n = im.width * im.height, lum = new Float32Array(n); for (let i = 0; i < n; i++) lum[i] = 0.299 * im.data[4 * i] + 0.587 * im.data[4 * i + 1] + 0.114 * im.data[4 * i + 2];
      for (const o of [{ rmin: 3, rmax: 40 }, { rmin: 5, rmax: 14, r: 9 }, { rmin: 3, rmax: 20, shape: 'off', lines: false }, { rmin: 6, rmax: 30, shape: 'strict', sens: 10, edgeStep: 4 }]) bb.round.push({ img: id, o, expected: plain(CC.findRound(lum, im.width, im.height, o)) });
    }
    write('tests/fixtures/parity-images-cellcount.json', { images: imgs, cases, blocks: bb });
  }

  /* ======================= gel-image ======================= */
  {
    const r = makeRng(0x9e1);
    // a synthetic gel: N lanes, a row of wells, bands at known rows, optionally tilted and/or inverted, with optional dust, haze and a black frame
    function gel({ N = 12, w = 160, h = 112, pitch = 12, x0 = 10, bands = null, tilt = 0, invert = false, seed = 5, wells = true, dust = 0, haze = 0, frame = 0, wellY = [0.057, 0.086] } = {}) {
      let sd = seed; const rnd = () => { sd = (sd * 1664525 + 1013904223) >>> 0; return sd / 4294967296; };
      const f = new Float32Array(w * h).fill(0.08), S = h / 420;
      const ladder = [90, 130, 170, 215, 260, 300].map(v => v * S);
      for (let l = 0; l < N; l++) {
        const cx = x0 + l * pitch, lw = pitch * 0.62, mine = bands ? bands[l] : (l === 0 ? ladder : (l % 3 === 0 ? [] : [(140 + (l % 4) * 30) * S, 250 * S]));
        for (let y = 0; y < h; y++) for (let x = Math.floor(cx - lw / 2 - 4); x <= Math.ceil(cx + lw / 2 + 4); x++) {
          const xs = x - (y - h / 2) * Math.tan(tilt * Math.PI / 180) * -1, e = 1 / (1 + Math.exp((Math.abs(xs - cx) - lw / 2) / 1.0)); let v = 0;
          if (wells && y > wellY[0] * h && y < wellY[1] * h) v += 0.5 * e;
          for (const by of mine) { const dy = y - by; v += 0.55 * e * Math.exp(-dy * dy / 8); }
          if (x >= 0 && x < w) f[y * w + x] += v;
        }
      }
      for (let k = 0; k < dust; k++) { const x = Math.floor(rnd() * w), y = Math.floor(rnd() * h); f[y * w + x] += 0.6; if (x + 1 < w) f[y * w + x + 1] += 0.3; }
      const g = new Uint16Array(w * h);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const i = y * w + x; let v = f[i] + haze * (0.5 + 0.5 * Math.sin(x / 31) * Math.cos(y / 23)) + (rnd() - 0.5) * 0.03;
        if (frame && (x < frame || y < frame || x >= w - frame || y >= h - frame)) v = 0.0;
        v = Math.min(1, Math.max(0, v)); if (invert) v = 1 - v; g[i] = Math.round(v * 65535);
      }
      return { g, w, h };
    }
    const gels = {}, all = {};
    const put = (id, s) => { gels[id] = { w: s.w, h: s.h, b64: b64(s.g) }; all[id] = s; return s; };
    put('std', gel());
    put('inverted', gel({ invert: true, seed: 6, w: 140, h: 100, pitch: 11, x0: 8 }));
    put('tilt', gel({ tilt: 3, seed: 7, N: 8, pitch: 14, x0: 16, w: 140, h: 100 }));
    put('dust-haze', gel({ dust: 40, haze: 0.08, seed: 8, N: 9, w: 120, h: 90, pitch: 12, x0: 10 }));
    put('frame', gel({ frame: 6, seed: 9, N: 6, pitch: 16, x0: 22, w: 120, h: 84 }));
    put('nowells', gel({ wells: false, seed: 10, N: 7, w: 120, h: 90, pitch: 15, x0: 16, bands: Array.from({ length: 7 }, (_, l) => l % 4 === 3 ? [] : [40 + l * 3, 80, 110 + (l % 3) * 9]) }));
    put('small', gel({ N: 6, w: 100, h: 70, pitch: 14, x0: 12, seed: 11 }));
    put('two', gel({ N: 2, w: 80, h: 70, pitch: 30, x0: 20, seed: 12 }));
    put('one', gel({ N: 1, w: 60, h: 70, pitch: 30, x0: 30, seed: 13 }));
    put('flat', { w: 90, h: 60, g: new Uint16Array(90 * 60).fill(30000) });
    put('noise', { w: 90, h: 60, g: Uint16Array.from({ length: 90 * 60 }, () => Math.floor(r.rnd() * 65535)) });
    put('narrow', { w: 15, h: 40, g: Uint16Array.from({ length: 15 * 40 }, (_, i) => 20000 + (i % 15) * 1000) });
    put('stripes', { w: 120, h: 60, g: Uint16Array.from({ length: 120 * 60 }, (_, i) => 5000 + (Math.floor((i % 120) / 10) % 2) * 40000 + Math.floor(r.rnd() * 500)) });
    put('tiny', { w: 12, h: 10, g: Uint16Array.from({ length: 120 }, () => Math.floor(r.rnd() * 65535)) });
    const G = id => all[id];
    const out = { gels, ladders: plain(GI.PROTEIN_LADDERS) };

    // 1-D helpers
    const sig = (n, kind) => Array.from({ length: n }, (_, i) => kind === 'peaks' ? 0.2 + 0.7 * Math.exp(-Math.pow((i % 17) - 8, 2) / 6) + 0.05 * r.rnd() : kind === 'ints' ? r.int(0, 9) : r.rnd() * 3 - 1);
    out.oned = [];
    for (let i = 0; i < 30; i++) {
      const n = r.pick([0, 1, 2, 3, 5, 12, 40, 97]), a = sig(n, r.pick(['peaks', 'ints', 'rand'])), sigma = r.pick([0, 0.39, 0.4, 1, 2.5, 6, 17.3]), R = r.pick([1, 2, 4, 7.4, 12]);
      const A = Float32Array.from(a);
      out.oned.push({ a, sigma, R, gauss: plain(GI.gauss(A, sigma)), minF: plain(GI.minF(A, Math.round(R))), maxF: plain(GI.maxF(A, Math.round(R))), baseline: plain(GI.baseline(A, R)), median: GI.median(a), pct: [0, 0.3, 0.995, 1].map(q => GI.percentile(a, q)), localMax: [[0, n], [-3, 4], [n - 2, n + 5], [5, 2]].map(([f, t]) => plain(GI.localMax(A, f, t))), autocorr: run(() => GI.autocorrPitch(A)), period: [3, 8, 17.5].map(p0 => run(() => GI.periodScore(A, p0))), runBox: run(() => GI.runBox(A, 0.35)), peaks: plain(GI.peaks(A)) });
    }
    out.comb = [];
    for (let i = 0; i < 16; i++) {
      const n = r.pick([60, 120, 300, 1300]), N = r.pick([2, 3, 5, 8]), pitch = n / (N + 1), sm = Array.from({ length: n }, (_, x) => { let v = 0.05 * r.rnd(); for (let k = 0; k < N; k++) v += Math.exp(-Math.pow(x - (pitch * 0.6 + k * pitch), 2) / (2 * Math.pow(pitch * 0.12, 2))); return v; });
      const A = Float32Array.from(sm), mb = r.pick([undefined, 0, 400, 1500]);
      out.comb.push({ sm, N, pMin: pitch * 0.5, pMax: pitch * 1.5, maxBins: mb === undefined ? null : mb, expected: plain(GI.combFit(A, N, pitch * 0.5, pitch * 1.5, mb)) });
    }

    // image statistics, polarity
    out.stats = [];
    for (const id of Object.keys(all)) { const s = G(id); out.stats.push({ id, hist: (h => ({ ...plain(h), hist: Array.from(h.hist).map((c, i) => c ? [i, c] : null).filter(Boolean) }))(GI.histStats(s.g, s.w, s.h)), pol: GI.histogramPolarity(s.g, s.w, s.h), evidence: run(() => GI.polarityEvidence(s.g, s.w, s.h)), auto: run(() => GI.autoPolarity(s.g, s.w, s.h)) }); }

    // detection
    out.detect = [];
    const dets = (id, N, pol) => { const s = G(id); return { id, N, pol, robust: run(() => GI.detectLanesRobust(s.g, s.w, s.h, pol, N)), v2: run(() => GI.detectLanesV2(s.g, s.w, s.h, pol, N)), legacy: run(() => GI.detectLanesLegacy(s.g, s.w, s.h, pol, N)), plain: run(() => GI.detectLanes(s.g, s.w, s.h, pol, N)) }; };
    for (const [id, N, pol] of [['std', 0, 'auto'], ['std', 12, 'auto'], ['std', 8, 'bright'], ['std', 1, 'auto'], ['std', 0, 'dark'], ['inverted', 0, 'auto'], ['inverted', 12, 'dark'], ['inverted', 0, 'bright'], ['tilt', 0, 'auto'], ['tilt', 10, 'auto'], ['dust-haze', 0, 'auto'], ['dust-haze', 12, 'bright'], ['frame', 0, 'auto'], ['frame', 8, 'bright'], ['nowells', 0, 'auto'], ['nowells', 9, 'bright'], ['small', 0, 'auto'], ['small', 6, 'auto'], ['two', 0, 'auto'], ['two', 2, 'auto'], ['one', 0, 'auto'], ['one', 1, 'auto'], ['flat', 0, 'auto'], ['flat', 3, 'bright'], ['noise', 0, 'auto'], ['noise', 4, 'auto'], ['narrow', 0, 'auto'], ['narrow', 2, 'bright'], ['stripes', 0, 'auto'], ['stripes', 6, 'bright'], ['tiny', 0, 'auto'], ['tiny', 2, 'dark']]) out.detect.push(dets(id, N, pol));
    out.detectOpts = [];
    for (const id of ['std', 'tilt', 'small']) { const s = G(id), rows = [Math.round(s.h * 0.1), Math.round(s.h * 0.9)], weights = Float32Array.from({ length: s.h }, (_, y) => y < s.h * 0.2 ? 0 : 0.5 + (y % 7) * 0.1); out.detectOpts.push({ id, rows, weights: Array.from(weights), rowsOnly: run(() => GI.detectLanes(s.g, s.w, s.h, 'bright', 0, { rows })), weightsOnly: run(() => GI.detectLanes(s.g, s.w, s.h, 'bright', 5, { weights })), both: run(() => GI.detectLanes(s.g, s.w, s.h, 'bright', 0, { rows, weights })), none: run(() => GI.detectLanes(s.g, s.w, s.h, 'bright', 0, {})) }); }

    // features and the pieces under them
    out.features = [];
    for (const id of ['two', 'tiny', 'std']) {
      const s = G(id), F = GI.features(s.g, s.w, s.h, 'bright'), big = F.T.length > 6000;
      const rec = { id, W: F.W, H: F.H, f: F.f, T: big ? null : plain(F.T), a: big ? null : plain(F.a), sumT: Array.from(F.T).reduce((a, b) => a + b, 0), sumA: Array.from(F.a).reduce((a, b) => a + b, 0), samples: [] };
      for (let k = 0; k < 120; k++) { const i = Math.floor(k * F.T.length / 120); rec.samples.push([i, F.T[i], F.a[i]]); }
      const cs = GI.colSum(F.T, F.W, F.H, 0, F.H); rec.colSum = plain(cs); rec.colSums = [[0, 5], [3.7, 9.9], [-4, 1e6], [10, 2]].map(([a, b]) => ({ a, b, v: plain(GI.colSum(F.T, F.W, F.H, a, b)) }));
      rec.skew = [[0, F.H], [2, F.H - 2], [0, 10], [5, 1e6]].map(([a, b]) => ({ a, b, v: GI.estimateSkew(F, a, b) }));
      rec.period = run(() => GI.periodScore(cs, Math.max(3, F.W / 8)));
      out.features.push(rec);
    }
    // direct filters, boxDown, lowpass, opening
    out.filters = [];
    for (let i = 0; i < 7; i++) {
      const w = r.int(1, 20), h = r.int(1, 16), a = Array.from({ length: w * h }, () => +r.rnd().toFixed(r.int(1, 6))), A = Float32Array.from(a), k = r.pick([1, 3, 5, 9]);
      const g = Uint16Array.from({ length: w * h }, () => r.int(0, 65535)), f = r.pick([1, 2, 3, 4]), sigma = r.pick([5, 20, 31, 64]);
      out.filters.push({ w, h, a, g: Array.from(g), k, f, sigma, filt: [true, false].map(m => plain(GI.filt(A, w, h, k, m))), filt1: [[true, true], [true, false], [false, true], [false, false]].map(([m, v]) => plain(GI.filt1(A, w, h, k, m, v))), opening: plain(GI.opening(A, w, h, k)), boxDown: ['bright', 'dark'].map(p => plain(GI.boxDown(g, w, h, f, p))), lowpass: plain(GI.lowpass(A, w, h, sigma)) });
    }
    out.prepare = [];
    for (const [id, pol] of [['std', 'bright'], ['inverted', 'dark'], ['frame', 'bright'], ['dust-haze', 'bright'], ['small', 'bright'], ['flat', 'bright'], ['noise', 'bright'], ['narrow', 'bright'], ['tiny', 'dark']]) {
      const s = G(id), p = run(() => GI.prepare(s.g, s.w, s.h, pol));
      if (p.ok) { const t = p.ok.t; p.ok.sum = t.reduce((a, b) => a + b, 0); p.ok.samples = []; for (let k = 0; k < 100; k++) { const i = Math.floor(k * t.length / 100); p.ok.samples.push([i, t[i]]); } if (t.length > 6000) p.ok.t = null; }
      out.prepare.push({ id, pol, expected: p });
    }

    // bands: lane profiles from the detected lanes, then bands by both methods
    out.bands = [];
    for (const id of ['std', 'inverted', 'tilt', 'dust-haze', 'nowells', 'small']) {
      const s = G(id), pol = id === 'inverted' ? 'dark' : 'bright', det = GI.detectLanesRobust(s.g, s.w, s.h, pol, 0), F = GI.features(s.g, s.w, s.h, pol);
      for (const [pi_, [pct, doBase, sens]] of [[0.08, true, 50], [0.05, false, 20], [0.12, true, 90]].entries()) {
        const lanes = det.lanes.map(l => ({ x: l.x, w: l.w, y0: det.y0, y1: det.y1 }));
        const profs = lanes.map(l => GI.prepProfile(GI.laneProfile(s.g, s.w, s.h, pol, l), pct, doBase));
        out.bands.push({ id, pol, pct, doBase, sens, lanes, raw0: pi_ ? null : plain(GI.laneProfile(s.g, s.w, s.h, pol, lanes[0])), profs: pi_ ? plain(profs.map(p => ({ y0: p.y0, n: p.n }))) : plain(profs), bandsT: run(() => GI.findBandsT(profs, sens, F)), bands: run(() => GI.findBands(profs, sens)), bandsCtx: run(() => GI.findBands(profs, sens, { F })), stats: profs.slice(0, 2).map(p => [[p.y0, p.y0 + 10], [p.y0 - 5, p.y0 + p.n + 9], [p.y0 + 3.4, p.y0 + 3.6]].map(([a, b]) => ({ a, b, v: plain(GI.bandStats(p, a, b)) }))), thin: profs.slice(0, 3).map(p => [[p.y0, p.y0 + 8], [p.y0 + p.n / 2, p.y0 + p.n / 2 + 4]].map(([a, b]) => GI.thinFeatureAt(F, p, a, b))) });
      }
    }
    out.laneProfileEdge = [];
    for (const [id, lane] of [['std', { x: -5, w: 12, y0: -3, y1: 20 }], ['std', { x: 190, w: 30, y0: 120, y1: 400 }], ['small', { x: 10.4, w: 13.5, y0: 5.5, y1: 5.6 }], ['small', { x: 0, w: 1, y0: 0, y1: 1 }]]) { const s = G(id); out.laneProfileEdge.push({ id, lane, expected: run(() => GI.prepProfile(GI.laneProfile(s.g, s.w, s.h, 'bright', lane), 0.08, true)) }); }

    // the gel's bottom edge
    out.bottom = [];
    for (const id of ['std', 'tilt', 'small', 'nowells', 'dust-haze']) { const s = G(id); for (const [top, from] of [[0, 0], [20, 40], [s.h * 0.2, s.h * 0.6], [s.h * 0.5, s.h * 0.9], [-5, -5]]) { const cols = [{ x0: s.w * 0.1, x1: s.w * 0.3 }, { x0: s.w * 0.5, x1: s.w * 0.6 }]; out.bottom.push({ id, cols, top, from, expected: run(() => GI.gelBottom(s.g, s.w, s.h, cols, top, from)) }); } }

    // size from markers, size standards
    out.sizes = [];
    for (let i = 0; i < 60; i++) {
      const n = r.int(0, 8), markers = Array.from({ length: n }, () => r.rnd() < 0.1 ? r.pick([{ rf: null, size: 10 }, { rf: 0.4, size: -1 }, { rf: 0.4 }, { size: 5 }, { rf: 0.5, size: 0 }]) : { rf: +r.rnd().toFixed(r.pick([1, 2, 5])), size: r.pick([10, 15, 25, 50, 100, 250, 3.5]) });
      const rfs = Array.from({ length: r.int(0, 6) }, () => +(r.rnd() * 1.4 - 0.2).toFixed(3));
      out.sizes.push({ markers: plain(markers), rfs, expected: run(() => GI.sizeFromMarkers(markers, rfs)) });
    }
    out.sizes.push({ markers: [{ rf: 0.1, size: 100 }, { rf: 0.5, size: 10 }], rfs: [0.1, 0.3, 0.5, 0.05, 0.6], expected: run(() => GI.sizeFromMarkers([{ rf: 0.1, size: 100 }, { rf: 0.5, size: 10 }], [0.1, 0.3, 0.5, 0.05, 0.6])) });
    out.sizes.push({ markers: [], rfs: [0.1], expected: run(() => GI.sizeFromMarkers([], [0.1])) });
    out.parse = ['250, 150 100', '', '  ', '10;20;30', '3.5 0 -4 abc 1e2', '0x10, 5', 'Infinity 4', '1,,2;;3', ' 5　6', '5\u00856', '7e-1 .5 5.'].map(t => ({ t, expected: run(() => GI.parseSizes(t)) }));
    write('tests/fixtures/parity-images-gel.json', plain(out));
  }
};
