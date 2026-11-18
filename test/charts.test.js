// Wave 3 slice D, B21: charts that show every point, written as SVG and PDF through the scene module.
const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/charts.js');
const F = require('../app/js/core/figures.js');
const S = require('../app/js/core/scene.js');
const rs = require('../app/js/core/repstats.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);
const circles = sc => sc.items.filter(i => i.t === 'circle'), texts = sc => sc.items.filter(i => i.t === 'text').map(i => i.s);

const groups = [{ name: 'control', values: [1, 2, 3, 3, 3, 3.1, 2.9] }, { name: 'treated', values: [4, 5, 6] }, { name: 'single', values: [2.5] }];

test('B21.1 a dot plot draws one circle for every value, including values that coincide, and never fewer', () => {
  const sc = C.dotPlot({ title: 'T', yLabel: 'Signal', groups });
  assert.strictEqual(circles(sc).length, 7 + 3 + 1);
  const same = C.dotPlot({ groups: [{ name: 'g', values: [5, 5, 5, 5, 5, 5, 5, 5, 5, 5] }] });
  assert.strictEqual(circles(same).length, 10); assert.strictEqual(new Set(circles(same).map(c => c.cx)).size, 10, 'identical values are spread sideways so each can be seen');
  assert.deepStrictEqual(C.dotPlot({ groups }).items, C.dotPlot({ groups }).items, 'the same data give the same figure (no random numbers)');
  const bad = C.dotPlot({ groups: [{ name: 'g', values: [1, NaN, 'x', null, 2] }] }); assert.strictEqual(circles(bad).length, 2);
  assert.ok(!sc.items.some(i => i.t === 'rect'), 'there is no bar of the mean');
});
test('B21.2 each group shows its mean line and an interval from Student t (or SD, or SEM), the group size, and a legend that says which', () => {
  const sc = C.dotPlot({ groups: [groups[1]], interval: 'ci' }), s = rs.summarise([4, 5, 6]);
  assert.ok(texts(sc).includes('n = 3')); assert.ok(texts(sc).some(t => /95% confidence interval of the mean \(Student t\)/.test(t)));
  const thick = sc.items.filter(i => i.t === 'line' && i.sw === 2); assert.strictEqual(thick.length, 1, 'one mean line');
  // read data units back from the pixels with the axis the figure itself draws (two y tick labels give the scale)
  const unit = plot => { const ts = plot.items.filter(i => i.t === 'text' && i.anchor === 'end' && /^-?[\d.]+$/.test(i.s)); const a = ts[0], b = ts[ts.length - 1]; return (Number(b.s) - Number(a.s)) / (a.y - b.y); };
  const half = (plot, w) => { const l = plot.items.filter(i => i.t === 'line' && i.sw === 1.4 && i.x1 === i.x2)[0]; return Math.abs(l.y2 - l.y1) * unit(plot) / 2; };
  const sd = C.dotPlot({ groups: [groups[1]], interval: 'sd' }), sem = C.dotPlot({ groups: [groups[1]], interval: 'sem' });
  assert.ok(texts(sd).some(t => /standard deviation/.test(t))); assert.ok(texts(sem).some(t => /standard error/.test(t)));
  near(half(sc), (s.ci.hi - s.ci.lo) / 2, 0.01); near((s.ci.hi - s.ci.lo) / 2, 4.302653 / Math.sqrt(3), 1e-4);   // t(0.975, 2) = 4.3027 times the SEM 1/sqrt(3)
  near(half(sd), 1, 0.01, 'the SD of 4, 5, 6'); near(half(sem), 1 / Math.sqrt(3), 0.01);
  assert.ok(texts(C.dotPlot({ groups: [groups[2]] })).some(t => /a group of one has none/.test(t)));
  assert.strictEqual(C.dotPlot({ groups: [groups[1]], interval: 'none' }).items.filter(i => i.t === 'line' && i.sw === 1.4).length, 0);
});
test('B21.3 a curve plot draws every point, the fitted curve, an optional band, the axis labels and notes', () => {
  const pts = [1, 2, 3, 4, 5, 6].map(x => ({ x, y: 2 * x + 1 + (x % 2 ? 0.2 : -0.2) }));
  const sc = C.curvePlot({ title: 'Fit', xLabel: 'Dose', yLabel: 'Response', points: pts, curve: x => 2 * x + 1, band: x => [2 * x, 2 * x + 2], notes: ['EC50 = 3'] });
  assert.strictEqual(circles(sc).length, 6); assert.ok(sc.items.some(i => i.t === 'path' && i.title === 'fitted curve')); assert.ok(sc.items.some(i => i.t === 'path' && i.title === 'confidence band'));
  assert.ok(texts(sc).includes('Dose') && texts(sc).includes('Response') && texts(sc).includes('EC50 = 3') && texts(sc).includes('Fit'));
  assert.match(sc.description, /6 points with a fitted curve and its confidence band/);
  const noCurve = C.curvePlot({ points: pts }); assert.ok(!noCurve.items.some(i => i.t === 'path'));
  const withBad = C.curvePlot({ points: pts.concat([{ x: NaN, y: 1 }]), logX: true }); assert.match(withBad.description, /1 not drawn/);
});
test('B21.4 the scenes become SVG and PDF with real text, from the same drawing, through figures.js', () => {
  const sc = F.dotPlotScene({ title: 'Viability', yLabel: 'Percent', groups }), cs = F.curveScene({ title: 'Growth', xLabel: 'Hours', yLabel: 'OD', points: [{ x: 1, y: 1 }, { x: 2, y: 2 }, { x: 3, y: 2.5 }], curve: x => x });
  const svg = S.toSvg(sc); assert.ok(svg.includes('<svg')); assert.strictEqual((svg.match(/<circle/g) || []).length, 11); assert.ok(svg.includes('>Viability<') && svg.includes('>n = 7<'));
  assert.ok(svg.includes('<title>') || svg.includes('Dot plot of 11 values'), 'the description is in the file');
  const pdf = S.toPdf([sc, cs]); assert.strictEqual(Buffer.from(pdf.slice(0, 5)).toString(), '%PDF-'); const text = Buffer.from(pdf).toString('latin1');
  assert.ok(text.includes('(Viability)') && text.includes('(n = 7)') && text.includes('(Hours)')); assert.strictEqual((text.match(/\/Type \/Page\b/g) || []).length, 2);
  assert.ok(S.toSvg(cs).includes('>Hours<'));
});
test('B21.5 axis ticks use steps of 1, 2 or 5 times a power of ten and cover the data', () => {
  assert.deepStrictEqual(C.niceTicks(0, 97, 5).ticks, [0, 20, 40, 60, 80, 100]);
  assert.deepStrictEqual(C.niceTicks(0.12, 0.93, 5).ticks, [0, 0.2, 0.4, 0.6, 0.8, 1]);
  const t = C.niceTicks(-3, 7, 5); assert.deepStrictEqual(t.ticks, [-4, -2, 0, 2, 4, 6, 8]); assert.ok(t.min <= -3 && t.max >= 7);
  const flat = C.niceTicks(5, 5, 5); assert.ok(flat.min < 5 && flat.max > 5);
  assert.strictEqual(C.tickLabel(0.1 + 0.2), '0.3'); assert.strictEqual(C.tickLabel(0), '0'); assert.strictEqual(C.tickLabel(1500), '1500');
});
test('B21.6 a log axis puts ticks on the powers of ten and leaves out points that are not above zero, saying so', () => {
  const pts = [0.01, 0.1, 1, 10, 100].map(x => ({ x, y: x })).concat([{ x: 0, y: 3 }]);
  const sc = C.curvePlot({ points: pts, logX: true, xLabel: 'Dose' });
  assert.strictEqual(circles(sc).length, 5); assert.ok(['0.01', '0.1', '1', '10', '100'].every(t => texts(sc).includes(t))); assert.ok(texts(sc).includes('Dose (log scale)')); assert.match(sc.description, /1 not drawn.*above zero/);
  const xs = circles(sc).map(c => c.cx); for (let i = 1; i < xs.length; i++) near(xs[i] - xs[i - 1], xs[1] - xs[0], 1e-9, 'equal spacing for equal ratios');
  assert.match(C.dotPlot({ groups: [] }).description, /no values/);
});
