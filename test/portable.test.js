// Spec 01 step 9: the portable marker, paths kept relative to the exe, and the Windows file-name and path rules.
// Windows itself is not available here: every rule takes the platform as a parameter and is tested for both systems; what needs a real
// Windows machine is listed in test/e2e/README.md.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const portable = require('../electron/portable.js');
const rootsLib = require('../electron/roots.js');
const stateFiles = require('../electron/statefiles.js');
const savefile = require('../electron/savefile.js');
const sidecarHost = require('../electron/sidecar-host.js');
const rules = require('../app/js/core/pathrules.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const treeHash = dir => {
  const h = crypto.createHash('sha256');
  const walk = d => { for (const n of fs.readdirSync(d).sort()) { const p = path.join(d, n), st = fs.lstatSync(p); h.update(path.relative(dir, p) + (st.isDirectory() ? '/' : ':' + fs.readFileSync(p).toString('base64'))); if (st.isDirectory()) walk(p); } };
  walk(dir); return h.digest('hex');
};
const fakeApp = () => { const set = {}; return { set, setPath: (k, v) => { set[k] = v; } }; };

test('the marker file beside the exe opts in; without it the exe behaves like the installed one and writes nothing next to itself', () => {
  const exe = tmp('cb-portable-');
  try {
    assert.deepStrictEqual(portable.plan({}), { portable: false, reason: 'not a portable build' });
    const before = treeHash(exe);
    const app = fakeApp();
    assert.deepStrictEqual(portable.apply(app, { PORTABLE_EXECUTABLE_DIR: exe }), { portable: false });
    assert.deepStrictEqual(app.set, {}, 'no paths were changed');
    assert.strictEqual(treeHash(exe), before, 'nothing was written beside the exe');
    fs.writeFileSync(path.join(exe, 'CloneBio.portable'), '');
    const st = portable.apply(app, { PORTABLE_EXECUTABLE_DIR: exe });
    assert.deepStrictEqual([st.portable, st.dir], [true, path.join(exe, 'CloneBioData')]);
    assert.deepStrictEqual(app.set, { userData: path.join(exe, 'CloneBioData'), sessionData: path.join(exe, 'CloneBioData', 'Chromium') }, 'the data folder and the browser profile both move');
    assert.ok(fs.statSync(path.join(exe, 'CloneBioData', 'Chromium')).isDirectory());
    assert.deepStrictEqual(fs.readdirSync(path.join(exe, 'CloneBioData')), ['Chromium'], 'the write test left nothing behind');
  } finally { fs.rmSync(exe, { recursive: true, force: true }); }
});

test('the marker names the folder on its first line, relative to the exe; comments, a byte-order mark and Windows line ends are fine', () => {
  const exe = tmp('cb-portable-');
  try {
    const plan = text => { fs.writeFileSync(path.join(exe, 'CloneBio.portable'), text); return portable.plan({ PORTABLE_EXECUTABLE_DIR: exe }).dir; };
    assert.strictEqual(plan('\uFEFFlab data\r\nignored second line\r\n'), path.join(exe, 'lab data'));
    assert.strictEqual(plan('# where the data goes\n\nsub/Data\n'), path.join(exe, 'sub', 'Data'));
    assert.strictEqual(plan('   \n'), path.join(exe, 'CloneBioData'));
    assert.strictEqual(plan('bad\u0000name'), path.join(exe, 'CloneBioData'), 'a control character falls back to the default');
  } finally { fs.rmSync(exe, { recursive: true, force: true }); }
});

// An ordinary file stands where CloneBioData has to go, so the folder cannot be made on any system. chmod was used here
// before: it does nothing to a folder on Windows, where the write then succeeded and this branch was never reached.
test('a data folder that cannot be written is said plainly, and the usual place is used for that run', () => {
  const exe = tmp('cb-portable-');
  try {
    fs.writeFileSync(path.join(exe, 'CloneBio.portable'), '');
    fs.writeFileSync(path.join(exe, 'CloneBioData'), 'a file, so no folder of that name can be made here');
    const app = fakeApp();
    const st = portable.apply(app, { PORTABLE_EXECUTABLE_DIR: exe });
    assert.strictEqual(st.portable, false);
    assert.match(st.problem, /cannot be written/);
    assert.deepStrictEqual(app.set, {});
  } finally { fs.rmSync(exe, { recursive: true, force: true }); }
});

test('a path on the exe\'s drive is kept relative and made whole again, so a changed drive letter does not matter; another drive is kept as it is', () => {
  const state = { portable: true, exeDir: 'E:\\tools\\CloneBio' };
  const m = portable.mapper(state, { platform: 'win32' });
  assert.strictEqual(m.mapOut('E:\\seqs\\cloning'), 'rel:../../seqs/cloning');
  assert.strictEqual(m.mapOut('e:\\tools\\CloneBio\\CloneBioData\\x.gb'), 'rel:CloneBioData/x.gb');
  assert.strictEqual(m.mapOut('D:\\elsewhere\\x.gb'), 'D:\\elsewhere\\x.gb', 'another drive is stored as it is');
  assert.strictEqual(m.mapOut('relative.gb'), 'relative.gb');
  assert.strictEqual(m.mapIn('D:\\elsewhere\\x.gb'), 'D:\\elsewhere\\x.gb');
  // the stick comes back as drive F:
  const m2 = portable.mapper({ portable: true, exeDir: 'F:\\tools\\CloneBio' }, { platform: 'win32' });
  assert.strictEqual(m2.mapIn(m.mapOut('E:\\seqs\\cloning')), 'F:\\seqs\\cloning');
  assert.strictEqual(m2.mapIn('rel:CloneBioData/x.gb'), 'F:\\tools\\CloneBio\\CloneBioData\\x.gb');
  const plain = portable.mapper({ portable: false });
  assert.strictEqual(plain.mapOut('C:\\a'), 'C:\\a');
  assert.strictEqual(plain.mapIn('rel:a'), 'rel:a', 'without the marker nothing is mapped');
});

test('every path in the saved arrangement is mapped, and the input is not changed', () => {
  const ds = { schema: 1, spaces: [{ id: 's', name: 'x', folders: [{ rootId: 'r', path: '/a/b' }] }], tabs: [{ kind: 'doc', path: '/a/b/c.gb' }, { kind: 'doc', draft: '/a/d.gb' }, { kind: 'gel' }], pins: [{ path: '/a/b/c.gb', seqId: 'x' }], window: { sidebar: true } };
  const copy = JSON.stringify(ds);
  const out = portable.mapDeviceState(ds, p => 'M' + p);
  assert.strictEqual(JSON.stringify(ds), copy);
  assert.deepStrictEqual([out.spaces[0].folders[0].path, out.tabs[0].path, out.tabs[1].draft, out.pins[0].path, out.pins[0].seqId, out.window.sidebar], ['M/a/b', 'M/a/b/c.gb', 'M/a/d.gb', 'M/a/b/c.gb', 'x', true]);
});

test('roots.json and device-state.json keep paths on the stick relative, and a copied or re-lettered stick still finds its folders', () => {
  const base = tmp('cb-stick-');
  try {
    const stickA = path.join(base, 'driveE'), stickB = path.join(base, 'driveF');
    const exe = path.join(stickA, 'tools'), data = path.join(exe, 'CloneBioData'), seqs = path.join(stickA, 'seqs');
    fs.mkdirSync(data, { recursive: true }); fs.mkdirSync(seqs, { recursive: true }); fs.writeFileSync(path.join(seqs, 'a.gb'), 'x');
    const same = (a, b) => a.startsWith(stickA) && b.startsWith(stickA);        // one volume: the stick
    const mapA = portable.mapper({ portable: true, exeDir: exe }, { sameVolume: same });
    let n = 0;
    const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'r' + (++n), mapOut: mapA.mapOut, mapIn: mapA.mapIn }).load();
    roots.addFolder(seqs);
    const rawRoots = JSON.parse(fs.readFileSync(path.join(data, 'roots.json'), 'utf8'));
    assert.strictEqual(rawRoots.folders[0].path, 'rel:../seqs');
    // the arrangement: written by the page with whole paths, stored relative, read back whole
    const sf = stateFiles.create(data, { mapOut: mapA.mapOut, mapIn: mapA.mapIn });
    const ds = { kind: 'device-state', schema: 1, deviceId: 'x', spaces: [{ id: 's', name: 'Bench', color: 'c', folders: [{ rootId: 'r1', path: seqs }] }], tabs: [{ kind: 'doc', path: path.join(seqs, 'a.gb') }], pins: [{ path: path.join(seqs, 'a.gb') }], window: {} };
    return sf.write('device-state.json', JSON.stringify(ds, null, 2) + '\n').then(async () => {
      const onDisk = JSON.parse(fs.readFileSync(path.join(data, 'device-state.json'), 'utf8'));
      assert.deepStrictEqual([onDisk.spaces[0].folders[0].path, onDisk.tabs[0].path, onDisk.pins[0].path], ['rel:../seqs', 'rel:../seqs/a.gb', 'rel:../seqs/a.gb']);
      assert.deepStrictEqual(JSON.parse(await sf.read('device-state.json')), ds, 'the page sees whole paths');
      await sf.write('settings.json', JSON.stringify({ kind: 'settings', schema: 1, settings: { x: seqs } }));
      // read as JSON, not as a substring of the file: on Windows a path's backslashes are doubled in JSON text, so a raw search for it never matched
      assert.strictEqual(JSON.parse(fs.readFileSync(path.join(data, 'settings.json'), 'utf8')).settings.x, seqs, 'settings are not touched');
      // the whole stick is copied to another drive: the same relative paths lead to the new place
      fs.cpSync(stickA, stickB, { recursive: true });
      const exeB = path.join(stickB, 'tools'), dataB = path.join(exeB, 'CloneBioData');
      const mapB = portable.mapper({ portable: true, exeDir: exeB }, { sameVolume: (a, b) => a.startsWith(stickB) && b.startsWith(stickB) });
      const rootsB = rootsLib.create({ file: path.join(dataB, 'roots.json'), mintId: () => 'x', mapOut: mapB.mapOut, mapIn: mapB.mapIn }).load();
      assert.deepStrictEqual(rootsB.folders().map(f => [f.path, f.exists]), [[path.join(stickB, 'seqs'), true]]);
      const sfB = stateFiles.create(dataB, { mapOut: mapB.mapOut, mapIn: mapB.mapIn });
      const back = JSON.parse(await sfB.read('device-state.json'));
      assert.strictEqual(back.tabs[0].path, path.join(stickB, 'seqs', 'a.gb'));
      assert.strictEqual(rootsB.allows(path.join(stickB, 'seqs', 'a.gb')), true);
    });
  } finally { /* the folder is removed after the promise settles */ process.on('exit', () => fs.rmSync(base, { recursive: true, force: true })); }
});

test('file and folder names for each system: reserved names, trailing dots and spaces, forbidden characters, length, Unicode', () => {
  const W = n => rules.checkName(n, 'win32'), M = n => rules.checkName(n, 'darwin');
  for (const bad of ['CON', 'con', 'PRN.txt', 'aux.gb', 'NUL', 'COM1', 'com9.fa', 'LPT3.x', 'a.', 'a ', 'a<b', 'a>b', 'a:b', 'a"b', 'a/b', 'a\\b', 'a|b', 'a?b', 'a*b', 'x\u0001y', '', '.', '..', 'a'.repeat(256)]) assert.strictEqual(W(bad).ok, false, 'Windows refuses ' + JSON.stringify(bad));
  for (const good of ['CONSOLE', 'COM10', 'comx.gb', 'pUC19.gb', 'plasmid µ.gb', 'a b.gb', '日本.gb', 'a.b.c', 'LPT.txt', 'con-1.txt', 'a'.repeat(255)]) assert.strictEqual(W(good).ok, true, 'Windows accepts ' + JSON.stringify(good));
  for (const bad of ['a/b', 'a:b', '', '.', '..', 'x\u0000', 'é'.repeat(130)]) assert.strictEqual(M(bad).ok, false, 'a Mac refuses ' + JSON.stringify(bad));
  for (const good of ['CON', 'a.', 'a b', 'a\\b', 'a*b', 'é'.repeat(100)]) assert.strictEqual(M(good).ok, true, 'a Mac accepts ' + JSON.stringify(good));
  assert.match(W('NUL').reason, /keeps for itself/);
  // a NFC and a NFD spelling of one name are one name for the comparison
  assert.strictEqual(rules.pathKey('/a/Caf\u00e9.gb', 'darwin'), rules.pathKey('/a/Cafe\u0301.gb', 'darwin'));
  assert.strictEqual(rules.pathKey('C:\\A\\B.gb', 'win32'), rules.pathKey('c:/a/b.GB', 'win32'));
});

test('a name from a record or another system is made safe for this one and keeps its extension', () => {
  const S = (n, p) => rules.safeFileName(n, p);
  assert.strictEqual(S('gel-2026-11-09.tif', 'win32'), 'gel-2026-11-09.tif');
  assert.strictEqual(S('CON.png', 'win32'), '_CON.png');
  assert.strictEqual(S('a:b?.png', 'win32'), 'a_b_.png');
  assert.strictEqual(S('a:b?.png', 'darwin'), 'a_b?.png');
  assert.strictEqual(S('.hidden.gb', 'darwin'), 'hidden.gb');
  assert.ok(S('x'.repeat(400) + '.tiff', 'win32').length <= 105 + 5);
  assert.ok(S('x'.repeat(400) + '.tiff', 'win32').endsWith('.tiff'));
  for (const n of ['CON.png', 'a.', 'NUL', 'x/y.gb', '..', 'AUX.tar.gz']) assert.strictEqual(rules.checkName(S(n, 'win32'), 'win32').ok, true, n);
});

test('a path too long for Windows is said plainly, and the long-path form is used only for long Windows paths', () => {
  const p = (n, drive) => (drive || 'C:\\') + 'a'.repeat(n - 3);
  assert.deepStrictEqual(rules.checkLength(p(259), 'win32'), { ok: true });
  assert.strictEqual(rules.checkLength(p(260), 'win32').ok, false);
  assert.match(rules.checkLength(p(300), 'win32').message, /300 characters/);
  assert.deepStrictEqual(rules.checkLength(p(500), 'darwin'), { ok: true }, 'a Mac has a much longer limit');
  assert.deepStrictEqual(rules.checkLength('\\\\?\\' + p(500), 'win32'), { ok: true }, 'already in the long form');
  assert.strictEqual(rules.longPath('C:\\short\\x.gb', 'win32'), 'C:\\short\\x.gb');
  const long = 'C:\\' + 'folder\\'.repeat(40) + 'file.gb';
  assert.strictEqual(rules.longPath(long, 'win32'), '\\\\?\\' + long);
  assert.strictEqual(rules.longPath('C:/' + 'folder/'.repeat(40) + 'f.gb', 'win32'), '\\\\?\\C:\\' + 'folder\\'.repeat(40) + 'f.gb', 'slashes are made backslashes');
  assert.strictEqual(rules.longPath('\\\\server\\share\\' + 'folder\\'.repeat(40) + 'f.gb', 'win32'), '\\\\?\\UNC\\server\\share\\' + 'folder\\'.repeat(40) + 'f.gb');
  assert.strictEqual(rules.longPath('\\\\?\\' + long, 'win32'), '\\\\?\\' + long, 'not done twice');
  assert.strictEqual(rules.longPath(long, 'darwin'), long);
});

test('Save refuses a path Windows could not write, before touching anything', async () => {
  const dir = tmp('cb-long-');
  try {
    const target = path.join(dir, 'x'.repeat(260) + '.gb');
    const r = await savefile.saveFileSafely(target, 'text', { platform: 'win32', backupDir: path.join(dir, 'b') });
    assert.strictEqual(r.status, 'error');
    assert.match(r.message, /characters/);
    assert.deepStrictEqual(fs.readdirSync(dir), [], 'nothing was made');
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('the app\'s own writes inside the hidden folder go through the long-path form', () => {
  const base = tmp('cb-longside-'), root = path.join(base, 'lab');
  try {
    fs.mkdirSync(root);
    let n = 0;
    const roots = rootsLib.create({ file: path.join(base, 'roots.json'), mintId: () => 'r' + (++n) }).load();
    roots.addFolder(root);
    fs.writeFileSync(path.join(root, 'a.gb'), 'x');
    const seen = [];
    const host = sidecarHost.create({ roots, now: () => 1_700_000_000_000, mintId: () => '0192f4a8-0001-7a52-b8d4-5e0c1f2a9b01', platform: 'win32', hide: () => {}, longPath: p => { seen.push(p); return p; } });
    host.ensure(host.locate(path.join(root, 'a.gb')));
    assert.ok(seen.length > 5 && seen.filter(p => p.includes('.clonebio')).length > 5);
  } finally { fs.rmSync(base, { recursive: true, force: true }); }
});
