const test = require('node:test');
const assert = require('node:assert');
const ids = require('../app/js/core/ids.js');
const idgen = require('./helpers/idgen.js');
const random = idgen.random;
let fake = 1_700_000_000_000;
const make = () => ids.create({ now: () => (fake += 1), random });

test('identifiers are valid version 7 text and strictly increasing', () => {
  const g = make();
  let prev = '';
  for (let i = 0; i < 200000; i++) {
    const x = g.next();
    assert.ok(ids.isValid(x), x);
    assert.ok(x > prev, x + ' after ' + prev);
    prev = x;
  }
});
test('a repeated millisecond, a clock that goes back, and thousands in one millisecond all keep the order', () => {
  let t = 1_700_000_000_000;
  const g = ids.create({ now: () => t, random });
  const out = [];
  for (let i = 0; i < 5000; i++) out.push(g.next());       // 5000 in one millisecond rolls the timestamp on
  t -= 3_600_000;                                          // an hour back
  for (let i = 0; i < 10; i++) out.push(g.next());
  t += 7_200_000;
  for (let i = 0; i < 10; i++) out.push(g.next());
  for (let i = 1; i < out.length; i++) assert.ok(out[i] > out[i - 1], String(i));
  assert.strictEqual(new Set(out).size, out.length);
});
test('the time is in the first 48 bits, the version is 7 and the variant is 10', () => {
  const t = 1_731_230_000_123;
  const x = ids.create({ now: () => t, random }).next();
  assert.strictEqual(parseInt(x.replace(/-/g, '').slice(0, 12), 16), t);
  assert.strictEqual(x[14], '7');
  assert.ok('89ab'.includes(x[19]));
});
test('two generators do not collide, and a hand-edited identifier is read in any case and version', () => {
  const a = make(), b = make(), seen = new Set();
  for (let i = 0; i < 50000; i++) { seen.add(a.next()); seen.add(b.next()); }
  assert.strictEqual(seen.size, 100000);
  assert.strictEqual(ids.normalise('0192F4A8-3C1E-4A52-B8D4-5E0C1F2A9B73'), '0192f4a8-3c1e-4a52-b8d4-5e0c1f2a9b73');
  assert.strictEqual(ids.normalise('not an id'), null);
});

test('the clock and the random source are required, never defaulted', () => {
  assert.throws(() => ids.create(), /needs/);
  assert.throws(() => ids.create({ now: () => 1 }), /needs/);
});
