// Packaged-app smoke check (Wave 0 spec 03, R21). Only active when the environment variable CLONEBIO_SMOKE_OUT names a file: the app then waits
// until its first screen is drawn, opens the bundled example plasmid, writes a small JSON report to that file and quits. It reads nothing
// of the user's, opens no network connection and does nothing when the variable is not set (an ordinary start never reaches it).
'use strict';
const fs = require('node:fs');

// win: the BrowserWindow; app: Electron's app. Returns nothing; failures are written to the report instead of thrown.
function start(app, getWin) {
  const out = process.env.CLONEBIO_SMOKE_OUT;
  if (!out) return;
  const started = Date.now();
  const report = { ok: false, platform: process.platform, arch: process.arch, packaged: app.isPackaged, version: app.getVersion(), electron: process.versions.electron };
  const finish = () => { try { report.ms = Date.now() - started; fs.writeFileSync(out, JSON.stringify(report)); } catch (_) { /* nothing more can be done */ } setTimeout(() => app.quit(), 200); };
  const wait = ms => new Promise(r => setTimeout(r, ms));
  (async () => {
    try {
      let w = null;
      for (let i = 0; i < 300 && !w; i++) { w = getWin(); if (!w || w.isDestroyed()) w = null; if (!w) await wait(100); }
      if (!w) throw new Error('no window');
      let ready = false;
      for (let i = 0; i < 300 && !ready; i++) {
        ready = await w.webContents.executeJavaScript("document.readyState === 'complete' && !!document.querySelector('#tabbar') && !!document.querySelector('#sb-space-name') && document.querySelector('#sb-space-name').textContent.length > 0", true).catch(() => false);
        if (!ready) await wait(100);
      }
      if (!ready) throw new Error('the first screen was not drawn');
      report.screen = true;
      report.example = await w.webContents.executeJavaScript("(function () { var CB = window.CloneBio; var d = CB.formats.parseGenBank(CB.examples.PLASMID_GB)[0]; return { bases: d.seq.length, features: d.features.length, circular: !!d.circular }; })()", true);
      report.ok = !!(report.example && report.example.bases > 1000);
      if (!report.ok) throw new Error('the bundled example did not open');
    } catch (e) { report.error = String(e && e.message || e); }
    finish();
  })();
}
module.exports = { start };
