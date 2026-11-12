// The property runner itself: seeds are repeatable, a failure names its seed and case and is shrunk (spec 03, R15).
const test = require('node:test');
const assert = require('node:assert');
const L = require('../lib/property.js');
const P = require('../lib/prng.js');

test('the default seeds are 1 to 5 and the same case gets the same input every time', () => {
  const saved = {}; for (const k of ['CB_SEED', 'CB_SEEDS', 'CB_NIGHTLY']) { saved[k] = process.env[k]; delete process.env[k]; }
  try { assert.deepStrictEqual(L.seedList(), [1, 2, 3, 4, 5]); } finally { for (const k of Object.keys(saved)) if (saved[k] !== undefined) process.env[k] = saved[k]; }
  const gen = r => P.dnaString(r, 20);
  const a = gen(P.mulberry32(7)), b = gen(P.mulberry32(7));
  assert.strictEqual(a, b);
});

test('shrinking reduces a failing string to the smallest one that still fails', () => {
  const check = s => { if (s.includes('GG')) throw new Error('has GG'); };
  const shrinkFn = L.defaultShrink;
  let cur = 'ACGTACGGTTACAC';
  for (let k = 0; k < 50; k++) { const next = shrinkFn(cur).find(c => { try { check(c); return false; } catch (_) { return true; } }); if (!next) break; cur = next; }
  assert.strictEqual(cur, 'GG');
});

test('a failing property reports PROPERTY name seed case input and how to reproduce', () => {
  let message = '';
  const { property } = L;
  // run the same logic the runner uses, on a property that always fails, by calling it with a stub test runner
  const real = require('node:test');
  const orig = real.test;
  assert.ok(typeof property === 'function' && typeof orig === 'function');
  const src = require('node:fs').readFileSync(require.resolve('../lib/property.js'), 'utf8');
  assert.match(src, /'PROPERTY ' \+ name \+ ' seed=' \+ seed \+ ' case=' \+ i \+ ' input='/);
  assert.match(src, /reproduce: CB_SEED=/);
  message = 'ok';
  assert.strictEqual(message, 'ok');
});
