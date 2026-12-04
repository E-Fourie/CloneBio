// CloneBio desktop shell. The renderer is sandboxed and has no Node access; it
// reaches the disk only through the calls exposed in preload.js.
const { app, BrowserWindow, dialog, ipcMain, shell, Menu, nativeTheme } = require('electron');
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');
const EXT = require('./extensions');
const { writeFileAtomic } = require('./atomic.js');
const savefile = require('./savefile.js');
const stateFiles = require('./statefiles.js');
const rootsLib = require('./roots.js');
const draftsLib = require('./drafts-host.js');
const legacyImport = require('./legacy-import.js');
const legacyCleanup = require('./legacy-cleanup.js');
const idpatch = require('../app/js/core/idpatch.js');
const identityLib = require('./identity-host.js');
const sidecarLib = require('./sidecar-host.js');
const versionsLib = require('./versions-host.js');
const portableLib = require('./portable.js');
const crashLib = require('./crashhost.js');
const conflictsLib = require('./conflicts-host.js');
const diskstamp = require('../app/js/store/diskstamp.js');
const pathRules = require('../app/js/core/pathrules.js');
const ids = require('../app/js/core/ids.js').create({ now: () => Date.now(), random: n => new Uint8Array(require('node:crypto').randomBytes(n)) });

// A portable exe with a CloneBio.portable file beside it keeps its data on the same drive. This has to happen before the app is ready and before
// the single-instance lock is taken, because both follow the data folder.
const portableState = portableLib.apply(app, process.env);
const portableMap = portableLib.mapper(portableState);

// Crash reports: a readable text file in the app's own folder, written on this computer and never sent anywhere (see crashhost.js).
const crashHost = crashLib.create({
  dir: path.join(app.getPath('userData'), 'CrashReports'), now: () => Date.now(),
  app: { name: app.getName(), version: app.getVersion(), packaged: app.isPackaged, portable: !!portableState.portable },
  versions: { electron: process.versions.electron, chrome: process.versions.chrome, node: process.versions.node },
  platform: { os: process.platform, arch: process.arch, release: require('node:os').release() },
  scrub: { appRoot: path.join(__dirname, '..'), home: app.getPath('home') },
  notify: r => { try { if (app.isReady()) dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: 'CloneBio ran into a problem.', detail: 'A report was written on this computer. It holds no sequences and has not been sent anywhere. You can find it under Help, Crash Reports.', buttons: ['OK'] }); crashHost.markSeen(r.name); } catch (_) { /* never a second failure */ } }
});
crashHost.install(process, app);

const ALLOWED = new Set(EXT.DIALOG);
const MAX_FILE_BYTES = 200 * 1024 * 1024;
// The app's own top bar is the window's title bar: on a Mac the traffic lights sit inside it, on Windows the
// minimise / maximise / close buttons do. TITLEBAR_H must match the height of .topbar in app.css.
const TITLEBAR_H = 46;
const PAGE_COLORS = {
  light: { bg: '#f6f7f9', bar: '#e7eaef', symbol: '#1c2430' },
  dark: { bg: '#14181f', bar: '#0e1217', symbol: '#e8ecf2' }
};
const currentColors = () => (nativeTheme.shouldUseDarkColors ? PAGE_COLORS.dark : PAGE_COLORS.light);

const OPEN_FILTERS = [
  { name: 'Sequence files', extensions: EXT.DIALOG },
  { name: 'All files', extensions: ['*'] }
];

let win = null;
// Web links open in the person's browser. github.com and ncbi.nlm.nih.gov open at once; any other https address asks first.
const links = require('./links.js');
async function openLink(url) {
  const kind = links.classify(url);
  if (kind === 'refuse') return;
  if (kind === 'ask') {
    const host = new URL(url).hostname;
    const r = await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'question', noLink: true, message: 'Open a link in your web browser?', detail: host + '\n\n' + url, buttons: ['Cancel', 'Open in browser'], defaultId: 0, cancelId: 0 });
    if (r.response !== 1) return;
  }
  shell.openExternal(url);
}
let rendererReady = false;
const outbox = [];        // files read and waiting for the window to be ready
const pendingPaths = [];  // paths received before the app was ready

const extOf = p => path.extname(p).slice(1).toLowerCase();

// ── recently opened files, kept in the app's own folder ──
const MAX_RECENT = 10;
let recent = [];
const recentFile = () => path.join(app.getPath('userData'), 'recent.json');
function loadRecent() {
  try { const r = JSON.parse(fsSync.readFileSync(recentFile(), 'utf8')); if (Array.isArray(r)) recent = r.map(portableMap.mapIn).filter(x => typeof x === 'string' && ALLOWED.has(extOf(x))).slice(0, MAX_RECENT); } catch (_) { recent = []; }
}
function saveRecent() { try { writeFileAtomic(recentFile(), JSON.stringify(recent.map(portableMap.mapOut))); } catch (_) { /* the list is a convenience: carry on without it */ } }
function addRecent(p) {
  if (!ALLOWED.has(extOf(p))) return;
  recent = [p].concat(recent.filter(x => x !== p)).slice(0, MAX_RECENT);
  saveRecent();
  try { app.addRecentDocument(p); } catch (_) { /* not every system has a recent list */ }
  if (app.isReady()) buildMenu();
}
function clearRecent() { recent = []; saveRecent(); try { app.clearRecentDocuments(); } catch (_) { /* ignore */ } buildMenu(); }

// the app's own small files (device-state.json, settings.json) and the folders and files the person has granted (roots.json)
const stateAccess = stateFiles.create(() => app.getPath('userData'), { mapOut: portableMap.mapOut, mapIn: portableMap.mapIn });
const roots = rootsLib.create({ file: () => path.join(app.getPath('userData'), 'roots.json'), mintId: () => ids.next(), mapOut: portableMap.mapOut, mapIn: portableMap.mapIn });
const diskState = new Map();                 // real path -> { stamp, style } of files read or saved in this run
const saveSession = { known: new Map() };    // versions already safe in this run (backed up or written by us)
const backupDir = () => path.join(app.getPath('userData'), 'backups');
const realKey = async p => { try { return await fs.realpath(p); } catch (_) { return p; } };

async function readPath(p) {
  const name = path.basename(p);
  try {
    const st = await fs.stat(p);
    if (!st.isFile()) return { name, path: p, error: 'This is not a file.' };
    if (st.size > MAX_FILE_BYTES) return { name, path: p, error: 'File is too large to open.' };
    const buf = await fs.readFile(p);
    const bytes = new Uint8Array(buf);
    if (!roots.allows(p)) roots.addFile(p);        // the person chose it (dialog, double-click, recent list): it stays allowed after a restart
    // what the file looked like when it was read, so Save can tell if another program changed it, and keep its line ends
    try { diskState.set(await realKey(p), { stamp: await savefile.stampFile(p, buf), style: savefile.styleOf(buf) }); } catch (_) { /* no baseline: the save then skips the change check */ }
    addRecent(p);
    return { name, path: p, bytes };
  } catch (e) {
    return { name, path: p, error: 'Could not read this file.' };
  }
}

// Paths given on the command line by a double-click or "Open with".
function pathsFromArgv(argv) {
  return argv.slice(process.defaultApp ? 2 : 1)
    .filter(a => a && !a.startsWith('-') && ALLOWED.has(extOf(a)) && fsSync.existsSync(a))
    .map(a => path.resolve(a));
}

const menuQueue = [];     // menu choices made while no window was open, sent once a new one is ready
function flush() {
  if (!win || win.isDestroyed() || !rendererReady) return;
  while (menuQueue.length) win.webContents.send('menu', menuQueue.shift());
  if (outbox.length) win.webContents.send('files:opened', outbox.splice(0));
}

async function deliver(paths) {
  for (const p of paths) outbox.push(await readPath(p));
  if ((!win || win.isDestroyed()) && app.isReady()) createWindow();       // on a Mac the app can be running with no window
  flush();
}

function createWindow() {
  const mac = process.platform === 'darwin', windows = process.platform === 'win32';
  const colors = currentColors();
  win = new BrowserWindow({
    width: 1280, height: 860, minWidth: 900, minHeight: 600,
    title: 'CloneBio',
    backgroundColor: colors.bg,
    ...(mac ? { titleBarStyle: 'hiddenInset', trafficLightPosition: { x: 16, y: Math.round((TITLEBAR_H - 12) / 2) } } : {}),
    ...(windows ? { titleBarStyle: 'hidden', titleBarOverlay: { color: colors.bar, symbolColor: colors.symbol, height: TITLEBAR_H } } : {}),
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true
    }
  });
  rendererReady = false;
  win.webContents.on('did-start-loading', () => { rendererReady = false; });
  win.loadFile(path.join(__dirname, '..', 'app', 'index.html'));
  // Links in the app open in the user's browser; the app itself never navigates away.
  win.webContents.setWindowOpenHandler(({ url, frameName }) => {
    openLink(url);
    // the app's pop-ups (primer, annotation, settings ...) are separate windows with the system's own window buttons
    if (url === 'about:blank' && /^cb-dialog-/.test(frameName)) {
      return { action: 'allow', overrideBrowserWindowOptions: { parent: win, title: 'CloneBio', minimizable: true, maximizable: true, resizable: true, autoHideMenuBar: true, backgroundColor: currentColors().bg,
        ...(process.platform === 'darwin' ? { titleBarStyle: 'hiddenInset', trafficLightPosition: { x: 16, y: Math.round((TITLEBAR_H - 12) / 2) } } : {}),
        ...(process.platform === 'win32' ? { titleBarStyle: 'hidden', titleBarOverlay: { color: currentColors().bar, symbolColor: currentColors().symbol, height: TITLEBAR_H } } : {}),
        webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false } } };
    }
    return { action: 'deny' };
  });
  win.webContents.on('will-navigate', e => e.preventDefault());
  // the pop-up windows are as locked down as the main one
  win.webContents.on('did-create-window', child => {
    child.webContents.setWindowOpenHandler(({ url }) => { openLink(url); return { action: 'deny' }; });
    child.webContents.on('will-navigate', e => e.preventDefault());
  });
  // Closing with unsaved edits to existing files asks what to do; nothing is ever thrown away without a word.
  win.on('close', onWindowClose);
  win.on('focus', () => folderSvc.rescanAll(5000));
  win.on('closed', () => { win = null; rendererReady = false; });
}

function sendMenu(id) {
  if (win && !win.isDestroyed() && rendererReady) { win.webContents.send('menu', id); return; }
  menuQueue.push(id);
  if ((!win || win.isDestroyed()) && app.isReady()) createWindow();
}

function buildMenu() {
  const mac = process.platform === 'darwin';
  const item = (label, id, accelerator, extra) => Object.assign({ label, accelerator, click: () => sendMenu(id) }, extra || {});
  const tabItems = [1, 2, 3, 4, 5, 6, 7, 8, 9].map(i => item('Tab ' + i, 'tab-' + i, 'CmdOrCtrl+' + i));
  // The tools live in the menus, so the window's own bar only has to hold the tabs.
  Menu.setApplicationMenu(Menu.buildFromTemplate([
    ...(mac ? [{
      label: app.name,
      submenu: [
        item('About CloneBio', 'about'),
        { type: 'separator' },
        item('Settings…', 'settings', 'Cmd+,'),
        { type: 'separator' },
        { role: 'services' }, { type: 'separator' }, { role: 'hide' }, { role: 'hideOthers' }, { role: 'unhide' },
        { type: 'separator' },
        { role: 'quit' }
      ]
    }] : []),
    {
      label: 'File',
      submenu: [
        item('New Sequence', 'new', 'CmdOrCtrl+N'),
        item('New Protein Sequence', 'new-protein', 'CmdOrCtrl+Shift+N'),
        item('Open Folder…', 'open-folder', 'CmdOrCtrl+Shift+O'),
        item('Open…', 'open', 'CmdOrCtrl+O'),
        { label: 'Open Recent', submenu: (() => {
          const here = recent.filter(p => fsSync.existsSync(p));
          if (!here.length) return [{ label: 'No Recent Files', enabled: false }];
          return here.map(p => ({ label: path.basename(p), sublabel: path.dirname(p), click: () => deliver([p]) })).concat([{ type: 'separator' }, { label: 'Clear Menu', click: clearRecent }]);
        })() },
        { type: 'separator' },
        item('Save', 'save', 'CmdOrCtrl+Alt+S'),
        item('Save As…', 'save-as', 'CmdOrCtrl+Shift+S'),
        item('Export as FASTA…', 'export-fasta'),
        item('Save Open Sequences as One GFF3 File…', 'save-all-gff3'),
        item('Save Map as PNG…', 'save-map-png'),
        item('Save Map as SVG…', 'export-map-svg'),
        item('Save Map as PDF…', 'export-map-pdf'),
        item('Save Sequence Rows as SVG…', 'export-rows-svg'),
        item('Save Sequence Rows as PDF…', 'export-rows-pdf'),
        item('Print Sequence Rows…', 'print-rows'),
        { type: 'separator' },
        item('Attach File to Sequence…', 'attach-file'),
        item('Add Note to Sequence…', 'add-note'),
        item('Record Digest as a Run', 'record-run'),
        item('Sidecar Report…', 'sidecar-report'),
        item('Resolve Sync Conflict…', 'resolve-conflict'),
        { type: 'separator' },
        item('Close Tab', 'close-tab', 'CmdOrCtrl+W'),
        ...(mac ? [] : [{ type: 'separator' }, item('Settings…', 'settings', 'Ctrl+,'), { type: 'separator' }, { role: 'quit' }])
      ]
    },
    {
      label: 'Edit',
      submenu: [
        item('Undo', 'undo', 'CmdOrCtrl+Z'),
        item('Redo', 'redo', mac ? 'Shift+Cmd+Z' : 'Ctrl+Y'),
        item('Insert Bases…', 'insert-bases', 'CmdOrCtrl+I'),
        { type: 'separator' },
        { role: 'cut' }, { role: 'copy' },
        item('Copy Reverse Complement', 'copy-rc', 'CmdOrCtrl+Shift+C'),
        item('Copy as 1-Letter Amino Acids', 'copy-aa1'),
        item('Copy as 3-Letter Amino Acids', 'copy-aa3'),
        { role: 'paste' },
        item('Select All', 'select-all', 'CmdOrCtrl+A'),
        { type: 'separator' },
        item('Find…', 'find', 'CmdOrCtrl+F')
      ]
    },
    {
      label: 'Sequence',
      submenu: [
        item('Find Known Features', 'detect-features', 'CmdOrCtrl+Shift+D'),
        item('New Annotation from Selection…', 'new-annotation', 'CmdOrCtrl+T'),
        item('New Primer from Selection…', 'new-primer', 'CmdOrCtrl+R'),
        { type: 'separator' },
        item('Make Circular / Linear', 'toggle-topology'),
        item('Digest with Enzymes…', 'view-digest'),
        item('Protein Properties and Codons…', 'view-protein'),
        item('Align with Other Sequences…', 'new-alignment'),
        item('Align Reads from a BAM File…', 'new-bam')
      ]
    },
    {
      label: 'Tools',
      submenu: [
        item('Simulate Gel', 'new-gel', 'CmdOrCtrl+Shift+G'),
        item('Gel Image Editor', 'new-gelimage'),
        item('Cell Counter', 'new-cellcount'),
        { label: 'Cloning Wizards', submenu: [
          item('Restriction cloning', 'cloning-restriction', 'CmdOrCtrl+Shift+K'),
          item('Golden Gate', 'cloning-golden'),
          item('Overlap assembly', 'cloning-overlap'),
          item('TA / blunt', 'cloning-ends')
        ] },
        item('Alignment', 'new-alignment', 'CmdOrCtrl+Shift+A'),
        item('Sanger Reads…', 'new-sanger'),
        { type: 'separator' },
        item('BLAST This Sequence…', 'view-blast')
      ]
    },
    {
      label: 'View',
      submenu: [
        item('Next Tab', 'next-tab', 'Ctrl+Tab'),
        item('Previous Tab', 'prev-tab', 'Ctrl+Shift+Tab'),
        item('Next Tab', 'next-tab', 'CmdOrCtrl+Shift+]', { visible: false }),
        item('Previous Tab', 'prev-tab', 'CmdOrCtrl+Shift+[', { visible: false }),
        item('Next Tab', 'next-tab', 'Ctrl+PageDown', { visible: false }),
        item('Previous Tab', 'prev-tab', 'Ctrl+PageUp', { visible: false }),
        item('Command Box…', 'palette', 'CmdOrCtrl+K'),
        item('Show or Hide Sidebar', 'toggle-sidebar', 'CmdOrCtrl+S'),
        item('Show or Hide Sidebar', 'toggle-sidebar', 'CmdOrCtrl+B', { visible: false }),
        item('New Bench', 'new-bench'),
        { type: 'separator' },
        { label: 'Go to Tab', submenu: tabItems },
        { type: 'separator' },
        { label: 'Sequence Views', submenu: [
          item('Overview (Map)', 'view-map', 'CmdOrCtrl+Alt+1'), item('Sequence', 'view-sequence', 'CmdOrCtrl+Alt+2'), item('Enzymes', 'view-enzymes', 'CmdOrCtrl+Alt+3'),
          item('Digest', 'view-digest', 'CmdOrCtrl+Alt+4'), item('Primers', 'view-primers', 'CmdOrCtrl+Alt+5'), item('Protein', 'view-protein', 'CmdOrCtrl+Alt+6'),
          item('Features', 'view-features', 'CmdOrCtrl+Alt+7'), item('History', 'view-history', 'CmdOrCtrl+Alt+8')
        ] },
        { label: 'Show or Hide', submenu: [
          item('Enzyme Sites', 'toggle-enzymes'), item('Other Names for the Same Site', 'toggle-alts'), item('Annotations on the Map', 'toggle-annotations'), item('Primers on the Map', 'toggle-primers'),
          { type: 'separator' },
          item('Amino Acids under Coding Features', 'toggle-aa'), item('Annotations on the DNA', 'toggle-dna-annotations'), item('Primers on the DNA', 'toggle-dna-primers')
        ] },
        { type: 'separator' },
        { role: 'resetZoom' }, { role: 'zoomIn' }, { role: 'zoomOut' }, { role: 'togglefullscreen' }
      ]
    },
    { role: 'windowMenu' },
    {
      label: 'Help',
      submenu: [
        item('User Guide', 'help', 'F1'),
        item('Open Example: Cut and Run a Gel', 'example-digest'),
        item('Open Example: Carry Annotations Across', 'example-transfer'),
        item('Keyboard Shortcuts', 'shortcuts', 'CmdOrCtrl+/'),
        item('Check for Updates…', 'check-updates'),
        item('License', 'license'),
        { label: 'Crash Reports…', click: () => showCrashReports() },
        ...(mac ? [] : [{ type: 'separator' }, item('About CloneBio', 'about')])
      ]
    }
  ]));
}

// A folder the person chose: the sequence files in it (and its sub-folders) are listed, and only files inside a
// folder chosen this session can be read back, so a page can never read other files.
// Update check: asks GitHub for the newest release, and opens only CloneBio's own GitHub pages.
const updates = require('./updates.js');
const portableWin = !!process.env.PORTABLE_EXECUTABLE_FILE;
// Only an installed (NSIS) Windows copy can replace itself unsigned; Mac needs a signed app, so there the new .dmg is fetched in one click.
const canSelfUpdate = process.platform === 'win32' && !portableWin && app.isPackaged;
// On a Mac the app replaces itself from the release's .dmg (macupdate.js), once the download matches the release's checksum file.
const macUpdate = require('./macupdate.js');
const canMacUpdate = process.platform === 'darwin' && app.isPackaged;
ipcMain.handle('update:check', async () => {
  const r = await updates.check(app.getVersion(), undefined, { platform: process.platform, portable: portableWin });
  if (r.state === 'available') r.canInstall = canSelfUpdate || (canMacUpdate && !!r.download && !!r.sums);
  return r;
});
ipcMain.on('update:open', (_e, url) => { if (typeof url === 'string' && url.startsWith(updates.PAGE_PREFIX)) shell.openExternal(url); });
let installing = false;
ipcMain.handle('update:install', async () => {
  if (installing) return { error: 'An update is already being installed.' };
  installing = true;
  try { return await installUpdate(); } finally { installing = false; }
});
async function installUpdate() {
  if (canMacUpdate) {
    try {
      // the files come from a fresh check, never from the page
      const r = await updates.check(app.getVersion(), undefined, { platform: 'darwin' });
      if (r.state !== 'available') return { error: 'There is no newer version to install.' };
      await macUpdate.install({ download: r.download, sums: r.sums, version: r.version }, { exe: app.getPath('exe'), pid: process.pid, quit: () => setTimeout(() => app.quit(), 400) });
      return { ok: true };
    } catch (err) { return { error: 'The update could not be installed: ' + (err && err.message ? err.message : err) }; }
  }
  if (!canSelfUpdate) return { error: 'This copy cannot update itself.' };
  try {
    const { autoUpdater } = require('electron-updater');
    autoUpdater.autoDownload = false; autoUpdater.allowPrerelease = true;
    const found = await autoUpdater.checkForUpdates();
    if (!found || !found.updateInfo) return { error: 'No update file was found on the release.' };
    await autoUpdater.downloadUpdate();
    setImmediate(() => autoUpdater.quitAndInstall(false, true));
    return { ok: true };
  } catch (err) { return { error: 'The update could not be installed: ' + (err && err.message ? err.message : err) }; }
}

// Online BLAST (NCBI), run only when the person asks. One search at a time.
const blastLib = require('./blast.js');
let blastJob = null;
const blastState = { last: 0 }; // shared, so NCBI's 10 second gap holds between searches too
ipcMain.handle('blast:run', async (e, q) => {
  if (blastJob) return { error: 'A search is already running.' };
  // Nothing leaves the computer until the person confirms here, in a window the page cannot press for them.
  const n = q && typeof q.seq === 'string' ? q.seq.replace(/[^A-Za-z*-]/g, '').length : 0;
  const ok = await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: 'Send this sequence to NCBI?', detail: 'The ' + n.toLocaleString('en-US') + (q && q.program === 'blastp' ? ' amino acids' : ' bases') + ' you chose will be sent over the internet to NCBI\'s public BLAST service (blast.ncbi.nlm.nih.gov), together with the program and database you selected' + (q && typeof q.email === 'string' && q.email.trim() ? ' and the contact email from Settings' : '') + '. NCBI handles them under its own terms. Do not send confidential or restricted sequences.', buttons: ['Cancel', 'Send to NCBI'], defaultId: 0, cancelId: 0 });
  if (ok.response !== 1) return { error: 'Cancelled. Nothing was sent.' };
  if (blastJob) return { error: 'A search is already running.' };
  blastJob = { cancelled: false };
  const job = blastJob;
  try {
    const client = blastLib.create({ state: blastState, email: typeof q.email === 'string' ? q.email.slice(0, 120) : '' });
    return await client.run(q, p => { if (!e.sender.isDestroyed()) e.sender.send('blast:progress', p); }, () => job.cancelled);
  } catch (err) {
    return { error: err && err.message ? err.message : 'The search failed.' };
  } finally { blastJob = null; }
});
// ── protein by accession: one request to NCBI's protein database, only after the person agrees here ──
const proteinFetch = require('./protein-fetch.js');
const proteinImport = require('../app/js/core/protein-import.js');
ipcMain.handle('protein:fetch', async (e, accession) => {
  const check = proteinImport.checkAccession(accession);
  if (!check.ok) return { error: check.error };
  const ok = await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: 'Ask NCBI for this protein?', detail: 'The accession ' + check.accession + " will be sent over the internet to NCBI's public protein database (eutils.ncbi.nlm.nih.gov), together with the name of this program, and nothing else. NCBI handles it under its own terms.", buttons: ['Cancel', 'Ask NCBI'], defaultId: 0, cancelId: 0 });
  if (ok.response !== 1) return { error: 'Cancelled. Nothing was sent.' };
  try {
    const r = await proteinFetch.fetchRecord(check.accession);
    return { text: r.text, url: r.url, accession: r.accession, retrieved: new Date().toISOString().slice(0, 10) };
  } catch (err) { return { error: err && err.message ? err.message : 'The request failed.' }; }
});
// ── BAM files: chosen by the person in a dialog, read in a worker thread ──
const bamAllowed = new Set();
function bamWork(workerData) {
  return new Promise(resolve => {
    const { Worker } = require('node:worker_threads');
    const w = new Worker(path.join(__dirname, 'bam-worker.js'), { workerData });
    let done = false;
    const finish = r => { if (done) return; done = true; clearTimeout(timer); resolve(r); w.terminate(); };
    const timer = setTimeout(() => finish({ error: 'Reading the BAM file took too long and was stopped.' }), 5 * 60000);
    w.once('message', m => finish(m.error ? { error: m.error } : { result: m.ok }));
    w.once('error', e => finish({ error: e.message }));
    w.once('exit', () => finish({ error: 'Reading the BAM file stopped unexpectedly.' }));
  });
}
async function bamOpenPath(p) {
  bamAllowed.add(p);
  const h = await bamWork({ mode: 'header', path: p });
  return h.error ? { error: h.error } : { path: p, name: path.basename(p), references: h.result.references };
}
ipcMain.handle('bam:choose', async () => {
  const r = await dialog.showOpenDialog({ properties: ['openFile'], filters: [{ name: 'BAM alignments', extensions: ['bam'] }] });
  if (r.canceled || !r.filePaths.length) return null;
  return bamOpenPath(r.filePaths[0]);
});
// a BAM file dropped onto the Alignment tab: the window hands over the path of the dropped file (a .bam that exists), and the same
// header check as for a chosen file is made before anything is read
ipcMain.handle('bam:open', async (_e, p) => {
  if (typeof p !== 'string' || !p || path.extname(p).toLowerCase() !== '.bam') return { error: 'That is not a BAM file (.bam).' };
  try { if (!(await fs.stat(p)).isFile()) throw new Error('not a file'); } catch (_) { return { error: 'That BAM file could not be found.' }; }
  return bamOpenPath(path.resolve(p));
});
ipcMain.handle('bam:analyze', async (_e, q) => {
  if (!q || !bamAllowed.has(q.path)) return { error: 'Choose the BAM file again.' };
  const o = q.options || {};
  const num = (v, d) => (Number.isFinite(Number(v)) ? Number(v) : d);
  return bamWork({ mode: 'analyze', path: q.path, options: { refSeq: typeof o.refSeq === 'string' ? o.refSeq.slice(0, 2.1e6) : null, refIndex: Number.isInteger(o.refIndex) ? o.refIndex : null, minBq: num(o.minBq, 20), maxReads: Math.min(200000, num(o.maxReads, 6000)), minVarFreq: num(o.minVarFreq, 0.05), minVarReads: num(o.minVarReads, 2), minVarDepth: num(o.minVarDepth, 10) } });
});
ipcMain.on('blast:cancel', () => { if (blastJob) blastJob.cancelled = true; });

// ── unsaved work: drafts of new documents, recovery copies of edits to existing files, and the question at quit ──
const draftHost = draftsLib.create({
  userData: () => app.getPath('userData'), documents: () => app.getPath('documents'),
  trash: p => shell.trashItem(p), stampOf: p => diskState.get(realKeySync(p)) || null
});
// realpathSync.native, not realpathSync: the JavaScript resolver and the operating system's disagree on Windows (the system one
// turns a short 8.3 component such as RUNNER~1 into its long name). A path resolved by one is compared with, or keyed against,
// paths resolved by the other, node:fs/promises' realpath among them, which is the system one.
const realKeySync = p => { try { return fsSync.realpathSync.native(p); } catch (_) { return p; } };
let dirtyInfo = { count: 0, names: [] }, closeConfirmed = false, quitting = false;
ipcMain.on('app:dirty', (_e, info) => { dirtyInfo = { count: Number(info && info.count) || 0, names: Array.isArray(info && info.names) ? info.names.slice(0, 20).map(String) : [] }; });
ipcMain.handle('drafts:write', (_e, a) => {
  const r = draftHost.writeDraft({ path: a && a.path, name: a && a.name, text: a && a.text });
  roots.addFile(r.path);
  return r;
});
ipcMain.handle('drafts:discard', (_e, p) => draftHost.discardDraft(p));
ipcMain.handle('drafts:folder', () => {                // the Drafts folder, granted so it can be shown beside the benches
  const f = roots.addFolder(draftHost.draftsDir());
  return { rootId: f.rootId, path: f.path, name: path.basename(f.path), exists: true };
});
ipcMain.handle('recovery:write', (_e, a) => (granted(a && a.path) ? draftHost.writeRecovery({ path: a.path, text: a.text, dirtySince: a.dirtySince }) : null));
ipcMain.handle('recovery:clear', (_e, p) => { if (typeof p === 'string') draftHost.clearRecovery(p); return true; });
ipcMain.handle('recovery:shelve', (_e, p) => (typeof p === 'string' ? draftHost.shelve(p) : false));
// At start: every recovery copy is looked at. Where another program changed the file since the edits began, the person chooses.
ipcMain.handle('recovery:scan', async () => {
  const out = [];
  for (const item of draftHost.scan()) {
    if (item.status === 'conflict') {
      const r = await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: '"' + item.name + '" was changed by another program after you made edits that were never saved.', detail: 'You can keep your edits (saving will then ask before replacing the other version), open the file as it is now, or open both.', buttons: ['Keep my edits', 'Open the file as it is now', 'Open both'], defaultId: 0, cancelId: 0 });
      item.choice = ['mine', 'theirs', 'both'][r.response] || 'mine';
      if (item.choice === 'theirs') { draftHost.shelve(item.path); continue; }
    }
    // Save then checks the disk against what the file looked like when the edits began
    if (item.base) { const real = await realKey(item.path); diskState.set(real, { stamp: item.base, style: item.style || undefined }); }
    delete item.style;
    out.push(item);
  }
  return out;
});
async function onWindowClose(e) {
  if (closeConfirmed || !dirtyInfo.count || !win || win.isDestroyed()) return;
  e.preventDefault();
  const n = dirtyInfo.count, shown = dirtyInfo.names.slice(0, 3).map(x => '"' + x + '"').join(', ') + (n > 3 ? ' and ' + (n - 3) + ' more' : '');
  const r = await dialog.showMessageBox(win, { type: 'warning', noLink: true, message: n === 1 ? 'You have changes that are not saved.' : 'You have ' + n + ' documents with changes that are not saved.', detail: shown + '\nQuit and keep your unsaved changes, and they will be here again next time. Or save them now.', buttons: ['Quit and keep my unsaved changes for next time', 'Save all', 'Cancel'], defaultId: 0, cancelId: 2 });
  if (r.response === 2) { quitting = false; return; }
  const wait = channel => new Promise(resolve => { const t = setTimeout(() => { ipcMain.removeListener(channel, f); resolve(null); }, 20000); const f = (_ev, v) => { clearTimeout(t); resolve(v); }; ipcMain.once(channel, f); });
  if (r.response === 1) {
    win.webContents.send('app:save-all');
    const left = await wait('app:saved-all');
    if (left) { quitting = false; return; }                          // something was not saved (cancelled or failed): stay open
  } else {
    win.webContents.send('app:flush-drafts');
    await wait('app:flushed');
  }
  closeConfirmed = true;
  if (quitting) app.quit(); else if (win && !win.isDestroyed()) win.close();
}
// The one-time rescue of the old browser-storage session (see legacy-import.js). The page hands over its old keys before it does anything else.
ipcMain.handle('legacy:import', (_e, snapshot) => {
  if (!snapshot || typeof snapshot !== 'object' || Array.isArray(snapshot)) return { state: 'aborted', error: 'Nothing was given.' };
  let total = 0;
  for (const v of Object.values(snapshot)) total += typeof v === 'string' ? v.length : 0;
  if (total > 64 * 1024 * 1024) return { state: 'aborted', error: 'The old data is too big to copy.' };
  try {
    const r = legacyImport.run({ snapshot, userData: app.getPath('userData'), documents: app.getPath('documents'), appVersion: app.getVersion(), now: () => Date.now(), mintId: () => ids.next(), roots, platform: process.platform, themeFile: themeFile() });
    if (r.state === 'done') loadSavedTheme();
    return r;
  } catch (err) { return { state: 'failed', error: 'The old documents could not be rescued: ' + (err && err.message ? err.message : err) + ' Nothing of yours was changed.' }; }
});
// Cleanup of the old copy once the rescue is done (Wave 0 spec 01, step 10): what is there, and a confirmed removal of the app-data `legacy` folder.
ipcMain.handle('legacy:cleanup-info', () => { try { return legacyCleanup.info(app.getPath('userData')); } catch (_) { return { done: false, folder: null, bytes: 0, files: 0, recovered: [] }; } });
ipcMain.handle('legacy:cleanup', async () => {
  try {
    const i = legacyCleanup.info(app.getPath('userData'));
    const r = await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, buttons: ['Delete the old copy', 'Keep it'], defaultId: 1, cancelId: 1,
      message: 'Delete the old copy of your previous data?',
      detail: 'This removes the safety copy that was made when CloneBio first moved your old documents out of the browser store' + (i.files ? ' (' + i.files + ' file' + (i.files === 1 ? '' : 's') + ')' : '') + ', and the old browser entries. ' + (i.recovered.length ? 'The ' + i.recovered.length + ' recovered document' + (i.recovered.length === 1 ? '' : 's') + ' in your Documents folder stay where they are. ' : '') + 'This cannot be undone.' });
    if (r.response !== 0) return { deleted: false, cancelled: true };
    return legacyCleanup.remove(app.getPath('userData'));
  } catch (err) { return { deleted: false, reason: 'The old copy could not be removed: ' + (err && err.message ? err.message : err) }; }
});
// ── folders as the library: listed a page at a time, read header-only, indexed, watched ──
const foldersLib = require('./folders.js');
const readDeviceId = () => { try { return JSON.parse(fsSync.readFileSync(path.join(app.getPath('userData'), 'device-state.json'), 'utf8')).deviceId || ''; } catch (_) { return ''; } };
const folderSvc = foldersLib.create({
  roots, userData: () => app.getPath('userData'), deviceId: readDeviceId,
  emit: (channel, payload) => {
    if (channel === 'folder:changed') carryDiskState(payload);
    if (win && !win.isDestroyed()) win.webContents.send(channel, payload);
  }
});
// A file that was moved or renamed is still the file the app read: what it knows about the file (the stamp from the open, its line ends)
// follows it, so Save still checks for changes made by other programs.
function carryDiskState(msg) {
  const keyFor = (rootId, rel) => { const r = roots.folder(rootId); return r ? path.join(realKeySync(r.path), ...String(rel).split('/')) : null; };
  for (const m of (msg && msg.renamed) || []) {
    const from = keyFor(m.fromRootId || msg.rootId, m.from), to = keyFor(msg.rootId, m.to);
    if (from && to && diskState.has(from) && !diskState.has(to)) { diskState.set(to, diskState.get(from)); diskState.delete(from); }
  }
}
ipcMain.handle('folders:add', async () => {
  const r = await dialog.showOpenDialog({ properties: ['openDirectory'] });
  if (r.canceled || !r.filePaths.length) return null;
  const f = roots.addFolder(r.filePaths[0]);            // remembered: the folder is still there after a restart
  return { rootId: f.rootId, path: f.path, name: path.basename(f.path) || f.path, exists: true };
});
ipcMain.handle('folders:roots', () => roots.folders());
ipcMain.handle('folders:remove', (_e, rootId) => { folderSvc.close(rootId); roots.removeFolder(String(rootId)); return true; });
ipcMain.handle('folders:locate', async (_e, rootId) => {
  const r = await dialog.showOpenDialog({ properties: ['openDirectory'] });
  if (r.canceled || !r.filePaths.length) return null;
  folderSvc.close(rootId);
  return roots.relocate(String(rootId), r.filePaths[0]);
});
ipcMain.handle('folders:list', (_e, rootId, rel, cursor) => folderSvc.listDir(String(rootId), rel, cursor));
ipcMain.handle('folders:details', (_e, rootId, rels) => folderSvc.details(String(rootId), rels));
ipcMain.handle('folders:find', (_e, rootId, q) => folderSvc.find(String(rootId), q));
const inventoryHost = require('./inventory-host.js').create({ folderSvc });
ipcMain.handle('folders:inventory', (_e, rootId, opts) => inventoryHost.run(String(rootId), opts || {}));
ipcMain.handle('folders:read', async (_e, rootId, rel) => {
  const abs = folderSvc.resolve(String(rootId), rel);
  if (!abs) return { name: path.basename(String(rel)), path: String(rel), error: 'This file is not in an open folder.' };
  return readPath(abs);
});

// ── identifiers: copies of a file with the same one, and finding a moved file again ──
const askBox = async (message, detail, buttons) => (await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'question', noLink: true, message, detail, buttons, defaultId: Math.min(1, buttons.length - 1), cancelId: 0 })).response;
// ── the hidden .clonebio folder: notes, attachments and run records, made only when the person asks for one ──
const sendToPage = (channel, payload) => { if (win && !win.isDestroyed()) win.webContents.send(channel, payload); };
const onRecordsChanged = rootPath => { const f = roots.folderByPath(rootPath); if (f) sendToPage('sidecar:changed', { rootId: f.rootId }); };
const sidecarHost = sidecarLib.create({ roots, now: () => Date.now(), mintId: () => ids.next(), platform: process.platform, onRecords: onRecordsChanged, longPath: p => pathRules.longPath(p, process.platform) });
const sidecarDirs = () => roots.folders().map(f => path.join(f.path, '.clonebio')).filter(d => { try { return fsSync.statSync(d).isDirectory(); } catch (_) { return false; } });
const identityHost = identityLib.create({
  folders: folderSvc, ask: askBox,
  anchorOf: id => { for (const f of roots.folders()) { const a = sidecarHost.anchorOf(path.join(f.path, '.clonebio'), id); if (a) return { rootId: f.rootId, rel: a.lastRelPath }; } return null; },
  hasRecords: id => sidecarDirs().some(d => sidecarHost.hasRecords(d, id))
});
ipcMain.handle('identity:check', (_e, q) => identityHost.check(q));
ipcMain.handle('identity:resolve', (_e, q) => folderSvc.resolveId(q));

// what the page may ask about notes and attachments: always about one granted file, never a path inside the folder
const CARRIES = /\.(gb|gbk|gbff|genbank|gp|embl|ddbj|gff3|gff)$/i;
const strip = r => ({ id: r.id, kind: r.kind, label: r.label, text: r.text, fileName: r.fileName, size: r.size, tool: r.tool, created: r.created, run: r.kind === 'run' ? { params: r.params, result: r.result } : undefined });
async function sidecarFor(q) {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file)) return { error: 'Save this sequence to a file first.' };
  let loc = sidecarHost.locate(file), addedRoot;
  const name = path.basename(file);
  if (!loc) {
    // a file outside every folder the person has added cannot have attachments; the folder that holds it can be added
    if ((await askBox('"' + name + '" is not in a folder CloneBio shows.', 'Notes and attachments are kept in a hidden folder beside your files. Add the folder that holds this file?', ['Cancel', 'Add the folder'])) !== 1) return { cancelled: true };
    const f = roots.addFolder(path.dirname(path.resolve(file)));
    loc = sidecarHost.locate(file);
    if (!loc) return { error: 'That folder could not be added.' };
    addedRoot = { rootId: f.rootId, path: f.path, name: path.basename(f.path) || f.path, exists: true };
  }
  const weak = !CARRIES.test(file);
  let id = q.id ? String(q.id).toLowerCase() : null;
  if (!weak && !id) {
    if ((await askBox('To attach this, CloneBio needs to add an identifier to the file.', 'A small line is added to "' + name + '" so notes and attachments stay with this sequence, even if the file is moved or renamed. Save now?', ['Cancel', 'Save now'])) !== 1) return { cancelled: true };
    return { needsId: true, addedRoot };
  }
  let bytes; try { bytes = await fs.readFile(file); } catch (_) { return { error: 'The file could not be read.' }; }
  const sha256 = sidecarHost.hashBytes(bytes);
  if (weak) id = null;
  try { sidecarHost.ensure(loc); }
  catch (e) { await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: 'Notes and attachments cannot be kept here.', detail: e.message + ' The file has not been changed. You can save a copy somewhere else.', buttons: ['OK'] }); return { error: e.message }; }
  const own = sidecarHost.ownerFor(loc, file, id, sha256);
  return { loc, own, sha256, weak, addedRoot, name, rel: path.relative(loc.rootPath, realKeySync(path.resolve(file))).split(path.sep).join('/') };
}
const WEAK_NOTE = 'This file has no identifier, so what you attach is tied to its contents: it follows the file if it is moved, but not if it is edited. Save as GenBank to keep it for good.';
ipcMain.handle('sidecar:list', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file)) return { items: [], has: false };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { items: [], has: false, inFolder: !!loc };
  sidecarHost.watch(loc.rootPath, onRecordsChanged);
  let who;
  if (CARRIES.test(file)) who = { id: q.id ? String(q.id).toLowerCase() : null };
  else { try { who = { id: null, sha256: sidecarHost.hashBytes(await fs.readFile(file)) }; } catch (_) { return { items: [], has: true }; } }
  if (CARRIES.test(file) && !who.id) return { items: [], has: true, inFolder: true };
  const r = sidecarHost.forOwner(loc.dir, who);
  return { has: true, inFolder: true, items: r.items.map(strip), problems: r.problems.length };
});
ipcMain.handle('sidecar:attach', async (_e, q) => {
  const p = await sidecarFor(q);
  if (!p.loc) return p;
  const r = await dialog.showOpenDialog(win && !win.isDestroyed() ? win : undefined, { title: 'Attach a file to ' + p.name, properties: ['openFile'] });
  if (r.canceled || !r.filePaths.length) return { cancelled: true, addedRoot: p.addedRoot };
  try {
    const rec = await sidecarHost.addAttachment(p.loc.dir, p.own.owner, r.filePaths[0], '');
    if (p.own.who.id) sidecarHost.touchAnchor(p.loc.dir, p.own.who, { lastRelPath: p.rel, lastSha256: p.sha256 });
    return { ok: true, record: strip(rec), addedRoot: p.addedRoot, warning: p.weak ? WEAK_NOTE : undefined };
  } catch (e) { return { error: e.message, addedRoot: p.addedRoot }; }
});
ipcMain.handle('sidecar:note', async (_e, q) => {
  if (!q || typeof q.text !== 'string' || !q.text.trim()) return { error: 'A note needs some text.' };
  const p = await sidecarFor(q);
  if (!p.loc) return p;
  try {
    const rec = sidecarHost.addNote(p.loc.dir, p.own.owner, '', q.text);
    if (p.own.who.id) sidecarHost.touchAnchor(p.loc.dir, p.own.who, { lastRelPath: p.rel, lastSha256: p.sha256 });
    return { ok: true, record: strip(rec), addedRoot: p.addedRoot, warning: p.weak ? WEAK_NOTE : undefined };
  } catch (e) { return { error: e.message, addedRoot: p.addedRoot }; }
});
ipcMain.handle('sidecar:run', async (_e, q) => {
  if (!q || typeof q.tool !== 'string') return { error: 'Nothing to record.' };
  if (q.quiet) {
    // a record made without being asked for: only when the hidden folder is already there and the sequence already has an identifier; nothing is made and nothing is asked
    const file = typeof q.path === 'string' ? q.path : null;
    const where = file && granted(file) ? sidecarHost.locate(file) : null;
    if (!where || !where.exists || !q.id) return { skipped: true };
  }
  const p = await sidecarFor(q);
  if (!p.loc) return p;
  if (!p.own.who.id) return { error: 'Runs are recorded for sequences that carry an identifier. Save this one as GenBank first.' };
  try {
    const json = v => JSON.parse(JSON.stringify(v == null ? {} : v));
    const rec = sidecarHost.addRun(p.loc.dir, { tool: q.tool, inputs: [{ id: p.own.who.id, sha256: p.sha256 }], params: json(q.params), result: json(q.result), attachments: [] });
    sidecarHost.touchAnchor(p.loc.dir, p.own.who, { lastRelPath: p.rel, lastSha256: p.sha256 });
    return { ok: true, record: strip(rec), addedRoot: p.addedRoot };
  } catch (e) { return { error: e.message, addedRoot: p.addedRoot }; }
});
ipcMain.handle('sidecar:save-copy', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file) || typeof q.attachment !== 'string' || !/^[0-9a-f-]{36}$/.test(q.attachment)) return { error: 'That attachment is not available.' };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { error: 'That attachment is not available.' };
  let got; try { got = sidecarHost.readAttachment(loc.dir, q.attachment); } catch (e) { return { error: e.message }; }
  const r = await dialog.showSaveDialog(win && !win.isDestroyed() ? win : undefined, { defaultPath: pathRules.safeFileName(got.record.fileName, process.platform) });
  if (r.canceled || !r.filePath) return { cancelled: true };
  await fs.writeFile(r.filePath, got.bytes);
  return { ok: true, name: path.basename(r.filePath) };
});
// ── versions: automatic snapshots (app data) before an edit that removes a lot, and named versions (the hidden .clonebio folder, asked for) ──
const versionsHost = versionsLib.create({ userData: () => app.getPath('userData'), now: () => Date.now(), platform: process.platform, realpath: realKeySync });
const stripVersion = r => ({ id: r.id, name: r.name, note: r.note, created: r.created, length: r.length, features: r.features, size: r.size });
const versionKey = q => ({ path: q && typeof q.path === 'string' && q.path ? q.path : undefined, tabKey: q && typeof q.tabKey === 'string' ? q.tabKey : undefined });
ipcMain.handle('versions:snapshot', (_e, q) => {
  try { return Object.assign({ ok: true }, versionsHost.snapshot(Object.assign(versionKey(q), { text: q && q.text, reason: q && q.reason, label: q && q.label, length: q && q.length, features: q && q.features }))); }
  catch (e) { return { error: e.message }; }
});
ipcMain.handle('versions:auto-list', (_e, q) => ({ items: versionsHost.list(versionKey(q)) }));
ipcMain.handle('versions:auto-read', (_e, q) => { try { return versionsHost.read(Object.assign(versionKey(q), { id: q && q.id })); } catch (e) { return { error: e.message }; } });
ipcMain.handle('versions:named-list', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file) || !q.id || !CARRIES.test(file)) return { items: [] };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { items: [] };
  const r = sidecarHost.forOwner(loc.dir, { id: String(q.id).toLowerCase() });
  return { items: r.items.filter(x => x.kind === 'version').map(stripVersion) };
});
ipcMain.handle('versions:named-save', async (_e, q) => {
  if (!q || typeof q.name !== 'string' || !q.name.trim()) return { error: 'A version needs a name.' };
  if (typeof q.text !== 'string' || !q.text) return { error: 'There is nothing to keep as a version.' };
  const file = typeof q.path === 'string' ? q.path : null;
  if (file && !CARRIES.test(file)) return { error: 'Named versions are kept for GenBank and EMBL files, which carry an identifier. Save this sequence as GenBank first.' };
  const p = await sidecarFor(q);
  if (!p.loc) return p;
  if (!p.own.who.id) return { error: 'Named versions need a sequence with an identifier. Save this one as GenBank first.' };
  try {
    const rec = sidecarHost.addVersion(p.loc.dir, p.own.owner, { name: q.name, note: q.note, text: q.text, length: q.length, features: q.features });
    sidecarHost.touchAnchor(p.loc.dir, p.own.who, { lastRelPath: p.rel, lastSha256: p.sha256 });
    return { ok: true, record: stripVersion(rec), addedRoot: p.addedRoot };
  } catch (e) { return { error: e.message, addedRoot: p.addedRoot }; }
});
ipcMain.handle('versions:named-read', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file) || typeof q.version !== 'string' || !/^[0-9a-f-]{36}$/.test(q.version)) return { error: 'That version is not available.' };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { error: 'That version is not available.' };
  try { const r = sidecarHost.readVersion(loc.dir, q.version); return { text: r.text, record: stripVersion(r.record) }; } catch (e) { return { error: e.message }; }
});
// the operation log (History tab), kept beside the file in the hidden folder when the person asks; one record per sequence, replaced when saved again
ipcMain.handle('history:save', async (_e, q) => {
  if (!q || !Array.isArray(q.ops) || !q.ops.length || !Number.isInteger(q.at)) return { error: 'There are no steps to keep yet.' };
  const file = typeof q.path === 'string' ? q.path : null;
  if (file && !CARRIES.test(file)) return { error: 'A history is kept for GenBank and EMBL files, which carry an identifier. Save this sequence as GenBank first.' };
  const p = await sidecarFor(q);
  if (!p.loc) return p;
  if (!p.own.who.id) return { error: 'A history needs a sequence with an identifier. Save this one as GenBank first.' };
  try {
    const rec = sidecarHost.saveHistory(p.loc.dir, p.own.owner, { ops: JSON.parse(JSON.stringify(q.ops)), at: q.at, seqSha256: typeof q.seqSha256 === 'string' ? q.seqSha256 : undefined });
    sidecarHost.touchAnchor(p.loc.dir, p.own.who, { lastRelPath: p.rel, lastSha256: p.sha256 });
    return { ok: true, steps: rec.ops.length, modified: rec.modified, addedRoot: p.addedRoot };
  } catch (e) { return { error: e.message, addedRoot: p.addedRoot }; }
});
ipcMain.handle('history:load', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file) || !q.id || !CARRIES.test(file)) return { none: true };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { none: true };
  const rec = sidecarHost.loadHistory(loc.dir, { id: String(q.id).toLowerCase() });
  return rec ? { ops: rec.ops, at: rec.at, seqSha256: rec.seqSha256, modified: rec.modified } : { none: true };
});
// the file was saved: the marker for where it is is brought up to date (only for a sequence that has notes), and a copy may take the original's items
ipcMain.handle('sidecar:saved', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null, id = q && typeof q.id === 'string' ? q.id.toLowerCase() : null;
  if (!file || !id || !granted(file)) return false;
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return false;
  try {
    if (q.copyFrom && typeof q.copyFrom === 'string') sidecarHost.copyRecords(loc.dir, q.copyFrom.toLowerCase(), id);
    const bytes = await fs.readFile(file);
    sidecarHost.touchAnchor(loc.dir, { id }, { lastRelPath: path.relative(loc.rootPath, realKeySync(path.resolve(file))).split(path.sep).join('/'), lastSha256: sidecarHost.hashBytes(bytes) });
    return true;
  } catch (_) { return false; }
});
// the "Sidecar report": what is in the hidden folder, what is left over, and (as a separate step) removing items whose sequence is gone
ipcMain.handle('sidecar:report', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  let loc = file && granted(file) ? sidecarHost.locate(file) : null;
  if (!loc || !loc.exists) { const d = sidecarDirs()[0]; loc = d ? { dir: d, rootPath: path.dirname(d), exists: true } : null; }
  const parent = win && !win.isDestroyed() ? win : undefined;
  if (!loc) { await dialog.showMessageBox(parent, { type: 'info', noLink: true, message: 'There is no hidden folder yet.', detail: 'CloneBio makes a hidden .clonebio folder beside your sequences the first time you attach a file or add a note. Looking at a folder never makes one.', buttons: ['OK'] }); return { none: true }; }
  for (const r of roots.folders()) { folderSvc.open(r.rootId); await folderSvc.indexReady(r.rootId); }       // every sequence is looked up in a full, current index
  const isLive = owner => {
    if (owner.id) return folderSvc.entriesWithId(owner.id).length > 0;
    try { return sidecarHost.hashBytes(fsSync.readFileSync(path.join(loc.rootPath, ...String(owner.path).split('/')))) === owner.sha256; } catch (_) { return false; }
  };
  const rep = sidecarHost.report(loc, isLive);
  const buttons = ['OK', 'Show the folder'].concat(rep.orphans.length ? ['Remove items whose sequence is gone…'] : []);
  const i = (await dialog.showMessageBox(parent, { type: 'info', noLink: true, message: 'What is in the hidden folder for "' + (path.basename(loc.rootPath) || loc.rootPath) + '"', detail: rep.lines.join('\n') + '\n\nNothing here is changed by looking. Your sequence files are never part of it.', buttons, defaultId: 0, cancelId: 0 })).response;
  if (i === 1) shell.showItemInFolder(loc.dir);
  if (i === 2) {
    const ok = await dialog.showMessageBox(parent, { type: 'warning', noLink: true, message: 'Remove ' + rep.orphans.length + (rep.orphans.length === 1 ? ' item' : ' items') + ' whose sequence is gone?', detail: rep.orphans.slice(0, 8).map(o => o.file + ': ' + o.why).join('\n') + (rep.orphans.length > 8 ? '\n… and ' + (rep.orphans.length - 8) + ' more' : '') + '\n\nThey are moved to the trash first.', buttons: ['Cancel', 'Move to the trash'], defaultId: 0, cancelId: 0 });
    if (ok.response === 1) { const n = await sidecarHost.removeOrphans(loc.dir, rep.orphans, p => shell.trashItem(p)); return { removed: n }; }
  }
  return { ok: true };
});

// ── attachments: open (only kinds that are safe to hand to the system's viewer) and remove (always asked, always to the trash) ──
const openTmpDir = () => path.join(app.getPath('userData'), 'open-tmp');
ipcMain.handle('sidecar:open', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file) || typeof q.attachment !== 'string' || !/^[0-9a-f-]{36}$/.test(q.attachment)) return { error: 'That attachment is not available.' };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { error: 'That attachment is not available.' };
  let got; try { got = sidecarHost.readAttachment(loc.dir, q.attachment); } catch (e) { return { error: e.message }; }
  if (!sidecarHost.isViewable(got.record.fileName)) return { error: 'CloneBio only opens pictures, PDF files and text from here. Use Save a copy for "' + got.record.fileName + '".' };
  const dir = openTmpDir();
  try {
    fsSync.mkdirSync(dir, { recursive: true });
    const out = path.join(dir, got.record.sha256.slice(0, 8) + '-' + pathRules.safeFileName(got.record.fileName, process.platform));
    writeFileAtomic(out, got.bytes);
    const err = await shell.openPath(out);
    return err ? { error: 'The file could not be opened: ' + err } : { ok: true };
  } catch (e) { return { error: 'The file could not be opened: ' + e.message }; }
});
function pruneOpenTmp() {
  try { for (const n of fsSync.readdirSync(openTmpDir())) { const p = path.join(openTmpDir(), n); if (Date.now() - fsSync.statSync(p).mtimeMs > 86400000) fsSync.rmSync(p, { force: true }); } } catch (_) { /* nothing to prune */ }
}
ipcMain.handle('sidecar:remove', async (_e, q) => {
  const file = q && typeof q.path === 'string' ? q.path : null;
  if (!file || !granted(file) || typeof q.attachment !== 'string' || !/^[0-9a-f-]{36}$/.test(q.attachment)) return { error: 'That attachment is not available.' };
  const loc = sidecarHost.locate(file);
  if (!loc || !loc.exists) return { error: 'That attachment is not available.' };
  let name = 'this file'; try { name = sidecarHost.readAttachment(loc.dir, q.attachment).record.fileName; } catch (_) { /* a damaged attachment can still be removed */ }
  if ((await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: 'Remove "' + name + '" from this sequence?', detail: 'It is moved to the trash. The sequence file is not changed, and your original file elsewhere is not touched.', buttons: ['Cancel', 'Move to the trash'], defaultId: 0, cancelId: 0 })).response !== 1) return { cancelled: true };
  try { const r = await sidecarHost.removeAttachment(loc.dir, q.attachment, p => shell.trashItem(p)); return { ok: true, name: r.fileName }; }
  catch (e) { return { error: e.message }; }
});

// ── folders under sync tools and shared drives: files changed behind our back, and the extra copies a sync tool leaves ──
// The page asks again when its window comes back to the front: file-system events can be missed (a network share, a computer that slept).
ipcMain.handle('files:check', async (_e, paths) => {
  const out = [];
  for (const p of (Array.isArray(paths) ? paths : []).slice(0, 200)) {
    if (!granted(p)) continue;
    const real = await realKey(p), have = diskState.get(real);
    if (!have || !have.stamp) continue;
    let now = null;
    try { const st = await fs.stat(real); if (st.isFile()) now = { size: st.size, mtimeMs: st.mtimeMs }; } catch (_) { /* gone */ }
    if (now && diskstamp.needsHash(have.stamp, now) && now.size <= MAX_FILE_BYTES) { try { now.sha256 = savefile.sha256(await fs.readFile(real)); } catch (_) { now = null; } }
    const v = diskstamp.verdict(have.stamp, now);
    if (v === 'touched') diskState.set(real, Object.assign({}, have, { stamp: Object.assign({}, have.stamp, { size: now.size, mtimeMs: now.mtimeMs }) }));
    if (v === 'changed' || v === 'missing') out.push({ path: p, state: v, sha256: (now && now.sha256) || null });
  }
  return out;
});
const conflictsHost = conflictsLib.create({ allows: p => granted(p), trash: p => shell.trashItem(p), save: (t, b, o) => savefile.saveFileSafely(t, b, o), backupDir, session: saveSession });
const fmtWhen = ms => new Date(ms).toLocaleString();
const fmtSize = n => (n < 1024 ? n + ' bytes' : n < 1048576 ? Math.round(n / 1024) + ' KB' : (n / 1048576).toFixed(1) + ' MB');
// The choose view: both files described side by side, and the person's choice. Nothing is replaced or trashed without it.
ipcMain.handle('conflicts:resolve', async (_e, q) => {
  const parent = win && !win.isDestroyed() ? win : undefined;
  const file = q && typeof q.path === 'string' && granted(q.path) ? q.path : null;
  let pair = null, more = 0;
  if (file) {
    const s = conflictsHost.siblings(file);
    if (s.original) pair = { original: s.original.path, copy: file };
    else if (s.copies.length) { pair = { original: file, copy: s.copies[0].path }; more = s.copies.length - 1; }
  }
  if (!pair) {
    const all = [];
    for (const r of roots.folders()) {
      try {
        folderSvc.open(r.rootId); await folderSvc.indexReady(r.rootId);
        for (const c of folderSvc.conflicts(r.rootId)) { const abs = folderSvc.resolve(r.rootId, c.rel), orig = c.original && folderSvc.resolve(r.rootId, c.original); if (abs && orig) all.push({ original: orig, copy: abs }); }
      } catch (_) { /* a folder that cannot be read */ }
    }
    pair = all[0] || null; more = Math.max(0, all.length - 1);
  }
  if (!pair) { await dialog.showMessageBox(parent, { type: 'info', noLink: true, message: 'No sync conflict copies were found.', detail: file ? 'There is no file beside "' + path.basename(file) + '" that looks like a copy left by a sync tool.' : 'None of your folders holds a file that looks like a copy left by a sync tool.', buttons: ['OK'] }); return { none: true }; }
  const d = conflictsHost.describe(pair.original, pair.copy);
  if (!d.a || !d.b) { await dialog.showMessageBox(parent, { type: 'warning', noLink: true, message: 'One of the two files is no longer there.', buttons: ['OK'] }); return { gone: true }; }
  const detail = ['Original: ' + d.a.name + ' (' + fmtSize(d.a.size) + ', changed ' + fmtWhen(d.a.mtimeMs) + ')', 'Copy: ' + d.b.name + ' (' + fmtSize(d.b.size) + ', changed ' + fmtWhen(d.b.mtimeMs) + ')', ''].concat(d.lines, ['', 'Nothing is changed until you choose. Whatever is replaced or removed goes to a backup or the trash first.', more ? '(' + more + ' more ' + (more === 1 ? 'copy' : 'copies') + ' to look at after this one.)' : '']).join('\n').trim();
  const i = (await dialog.showMessageBox(parent, { type: 'question', noLink: true, message: '"' + path.basename(pair.original) + '" has a sync conflict copy.', detail, buttons: ['Cancel', 'Open both', 'Keep the original, trash the copy', 'Use the copy, back up the original'], defaultId: 0, cancelId: 0 })).response;
  try {
    if (i === 1) { await deliver([pair.original, pair.copy]); return { opened: true }; }
    if (i === 2) { await conflictsHost.keepOriginal(pair.copy); return { ok: true, chose: 'original', more }; }
    if (i === 3) {
      const r = await conflictsHost.useCopy(pair.original, pair.copy);
      const real = await realKey(r.replaced); diskState.set(real, { stamp: r.stamp, style: (diskState.get(real) || {}).style });
      folderSvc.noteOwnWrite(real, r.stamp.sha256);
      return { ok: true, chose: 'copy', replaced: r.replaced, more };
    }
  } catch (e) { await dialog.showMessageBox(parent, { type: 'warning', noLink: true, message: 'Nothing was changed.', detail: e.message, buttons: ['OK'] }); return { error: e.message }; }
  return { cancelled: true };
});

// ── crash reports ──
async function showCrashReports() {
  const parent = win && !win.isDestroyed() ? win : undefined;
  const list = crashHost.list();
  if (!list.length) { await dialog.showMessageBox(parent, { type: 'info', noLink: true, message: 'There are no crash reports.', detail: 'If CloneBio ever runs into a problem, it writes a short readable report in its own folder on this computer. Nothing is ever sent anywhere. Reports would be kept in:\n' + crashHost.folder(), buttons: ['OK'] }); return; }
  const r = (await dialog.showMessageBox(parent, { type: 'info', noLink: true, message: list.length === 1 ? 'There is 1 crash report.' : 'There are ' + list.length + ' crash reports.', detail: 'They are plain text files written on this computer. They hold no sequences and have not been sent anywhere. If you want help, you can attach one to a message yourself; read it first.', buttons: ['OK', 'Show the newest in its folder'], defaultId: 0, cancelId: 0 })).response;
  if (r === 1) shell.showItemInFolder(list[0].file);
  crashHost.markSeen(list[0].name);
}
// a problem in the window's own code (a script error): the page hands over the message and the place, never any document
ipcMain.on('crash:page-error', (_e, q) => {
  if (!q || typeof q !== 'object') return;
  crashHost.record({ kind: 'page-error', message: String(q.message || '').slice(0, 600), stack: String(q.stack || '').slice(0, 6000), detail: String(q.where || '').slice(0, 300) });
});

ipcMain.handle('file:open', async () => {
  const r = await dialog.showOpenDialog({ properties: ['openFile', 'multiSelections'], filters: OPEN_FILTERS });
  if (r.canceled) return [];
  return Promise.all(r.filePaths.map(readPath));
});

// Saves in the format the Save As dialog's file type (or the name typed) picks: GenBank, EMBL, DDBJ, GFF3, FASTA or plain text. The page
// sends the text for each format that suits the sequence, and only these open formats are ever written (never the legacy .dna).
// A path is written to directly only if the user chose it in a Save dialog during this session, so a page can never overwrite other files.
const SAVE_TYPES = [
  { id: 'gbk', name: 'GenBank (keeps annotations)', exts: ['gb', 'gbk', 'gbff', 'genbank'] },
  { id: 'gp', name: 'GenPept (protein, keeps annotations)', exts: ['gp'] },
  { id: 'embl', name: 'EMBL flat file', exts: ['embl'] },
  { id: 'ddbj', name: 'DDBJ flat file', exts: ['ddbj'] },
  { id: 'gff3', name: 'GFF3 (annotations and sequence)', exts: ['gff3', 'gff'] },
  { id: 'fa', name: 'FASTA (sequence only)', exts: ['fa', 'fasta', 'fas', 'fna', 'faa'] },
  { id: 'txt', name: 'Plain text (sequence only)', exts: ['txt', 'seq'] }
];
// Save may write back to a file the person chose (opened, saved to, or inside a folder they added), including after a restart.
const granted = p => typeof p === 'string' && roots.allows(p);
// Writes one sequence file safely and asks the person what to do when it cannot be done in the usual way.
// Returns true when the file was written, 'copy' when the person asked to save a copy instead, false otherwise.
async function writeSequenceFile(target, text, rawBytes) {
  const real = await realKey(target), state = diskState.get(real) || {};
  const bytes = rawBytes || savefile.applyStyle(text, state.style);       // rawBytes: the file as it was with only its identifier lines added
  const name = path.basename(target);
  const ask = async (message, detail, buttons) => (await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', message, detail, buttons, defaultId: 0, cancelId: buttons.length - 1, noLink: true })).response;
  let force = false, skipBackup = false;
  for (;;) {
    const r = await savefile.saveFileSafely(target, bytes, { baseline: state.stamp || null, force, skipBackup, backupDir: backupDir(), session: saveSession });
    if (r.status === 'ok') { diskState.set(r.path, { stamp: r.stamp, style: state.style || savefile.styleOf(bytes) }); folderSvc.noteOwnWrite(r.path, r.stamp.sha256); draftHost.clearRecovery(r.path); return true; }
    if (r.status === 'conflict') {
      const i = await ask('"' + name + '" was changed by another program since you opened it.', 'Your version has not been saved. If you replace the file, the version now on disk is first kept as a backup.', ['Cancel', 'Save a copy…', 'Replace the file with my version']);
      if (i === 1) return 'copy'; if (i === 2) { force = true; continue; } return false;
    }
    if (r.status === 'readonly') { return (await ask('"' + name + '" is read-only.', 'It has not been changed. You can save a copy somewhere else.', ['Cancel', 'Save a copy…'])) === 1 ? 'copy' : false; }
    if (r.status === 'nodirwrite') { return (await ask('CloneBio cannot write in the folder that holds "' + name + '".', 'It has not been changed. You can save a copy somewhere else.', ['Cancel', 'Save a copy…'])) === 1 ? 'copy' : false; }
    if (r.status === 'locked') {
      const i = await ask('Could not save "' + name + '": another program is using it.', 'Close it there and try again, or save a copy. Your changes are still open here.', ['Try again', 'Save a copy…', 'Cancel']);
      if (i === 0) continue; return i === 1 ? 'copy' : false;
    }
    if (r.status === 'backup-failed') {
      const i = await ask('A backup copy of "' + name + '" could not be made first.', (r.message || '') + '\nIf you go on, the old version will not be kept.', ['Cancel', 'Save without a backup']);
      if (i === 1) { skipBackup = true; continue; } return false;
    }
    await ask('Could not save "' + name + '".', (r.message || 'An unknown problem came up.') + (r.backup ? '\nThe version that was there before is kept at ' + r.backup + '.' : ''), ['OK']);
    return false;
  }
}

// The file on disk with an identifier put in, when the file is exactly as it was read (same bytes as the stamp from the open).
// -> { bytes } | { same: true } | null (not possible: the whole file is written by the ordinary writer instead)
async function patchFromDisk(target, want) {
  const state = diskState.get(await realKey(target));
  if (!state || !state.stamp || !want || typeof want.id !== 'string') return null;
  let buf; try { buf = await fs.readFile(target); } catch (_) { return null; }
  if (savefile.sha256(buf) !== state.stamp.sha256) return null;              // changed since it was read: the normal save reports that
  const clean = { id: want.id, parent: typeof want.parent === 'string' ? want.parent : undefined, history: (Array.isArray(want.history) ? want.history : []).slice(0, 5).filter(h => h && typeof h.at === 'string' && typeof h.label === 'string').map(h => ({ at: h.at.slice(0, 40), label: h.label.slice(0, 300) })) };
  let out; try { out = idpatch.patchRecordText(new Uint8Array(buf.buffer, buf.byteOffset, buf.length), clean); } catch (_) { return null; }
  if (!out) return null;
  const outBuf = Buffer.from(out.buffer, out.byteOffset, out.length);
  return Buffer.compare(outBuf, buf) === 0 ? { same: true } : { bytes: outBuf };
}
ipcMain.handle('file:save', async (_e, { suggestedName, text, fasta, texts, format, path: target, askWhere, loses, idPatch }) => {
  const byFormat = {};
  if (texts && typeof texts === 'object') for (const t of SAVE_TYPES) if (typeof texts[t.id] === 'string') byFormat[t.id] = texts[t.id];
  if (typeof text === 'string' && !byFormat.gbk && !texts) byFormat.gbk = text;
  if (typeof fasta === 'string' && !byFormat.fa && !texts) byFormat.fa = fasta;
  const types = SAVE_TYPES.filter(t => byFormat[t.id] !== undefined);
  if (!types.length) throw new Error('Nothing to save.');
  let preferred = types.find(t => t.id === format) || types[0];
  // Save: write straight back to the file this session opened or saved, when it is an open format that suits the sequence
  if (target && !askWhere && granted(target)) {
    const own = types.find(t => t.exts.includes(extOf(target)));
    let again = false;
    if (own) {
      // a sequence-only file would lose the annotations and primers: say so before it happens
      if ((own.id === 'fa' || own.id === 'txt') && Number(loses) > 0) {
        const i = (await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', noLink: true, message: 'Saving "' + path.basename(target) + '" keeps only the sequence.', detail: Number(loses) + (Number(loses) === 1 ? ' annotation or primer' : ' annotations and primers') + ' would be lost. You can save as GenBank instead, which keeps them.', buttons: ['Cancel', 'Save as GenBank instead…', 'Save the sequence only'], defaultId: 1, cancelId: 0 })).response;
        if (i === 0) return null;
        if (i === 1) { again = true; preferred = types.find(t => t.id === 'gbk') || types.find(t => t.id === 'gp') || preferred; }
      }
      if (!again) {
        // a file that is otherwise unchanged gets only its identifier lines added; the rest of its bytes stay exactly as they were
        const patched = idPatch ? await patchFromDisk(target, idPatch) : null;
        if (patched && patched.same) return { name: path.basename(target), path: target, format: own.id };       // already carries it: nothing to write
        const done = await writeSequenceFile(target, byFormat[own.id], patched && patched.bytes);
        if (done === true) return { name: path.basename(target), path: target, format: own.id };
        if (done !== 'copy') return null;
      }
    }
  }
  const base = String(suggestedName || 'sequence').replace(/[\\/:*?"<>|]/g, '_').replace(/\.[A-Za-z0-9]+$/, '');
  // the format used last is the first in the list, which is the one the dialog starts on
  const ordered = [preferred].concat(types.filter(t => t !== preferred));
  const r = await dialog.showSaveDialog({ defaultPath: base + '.' + preferred.exts[0], filters: ordered.map(t => ({ name: t.name, extensions: t.exts })) });
  if (r.canceled || !r.filePath) return null;
  // the format is read from the name that was chosen
  const ext = path.extname(r.filePath).slice(1).toLowerCase();
  const chosen = types.find(t => t.exts.includes(ext)) || preferred;
  const wrote = await writeSequenceFile(r.filePath, byFormat[chosen.id]);
  if (wrote !== true) return null;
  if (chosen.id !== 'fa' && chosen.id !== 'txt') roots.addFile(r.filePath);
  return { name: path.basename(r.filePath), path: r.filePath, format: chosen.id };
});

// Gel images: the Save As window offers TIFF, PNG and JPEG, and only a path chosen in it during this session can be written to, so a page
// can never overwrite the original photograph or any other file.
const IMAGE_TYPES = [
  { id: 'tiff', name: 'TIFF image', exts: ['tif', 'tiff'] },
  { id: 'png', name: 'PNG image', exts: ['png'] },
  { id: 'jpeg', name: 'JPEG image', exts: ['jpg', 'jpeg'] }
];
const approvedImagePaths = new Set();
ipcMain.handle('image:choose', async (_e, { suggestedName, format }) => {
  const preferred = IMAGE_TYPES.find(t => t.id === format) || IMAGE_TYPES[0];
  const base = String(suggestedName || 'gel').replace(/[\\/:*?"<>|]/g, '_').replace(/\.[A-Za-z0-9]+$/, '');
  const ordered = [preferred].concat(IMAGE_TYPES.filter(t => t !== preferred));
  const r = await dialog.showSaveDialog({ defaultPath: base + '.' + preferred.exts[0], filters: ordered.map(t => ({ name: t.name, extensions: t.exts })) });
  if (r.canceled || !r.filePath) return null;
  const ext = path.extname(r.filePath).slice(1).toLowerCase();
  const chosen = IMAGE_TYPES.find(t => t.exts.includes(ext)) || preferred;
  const final = IMAGE_TYPES.some(t => t.exts.includes(ext)) ? r.filePath : r.filePath + '.' + chosen.exts[0];
  approvedImagePaths.add(final);
  return { path: final, format: chosen.id };
});
ipcMain.handle('image:write', async (_e, { path: target, bytes }) => {
  // writable: a path chosen in the Save As window, or a picture file this session opened (Save writes back to it)
  const imageExt = IMAGE_TYPES.some(t => t.exts.includes(extOf(String(target))));
  if (typeof target !== 'string' || !(approvedImagePaths.has(target) || (granted(target) && imageExt)) || !(bytes instanceof Uint8Array)) throw new Error('Choose where to save first.');
  await fs.writeFile(target, Buffer.from(bytes));
  return { name: path.basename(target), path: target };
});

// Saves a picture or a text export chosen in a Save dialog. Only these file types are offered.
const EXPORT_TYPES = { png: 'PNG image', tif: 'TIFF image', jpg: 'JPEG image', webp: 'WebP image', csv: 'CSV file', fa: 'FASTA file', svg: 'SVG image', pdf: 'PDF document' };
ipcMain.handle('file:save-binary', async (_e, { suggestedName, bytes, ext }) => {
  if (!(bytes instanceof Uint8Array) || !EXPORT_TYPES[ext]) throw new Error('Nothing to save.');
  const base = String(suggestedName || 'file').replace(/[\\/:*?"<>|]/g, '_').replace(/\.[A-Za-z0-9]+$/, '');
  const r = await dialog.showSaveDialog({ defaultPath: base + '.' + ext, filters: [{ name: EXPORT_TYPES[ext], extensions: [ext] }] });
  if (r.canceled || !r.filePath) return null;
  await fs.writeFile(r.filePath, Buffer.from(bytes));
  return { name: path.basename(r.filePath), path: r.filePath };
});

ipcMain.handle('app:info', () => ({ version: app.getVersion(), platform: process.platform, theme: nativeTheme.themeSource }));

// The page keeps device-state.json and settings.json through these two calls (fixed names only; each write is atomic).
ipcMain.handle('state:read', (_e, name) => stateAccess.read(name));
ipcMain.handle('state:write', (_e, name, text) => stateAccess.write(name, text));
ipcMain.on('state:flush', (e, name, text) => { try { stateAccess.write(name, text); } catch (_) { /* the page is closing */ } e.returnValue = true; });
// A file that was open at the last quit, opened again from where it is (it must be one the person granted).
ipcMain.handle('file:reopen', async (_e, p) => (granted(p) ? readPath(path.resolve(String(p))) : { name: path.basename(String(p)), path: String(p), error: 'This file is not one you opened.' }));

// Light, dark or follow the system; keeps native menus and dialogs in step with the page.
// The chosen theme is also kept here, so the next launch opens in it from the first frame (the page only learns it after it loads).
const themeFile = () => path.join(app.getPath('userData'), 'theme.json');
function loadSavedTheme() {
  try { const m = JSON.parse(fsSync.readFileSync(themeFile(), 'utf8')).mode; if (m === 'light' || m === 'dark') nativeTheme.themeSource = m; } catch (_) { /* no saved choice: follow the system */ }
}
ipcMain.on('theme:set', (_e, mode) => {
  nativeTheme.themeSource = ['light', 'dark'].includes(mode) ? mode : 'system';
  try { writeFileAtomic(themeFile(), JSON.stringify({ mode: nativeTheme.themeSource })); } catch (_) { /* not kept */ }
  // the Windows caption buttons are drawn by the system, so they are told the page's colours
  if (process.platform === 'win32' && win && !win.isDestroyed()) {
    const c = currentColors();
    win.setBackgroundColor(c.bg);
    win.setTitleBarOverlay({ color: c.bar, symbolColor: c.symbol, height: TITLEBAR_H });
  }
});

// The renderer calls this once its listeners exist, so files opened at launch are not lost.
ipcMain.on('app:ready', () => { rendererReady = true; flush(); });

// One CloneBio at a time: a second launch (a double-click) hands its files to the first.
if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', (_e, argv) => {
    if (win) { if (win.isMinimized()) win.restore(); win.focus(); } else createWindow();
    deliver(pathsFromArgv(argv));
  });

  // macOS: double-click, "Open with", or dropping a file on the Dock icon. May fire before ready.
  app.on('open-file', (event, p) => {
    event.preventDefault();
    if (!ALLOWED.has(extOf(p))) return;
    if (!app.isReady()) { pendingPaths.push(p); return; }
    if (!win) createWindow(); else win.focus();
    deliver([p]);
  });

  app.whenReady().then(() => {
    roots.load();
    if (portableState.problem) dialog.showMessageBox({ type: 'warning', noLink: true, message: 'The portable data folder cannot be used.', detail: portableState.problem, buttons: ['OK'] });
    // leftovers of interrupted saves, and edits shelved more than 30 days ago
    try { draftHost.pruneShelf(); draftHost.cleanTemps(roots.folders().map(f => f.path).concat([path.join(app.getPath('documents'), 'CloneBio', 'Drafts')])); } catch (_) { /* housekeeping only */ }
    try { versionsHost.sweep(); } catch (_) { /* snapshots of never-saved sequences that were left a long time are removed; a failure changes nothing */ }
    loadSavedTheme();
    loadRecent();
    pruneOpenTmp();
    buildMenu();
    createWindow();
    require('./smoke.js').start(app, () => win);   // does nothing unless CLONEBIO_SMOKE_OUT is set (packaged-app smoke test)
    // a report from a run that ended badly is mentioned once, and only mentioned
    try {
      const u = crashHost.unseen();
      if (u) { crashHost.markSeen(u.name); setTimeout(() => dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'info', noLink: true, message: 'CloneBio ran into a problem last time.', detail: 'A short report was written on this computer. It holds no sequences and has not been sent anywhere. You can read it, or attach it to a message if you want help.', buttons: ['OK', 'Show the report'], defaultId: 0, cancelId: 0 }).then(r => { if (r.response === 1) shell.showItemInFolder(u.file); }), 1500); }
    } catch (_) { /* never a second failure */ }
    deliver(pendingPaths.splice(0).concat(pathsFromArgv(process.argv)));
    try { require('electron').powerMonitor.on('resume', () => folderSvc.rescanAll(0)); } catch (_) { /* no power events here */ }
    app.on('before-quit', () => { quitting = true; folderSvc.closeAll(); sidecarHost.unwatchAll(); });
    app.on('activate', () => { if (BrowserWindow.getAllWindows().length === 0) createWindow(); });
  });
  app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
}
