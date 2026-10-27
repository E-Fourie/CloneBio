const test = require('node:test');
const assert = require('node:assert');
const L = require('../app/js/core/enzymelists.js');
const enz = require('../app/js/core/enzymes.js');

test('a typed list is read into enzyme names, with the unknown words reported', () => {
  assert.deepStrictEqual(L.parse('ecori, BamHI  hindiii; EcoRI nonsense'), { names: ['EcoRI', 'BamHI', 'HindIII'], unknown: ['nonsense'] });
  assert.deepStrictEqual(L.parse(''), { names: [], unknown: [] });
});

test('the Golden Gate list holds real enzymes that make 3 or 4 base overhangs outside their site', () => {
  for (const n of L.GG) {
    const e = enz.byName[n];
    assert.ok(e, n + ' is not in the catalogue');
    assert.ok(e.top > e.site.length, n + ' should cut outside its site');
    assert.ok(Math.abs(e.bottom - e.top) >= 3 && Math.abs(e.bottom - e.top) <= 4, n + ' overhang');
  }
});

test('dropdown options: built-ins that are on, then my lists (never a None)', () => {
  const o = L.options(['dual', 'neb'], [{ id: 'a1', name: 'Cloning set' }]);
  assert.deepStrictEqual(o.map(x => x[0]), ['unique6', 'unique', 'preset', 'gg', 'list:a1']);
  assert.strictEqual(o[o.length - 1][1], 'Cloning set (mine)');
});
