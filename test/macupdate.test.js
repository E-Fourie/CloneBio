const test = require('node:test');
const { after } = test;
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');
const U = require('../electron/macupdate.js');
const updates = require('../electron/updates.js');

test('the checksum for a file is read from a SHA256SUMS list', () => {
  const sums = 'a'.repeat(64) + '  CloneBio-1.0.0-mac-universal.dmg\n' + 'B'.repeat(64) + ' *CloneBio-1.0.0-win-x64-setup.exe\n';
  assert.strictEqual(U.hashFor(sums, 'CloneBio-1.0.0-mac-universal.dmg'), 'a'.repeat(64));
  assert.strictEqual(U.hashFor(sums, 'CloneBio-1.0.0-win-x64-setup.exe'), 'b'.repeat(64));
  assert.strictEqual(U.hashFor(sums, 'other.dmg'), null);
});
test('the app is replaced where it runs, or in /Applications when it runs from a disk image', () => {
  assert.strictEqual(U.targetBundle('/Users/x/Applications/CloneBio.app/Contents/MacOS/CloneBio'), '/Users/x/Applications/CloneBio.app');
  assert.strictEqual(U.targetBundle('/Volumes/CloneBio 1.0/CloneBio.app/Contents/MacOS/CloneBio'), '/Applications/CloneBio.app');
  assert.strictEqual(U.targetBundle('/private/var/folders/ab/T/AppTranslocation/X/d/CloneBio.app/Contents/MacOS/CloneBio'), '/Applications/CloneBio.app');
});
test('the update check takes the newest release (betas included) and finds the .dmg and its checksum file', async () => {
  const base = updates.PAGE_PREFIX + 'releases/download/';
  const list = [
    { tag_name: 'v0.1.2', draft: false, html_url: updates.PAGE_PREFIX + 'releases/tag/v0.1.2', assets: [] },
    { tag_name: 'v0.2.0', draft: false, prerelease: true, html_url: updates.PAGE_PREFIX + 'releases/tag/v0.2.0', body: 'n', assets: [{ name: 'CloneBio-0.2.0-mac-universal.dmg', browser_download_url: base + 'v0.2.0/CloneBio-0.2.0-mac-universal.dmg' }, { name: 'SHA256SUMS.txt', browser_download_url: base + 'v0.2.0/SHA256SUMS.txt' }] },
    { tag_name: 'v9.9.9', draft: true, assets: [] }
  ];
  const r = await updates.check('0.1.2', async () => ({ ok: true, status: 200, json: async () => list }), { platform: 'darwin' });
  assert.strictEqual(r.state, 'available'); assert.strictEqual(r.version, '0.2.0');
  assert.ok(r.download.endsWith('.dmg')); assert.ok(r.sums.endsWith('SHA256SUMS.txt'));
});

// The real thing, on a Mac: a fake old app is replaced by the app inside a disk image, once the checksum matches.
const mac = process.platform === 'darwin';
const roots = [];                                                   // every temporary folder a test made, removed when the file is done
after(() => { for (const r of roots) fs.rmSync(r, { recursive: true, force: true }); });
function fixture(version) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-upd-test-'));
  roots.push(root);
  const mk = (dir, v) => { fs.mkdirSync(path.join(dir, 'CloneBio.app', 'Contents', 'MacOS'), { recursive: true }); fs.writeFileSync(path.join(dir, 'CloneBio.app', 'Contents', 'VERSION'), v); fs.writeFileSync(path.join(dir, 'CloneBio.app', 'Contents', 'MacOS', 'CloneBio'), '#!/bin/sh\n'); };
  mk(path.join(root, 'apps'), 'old'); mk(path.join(root, 'src'), version);
  const dmg = path.join(root, 'CloneBio-9.0.0-mac-universal.dmg');
  execFileSync('hdiutil', ['create', '-quiet', '-srcfolder', path.join(root, 'src'), '-volname', 'CloneBio', '-format', 'UDZO', dmg]);
  return { root, dmg, exe: path.join(root, 'apps', 'CloneBio.app', 'Contents', 'MacOS', 'CloneBio') };
}
const deadPid = () => { const r = spawnSync('true'); return r.pid; };
const run = async (fx, sumsText, ok = true) => {
  const info = { download: U.PREFIX + 'v9.0.0/CloneBio-9.0.0-mac-universal.dmg', sums: U.PREFIX + 'v9.0.0/SHA256SUMS.txt' };
  let quit = false;
  const p = U.install(info, { exe: fx.exe, pid: deadPid(), tmp: fx.root, noopen: true, quit: () => { quit = true; }, download: async (u, f) => fs.copyFileSync(fx.dmg, f), fetchText: async () => sumsText });
  return { p, get quit() { return quit; } };
};
// The swap is done by a detached shell script, so the test has to wait for it. It counts polls instead of reading a clock (the ceiling is generous: 600 polls).
const waitFor = async (fn, polls = 600) => { for (let i = 0; i < polls; i++) { try { if (fn()) return true; } catch (_) { /* mid-swap */ } await new Promise(r => setTimeout(r, 100)); } return false; };

test('a matching download replaces the installed app', { skip: !mac }, async () => {
  const fx = fixture('new');
  const sums = (await U.sha256File(fx.dmg)) + '  CloneBio-9.0.0-mac-universal.dmg\n';
  const h = await run(fx, sums); await h.p;
  assert.ok(h.quit, 'the app is asked to quit');
  const v = path.join(fx.root, 'apps', 'CloneBio.app', 'Contents', 'VERSION');
  assert.ok(await waitFor(() => fs.readFileSync(v, 'utf8') === 'new'), 'the new app is in place');
  assert.ok(!fs.existsSync(path.join(fx.root, 'apps', 'CloneBio.app.old')), 'the old copy is gone');
});
test('a download that does not match its checksum is not installed', { skip: !mac }, async () => {
  const fx = fixture('new');
  await assert.rejects((await run(fx, 'f'.repeat(64) + '  CloneBio-9.0.0-mac-universal.dmg\n')).p, /checksum/);
  assert.strictEqual(fs.readFileSync(path.join(fx.root, 'apps', 'CloneBio.app', 'Contents', 'VERSION'), 'utf8'), 'old');
});
test('a release that does not list the file in its checksums is not installed', { skip: !mac }, async () => {
  const fx = fixture('new');
  await assert.rejects((await run(fx, 'f'.repeat(64) + '  something-else.dmg\n')).p, /checksum/);
  assert.strictEqual(fs.readFileSync(path.join(fx.root, 'apps', 'CloneBio.app', 'Contents', 'VERSION'), 'utf8'), 'old');
});
