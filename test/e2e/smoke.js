// Packaged-app smoke test (Wave 0 spec 03, R21 and R22): starts the real built app, checks that it draws its first screen, opens the bundled
// example plasmid and exits cleanly. It uses the artefacts already built (never a rebuild).
//
//   node test/e2e/smoke.js --platform macOS|Windows|Linux --dist dist [--exe <path to the app executable>]
//
// macOS: dist/mac-universal/CloneBio.app (or mac/, mac-arm64/) is started from inside the bundle; if the .app folder is not there the .dmg
// is mounted and the app inside it is used. Windows: the installed app (--exe), or the portable exe in dist/ (run in place), whichever
// --exe names; with no --exe the unpacked win-unpacked/CloneBio.exe is used. Each run has a temporary profile (--user-data-dir) and a 180 s limit.
// The app writes its own report when CLONEBIO_SMOKE_OUT is set (electron/smoke.js); exit code 0 means it said ok and quit with code 0.
// `node --test` also walks this folder: this file only runs when started on purpose
if (process.env.NODE_TEST_CONTEXT) return;
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');

const arg = n => { const i = process.argv.indexOf('--' + n); return i > 0 ? process.argv[i + 1] : null; };
const platform = arg('platform') || ({ darwin: 'macOS', win32: 'Windows', linux: 'Linux' }[process.platform]);
const dist = path.resolve(arg('dist') || 'dist');
let exe = arg('exe'), mounted = null;

function find(dir, names) { for (const n of names) { const p = path.join(dir, n); if (fs.existsSync(p)) return p; } return null; }
if (!exe) {
  if (platform === 'macOS') {
    let app = null;
    for (const d of ['mac-universal', 'mac-arm64', 'mac']) { app = find(path.join(dist, d), ['CloneBio.app']); if (app) break; }
    if (!app) {
      const dmg = fs.readdirSync(dist).filter(n => n.endsWith('.dmg')).sort().pop();
      if (!dmg) { console.error('SMOKE FAIL: no CloneBio.app and no .dmg in ' + dist); process.exit(1); }
      mounted = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-smoke-mnt-'));
      execFileSync('hdiutil', ['attach', path.join(dist, dmg), '-nobrowse', '-readonly', '-mountpoint', mounted]);
      app = find(mounted, ['CloneBio.app']);
    }
    exe = app && path.join(app, 'Contents', 'MacOS', 'CloneBio');
  } else if (platform === 'Windows') {
    exe = find(path.join(dist, 'win-unpacked'), ['CloneBio.exe']);
  }
}
if (!exe || !fs.existsSync(exe)) { console.error('SMOKE FAIL: the executable was not found (' + exe + ')'); process.exit(1); }

const base = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-smoke-'));
const out = path.join(base, 'report.json');
console.log('SMOKE start: ' + exe);
const child = spawn(exe, ['--user-data-dir=' + path.join(base, 'profile')], { env: Object.assign({}, process.env, { CLONEBIO_SMOKE_OUT: out }), stdio: 'ignore' });
let timedOut = false;
const timer = setTimeout(() => { timedOut = true; child.kill('SIGKILL'); }, 180000);
child.on('exit', (code, signal) => {
  clearTimeout(timer);
  if (mounted) { try { execFileSync('hdiutil', ['detach', mounted, '-force']); } catch (_) { /* leave it */ } }
  let report = null; try { report = JSON.parse(fs.readFileSync(out, 'utf8')); } catch (_) { /* no report */ }
  console.log('SMOKE report: ' + JSON.stringify(report) + ' exit=' + code + (signal ? ' signal=' + signal : ''));
  const ok = !timedOut && report && report.ok && report.packaged !== false && code === 0;
  if (!ok) { console.error('SMOKE FAIL' + (timedOut ? ': timed out after 180 s' : '')); process.exit(1); }
  console.log('SMOKE PASS in ' + report.ms + ' ms (version ' + report.version + ', ' + report.platform + '/' + report.arch + ')');
  process.exit(0);
});
