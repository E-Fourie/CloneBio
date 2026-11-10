const test = require('node:test');
const assert = require('node:assert');
const S = require('../app/js/core/session.js');

const doc = (name, size, extra) => Object.assign({ k: 'doc', name, doc: { seq: 'A'.repeat(size) } }, extra);

test('everything fits: all items are kept in order and nothing is reported', () => {
  const items = [doc('a', 100, { path: '/x/a.gb' }), { k: 'gel', name: 'Gel' }, doc('b', 100)];
  const p = S.pack(items, {});
  assert.deepStrictEqual(p.keptIndexes, [0, 1, 2]);
  assert.deepStrictEqual(p.dropped, []);
  assert.strictEqual(S.warning(p.dropped), '');
});

test('too big: documents whose files hold them are left out first, quietly', () => {
  const items = [doc('saved-big', 3000, { path: '/x/big.gb' }), doc('new-small', 500), doc('saved-small', 400, { path: '/x/s.gb' })];
  const p = S.pack(items, { cap: 1500 });
  assert.deepStrictEqual(p.keptIndexes, [1, 2]);      // the unsaved one and the small saved one fit
  assert.ok(p.dropped.some(d => d.name === 'saved-big' && !d.onlyCopy));
  assert.strictEqual(S.warning(p.dropped), '');                              // nothing was lost, so nothing is said
});

test('the only copy of someone\'s work is kept before saved documents, and a warning names what could not be kept', () => {
  const items = [doc('saved', 600, { path: '/x/s.gb' }), doc('draft', 900), doc('huge-draft', 5000), doc('edited', 300, { path: '/x/e.gb', dirty: true })];
  const p = S.pack(items, { cap: 1700 });
  const keptNames = p.keptIndexes.map(i => items[i].name);
  assert.ok(keptNames.includes('draft') && keptNames.includes('edited'));
  assert.ok(!keptNames.includes('huge-draft'));
  const w = S.warning(p.dropped);
  assert.match(w, /huge-draft/);
  assert.match(w, /Save/);
  assert.ok(p.dropped.find(d => d.name === 'huge-draft').onlyCopy);
});

test('small items that are not documents always stay', () => {
  const items = [{ k: 'cloning', name: 'Cloning' }, doc('huge', 9000)];
  const p = S.pack(items, { cap: 500 });
  assert.deepStrictEqual(p.keptIndexes, [0]);
});

test('the active tab index follows the items that were kept', () => {
  const items = [doc('saved-big', 3000, { path: '/x/b.gb' }), doc('new', 200), { k: 'gel', name: 'Gel' }];
  const p = S.pack(items, { cap: 1000 });
  const text = S.serialise(items, p, 2, { activeSpace: 's1' });
  const back = JSON.parse(text);
  assert.strictEqual(back.items.length, p.keptIndexes.length);
  assert.strictEqual(back.items[back.active].k, 'gel');
  assert.strictEqual(back.activeSpace, 's1');
  assert.strictEqual(JSON.parse(S.serialise(items, p, 0, {})).active, -1);   // the active tab was left out
});

test('the saved text stays within the cap when documents are what is over it', () => {
  const items = [];
  for (let i = 0; i < 20; i++) items.push(doc('d' + i, 400));
  const p = S.pack(items, { cap: 3000, extra: { activeSpace: 's1' } });
  assert.ok(S.serialise(items, p, -1, { activeSpace: 's1' }).length <= 3000);
});
