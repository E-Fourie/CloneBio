// CloneBio desktop shell. The renderer is sandboxed and has no Node access; it
// reaches the disk only through the calls exposed in preload.js.
const { app, BrowserWindow, dialog, ipcMain, shell, Menu, nativeTheme } = require('electron');
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');
const EXT = require('./extensions');
const { writeFileAtomic } = require('./atomic.js');
const savefile = require('./savefile.js');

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
  try { const r = JSON.parse(fsSync.readFileSync(recentFile(), 'utf8')); if (Array.isArray(r)) recent = r.filter(x => typeof x === 'string' && ALLOWED.has(extOf(x))).slice(0, MAX_RECENT); } catch (_) { recent = []; }
}
function saveRecent() { try { writeFileAtomic(recentFile(), JSON.stringify(recent)); } catch (_) { /* the list is a convenience: carry on without it */ } }
function addRecent(p) {
  if (!ALLOWED.has(extOf(p))) return;
  recent = [p].concat(recent.filter(x => x !== p)).slice(0, MAX_RECENT);
  saveRecent();
  try { app.addRecentDocument(p); } catch (_) { /* not every system has a recent list */ }
  if (app.isReady()) buildMenu();
}
function clearRecent() { recent = []; saveRecent(); try { app.clearRecentDocuments(); } catch (_) { /* ignore */ } buildMenu(); }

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
    openedPaths.add(p);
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
  // The page asks to stay open when it has unsaved edits; let the user decide.
  win.webContents.on('will-prevent-unload', e => {
    const choice = dialog.showMessageBoxSync(win, {
      type: 'warning', buttons: ['Keep editing', 'Discard changes and close'], defaultId: 0, cancelId: 0,
      message: 'You have changes that are not saved.', detail: 'If you close now they will be lost.'
    });
    if (choice === 1) e.preventDefault();
  });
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
        item('Save', 'save', 'CmdOrCtrl+S'),
        item('Save As…', 'save-as', 'CmdOrCtrl+Shift+S'),
        item('Export as FASTA…', 'export-fasta'),
        item('Save Map as PNG…', 'save-map-png'),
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
        item('Show or Hide Sidebar', 'toggle-sidebar', 'CmdOrCtrl+B'),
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
        item('Keyboard Shortcuts', 'shortcuts', 'CmdOrCtrl+/'),
        item('Check for Updates…', 'check-updates'),
        item('License', 'license'),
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

const folderRoots = new Set();
const SKIP_DIRS = new Set(['node_modules', '.git']);
const MAX_LISTED = 5000;
async function listFolder(root) {
  const wanted = new Set(EXT.ALL), entries = [];
  async function walk(dir, depth) {
    let items;
    try { items = await fs.readdir(dir, { withFileTypes: true }); } catch (_) { return; }
    items.sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
    for (const it of items) {
      if (entries.length >= MAX_LISTED || it.name.startsWith('.')) continue;
      const full = path.join(dir, it.name);
      if (it.isDirectory()) { if (depth < 4 && !SKIP_DIRS.has(it.name)) await walk(full, depth + 1); }
      else if (it.isFile() && wanted.has(path.extname(it.name).slice(1).toLowerCase())) entries.push({ name: it.name, rel: path.relative(root, full), path: full });
    }
  }
  await walk(root, 0);
  return { name: path.basename(root), path: root, entries, truncated: entries.length >= MAX_LISTED };
}
ipcMain.handle('folder:choose', async () => {
  const r = await dialog.showOpenDialog({ properties: ['openDirectory'] });
  if (r.canceled || !r.filePaths.length) return null;
  folderRoots.add(r.filePaths[0]);
  return listFolder(r.filePaths[0]);
});
ipcMain.handle('folder:refresh', async (_e, root) => (folderRoots.has(root) ? listFolder(root) : null));
ipcMain.handle('folder:read', async (_e, p) => {
  let full = path.resolve(String(p));
  // judged on the real location, so a link inside the folder that points outside it does not count, and a drive root works
  try { full = fsSync.realpathSync(full); } catch (_) { /* a missing file is reported by readPath */ }
  const inside = [...folderRoots].some(r => {
    let root = r; try { root = fsSync.realpathSync(r); } catch (_) { /* use as given */ }
    const rel = path.relative(root, full);
    return !!rel && !rel.startsWith('..') && !path.isAbsolute(rel);
  });
  if (!inside) return { name: path.basename(full), path: full, error: 'This file is not in an open folder.' };
  return readPath(full);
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
const approvedSavePaths = new Set();
const openedPaths = new Set();      // files this session opened: Save may write back to them (unless they are a format CloneBio never writes)
// Writes one sequence file safely and asks the person what to do when it cannot be done in the usual way.
// Returns true when the file was written, 'copy' when the person asked to save a copy instead, false otherwise.
async function writeSequenceFile(target, text) {
  const real = await realKey(target), state = diskState.get(real) || {};
  const bytes = savefile.applyStyle(text, state.style);
  const name = path.basename(target);
  const ask = async (message, detail, buttons) => (await dialog.showMessageBox(win && !win.isDestroyed() ? win : undefined, { type: 'warning', message, detail, buttons, defaultId: 0, cancelId: buttons.length - 1, noLink: true })).response;
  let force = false, skipBackup = false;
  for (;;) {
    const r = await savefile.saveFileSafely(target, bytes, { baseline: state.stamp || null, force, skipBackup, backupDir: backupDir(), session: saveSession });
    if (r.status === 'ok') { diskState.set(r.path, { stamp: r.stamp, style: state.style || savefile.styleOf(bytes) }); return true; }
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

ipcMain.handle('file:save', async (_e, { suggestedName, text, fasta, texts, format, path: target, askWhere, loses }) => {
  const byFormat = {};
  if (texts && typeof texts === 'object') for (const t of SAVE_TYPES) if (typeof texts[t.id] === 'string') byFormat[t.id] = texts[t.id];
  if (typeof text === 'string' && !byFormat.gbk && !texts) byFormat.gbk = text;
  if (typeof fasta === 'string' && !byFormat.fa && !texts) byFormat.fa = fasta;
  const types = SAVE_TYPES.filter(t => byFormat[t.id] !== undefined);
  if (!types.length) throw new Error('Nothing to save.');
  let preferred = types.find(t => t.id === format) || types[0];
  // Save: write straight back to the file this session opened or saved, when it is an open format that suits the sequence
  if (target && !askWhere && (approvedSavePaths.has(target) || openedPaths.has(target))) {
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
        const done = await writeSequenceFile(target, byFormat[own.id]);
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
  if (chosen.id !== 'fa' && chosen.id !== 'txt') approvedSavePaths.add(r.filePath);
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
  if (typeof target !== 'string' || !(approvedImagePaths.has(target) || (openedPaths.has(target) && imageExt)) || !(bytes instanceof Uint8Array)) throw new Error('Choose where to save first.');
  await fs.writeFile(target, Buffer.from(bytes));
  return { name: path.basename(target), path: target };
});

// Saves a picture or a text export chosen in a Save dialog. Only these file types are offered.
const EXPORT_TYPES = { png: 'PNG image', tif: 'TIFF image', jpg: 'JPEG image', webp: 'WebP image', csv: 'CSV file', fa: 'FASTA file' };
ipcMain.handle('file:save-binary', async (_e, { suggestedName, bytes, ext }) => {
  if (!(bytes instanceof Uint8Array) || !EXPORT_TYPES[ext]) throw new Error('Nothing to save.');
  const base = String(suggestedName || 'file').replace(/[\\/:*?"<>|]/g, '_').replace(/\.[A-Za-z0-9]+$/, '');
  const r = await dialog.showSaveDialog({ defaultPath: base + '.' + ext, filters: [{ name: EXPORT_TYPES[ext], extensions: [ext] }] });
  if (r.canceled || !r.filePath) return null;
  await fs.writeFile(r.filePath, Buffer.from(bytes));
  return { name: path.basename(r.filePath), path: r.filePath };
});

ipcMain.handle('app:info', () => ({ version: app.getVersion(), platform: process.platform }));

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
    loadSavedTheme();
    loadRecent();
    buildMenu();
    createWindow();
    deliver(pendingPaths.splice(0).concat(pathsFromArgv(process.argv)));
    app.on('activate', () => { if (BrowserWindow.getAllWindows().length === 0) createWindow(); });
  });
  app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
}
