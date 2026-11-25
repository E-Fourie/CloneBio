// Host adapter: the desktop app uses native dialogs (window.cloneBioHost), the
// plain browser (used while developing) falls back to an <input type=file> and a download.
(function () {
  const native = window.cloneBioHost;

  // A script error in this window is handed to the main program, which writes a small local report (never sent anywhere; see PRIVACY.md).
  // Only the message, the stack and the place go, never a document.
  if (native && native.reportPageError) {
    const send = (message, stack, where) => { try { native.reportPageError({ message: String(message || ''), stack: String(stack || ''), where: String(where || '') }); } catch (_) { /* reporting must never fail the page */ } };
    window.addEventListener('error', e => send(e.message, e.error && e.error.stack, (e.filename ? String(e.filename).split('/').pop() : '') + ':' + e.lineno + ':' + e.colno));
    window.addEventListener('unhandledrejection', e => { const r = e.reason; send(r && r.message ? r.message : String(r), r && r.stack, 'promise'); });
  }

  function pickFiles() {
    return new Promise(resolve => {
      const input = document.createElement('input');
      input.type = 'file';
      input.multiple = true;
      input.accept = '.gb,.gbk,.gp,.gbff,.genbank,.fa,.fas,.fasta,.fna,.faa,.prot,.protein,.embl,.ddbj,.gff3,.gff,.txt,.seq,.dna,.ab1,.tif,.tiff,.png,.jpg,.jpeg,.bmp,.webp';
      input.onchange = () => resolve(readBrowserFiles(input.files));
      input.click();
    });
  }

  async function readBrowserFiles(fileList) {
    const out = [];
    for (const f of fileList) out.push({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) });
    return out;
  }

  // In a plain browser there is no Save dialog, so Save As asks which format by number, and the file is downloaded.
  const SAVE_LABELS = { gbk: ['GenBank', 'gb'], gp: ['GenPept', 'gp'], embl: ['EMBL', 'embl'], ddbj: ['DDBJ', 'ddbj'], gff3: ['GFF3', 'gff3'], fa: ['FASTA', 'fa'], txt: ['Plain text', 'txt'] };
  function downloadText(suggestedName, text, opts) {
    const o = opts || {};
    const texts = o.texts || { gbk: text, fa: o.fasta };
    const ids = Object.keys(SAVE_LABELS).filter(id => typeof texts[id] === 'string');
    let id = ids.includes(o.format) ? o.format : ids[0];
    if (o.askWhere && ids.length > 1 && typeof window.prompt === 'function') {
      const pick = window.prompt('Save as which format?\n' + ids.map((k, i) => (i + 1) + ' = ' + SAVE_LABELS[k][0]).join('\n'), String(ids.indexOf(id) + 1));
      if (pick === null) return Promise.resolve(null);
      id = ids[Number(pick) - 1] || id;
    }
    const base = String(suggestedName || 'sequence').replace(/[\\/:*?"<>|]/g, '_').replace(/\.[A-Za-z0-9]+$/, '');
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([texts[id]], { type: 'text/plain' }));
    a.download = base + '.' + SAVE_LABELS[id][1];
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);      // not at once: some browsers have not started the download yet
    return Promise.resolve({ name: a.download, path: null, format: id });
  }

  function downloadBytes(suggestedName, bytes, ext) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([bytes], { type: ext === 'png' ? 'image/png' : ext === 'csv' ? 'text/csv' : 'text/plain' }));
    a.download = String(suggestedName || 'file').replace(/[\\/:*?"<>|]/g, '_').replace(/\.[A-Za-z0-9]+$/, '') + '.' + ext;
    document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);      // not at once: some browsers have not started the download yet
    return Promise.resolve({ name: a.download, path: null });
  }

  // A folder bench's files: { roots: [{ rootId, name, path, missing }], sep, list(rootId, rel, cursor), details(rootId, rels), find(rootId, query),
  // read(rootId, rel), locate(rootId), remove(rootId), onChanged(cb), onIndexed(cb) }. On the desktop everything is asked of the main
  // process, a page at a time; in a plain browser (development only) a chosen folder is held in memory.
  const SEP = native && native.platform === 'win32' ? '\\' : '/';
  function nativeModel(roots) {
    return {
      roots: roots.map(r => ({ rootId: r.rootId, name: r.name, path: r.path, exists: r.exists !== false && !r.missing, missing: r.exists === false || !!r.missing })), sep: SEP,
      list: (id, rel, cursor) => native.foldersList(id, rel, cursor), details: (id, rels) => native.foldersDetails(id, rels), find: (id, q) => native.foldersFind(id, q),
      read: (id, rel) => native.foldersRead(id, rel), inventory: native.foldersInventory ? (id, opts) => native.foldersInventory(id, opts) : null, locate: id => native.foldersLocate(id), remove: id => native.foldersRemove(id),
      onChanged: cb => native.onFolderChanged(cb), onIndexed: cb => native.onFolderIndexed(cb)
    };
  }
  const WANTED = /\.(gbk|gb|gp|gbff|genbank|fa|fas|fasta|fna|faa|prot|protein|embl|ddbj|gff3|gff|dna|ab1)$/i;
  function webModel(name, files) {
    const rels = files.map(f => ({ rel: f.webkitRelativePath.split('/').slice(1).join('/'), file: f })).filter(x => x.rel && !/(^|\/)\./.test(x.rel) && WANTED.test(x.rel));
    const byRel = new Map(rels.map(x => [x.rel, x.file]));
    return {
      roots: [{ rootId: 'web', name, path: name, missing: false }], sep: '/',
      list: async (_id, rel) => {
        const dirs = new Set(), out = [], pre = rel ? rel + '/' : '';
        for (const x of rels) { if (!x.rel.startsWith(pre)) continue; const rest = x.rel.slice(pre.length), i = rest.indexOf('/'); if (i < 0) out.push({ name: rest, rel: x.rel, kind: 'file' }); else dirs.add(rest.slice(0, i)); }
        const col = new Intl.Collator(undefined, { numeric: true });
        return { entries: [...dirs].sort(col.compare).map(d => ({ name: d, rel: pre + d, kind: 'dir' })).concat(out.sort((a, b) => col.compare(a.name, b.name))), next: null };
      },
      details: async () => [], find: async (_id, q) => ({ matches: rels.filter(x => x.rel.toLowerCase().includes(String(q).toLowerCase())).map(x => ({ rel: x.rel, name: x.rel.split('/').pop() })), indexing: false }),
      read: async (_id, rel) => { const f = byRel.get(rel); return { name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) }; },
      locate: async () => null, remove: async () => true, onChanged: () => () => {}, onIndexed: () => () => {}
    };
  }
  async function pickFolder() {
    if (native && native.foldersAdd) { const r = await native.foldersAdd(); return r ? { root: r, model: nativeModel([r]) } : null; }
    return new Promise(resolve => {
      const input = document.createElement('input');
      input.type = 'file'; input.webkitdirectory = true;
      input.onchange = () => {
        if (!input.files.length) { resolve(null); return; }
        const top = (input.files[0].webkitRelativePath || '').split('/')[0] || 'Folder';
        resolve({ root: { rootId: 'web', name: top, path: top }, model: webModel(top, [...input.files]) });
      };
      input.oncancel = () => resolve(null);
      input.click();
    });
  }
  // folders remembered from the last run: the roots the main process still has, matched by identifier, then by path
  async function reopenFolders(wanted) {
    if (!native || !native.foldersRoots) return [];
    const have = await native.foldersRoots();
    return wanted.map(w => have.find(r => r.rootId === w.rootId) || have.find(r => r.path === w.path) || { rootId: w.rootId, path: w.path, name: w.path.split(/[\\/]/).pop() || w.path, exists: false, ungranted: true });
  }

  // What the old versions kept in the browser's own storage. This is the only place that reads it, and only for the one-time rescue.
  function readOldKeys() {
    const keys = {};
    try { for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); if (/^clonebio\./.test(k)) keys[k] = localStorage.getItem(k); } } catch (_) { /* no storage: nothing to rescue */ }
    return keys;
  }
  // the old keys that nothing reads or writes any more (the others, such as the layout and first-steps keys, are still in use and stay)
  const OLD_ONLY = /^clonebio\.(session|spaces|pinned|clean|sidebar|theme|setting\..+|pcrConditions|cellcount)$/;
  function oldOnlyKeys() { const out = []; try { for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); if (OLD_ONLY.test(k)) out.push(k); } } catch (_) { /* no storage */ } return out; }
  function readOldSession() { try { return JSON.parse(localStorage.getItem('clonebio.session') || 'null'); } catch (_) { return null; } }

  // The app's own small files (device-state.json, settings.json). In a plain browser they live in memory only (development use).
  const memoryFiles = new Map();
  const stateFiles = native && native.stateRead
    ? { read: n => native.stateRead(n), write: (n, t) => native.stateWrite(n, t), flush: (n, t) => native.stateFlush(n, t) }
    : { read: n => Promise.resolve(memoryFiles.has(n) ? memoryFiles.get(n) : null), write: (n, t) => { memoryFiles.set(n, t); return Promise.resolve(); }, flush: (n, t) => { memoryFiles.set(n, t); } };

  window.CloneBioHost = {
    stateFiles,
    // the one-time rescue of the old browser-storage session (desktop only)
    legacy: native && native.legacyImport ? { import: () => native.legacyImport(readOldKeys()), session: readOldSession, cleanup: {
      // what is left of the old version's data: the old browser entries (only the ones nothing uses any more) and the safety-copy folder
      info: async () => { const i = native.legacyCleanupInfo ? await native.legacyCleanupInfo() : { done: false, folder: null, recovered: [] }; return Object.assign({}, i, { oldKeys: oldOnlyKeys().length }); },
      run: async () => { const r = await native.legacyCleanup(); if (r && r.deleted) oldOnlyKeys().forEach(k => { try { localStorage.removeItem(k); } catch (_) { /* nothing more to do */ } }); return r; }
    } } : null,
    // unsaved work kept as files (desktop only; in a plain browser nothing is kept)
    drafts: native && native.draftsWrite ? { write: a => native.draftsWrite(a), discard: p => native.draftsDiscard(p), folder: () => native.draftsFolder() } : null,
    recovery: native && native.recoveryWrite ? { write: a => native.recoveryWrite(a), clear: p => native.recoveryClear(p), shelve: p => native.recoveryShelve(p), scan: () => native.recoveryScan() } : null,
    // identifiers (desktop only): is another file a copy of this one, and where is a sequence now
    identity: native && native.identityCheck ? { check: q => native.identityCheck(q), resolve: q => native.identityResolve(q) } : null,
    // notes, attachments and run records kept in the hidden .clonebio folder beside the files (desktop only)
    sidecar: native && native.sidecarList ? { list: q => native.sidecarList(q), attach: q => native.sidecarAttach(q), note: q => native.sidecarNote(q), run: q => native.sidecarRun(q), saveCopy: q => native.sidecarSaveCopy(q), open: q => native.sidecarOpen(q), remove: q => native.sidecarRemove(q), saved: q => native.sidecarSaved(q), report: q => native.sidecarReport(q), onChanged: cb => native.onSidecarChanged(cb) } : null,
    // versions (desktop only): automatic snapshots kept in app data, and named versions kept in the hidden .clonebio folder
    versions: native && native.versionsSnapshot ? { snapshot: q => native.versionsSnapshot(q), autoList: q => native.versionsAutoList(q), autoRead: q => native.versionsAutoRead(q), namedList: q => native.versionsNamedList(q), namedSave: q => native.versionsNamedSave(q), namedRead: q => native.versionsNamedRead(q), historySave: q => native.historySave(q), historyLoad: q => native.historyLoad(q) } : null,
    // files changed by other programs and the extra copies sync tools leave (desktop only)
    checkChanged: native && native.filesCheck ? paths => native.filesCheck(paths) : null,
    resolveConflict: native && native.conflictsResolve ? q => native.conflictsResolve(q) : null,
    setDirty: native && native.setDirty ? info => native.setDirty(info) : () => {},
    onSaveAll: native && native.onSaveAll ? cb => native.onSaveAll(cb) : () => {},
    onFlushDrafts: native && native.onFlushDrafts ? cb => native.onFlushDrafts(cb) : () => {},
    reportSavedAll: native && native.reportSavedAll ? n => native.reportSavedAll(n) : () => {},
    reportFlushed: native && native.reportFlushed ? () => native.reportFlushed() : () => {},
    // a file open at the last quit, read again from where it is: { name, path, bytes } or { error }
    reopenFile: native && native.reopenFile ? p => native.reopenFile(p) : null,
    onFolderChanged: native && native.onFolderChanged ? cb => native.onFolderChanged(cb) : () => () => {},
    // the folders remembered from the last run (see reopenFolders); the model for a set of roots
    reopenFolders, folderModel: native && native.foldersList ? nativeModel : null,
    checkForUpdates: native && native.checkForUpdates ? () => native.checkForUpdates() : null,
    installUpdate: native && native.installUpdate ? () => native.installUpdate() : null,
    openUpdatePage: native && native.openUpdatePage ? url => native.openUpdatePage(url) : () => {},
    // online BLAST (desktop only)
    blast: native && native.blastRun ? { run: q => native.blastRun(q), cancel: () => native.blastCancel(), onProgress: cb => native.onBlastProgress(cb) } : null,
    // protein record by accession (desktop only; the confirmation box is in the main process)
    proteinFetch: native && native.proteinFetch ? acc => native.proteinFetch(acc) : null,
    bam: native && native.bamChoose ? { choose: () => native.bamChoose(), analyze: q => native.bamAnalyze(q) } : null,
    // a BAM file dropped on the alignment tab: its path (the page has only a File) and the summary the desktop reads (desktop only)
    bamDrop: native && native.bamOpen && native.pathForFile ? { open: p => native.bamOpen(p), pathFor: f => native.pathForFile(f) } : null,
    openFolder: pickFolder,
    isDesktop: !!native,
    platform: native ? native.platform : 'web',
    openFiles: native ? () => native.openFiles() : pickFiles,
    readBrowserFiles,
    // resolves to { name, path } or null if the user cancelled; `path` is only known on the desktop
    saveText: native ? (n, t, o) => native.saveText(n, t, o) : (n, t, o) => downloadText(n, t, o),
    // pictures and other binary files; resolves to { name } or null if cancelled
    saveBinary: native ? (n, b, ext) => native.saveBinary(n, b, ext) : downloadBytes,
    // gel images: choose where (TIFF, PNG or JPEG), then write there
    chooseImage: native ? (n, fmt) => native.chooseImage(n, fmt) : (n, fmt) => Promise.resolve({ path: String(n || 'gel') + '.' + (fmt === 'jpeg' ? 'jpg' : fmt === 'png' ? 'png' : 'tif'), format: fmt }),
    writeImage: native ? (p, bytes) => native.writeImage(p, bytes) : (p, bytes) => downloadBytes(p.replace(/\.[A-Za-z0-9]+$/, ''), bytes, (p.split('.').pop() || 'png').toLowerCase()),
    info: native ? () => native.info() : () => Promise.resolve({ version: 'web', platform: 'web' }),
    onFilesOpened: native ? cb => native.onFilesOpened(cb) : () => {},
    onMenu: native ? cb => native.onMenu(cb) : () => {},
    ready: native ? () => native.ready() : () => {},
    setTheme: native ? mode => native.setTheme(mode) : () => {}
  };
})();
