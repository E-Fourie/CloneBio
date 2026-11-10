const { contextBridge, ipcRenderer, webUtils } = require('electron');

contextBridge.exposeInMainWorld('cloneBioHost', {
  platform: process.platform,
  openFiles: () => ipcRenderer.invoke('file:open'),
  checkForUpdates: () => ipcRenderer.invoke('update:check'),
  openUpdatePage: url => ipcRenderer.send('update:open', url),
  installUpdate: () => ipcRenderer.invoke('update:install'),
  blastRun: q => ipcRenderer.invoke('blast:run', q),
  blastCancel: () => ipcRenderer.send('blast:cancel'),
  onBlastProgress: cb => { const f = (_e, p) => cb(p); ipcRenderer.on('blast:progress', f); return () => ipcRenderer.removeListener('blast:progress', f); },
  bamChoose: () => ipcRenderer.invoke('bam:choose'),
  bamOpen: p => ipcRenderer.invoke('bam:open', p),
  pathForFile: f => { try { return webUtils.getPathForFile(f); } catch (_) { return ''; } },
  bamAnalyze: q => ipcRenderer.invoke('bam:analyze', q),
  chooseFolder: () => ipcRenderer.invoke('folder:choose'),
  refreshFolder: root => ipcRenderer.invoke('folder:refresh', root),
  readFromFolder: p => ipcRenderer.invoke('folder:read', p),
  saveText: (suggestedName, text, opts) => ipcRenderer.invoke('file:save', { suggestedName, text, fasta: opts && opts.fasta, texts: opts && opts.texts, format: opts && opts.format, path: opts && opts.path, askWhere: !!(opts && opts.askWhere), loses: opts && opts.loses }),
  chooseImage: (suggestedName, format) => ipcRenderer.invoke('image:choose', { suggestedName, format }),
  writeImage: (path, bytes) => ipcRenderer.invoke('image:write', { path, bytes }),
  saveBinary: (suggestedName, bytes, ext) => ipcRenderer.invoke('file:save-binary', { suggestedName, bytes, ext }),
  info: () => ipcRenderer.invoke('app:info'),
  stateRead: name => ipcRenderer.invoke('state:read', name),
  stateWrite: (name, text) => ipcRenderer.invoke('state:write', name, text),
  stateFlush: (name, text) => ipcRenderer.sendSync('state:flush', name, text),
  reopenFile: p => ipcRenderer.invoke('file:reopen', p),
  // Files opened by double-click or "Open with" arrive here as [{ name, path, bytes | error }].
  onFilesOpened: cb => { ipcRenderer.on('files:opened', (_e, files) => cb(files)); },
  onMenu: cb => { ipcRenderer.on('menu', (_e, id) => cb(id)); },
  ready: () => ipcRenderer.send('app:ready'),
  setTheme: mode => ipcRenderer.send('theme:set', mode)
});
