'use strict';
// scene.js and the number formatting every figure depends on.
module.exports = function ({ write, makeRng, load, bits, hash }) {
  const S = load('scene');
  const { rnd, int, pick } = makeRng(0xf16a01);

  // numbers: String(x), toFixed, toPrecision, toExponential, toLocaleString
  const vals = [0, -0, 1, -1, 0.5, 1.5, 2.5, -2.5, 0.005, 0.015, 0.025, 1.005, 1e21, 1e-7, 123456789.123456, 1e6, 999999.5, 0.0001, 0.00099999, 5e-324, 1.7976931348623157e308, NaN, Infinity, -Infinity, 0.1 + 0.2, 100, 1234.5678, -1234.5678, 0.045, 8.345, 1.45, 10.235, 1e20, 123456789012345680000, 4.35, 0.285];
  for (let i = 0; i < 600; i++) {
    const kind = int(0, 5), m = rnd() * (rnd() < 0.5 ? 1 : -1);
    vals.push(kind === 0 ? m * 1000 : kind === 1 ? Math.round(m * 1e4) / 100 : kind === 2 ? m * Math.pow(10, int(-12, 25)) : kind === 3 ? Math.round(m * 200) / 8 : kind === 4 ? int(-5, 3000000) : m);
  }
  const numCases = vals.map(v => {
    const o = { x: bits(v), str: String(v), r2: String(Math.round(v * 100) / 100), round: bits(Math.round(v)) };
    const f = int(0, 6), p = int(1, 12), e = int(0, 8);
    o.f = f; o.p = p; o.e = e;
    o.fixed = v === v && Math.abs(v) < 1e21 ? v.toFixed(f) : null;
    o.prec = isFinite(v) ? v.toPrecision(p) : null;
    o.exp = isFinite(v) ? v.toExponential(e) : null;
    o.expAuto = isFinite(v) ? v.toExponential() : null;
    o.locale = v.toLocaleString('en-US');
    return o;
  });
  write('tests/fixtures/parity-figures-numbers.json', numCases);

  // scenes
  const words = ['Alpha', 'a<b&c', 'say "hi"', "it's", '(paren)', 'back\\slash', 'café', '→ arrow ≥', 'tab\there', 'ctl\u0001x', 'long — dash…', ' nb', 'emoji \u{1F600}', '', 'plain', 'oct\\123'];
  const colours = ['#1c2430', '#abc', '#ABCDEF', '#aabbccdd', 'red', ' Blue ', 'none', 'transparent', 'nope', '#12', '', 'white', 'GREY', '#98a2b0'];
  const num = () => { const k = int(0, 4); return k === 0 ? int(-50, 600) : k === 1 ? Math.round(rnd() * 60000) / 100 : k === 2 ? rnd() * 3 - 1 : k === 3 ? int(0, 20) / 4 : rnd() * 1e4; };
  const opt = (o, k, v) => { if (rnd() < 0.55) o[k] = v; };
  const item = () => {
    const t = pick(['rect', 'line', 'path', 'circle', 'text', 'text']);
    const o = { t };
    if (t === 'rect') { Object.assign(o, { x: num(), y: num(), w: num(), h: num() }); opt(o, 'fill', pick(colours)); opt(o, 'stroke', pick(colours)); opt(o, 'sw', num() / 10); opt(o, 'rx', num() / 5); opt(o, 'opacity', rnd()); opt(o, 'title', pick(words)); opt(o, 'dash', [num() / 10, num() / 10]); }
    if (t === 'line') { Object.assign(o, { x1: num(), y1: num(), x2: num(), y2: num() }); opt(o, 'stroke', pick(colours)); opt(o, 'sw', num() / 10); opt(o, 'dash', [3, 2]); opt(o, 'opacity', rnd()); opt(o, 'fill', pick(colours)); }
    if (t === 'path') {
      const d = [['M', num(), num()]]; for (let k = int(0, 5); k > 0; k--) d.push(pick([['L', num(), num()], ['C', num(), num(), num(), num(), num(), num()], ['Z']])); if (rnd() < 0.5) d.push(['Z']);
      Object.assign(o, { d }); opt(o, 'fill', pick(colours)); opt(o, 'stroke', pick(colours)); opt(o, 'sw', num() / 10); opt(o, 'opacity', rnd()); opt(o, 'title', pick(words)); opt(o, 'dash', [1.5]);
    }
    if (t === 'circle') { Object.assign(o, { cx: num(), cy: num(), r: Math.abs(num()) / 4 }); opt(o, 'fill', pick(colours)); opt(o, 'stroke', pick(colours)); opt(o, 'sw', num() / 10); opt(o, 'opacity', rnd()); }
    if (t === 'text') { Object.assign(o, { x: num(), y: num(), s: pick(words) + (rnd() < 0.5 ? pick(words) : '') }); opt(o, 'size', pick([0, 8, 9.5, 12, 18, num() / 20])); opt(o, 'anchor', pick(['start', 'middle', 'end', 'weird'])); opt(o, 'fill', pick(colours)); opt(o, 'font', pick(['sans', 'mono', 'serif'])); opt(o, 'bold', pick([true, false])); opt(o, 'rotate', pick([0, -90, 45, 30.5])); opt(o, 'sx', pick([1, 0.5, 2, 0, -1])); opt(o, 'title', pick(words)); opt(o, 'opacity', rnd()); }
    return o;
  };
  const scenes = [];
  for (let i = 0; i < 70; i++) {
    const sc = { width: num() + 50, height: num() + 50, items: Array.from({ length: i < 3 ? 0 : int(1, 14) }, item) };
    if (rnd() < 0.8) sc.title = pick(words);
    if (rnd() < 0.6) sc.description = pick(words);
    scenes.push(sc);
  }
  const cases = scenes.map((sc, i) => { const svg = S.toSvg(sc), pdf = Buffer.from(S.toPdf(sc)).toString('latin1'); return { scene: sc, svg: hash(svg), pdf: hash(pdf, 'latin1'), full: i < 4 ? { svg, pdf } : null }; });
  const multi = [];
  for (let i = 0; i < 6; i++) { const list = Array.from({ length: int(1, 4) }, () => scenes[int(0, scenes.length - 1)]); multi.push({ scenes: list, pdf: hash(Buffer.from(S.toPdf(list)).toString('latin1'), 'latin1') }); }
  const widths = [];
  for (let i = 0; i < 120; i++) { const s = pick(words) + pick(words), size = pick([8, 11, 12.5]), font = pick(['sans', 'mono', undefined]), bold = rnd() < 0.5; widths.push({ s, size, font: font || null, bold, w: bits(S.textWidth(s, size, font, bold)) }); }
  const colourCases = [];
  for (const c of colours.concat(['#FfFfFf', '#12345g', '#1234567', ' red ', '﻿red', '#abcd', 'GREEN'])) colourCases.push({ c, v: S.safeColour(c), f: S.safeColour(c, '#123456') });
  const arcFull = [];
  for (let i = 0; i < 40; i++) { const a = [rnd() * 400, rnd() * 400, rnd() * 200 + 1, rnd() * 7 - 1, 0]; a[4] = a[3] + (rnd() < 0.15 ? 0 : rnd() * 9 - 2); arcFull.push({ a, out: S.arc(...a) }); }
  // the maths functions the figures use, on the arguments they use them with (V8 computes these with its own ports of fdlibm)
  const maths = [];
  const one = (f, a, b) => maths.push({ f, a: bits(a), b: b === undefined ? null : bits(b), out: bits(b === undefined ? Math[f](a) : Math[f](a, b)) });
  for (let k = -30; k <= 30; k++) one('pow', 10, k);
  for (let i = 0; i < 60; i++) { const c = rnd(); one('pow', (c + 0.055) / 1.055, 2.4); one('pow', rnd() * 2, 1 / 2.4); one('pow', rnd() * 5, rnd() * 3); one('pow', rnd(), 0.8); }
  for (let i = 0; i < 120; i++) { one('exp', -rnd() * 5); one('exp', rnd() * 20 - 10); one('log', rnd() * 1000 + 1e-9); one('log10', Math.pow(10, int(-8, 12)) * (rnd() < 0.5 ? 1 : 1 + rnd())); one('sin', rnd() * 8 - 1); one('cos', rnd() * 8 - 1); one('tan', (rnd() * 8 - 1) / 8); one('tanh', rnd() * 4); one('cbrt', rnd()); one('cbrt', 0.008856 + rnd()); }
  for (let k = -9; k <= 15; k++) one('log10', Math.pow(10, k));
  for (const v of [1, 10, 100, 1000, 12, 120, 2657, 100000, 999, 1e6]) one('log10', v);
  write('tests/fixtures/parity-figures-scene.json', { maths, cases, multi, widths, colourCases, arcFull, esc: words.map(w => [w, S.escXml(w)]) });
};
