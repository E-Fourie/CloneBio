// Wave 0 spec 01, step 10: the cleanup of the old copy. Only the app-data `legacy` folder is removed, only after the rescue is done.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const C = require('../electron/legacy-cleanup.js');

function setup(done) {
  const base = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-clean-'));
  const userData = path.join(base, 'userData'), docs = path.join(base, 'Documents');
  fs.mkdirSync(path.join(userData, 'legacy'), { recursive: true });
  fs.mkdirSync(docs, { recursive: true });
  fs.writeFileSync(path.join(userData, 'legacy', 'localstorage-x.json'), '{"keys":{}}');
  fs.writeFileSync(path.join(userData, 'device-state.json'), '{}');
  const rec = path.join(docs, 'Recovered.gb'); fs.writeFileSync(rec, 'LOCUS');
  fs.writeFileSync(path.join(userData, 'migrations.json'), JSON.stringify({ legacySession: { state: done ? 'done' : 'in-progress', report: { recovered: [{ name: 'p1', file: rec }, { name: 'gone', file: path.join(docs, 'missing.gb') }] } } }));
  return { base, userData, rec };
}

test('info lists the recovered files that still exist and the size of the old copy', () => {
  const s = setup(true);
  const i = C.info(s.userData);
  assert.strictEqual(i.done, true);
  assert.deepStrictEqual(i.recovered.map(r => r.name), ['p1']);
  assert.strictEqual(i.files, 1);
  assert.ok(i.bytes > 0 && i.folder === path.join(s.userData, 'legacy'));
});

test('remove deletes only the legacy folder; the recovered files, the device state and the journal stay', () => {
  const s = setup(true);
  const r = C.remove(s.userData);
  assert.deepStrictEqual([r.deleted, r.files], [true, 1]);
  assert.ok(!fs.existsSync(path.join(s.userData, 'legacy')));
  assert.ok(fs.existsSync(s.rec) && fs.existsSync(path.join(s.userData, 'device-state.json')) && fs.existsSync(path.join(s.userData, 'migrations.json')));
  assert.strictEqual(C.remove(s.userData).deleted, true, 'a second call has nothing left and still succeeds');
});

test('remove refuses while the rescue has not finished', () => {
  const s = setup(false);
  const r = C.remove(s.userData);
  assert.strictEqual(r.deleted, false);
  assert.ok(fs.existsSync(path.join(s.userData, 'legacy', 'localstorage-x.json')));
});

test('a link in place of the folder is never followed', () => {
  const s = setup(true);
  fs.rmSync(path.join(s.userData, 'legacy'), { recursive: true });
  const target = path.join(s.base, 'elsewhere'); fs.mkdirSync(target); fs.writeFileSync(path.join(target, 'keep.txt'), 'x');
  try { fs.symlinkSync(target, path.join(s.userData, 'legacy')); } catch (_) { return; }       // no link rights here: nothing to test
  const r = C.remove(s.userData);
  assert.strictEqual(r.deleted, false);
  assert.ok(fs.existsSync(path.join(target, 'keep.txt')));
});
