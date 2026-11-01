const test = require('node:test');
const assert = require('node:assert');
test('a primer\'s room: tail and name stop at the ends of a linear sequence and carry on at the other end of a circle', () => {
  const L = require('../app/js/core/layout.js');
  const o = (fwd, trim, tail, label) => ({ fwd, trim, tail, label });
  // linear: a forward primer at 2..22 with a 5-base tail and a name 6 long: the tail would start before 0, so it is cut there
  assert.deepStrictEqual(L.primerSpans([{ from: 2, to: 22 }], 100, false, o(true, 0, 5, 6)), [{ from: 0, to: 28 }]);
  // circular: the same primer's tail reaches back to the far end
  assert.deepStrictEqual(L.primerSpans([{ from: 2, to: 22 }], 100, true, o(true, 0, 5, 6)), [{ from: 97, to: 100 }, { from: 0, to: 28 }]);
  // circular: a forward primer near the end, with its name running over the origin
  assert.deepStrictEqual(L.primerSpans([{ from: 80, to: 98 }], 100, true, o(true, 0, 0, 6)), [{ from: 80, to: 100 }, { from: 0, to: 4 }]);
  // a reverse primer's tail is on the right: at the end of a circle it carries on at the start
  assert.deepStrictEqual(L.primerSpans([{ from: 80, to: 96 }], 100, true, o(false, 0, 7, 3)), [{ from: 77, to: 100 }, { from: 0, to: 3 }]);
  // a site that itself runs over the origin
  assert.deepStrictEqual(L.primerSpans([{ from: 95, to: 10 }], 100, true, o(true, 0, 0, 0)), [{ from: 95, to: 100 }, { from: 0, to: 10 }]);
  // unpaired bases at the site's 5' side (trim) are part of the tail, not extra room
  assert.deepStrictEqual(L.primerSpans([{ from: 10, to: 30 }], 100, true, o(true, 4, 6, 0)), [{ from: 8, to: 30 }]);
  // never more than the whole sequence
  const wide = L.primerSpans([{ from: 0, to: 90 }], 100, true, o(true, 0, 40, 30));
  assert.strictEqual(wide.reduce((t, p) => t + p.to - p.from, 0), 100);
});

test('the parts of one annotation may not overlap, though one may run over the end of a circular sequence', () => {
  const L = require('../app/js/core/layout.js'), n = 11293;
  // the case that was reported: part 2 starts at 3094 and runs over the end up to 2914, through part 1 (2821 to 2904)
  const bad = L.partsOverlap([{ from: 2821, to: 2904 }, { from: 3094, to: 2914 }], n);
  assert.ok(bad); assert.deepStrictEqual([bad.a, bad.b], [0, 1]);
  assert.strictEqual(bad.part, 1); assert.strictEqual(bad.endAtMost, 2820);
  // ... and 2820 is the furthest it can go
  assert.strictEqual(L.partsOverlap([{ from: 2821, to: 2904 }, { from: 3094, to: 2820 }], n), null);
  assert.ok(L.partsOverlap([{ from: 2821, to: 2904 }, { from: 3094, to: 2821 }], n));
  // touching is not overlapping; neither are parts on either side of the origin
  assert.strictEqual(L.partsOverlap([{ from: 1, to: 10 }, { from: 11, to: 20 }], n), null);
  assert.strictEqual(L.partsOverlap([{ from: 11000, to: 50 }, { from: 100, to: 200 }], n), null);
  // a part that runs on into the start of the other, either way round
  assert.deepStrictEqual(L.partsOverlap([{ from: 10, to: 50 }, { from: 40, to: 80 }], n), { a: 0, b: 1, part: 0, endAtMost: 39 });
  assert.deepStrictEqual(L.partsOverlap([{ from: 40, to: 80 }, { from: 10, to: 50 }], n), { a: 0, b: 1, part: 1, endAtMost: 39 });
  // identical parts overlap with no single fix
  const same = L.partsOverlap([{ from: 5, to: 9 }, { from: 5, to: 9 }], n);
  assert.ok(same && same.part === undefined);
  // two parts that both run over the end share the origin
  assert.ok(L.partsOverlap([{ from: 11000, to: 20 }, { from: 11200, to: 5 }], n));
  // a part ending at the last base and the next starting at the first do not overlap
  assert.strictEqual(L.partsOverlap([{ from: 11000, to: n }, { from: 1, to: 20 }], n), null);
  // one base
  assert.strictEqual(L.partsOverlap([{ from: 7, to: 7 }, { from: 8, to: 8 }], n), null);
  assert.ok(L.partsOverlap([{ from: 7, to: 7 }, { from: 7, to: 9 }], n));
});
