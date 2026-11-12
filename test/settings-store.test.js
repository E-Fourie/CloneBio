const test = require('node:test');
const assert = require('node:assert');
const mem = require('./helpers/memfiles.js');
const idgen = require('./helpers/idgen.js');
const SS = require('../app/js/store/statestore.js');
const thermo = require('../app/js/core/thermo.js');
const primers = require('../app/js/core/primers.js');

// library-store.js is a browser script that attaches itself to the page's CloneBio object
function loadLibraryStore() {
  globalThis.self = globalThis;
  globalThis.CloneBio = { primers, store: { devicestate: require('../app/js/store/devicestate.js') } };
  delete require.cache[require.resolve('../app/js/library-store.js')];
  require('../app/js/library-store.js');
  return globalThis.CloneBio.libraryStore;
}
const open = async files => {
  const store = SS.create(files, { ids: idgen(), now: () => 1_700_000_000_000 });
  const loaded = await store.load();
  const ls = loadLibraryStore();
  ls.init({ store, device: loaded.device, settings: loaded.settings, sync: (n, t) => { files.files.set(n, t); } });
  return ls;
};

test('settings, PCR conditions and layout choices are kept in settings.json and device-state.json, and come back', async () => {
  const files = mem.create();
  let ls = await open(files);
  ls.setSetting('dam', true);
  ls.setSetting('enzymeLists', [{ id: 'x', name: 'Mine' }]);
  ls.local.set('clonebio.mapAbove', '1');
  ls.local.set('clonebio.dockH', 220);
  ls.setCellcount({ v: 2, st: { preset: 'green' }, conc: {} });
  await ls.flush();
  ls = await open(files);
  assert.strictEqual(ls.getSetting('dam', false), true);
  assert.deepStrictEqual(ls.getSetting('enzymeLists', []), [{ id: 'x', name: 'Mine' }]);
  assert.strictEqual(ls.local.get('clonebio.mapAbove', ''), '1');
  assert.strictEqual(ls.local.get('dockH', 0), 220);
  assert.strictEqual(JSON.parse(files.files.get('device-state.json')).window.dockH, 220, 'the window layout is device state');
  assert.strictEqual(JSON.parse(files.files.get('settings.json')).ui.mapAbove, '1', 'a display choice is a setting');
  assert.strictEqual(ls.getCellcount().v, 2);
});

test('the melting-temperature conditions go through the same store (thermo.saveConditions / loadConditions)', async () => {
  const files = mem.create();
  let ls = await open(files);
  const c = thermo.normaliseConditions({ mono_mM: 80, mg_mM: 2, primer_nM: 250 });
  thermo.saveConditions(ls, c);
  await ls.flush();
  assert.ok(JSON.parse(files.files.get('settings.json')).pcrConditions.mono_mM === 80);
  ls = await open(files);
  assert.deepStrictEqual(thermo.loadConditions(ls), c);
});

test('a flush when the window is closing writes what is waiting in one step', async () => {
  const files = mem.create();
  const ls = await open(files);
  ls.setSetting('checkUpdates', false);
  ls.flushSync();
  assert.strictEqual(JSON.parse(files.files.get('settings.json')).settings.checkUpdates, false);
});
