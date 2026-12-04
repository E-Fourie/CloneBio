// roots.json: the folders and single files the person chose in a native dialog (or opened by double-click). Only the main process
// writes it, never the page. It is what lets a restored tab be saved straight away and a folder bench be listed again after a restart,
// while a page still cannot name any path of its own.
//
//   { "kind": "roots", "schema": 1, "folders": [{ "rootId": "r-…", "path": "/abs/dir" }], "files": ["/abs/file.gb", …] }
//
// Paths are judged on their real location (a link that leaves a granted folder does not count).
const fs = require('node:fs');
const path = require('node:path');
const { writeFileAtomic } = require('./atomic.js');

const MAX_FILES = 500;

function insideOf(rootReal, fullReal) {
  const rel = path.relative(rootReal, fullReal);
  return !!rel && !rel.startsWith('..') && !path.isAbsolute(rel);
}
// realpathSync.native, not realpathSync: the JavaScript resolver and the operating system's disagree on Windows (the system one
// turns a short 8.3 component such as RUNNER~1 into its long name). A path resolved by one is compared with, or keyed against,
// paths resolved by the other, node:fs/promises' realpath among them, which is the system one.
const real = p => { try { return fs.realpathSync.native(p); } catch (_) { return p; } };

// opts: { file, mintId(), mapOut(path) -> text, mapIn(text) -> path }
//   mapOut and mapIn are for the portable exe: a path on the exe's drive is stored as `rel:<path from the exe's folder>` and made whole again here,
//   so a folder on a USB stick is still found when the drive letter changes. In memory every path is whole.
function create(opts) {
  const o = opts;
  const mapOut = o.mapOut || (p => p), mapIn = o.mapIn || (p => p);
  const fileName = () => (typeof o.file === 'function' ? o.file() : o.file);
  let folders = [], files = [];
  const folderReal = new Map();     // rootId -> real path, refreshed when the folder is looked at

  function load() {
    folders = []; files = [];
    try {
      const j = JSON.parse(fs.readFileSync(fileName(), 'utf8'));
      if (j && j.kind === 'roots' && j.schema === 1) {
        folders = (Array.isArray(j.folders) ? j.folders : []).filter(f => f && typeof f.path === 'string' && typeof f.rootId === 'string').map(f => Object.assign({}, f, { path: mapIn(f.path) }));
        files = (Array.isArray(j.files) ? j.files : []).filter(f => typeof f === 'string').map(mapIn).slice(-MAX_FILES);
      }
    } catch (_) { /* none yet */ }
    return api;
  }
  function persist() {
    try { fs.mkdirSync(path.dirname(fileName()), { recursive: true }); writeFileAtomic(fileName(), JSON.stringify({ kind: 'roots', schema: 1, folders: folders.map(f => Object.assign({}, f, { path: mapOut(f.path) })), files: files.map(mapOut) }, null, 2) + '\n'); } catch (_) { /* grants then last for this run only */ }
  }

  const api = {
    load,
    folders: () => folders.map(f => ({ rootId: f.rootId, path: f.path, name: path.basename(f.path) || f.path, exists: fs.existsSync(f.path) })),
    addFolder(p) {
      const r = real(path.resolve(p));
      const have = folders.find(f => real(f.path) === r);
      if (have) return have;
      const f = { rootId: 'r-' + o.mintId(), path: path.resolve(p) };
      folders.push(f); persist();
      return f;
    },
    removeFolder(rootId) { folders = folders.filter(f => f.rootId !== rootId); persist(); },
    relocate(rootId, p) {
      const f = folders.find(x => x.rootId === rootId);
      if (!f) return null;
      f.path = path.resolve(p); persist();
      return { rootId: f.rootId, path: f.path, name: path.basename(f.path) || f.path, exists: true };
    },
    folder: rootId => folders.find(f => f.rootId === rootId) || null,
    folderByPath: p => { const r = real(path.resolve(String(p))); return folders.find(f => real(f.path) === r) || null; },
    addFile(p) {
      const full = path.resolve(p);
      if (files.includes(full)) return;
      files.push(full); if (files.length > MAX_FILES) files = files.slice(-MAX_FILES);
      persist();
    },
    // may the page read or write this file? (a granted file, or a file inside a granted folder, judged on real paths)
    allows(p) {
      const full = real(path.resolve(String(p)));
      if (files.some(f => real(f) === full)) return true;
      return folders.some(f => insideOf(real(f.path), full));
    },
    // the folder that holds this file, if any
    rootOf(p) {
      const full = real(path.resolve(String(p)));
      return folders.find(f => insideOf(real(f.path), full)) || null;
    },
    insideOf, real
  };
  return api;
}

module.exports = { create, insideOf };
