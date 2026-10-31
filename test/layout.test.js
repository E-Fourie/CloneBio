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
