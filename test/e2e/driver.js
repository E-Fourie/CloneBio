// Runs the real desktop app (electron/main.js) in an Electron process and drives its page with a scenario. Used by test/e2e/run.js;
// it is not part of the default `node --test`.
//
//   electron test/e2e/driver.js <scenario file> <phase number>
//
// Environment: CLONEBIO_E2E_USER_DATA (the app-data folder), CLONEBIO_E2E_DOCUMENTS (stands in for the Documents folder).
// A scenario is { phases: [async ctx => {...}, ...] }; each phase is one launch of the app, all sharing the same folders.
// ctx: { win, run(js), sleep(ms), waitFor(js, ms), dialogs, dirs, electron }, where dialogs stubs the native dialogs:
//   ctx.dialogs.message = (options) => buttonIndex      ctx.dialogs.open = () => [paths]      ctx.dialogs.save = () => path
// `node --test` also walks this folder: these files only run when started on purpose
if (process.env.NODE_TEST_CONTEXT) return;
const path = require('node:path');
const assert = require('node:assert');
const { app, BrowserWindow, dialog, shell } = require('electron');
const fs = require('node:fs');

const userData = process.env.CLONEBIO_E2E_USER_DATA, documents = process.env.CLONEBIO_E2E_DOCUMENTS;
if (!userData) { console.error('CLONEBIO_E2E_USER_DATA is not set'); process.exit(2); }
app.setPath('userData', userData);
if (documents) app.setPath('documents', documents);

const dialogs = { message: () => 0, open: () => [], save: () => null, shown: [] };
dialog.showMessageBox = async (a, b) => { const o = b || a; dialogs.shown.push(o); return { response: dialogs.message(o), checkboxChecked: false }; };
dialog.showMessageBoxSync = (a, b) => { const o = b || a; dialogs.shown.push(o); return dialogs.message(o); };
dialog.showOpenDialog = async (a, b) => { const o = b || a; const p = dialogs.open(o); return { canceled: !p || !p.length, filePaths: p || [] }; };
dialog.showSaveDialog = async (a, b) => { const o = b || a; const p = dialogs.save(o); return { canceled: !p, filePath: p || undefined }; };

// the system trash is not touched by tests: a trashed file is simply deleted
shell.trashItem = async p => { fs.unlinkSync(p); };

const scenario = require(path.resolve(process.argv[2]));
const phase = Number(process.argv[3] || 0);
const sleep = ms => new Promise(r => setTimeout(r, ms));

const appRoot = process.env.CLONEBIO_E2E_APP_ROOT || path.join(__dirname, '..', '..');
const mainModule = require(path.join(appRoot, 'electron', 'main.js'));

app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  const t0 = Date.now();
  while (!win() && Date.now() - t0 < 15000) await sleep(100);
  const w = win();
  const errors = [];
  w.webContents.on('console-message', (_e, level, message) => { if (level >= 3) errors.push(message); });
  const run = js => w.webContents.executeJavaScript(js, true);
  const waitFor = async (js, ms) => { const end = Date.now() + (ms || 8000); for (;;) { const v = await run(js).catch(() => null); if (v) return v; if (Date.now() > end) throw new Error('Timed out waiting for: ' + js); await sleep(100); } };
  // the app is ready when it has drawn its first tab list
  await waitFor("!!document.querySelector('#tabbar') && document.readyState === 'complete' && !!document.querySelector('#sb-space-name') && document.querySelector('#sb-space-name').textContent.length > 0");
  let failed = null;
  try { await scenario.phases[phase]({ win: w, run, sleep, waitFor, dialogs, assert, errors, dirs: { userData, documents }, electron: require('electron'), main: mainModule }); }
  catch (e) { failed = e; }
  if (failed) { console.error('E2E FAIL phase ' + phase + ': ' + (failed.stack || failed)); if (errors.length) console.error('Page errors:\n' + errors.join('\n')); }
  else console.log('E2E PASS phase ' + phase + (errors.length ? ' (page errors: ' + errors.join(' | ') + ')' : ''));
  setTimeout(() => process.exit(failed ? 1 : 0), 300);
});
