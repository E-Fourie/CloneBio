'use strict';
// repstats: the t distribution, summaries of pasted values (numbers, numeric text and junk), biological vs technical groups, Welch's test.
const path = require('node:path');
module.exports = function ({ run, write, makeRng, core }) {
  const S = require(path.join(core, 'repstats.js'));
  const { rnd, int, pick } = makeRng(0x57a75);
  const out = { dist: [], summary: [], reps: [], compare: [] };

  for (const df of [0.5, 1, 2, 3, 5, 10, 30, 100, 1000, 1e6, 0, -1])
    for (const t of [0, 0.1, -0.1, 0.5, 1, -1, 2, -2.5, 3.7, 10, -20, 100, 1e4]) out.dist.push(Object.assign({ fn: 'tCdf', args: [t, df] }, run(() => S.tCdf(t, df))));
  for (const df of [0.5, 1, 2, 3, 4, 5, 9, 10, 29, 30, 100, 1000, 1e5, 0])
    for (const p of [0, 1e-6, 0.001, 0.025, 0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95, 0.975, 0.995, 0.999999, 1, -1, 2]) out.dist.push(Object.assign({ fn: 'tQuantile', args: [p, df] }, run(() => S.tQuantile(p, df))));
  for (let i = 0; i < 60; i++) { const df = Math.round(rnd() * 80 * 100) / 100 + 0.5, p = rnd(); out.dist.push(Object.assign({ fn: 'tQuantile', args: [p, df] }, run(() => S.tQuantile(p, df)))); }

  const summ = (values, o) => out.summary.push(Object.assign({ values, opts: o }, run(() => S.summarise(values, o))));
  summ([], undefined); summ([1], undefined); summ([1, 2], undefined); summ([5, 5, 5], undefined); summ([0, 0], undefined); summ([-1, 1], undefined); summ(null, undefined); summ('12', undefined); summ({}, undefined);
  summ([1, 2, 3, 4, 5], { level: 0.9 }); summ([1, 2, 3], { level: 0.99 }); for (const level of [0, 1, -1, 2, 0.5]) summ([1, 2, 3], { level });
  summ(['1', ' 2 ', '3.5', '1e2', '0x10', '0b11', '0o7', '', '  ', 'abc', 'Infinity', '-Infinity', 'NaN', 'inf', '1_0', '1,5', '+4', '.5', '5.', '-', 'e5', null, true, false, [], {}, [1], '١٢'], undefined);
  summ([1e308, 1e308], undefined); summ([1e-300, 2e-300], undefined); summ([0.1, 0.2, 0.3], undefined); summ([1, null, 3, 'x', 5], undefined);
  for (let i = 0; i < 70; i++) {
    const n = int(0, 12), vals = Array.from({ length: n }, () => { const r = rnd(); return r < 0.08 ? pick(['', 'n/a', null, 'x']) : r < 0.2 ? String(Math.round(rnd() * 1000) / 10) : Math.round((rnd() - 0.3) * 10000) / 100; });
    summ(vals, i % 3 === 0 ? { level: pick([0.8, 0.9, 0.95, 0.99]) } : undefined);
  }

  const rep = (groups, o) => out.reps.push(Object.assign({ groups, opts: o }, run(() => S.replicates(groups, o))));
  rep([], undefined); rep([{ name: 'a', values: [1, 2, 3] }], {}); rep([{ name: 'a', values: [1, 2, 3] }], { kind: 'other' }); rep(null, { kind: 'biological' }); rep(undefined, { kind: 'technical' });
  for (const kind of ['biological', 'technical']) {
    rep([{ name: 'ctrl', values: [1, 2, 3, 4] }, { name: 'treated', values: [5, 'x', 7, null] }, { values: [1] }, null, { name: 'none' }, 0], { kind });
    rep([{ name: 'g1', units: [{ values: [1, 2, 3] }, { values: [4, 5, 6] }, { values: [] }, {}, { values: 'x' }, { values: 7 }] }, { name: 'g2', units: [] }, { units: [{ values: ['2', 3] }] }], { kind });
    rep([{ name: 'u', units: [{ values: [1, 2] }, { values: [3, 4] }] }], { kind, level: 0.9 }); rep([{ name: 'u', units: [{ values: [1, 2] }, { values: [3, 4] }] }], { kind, level: 5 });
    rep([{ name: 'u', units: [null] }], { kind }); rep([{ name: 7, values: [1, 2, 3] }, { name: null, values: [1, 2] }], { kind });
  }

  const cmp = (a, b) => out.compare.push(Object.assign({ a, b }, run(() => S.compare(a, b))));
  cmp([], []); cmp([1], [2, 3]); cmp([1, 1], [1, 1]); cmp([1, 2, 3], [1, 2, 3]); cmp([1, 2, 3], [4, 5, 6]); cmp(['1', '2', '3'], [4, 5, 'x']); cmp([1, 2], [1, 1, 1, 1]);
  for (let i = 0; i < 50; i++) { const g = () => Array.from({ length: int(2, 15) }, () => Math.round((rnd() * 10 + (i % 3)) * 100) / 100); cmp(g(), g()); }
  for (const k of Object.keys(out)) write('tests/fixtures/parity-align-repstats-' + k + '.json', out[k]);
};
