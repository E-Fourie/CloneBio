// Host adapter: the desktop app uses native dialogs (window.cloneBioHost), the
// plain browser (used while developing) falls back to an <input type=file> and a download.
(function () {
  const native = window.cloneBioHost;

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

  // A folder of sequence files: { name, path?, entries: [{ name, rel }], truncated, read(entry) -> file, refresh() }.
  const WANTED = /\.(gbk|gb|gp|gbff|genbank|fa|fas|fasta|fna|faa|prot|protein|embl|ddbj|gff3|gff|dna|ab1)$/i;
  function nativeFolder(r) {
    if (!r) return null;
    return { name: r.name, path: r.path, entries: r.entries, truncated: r.truncated, read: e => native.readFromFolder(e.path), refresh: async () => nativeFolder(await native.refreshFolder(r.path)) };
  }
  function pickFolder() {
    return new Promise(resolve => {
      const input = document.createElement('input');
      input.type = 'file'; input.webkitdirectory = true;
      input.onchange = () => {
        const files = [...input.files].filter(f => WANTED.test(f.name) && !/(^|\/)\./.test(f.webkitRelativePath));
        if (!input.files.length) { resolve(null); return; }
        const top = (input.files[0].webkitRelativePath || '').split('/')[0] || 'Folder';
        const entries = files.map(f => ({ name: f.name, rel: f.webkitRelativePath.split('/').slice(1).join('/'), file: f })).sort((a, b) => a.rel.localeCompare(b.rel, undefined, { numeric: true }));
        resolve({ name: top, entries, truncated: false, read: async e => ({ name: e.name, bytes: new Uint8Array(await e.file.arrayBuffer()) }), refresh: async () => null });
      };
      input.oncancel = () => resolve(null);
      input.click();
    });
  }

  // The app's own small files (device-state.json, settings.json). In a plain browser they live in memory only (development use).
  const memoryFiles = new Map();
  const stateFiles = native && native.stateRead
    ? { read: n => native.stateRead(n), write: (n, t) => native.stateWrite(n, t), flush: (n, t) => native.stateFlush(n, t) }
    : { read: n => Promise.resolve(memoryFiles.has(n) ? memoryFiles.get(n) : null), write: (n, t) => { memoryFiles.set(n, t); return Promise.resolve(); }, flush: (n, t) => { memoryFiles.set(n, t); } };

  window.CloneBioHost = {
    stateFiles,
    // a file open at the last quit, read again from where it is: { name, path, bytes } or { error }
    reopenFile: native && native.reopenFile ? p => native.reopenFile(p) : null,
    // a folder that was open at the last quit, listed again (null when it is gone)
    reopenFolder: native && native.refreshFolder ? async p => nativeFolder(await native.refreshFolder(p)) : null,
    checkForUpdates: native && native.checkForUpdates ? () => native.checkForUpdates() : null,
    installUpdate: native && native.installUpdate ? () => native.installUpdate() : null,
    openUpdatePage: native && native.openUpdatePage ? url => native.openUpdatePage(url) : () => {},
    // online BLAST (desktop only)
    blast: native && native.blastRun ? { run: q => native.blastRun(q), cancel: () => native.blastCancel(), onProgress: cb => native.onBlastProgress(cb) } : null,
    bam: native && native.bamChoose ? { choose: () => native.bamChoose(), analyze: q => native.bamAnalyze(q) } : null,
    openFolder: native ? async () => nativeFolder(await native.chooseFolder()) : pickFolder,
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
