// Frozen Tm outputs (spec 04, 9.1). Differences must be deliberate: regenerate with
// `node test/helpers/tm-pins.js --write` and give the reason in the commit message.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { collect } = require('./helpers/tm-pins.js');

function close(a, b, where) {
  if (typeof a === 'number' && typeof b === 'number') return assert.ok(Math.abs(a - b) < 1e-9, where + ': ' + a + ' vs ' + b);
  if (Array.isArray(a)) { assert.ok(Array.isArray(b) && a.length === b.length, where + ': length'); return a.forEach((x, i) => close(x, b[i], where + '[' + i + ']')); }
  if (a && typeof a === 'object') { assert.deepStrictEqual(Object.keys(a).sort(), Object.keys(b).sort(), where + ': keys'); return Object.keys(a).forEach(k => close(a[k], b[k], where + '.' + k)); }
  assert.deepStrictEqual(a, b, where);
}

test('Tm outputs are unchanged from the frozen pins (oligos, dnaFacts steps, sites, design, mutagenesis, cloning)', () => {
  const pins = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'tm-regression.json'), 'utf8'));
  close(JSON.parse(JSON.stringify(collect())), pins, 'pins');
});
