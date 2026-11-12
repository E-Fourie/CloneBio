const test = require('node:test');
const assert = require('node:assert');
const DS = require('../app/js/store/devicestate.js');
const SS = require('../app/js/store/statestore.js');
const LK = require('../app/js/store/legacy-keys.js');
const ids = { create: require('./helpers/idgen.js'), isValid: require('../app/js/core/ids.js').isValid };
const mem = require('./helpers/memfiles.js');

const problems = [];
const mk = files => SS.create(files, { ids: ids.create(), now: () => 1_700_000_000_000, onProblem: t => problems.push(t) });

test('a first start gives one empty bench and fresh state; saving and loading round trips', async () => {
  const f = mem.create();
  const s = mk(f);
  const a = await s.load();
  assert.ok(a.freshDevice && a.freshSettings);
  assert.strictEqual(a.device.spaces.length, 1);
  assert.ok(ids.isValid(a.device.deviceId));
  a.device.spaces[0].folders.push({ rootId: 'r-1', path: '/x/y' });
  a.settings.settings.dam = true;
  await s.saveDevice(); await s.saveSettings();
  const b = await mk(f).load();
  assert.deepStrictEqual(b.device.spaces[0].folders, [{ rootId: 'r-1', path: '/x/y' }]);
  assert.strictEqual(b.settings.settings.dam, true);
  assert.ok(!b.freshDevice);
});

test('fields this version does not know are kept when the file is written again', async () => {
  const f = mem.create({ 'device-state.json': JSON.stringify({ kind: 'device-state', schema: 1, deviceId: 'd', futureField: { a: 1 }, spaces: [{ id: 's', name: 'N', color: 'red', folders: [], extraOnSpace: 7 }], tabs: [], pins: [], window: { other: 1 } }) });
  const s = mk(f);
  const a = await s.load();
  await s.saveDevice(a.device);
  const out = JSON.parse(f.files.get('device-state.json'));
  assert.deepStrictEqual(out.futureField, { a: 1 });
  assert.strictEqual(out.spaces[0].extraOnSpace, 7);
  assert.strictEqual(out.window.other, 1);
});

test('a newer schema is read but never rewritten', async () => {
  const text = JSON.stringify({ kind: 'device-state', schema: 99, spaces: [{ id: 's', name: 'N' }] });
  const f = mem.create({ 'device-state.json': text, 'settings.json': JSON.stringify({ kind: 'settings', schema: 5, settings: { a: 1 } }) });
  const s = mk(f);
  const a = await s.load();
  assert.ok(a.deviceReadOnly && a.settingsReadOnly);
  assert.deepStrictEqual((await s.saveDevice()), { skipped: true });
  assert.deepStrictEqual((await s.saveSettings()), { skipped: true });
  assert.strictEqual(f.files.get('device-state.json'), text);
  assert.deepStrictEqual(f.writes, []);
});

test('a damaged file is kept aside under another name and the app starts fresh', async () => {
  problems.length = 0;
  const f = mem.create({ 'settings.json': '{ not json' });
  const a = await mk(f).load();
  assert.ok(a.freshSettings);
  assert.strictEqual(f.files.get('settings.bad.json'), '{ not json');
  assert.ok(problems.length >= 1);
});

test('settings keep five rolling older versions', async () => {
  let clock = 0;
  const f = mem.create();
  const s = SS.create(f, { ids: ids.create(), now: () => clock });
  const a = await s.load();
  for (let i = 1; i <= 8; i++) { clock += 11 * 60 * 1000; a.settings.settings.n = i; await s.saveSettings(); }
  assert.strictEqual(JSON.parse(f.files.get('settings.json')).settings.n, 8);
  assert.strictEqual(JSON.parse(f.files.get('settings.1.json')).settings.n, 7);
  assert.strictEqual(JSON.parse(f.files.get('settings.5.json')).settings.n, 3);
  assert.ok(!f.files.has('settings.6.json'));
});

test('a failed write leaves the previous file and reports the failure', async () => {
  const f = mem.create();
  const s = mk(f);
  const a = await s.load();
  await s.saveDevice();
  const before = f.files.get('device-state.json');
  a.device.tabs.push({ kind: 'gel' });
  f.failWrites = 1;
  await assert.rejects(() => s.saveDevice());
  assert.strictEqual(f.files.get('device-state.json'), before);
  await s.saveDevice();                                   // and the next write works
  assert.strictEqual(JSON.parse(f.files.get('device-state.json')).tabs.length, 1);
});

test('migration steps are pure: the input is not changed and the same input gives the same output', () => {
  const table = { 1: (s, ctx) => { s.added = ctx.mintId(); return s; } };
  const input = Object.freeze({ kind: 'x', schema: 1 });
  let n = 0; const ctx = { mintId: () => 'id' + (++n) };
  const a = DS.runMigrations(input, table, 2, ctx);
  n = 0;
  const b = DS.runMigrations(input, table, 2, ctx);
  assert.deepStrictEqual(a, b);
  assert.strictEqual(a.schema, 2);
  assert.strictEqual(input.schema, 1);
});

test('old shapes of every key are understood (each real release)', () => {
  const keys = {
    'clonebio.spaces': JSON.stringify([{ id: 's1', name: 'Bench', hue: 200 }, { id: 's17', name: 'B2', color: 'hsl(1 2% 3%)' }]),
    'clonebio.pinned': JSON.stringify(['/a/b.gb', 'name:Untitled']),
    'clonebio.clean': '1',
    'clonebio.sidebar': 'false',
    'clonebio.theme': 'dark',
    'clonebio.setting.dam': 'true',
    'clonebio.setting.enzymeLists': JSON.stringify([{ id: 'x', name: 'Mine', enzymes: ['EcoRI'] }]),
    'clonebio.pcrConditions': JSON.stringify({ naMM: 40 }),
    'clonebio.cellcount': JSON.stringify({ st: { preset: 'dark' }, conc: { ul: 5 } }),           // the first release of the counter: no version, conc ignored
    'clonebio.mapAbove': '1', 'clonebio.spaced': '0', 'clonebio.layout': 'map', 'clonebio.split': '0.5', 'clonebio.dockH': '220',
    'clonebio.session': JSON.stringify({ items: [{ k: 'doc', name: 'p', path: null, dirty: false, doc: { name: 'p', seq: 'ACGT', features: [], primers: [], meta: {} } }, { k: 'gel', name: 'Simulate Gel' }, { k: 'nonsense' }], active: 0 })
  };
  const p = LK.parse(keys);
  assert.strictEqual(p.spaces[0].color, 'hsl(200 58% 56%)');
  assert.strictEqual(p.spaces[1].color, 'hsl(1 2% 3%)');
  assert.deepStrictEqual(p.pins, ['/a/b.gb']);
  assert.deepStrictEqual(p.namePins, ['Untitled']);
  assert.strictEqual(p.settings.dam, true);
  assert.deepStrictEqual(p.cellcount, { v: 2, st: { preset: 'dark' }, conc: {} });
  assert.strictEqual(p.window.dockH, 220);
  assert.strictEqual(p.window.sidebar, false);
  assert.strictEqual(p.ui.spaced, '0');
  assert.strictEqual(p.theme, 'dark');
  assert.strictEqual(p.session.items.length, 2);
  assert.ok(p.problems.some(x => /not understood/.test(x.message)));
  const gen = ids.create();
  const built = LK.buildState(p, { mintId: () => gen.next() });
  assert.ok(built.device.spaces.every(z => ids.isValid(z.id)));
  assert.strictEqual(built.spaceIds.size, 2);
  assert.strictEqual(built.settings.cellcount.v, 2);
  const { state } = DS.loadDevice(built.device, { mintId: () => gen.next() });
  assert.strictEqual(state.spaces.length, 2);
});

test('a corrupt key is skipped and named, the others are still read', () => {
  const p = LK.parse({ 'clonebio.session': '{oops', 'clonebio.setting.dam': 'true' });
  assert.strictEqual(p.session, null);
  assert.strictEqual(p.settings.dam, true);
  assert.deepStrictEqual(p.problems.map(x => x.key), ['clonebio.session']);
});
