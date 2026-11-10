const test = require('node:test');
const assert = require('node:assert');
const L = require('../app/js/core/location.js');
const F = require('../app/js/core/formats.js');

const P = (t, n, circular) => L.parseInsdc(t, { n, circular });
const out = (r, n, circular) => L.formatInsdc({ locOp: r.locOp, locations: r.parts, remote: r.remote }, n, { circular });
const rt = (t, n, circular) => out(P(t, n, circular), n, circular);
const brief = r => r.parts.map(p => [p.from, p.to, p.strand]);

// the golden location corpus: text in, model out, text out
const CASES = [
  ['L01 plain-range', '1..100', 100, true, [[0, 100, 1]]],
  ['L02 single-base', '100', 100, true, [[99, 100, 1]]],
  ['L03 partial-both', '<1..>30', 100, false, [[0, 30, 1]]],
  ['L04 partial-one-end-minus', 'complement(<1..10)', 100, false, [[0, 10, -1]]],
  ['L05 site-middle', '5^6', 100, false, [[5, 5, 1]]],
  ['L06 site-circular-origin', '100^1', 100, true, [[0, 0, 1]]],
  ['L08 uncertain-start', '(5.9)..20', 100, false, [[4, 20, 1]]],
  ['L09 uncertain-end', '1..(5.9)', 100, false, [[0, 9, 1]]],
  ['L10 pick-one', '5.9', 100, false, [[4, 9, 1]]],
  ['L11 order-op', 'order(1..5,8..10)', 100, false, [[0, 5, 1], [7, 10, 1]]],
  ['L12 join-minus-reading', 'complement(join(1..10,21..30,41..50))', 100, false, [[40, 50, -1], [20, 30, -1], [0, 10, -1]]],
  ['L13 join-mixed-strand', 'join(1..5,complement(8..10))', 100, false, [[0, 5, 1], [7, 10, -1]]],
  ['L14 origin-plus', 'join(99..100,1..3)', 100, true, [[98, 100, 1], [0, 3, 1]]],
  ['L15 origin-minus', 'complement(join(99..100,1..3))', 100, true, [[0, 3, -1], [98, 100, -1]]],
];
for (const [name, text, n, circ, model] of CASES) {
  test(name + ': ' + text + ' reads to the model and writes back the same text', () => {
    const r = P(text, n, circ);
    assert.deepStrictEqual(r.warnings, []);
    assert.strictEqual(r.remote, null);
    assert.deepStrictEqual(brief(r), model);
    assert.strictEqual(out(r, n, circ), text);
  });
}

test('L19 nested complement reads to reading order and writes an equivalent location', () => {
  const r = P('complement(join(complement(1..5),8..10))', 100, false);
  assert.deepStrictEqual(brief(r), [[7, 10, -1], [0, 5, 1]]);
  assert.deepStrictEqual(brief(P(out(r, 100, false), 100, false)), brief(r));
});

test('D1 a site between bases is one site, not two bases (L05, L06)', () => {
  const r = P('5^6', 100, false);
  assert.deepStrictEqual(r.parts, [{ from: 5, to: 5, strand: 1, site: true }]);
  assert.strictEqual(out(r, 100, false), '5^6');
  assert.deepStrictEqual(P('100^1', 100, true).parts, [{ from: 0, to: 0, strand: 1, site: true }]);
  assert.strictEqual(rt('complement(5^6)', 100, false), 'complement(5^6)');
});

test('L07 a site written 0^1 on a linear record is kept as text with a warning', () => {
  const r = P('0^1', 100, false);
  assert.deepStrictEqual(r.parts, []);
  assert.strictEqual(r.remote, '0^1');
  assert.strictEqual(r.warnings[0].code, 'LOC_RANGE');
  assert.strictEqual(P('100^1', 100, false).remote, '100^1');
  assert.strictEqual(P('5^7', 100, false).remote, '5^7');
});

test('D2 a zero-length part is written as a site, a site at the ends of a linear record warns', () => {
  const w = [];
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 5, to: 5, strand: 1 }] }, 100, { warnings: w }), '5^6');
  assert.strictEqual(w.length, 0);
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 0, to: 0, strand: 1, site: true }] }, 100, { circular: true, warnings: w }), '100^1');
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 0, to: 0, strand: 1, site: true }] }, 100, { circular: false, warnings: w }), '1');
  assert.strictEqual(w[0].code, 'LOC_SITE_UNWRITABLE');
});

test('D4 partial markers are kept, and stay on the top-strand end under complement (L03, L04)', () => {
  const r = P('<1..>30', 100, false);
  assert.deepStrictEqual(r.parts, [{ from: 0, to: 30, strand: 1, openFrom: true, openTo: true }]);
  assert.strictEqual(out(r, 100, false), '<1..>30');
  assert.strictEqual(P('complement(<1..10)', 100).parts[0].openFrom, true);
  assert.strictEqual(rt('<5', 100), '<5');
  assert.strictEqual(rt('>5', 100), '>5');
  assert.strictEqual(rt('complement(join(<1..10,21..>30))', 100), 'complement(join(<1..10,21..>30))');
});

test('D5 other position forms are kept (L08 to L10) and remote or gap parts are kept verbatim (L17, L18)', () => {
  assert.deepStrictEqual(P('1.5', 100).parts, [{ from: 0, to: 5, strand: 1, pick: true }].map(p => Object.assign({}, p, { from: 0, to: 5 })));
  assert.deepStrictEqual(P('(5.9)..20', 100).parts[0], { from: 4, to: 20, strand: 1, fromMax: 8 });
  assert.deepStrictEqual(P('1..(5.9)', 100).parts[0], { from: 0, to: 9, strand: 1, toMin: 5 });
  assert.strictEqual(rt('(5.9)..(20.30)', 100), '(5.9)..(20.30)');
  for (const t of ['(5.9)..20', '1..(5.9)', '5.9', '1.5']) assert.strictEqual(rt(t, 100), t);
  for (const t of ['join(1..5,AB000001.1:10..20)', 'join(1..5,gap(10),20..30)']) {
    const r = P(t, 100);
    assert.deepStrictEqual(brief(r).length, t.includes('gap') ? 2 : 1);
    assert.strictEqual(r.remote, t);
    assert.strictEqual(r.warnings[0].code, 'LOC_REMOTE');
    assert.strictEqual(out(r, 100), t);
  }
  assert.strictEqual(P('complement(AB000001.1:10..20)', 100).parts.length, 0);
});

test('D6 order() stays order (L11)', () => {
  const r = P('order(1..5,8..10)', 100);
  assert.strictEqual(r.locOp, 'order');
  assert.strictEqual(out(r, 100), 'order(1..5,8..10)');
  assert.strictEqual(P('join(1..5,8..10)', 100).locOp, 'join');
});

test('D7 a minus-strand part over the origin is written with its parts in reading order (L15, L16)', () => {
  const one = { locations: [{ from: 98, to: 3, strand: -1 }] };
  assert.strictEqual(L.formatInsdc(one, 100, { circular: true }), 'complement(join(99..100,1..3))');
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 98, to: 3, strand: 1 }] }, 100, { circular: true }), 'join(99..100,1..3)');
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 0, to: 3, strand: -1 }, { from: 98, to: 100, strand: -1 }] }, 100), 'complement(join(99..100,1..3))');
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 20, to: 30, strand: -1 }, { from: 0, to: 10, strand: -1 }] }, 100), 'complement(join(1..10,21..30))');
  assert.strictEqual(L.formatInsdc({ locations: [{ from: 0, to: 30, strand: 1, openFrom: true, openTo: true }] }, 100), '<1..>30');
});

test('D24 location parsing is linear and bounded', () => {
  const t0 = Date.now();
  const r = P('join(' + 'a'.repeat(80000) + ')', 1000);
  assert.ok(Date.now() - t0 < 200, 'took ' + (Date.now() - t0) + ' ms');
  assert.deepStrictEqual(r.parts, []);
  assert.ok(r.warnings.length >= 1);
  const deep = P('join('.repeat(20000) + '1..2' + ')'.repeat(20000), 100);
  assert.deepStrictEqual(deep.parts, []);
  assert.match(deep.warnings[0].message, /deeper than 16/);
  const wide = P('join(' + Array.from({ length: 15000 }, (_, i) => (i + 1) + '..' + (i + 1)).join(',') + ')', 60000);
  assert.strictEqual(wide.parts.length, 10000);
  assert.ok(wide.warnings.some(w => /10000/.test(w.message)));
  assert.strictEqual(P('1..2' + ' '.repeat(10), 100).parts.length, 1);
  assert.strictEqual(P('1..' + '9'.repeat(30), 100).remote !== null, true);
  assert.strictEqual(P('1..2,'.repeat(100000), 100).parts.length, 0);
});

test('L20 nesting to depth 16 is read, depth 17 is refused with a warning', () => {
  const nest = d => 'complement('.repeat(d) + '1..5' + ')'.repeat(d);
  const ok = P(nest(16), 100);
  assert.strictEqual(ok.parts.length, 1);
  assert.deepStrictEqual(ok.warnings, []);
  const bad = P(nest(17), 100);
  assert.strictEqual(bad.parts.length, 0);
  assert.strictEqual(bad.remote, nest(17));
  assert.match(bad.warnings[0].message, /deeper than 16/);
});

test('D25 positions outside the record are refused with a warning, never accepted', () => {
  for (const t of ['0..3', '1..2000000000', '1..101', '0']) {
    const r = P(t, 100, false);
    assert.deepStrictEqual(r.parts, [], t);
    assert.strictEqual(r.remote, t, t);
    assert.strictEqual(r.warnings[0].code, 'LOC_RANGE', t);
  }
  assert.strictEqual(P('10..3', 100, false).parts.length, 0);
  assert.deepStrictEqual(brief(P('10..3', 100, true)), [[9, 3, 1]]);   // over the origin on a circular record
  const mixed = P('join(1..5,200..300)', 100, false);
  assert.deepStrictEqual(brief(mixed), [[0, 5, 1]]);
  assert.strictEqual(mixed.remote, 'join(1..5,200..300)');
});

test('syntax errors keep the text and say so', () => {
  for (const t of ['join(1..5', '1..', 'foo', 'join(1..5))', '(5.9)', '5..', '1...5']) {
    const r = P(t, 100);
    assert.deepStrictEqual(r.parts, [], t);
    assert.ok(r.warnings.length, t);
    assert.strictEqual(r.remote, t.replace(/\s/g, ''));
  }
});

test('validate reports bad parts', () => {
  assert.deepStrictEqual(L.validate({ locations: [{ from: 0, to: 10, strand: 1 }] }, 100, false), []);
  assert.ok(L.validate({ locations: [{ from: -1, to: 10, strand: 1 }] }, 100, false).length);
  assert.ok(L.validate({ locations: [{ from: 10, to: 3, strand: 1 }] }, 100, false).length);
  assert.deepStrictEqual(L.validate({ locations: [{ from: 10, to: 3, strand: 1 }] }, 100, true), []);
  assert.ok(L.validate({ locations: [{ from: 5, to: 5, strand: 1 }] }, 100, true).length);   // a site must say so
  assert.deepStrictEqual(L.validate({ locations: [{ from: 5, to: 5, strand: 1, site: true }] }, 100, true), []);
  assert.ok(L.validate({ locations: [] }, 100, true).length);
});

test('formats.parseLocation keeps its old shape', () => {
  assert.deepStrictEqual(F.parseLocation('<1..>30').map(p => [p.from, p.to]), [[0, 30]]);
  assert.strictEqual(F.parseLocation('J00194.1:100..202'), null);
  assert.strictEqual(F.parseLocation('join(1..5,AB000001.1:10..20)').length, 1);
});

// P1: a small seeded generator of location trees
function rng(seed) { let s = seed; return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }; }
function genRange(r, n) {
  const a = 1 + Math.floor(r() * (n - 1)), b = a + Math.floor(r() * (n - a));
  const k = r();
  if (k < 0.1) return a < n ? a + '^' + (a + 1) : '1';
  if (k < 0.2) return a < b ? a + '.' + b : String(a);
  let lo = String(a), hi = String(b);
  if (k < 0.35) lo = '<' + lo;
  if (k < 0.5 && k > 0.3) hi = '>' + hi;
  if (k > 0.8 && a < b) lo = '(' + a + '.' + Math.min(b, a + 3) + ')';
  if (k > 0.9) hi = '(' + Math.max(a, b - 3) + '.' + b + ')';
  return a === b && lo === String(a) && hi === String(b) ? String(a) : lo + '..' + hi;
}
function genTree(r, n, depth) {
  const k = r();
  if (depth === 0 || k < 0.4) return genRange(r, n);
  const items = Array.from({ length: 1 + Math.floor(r() * 3) }, () => genTree(r, n, depth - 1));
  if (k < 0.6) return 'complement(' + (items.length > 1 ? 'join(' + items.join(',') + ')' : items[0]) + ')';
  return (k < 0.8 ? 'join(' : 'order(') + items.join(',') + ')';
}
test('P1 reading, writing and reading again gives the same parts for random location trees', () => {
  const r = rng(7);
  for (let k = 0; k < 400; k++) {
    const n = 20 + Math.floor(r() * 200), t = genTree(r, n, 4);
    const first = P(t, n, false);
    if (!first.parts.length) continue;
    const text = out(first, n, false), second = P(text, n, false);
    assert.deepStrictEqual(second.parts, first.parts, t + ' -> ' + text);
    if (first.parts.length > 1) assert.strictEqual(second.locOp, first.locOp, t);
    assert.deepStrictEqual(second.warnings.map(w => w.code), first.warnings.map(w => w.code).filter(c => c !== 'LOC_OP_MIXED'), t);
  }
});
