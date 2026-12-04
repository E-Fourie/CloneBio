const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const S = require('../electron/savefile.js');

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'cb-save-'));
const rm = d => fs.rmSync(d, { recursive: true, force: true });
const stampOf = f => { const b = fs.readFileSync(f), st = fs.statSync(f); return { size: st.size, mtimeMs: st.mtimeMs, sha256: S.sha256(b) }; };
const fresh = dir => ({ backupDir: path.join(dir, 'backups'), session: { known: new Map() }, retryDelays: [1, 1, 1] });
const strays = dir => fs.readdirSync(dir).filter(n => n.endsWith('.tmp'));

test('saves over an existing file, returns a new stamp, leaves no temporary file', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD');
    const r = await S.saveFileSafely(f, 'NEW', Object.assign(fresh(d), { baseline: stampOf(f) }));
    assert.strictEqual(r.status, 'ok');
    assert.strictEqual(fs.readFileSync(f, 'utf8'), 'NEW');
    assert.strictEqual(r.stamp.sha256, S.sha256(Buffer.from('NEW')));
    assert.deepStrictEqual(strays(d), []);
  } finally { rm(d); }
});

test('creates a new file when there is none', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'new.gb');
    const r = await S.saveFileSafely(f, 'HELLO', fresh(d));
    assert.strictEqual(r.status, 'ok'); assert.strictEqual(fs.readFileSync(f, 'utf8'), 'HELLO');
  } finally { rm(d); }
});

test('a file changed by another program since it was read is not overwritten', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD');
    const base = stampOf(f);
    fs.writeFileSync(f, 'THEIRS-DIFFERENT');
    const r = await S.saveFileSafely(f, 'MINE', Object.assign(fresh(d), { baseline: base }));
    assert.strictEqual(r.status, 'conflict');
    assert.strictEqual(fs.readFileSync(f, 'utf8'), 'THEIRS-DIFFERENT');
    assert.strictEqual(r.theirs.sha256, S.sha256(Buffer.from('THEIRS-DIFFERENT')));
    assert.deepStrictEqual(strays(d), []);
  } finally { rm(d); }
});

test('only the modification time changed (a sync tool touching it): the save goes ahead', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'SAME');
    const base = stampOf(f);
    fs.utimesSync(f, new Date(Date.now() + 5000), new Date(Date.now() + 5000));
    const r = await S.saveFileSafely(f, 'MINE', Object.assign(fresh(d), { baseline: base }));
    assert.strictEqual(r.status, 'ok');
  } finally { rm(d); }
});

test('"replace it anyway" overwrites a changed file and keeps their version as a backup', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD');
    const base = stampOf(f);
    fs.writeFileSync(f, 'THEIRS');
    const o = fresh(d);
    const r = await S.saveFileSafely(f, 'MINE', Object.assign(o, { baseline: base, force: true }));
    assert.strictEqual(r.status, 'ok');
    assert.strictEqual(fs.readFileSync(f, 'utf8'), 'MINE');
    assert.ok(r.backup && fs.readFileSync(r.backup, 'utf8') === 'THEIRS');
  } finally { rm(d); }
});

test('the version on disk is backed up once, not on every save', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'V1');
    const o = fresh(d);
    let r = await S.saveFileSafely(f, 'V2', Object.assign({}, o, { baseline: stampOf(f) }));
    assert.ok(r.backup);
    r = await S.saveFileSafely(f, 'V3', Object.assign({}, o, { baseline: r.stamp }));
    assert.strictEqual(r.status, 'ok'); assert.strictEqual(r.backup, null);       // V2 was written by us in this run
    const dir = path.join(o.backupDir, S.fileKey(fs.realpathSync.native(f)));
    assert.deepStrictEqual(fs.readdirSync(dir).length, 1);
    assert.strictEqual(fs.readFileSync(path.join(dir, fs.readdirSync(dir)[0]), 'utf8'), 'V1');
  } finally { rm(d); }
});

test('old backups are pruned to the newest ten', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb');
    const o = fresh(d);
    let t = Date.now();
    for (let i = 0; i < 14; i++) {
      fs.writeFileSync(f, 'EXTERNAL-' + i);                                 // another program changes it each time
      const r = await S.saveFileSafely(f, 'MINE-' + i, Object.assign({}, o, { force: true, now: () => new Date(t += 1000) }));
      assert.strictEqual(r.status, 'ok');
    }
    const dir = path.join(o.backupDir, S.fileKey(fs.realpathSync.native(f)));
    assert.ok(fs.readdirSync(dir).length <= S.BACKUP_KEEP);
  } finally { rm(d); }
});

test('a read-only file is not touched', { skip: process.platform === 'win32' }, async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'KEEP'); fs.chmodSync(f, 0o444);
    const r = await S.saveFileSafely(f, 'NEW', fresh(d));
    assert.strictEqual(r.status, 'readonly');
    assert.strictEqual(fs.readFileSync(f, 'utf8'), 'KEEP');
  } finally { try { fs.chmodSync(path.join(d, 'a.gb'), 0o644); } catch (_) {} rm(d); }
});

test('a folder that cannot be written stops the save', { skip: process.platform === 'win32' || (process.getuid && process.getuid() === 0) }, async () => {
  const d = tmp(); try {
    const sub = path.join(d, 'ro'); fs.mkdirSync(sub); const f = path.join(sub, 'a.gb'); fs.writeFileSync(f, 'KEEP'); fs.chmodSync(sub, 0o555);
    const r = await S.saveFileSafely(f, 'NEW', fresh(d));
    assert.strictEqual(r.status, 'nodirwrite');
    assert.strictEqual(fs.readFileSync(f, 'utf8'), 'KEEP');
  } finally { try { fs.chmodSync(path.join(d, 'ro'), 0o755); } catch (_) {} rm(d); }
});

test('a link to a file is followed: the real file changes and the link stays a link', { skip: process.platform === 'win32' }, async () => {
  const d = tmp(); try {
    const real = path.join(d, 'real.gb'), link = path.join(d, 'link.gb'); fs.writeFileSync(real, 'OLD'); fs.symlinkSync(real, link);
    const r = await S.saveFileSafely(link, 'NEW', fresh(d));
    assert.strictEqual(r.status, 'ok');
    assert.ok(fs.lstatSync(link).isSymbolicLink());
    assert.strictEqual(fs.readFileSync(real, 'utf8'), 'NEW');
  } finally { rm(d); }
});

test('the file permissions survive the replace', { skip: process.platform === 'win32' }, async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD'); fs.chmodSync(f, 0o640);
    await S.saveFileSafely(f, 'NEW', fresh(d));
    assert.strictEqual(fs.statSync(f).mode & 0o777, 0o640);
  } finally { rm(d); }
});

test('macOS: Finder tags and other extended attributes survive the replace', { skip: process.platform !== 'darwin' }, async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD');
    execFileSync('/usr/bin/xattr', ['-w', 'com.example.cloneBioTest', 'kept', f]);
    const r = await S.saveFileSafely(f, 'NEW', fresh(d));
    assert.strictEqual(r.status, 'ok');
    assert.strictEqual(execFileSync('/usr/bin/xattr', ['-p', 'com.example.cloneBioTest', f]).toString().trim(), 'kept');
  } finally { rm(d); }
});

test('a change that sneaks in between the check and the replace is caught, nothing written, no stray file', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD');
    const r = await S.saveFileSafely(f, 'MINE', Object.assign(fresh(d), { baseline: stampOf(f), afterCheck: () => { fs.writeFileSync(f, 'SNEAKY-LONGER'); } }));
    assert.strictEqual(r.status, 'conflict');
    assert.strictEqual(fs.readFileSync(f, 'utf8'), 'SNEAKY-LONGER');
    assert.deepStrictEqual(strays(d), []);
  } finally { rm(d); }
});

test('a backup that cannot be made stops the save, unless the person says to go on without one', async () => {
  const d = tmp(); try {
    const f = path.join(d, 'a.gb'); fs.writeFileSync(f, 'OLD');
    const blocker = path.join(d, 'not-a-folder'); fs.writeFileSync(blocker, 'x');
    const o = { backupDir: path.join(blocker, 'backups'), session: { known: new Map() }, retryDelays: [1] };
    let r = await S.saveFileSafely(f, 'NEW', o);
    assert.strictEqual(r.status, 'backup-failed'); assert.strictEqual(fs.readFileSync(f, 'utf8'), 'OLD');
    r = await S.saveFileSafely(f, 'NEW', Object.assign({}, o, { skipBackup: true }));
    assert.strictEqual(r.status, 'ok'); assert.strictEqual(fs.readFileSync(f, 'utf8'), 'NEW');
  } finally { rm(d); }
});

test('the byte-order mark and line ends of the original are kept', () => {
  const crlf = Buffer.from('﻿LOCUS x\r\nORIGIN\r\n', 'utf8');
  const st = S.styleOf(crlf);
  assert.deepStrictEqual(st, { bom: true, eol: '\r\n' });
  const out = S.applyStyle('LOCUS y\nORIGIN\n', st);
  assert.deepStrictEqual([...out.subarray(0, 3)], [0xEF, 0xBB, 0xBF]);
  assert.strictEqual(out.subarray(3).toString('utf8'), 'LOCUS y\r\nORIGIN\r\n');
  assert.deepStrictEqual(S.styleOf(Buffer.from('a\nb\n')), { bom: false, eol: '\n' });
  assert.strictEqual(S.applyStyle('a\nb', { bom: false, eol: '\n' }).toString(), 'a\nb');
});
