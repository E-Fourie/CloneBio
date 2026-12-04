// Folders as the library: lists a folder a page at a time, reads only the start of each sequence file, keeps a rebuildable index of what it
// found, watches the folder for changes made by other programs, and tells the page what changed. Merely looking at a folder never
// writes anything inside it.
//
//   const svc = create({ roots, userData: () => dir, deviceId: () => text, emit(channel, payload), ...injections });
//   svc.open(rootId)                       start watching and indexing a folder (called when it is first listed)
//   svc.listDir(rootId, relDir, cursor)    -> { entries: [{ name, rel, kind: 'dir'|'file', size, mtimeMs, cloudOnly }], next }
//   svc.details(rootId, rels)              -> [{ rel, format, name, len, mol, circ, id, def, cloudOnly }]
//   svc.find(rootId, query)                -> { matches: [...], indexing: bool }       searched in the index, never by walking again
//   svc.resolve(rootId, rel)               -> absolute path of a file inside the folder, or null
//   svc.close(rootId) / svc.closeAll()     stop watching; the index is saved
//   svc.rescanAll(minAgeMs)                a full look at every open folder (the window came back, the computer woke up)
//   svc.noteOwnWrite(path, sha256)         the app just wrote this file: its own change is not reported back
//   svc.entriesWithId(id)                  -> [{ rootId, rel, abs, ft }]   every indexed file that carries this identifier, in every open folder
//   svc.conflicts(rootId)                  -> [{ rel, original, kind, strong }]   files that look like sync-conflict copies (names only; nothing is changed)
//   svc.duplicates(rootId)                 -> [rel]   the files of this folder that share an identifier with another file (nothing is changed)
//   svc.resolveId({ seqId, path })         -> Promise<{ path, via } | null>   where a sequence is now: by identifier first, then by path
// Changes are sent as emit('folder:changed', { rootId, added, removed, changed, renamed, rescan }).
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
// One way of resolving a real path, used everywhere in this file. node:fs's realpathSync is the JavaScript one and
// node:fs/promises' realpath is the operating system's, and on Windows they disagree: the system one turns a short
// 8.3 component such as RUNNER~1 into its long name, the JavaScript one leaves it alone. The folder was opened with
// one and listed with the other, so comparing the two made every folder look as though it sat outside itself and
// nothing could be listed. realpathSync.native is the same resolver the promise version uses.
const realSync = p => fsSync.realpathSync.native(p);
const path = require('node:path');
const crypto = require('node:crypto');
const { execFile } = require('node:child_process');
const EXT = require('./extensions');
const { writeFileAtomic } = require('./atomic.js');
const header = require('../app/js/core/fileheader.js');
const rules = require('../app/js/core/pathrules.js');
const indexcache = require('../app/js/store/indexcache.js');
const folderdiff = require('../app/js/store/folderdiff.js');
const conflictnames = require('../app/js/store/conflictnames.js');
const identity = require('../app/js/store/identity.js');
const { createBatcher } = require('../app/js/store/batcher.js');

const WANTED = new Set(EXT.ALL);
const PAGE = 1000, HEAD = 256 * 1024, HEAD_MORE = 2 * 1024 * 1024, FP_BYTES = 64 * 1024;
const SAVE_INDEX_EVERY = 30000, POLL_EVERY = 30000, SOFT_LIMIT = 100000, MAX_CHANGE_LIST = 5000;
const collator = new Intl.Collator(undefined, { numeric: true });
const sha = buf => crypto.createHash('sha256').update(buf).digest('hex');
const tick = () => new Promise(r => setImmediate(r));
const joinRel = (dir, name) => (dir ? dir + '/' + name : name);
const parentOf = rel => { const i = rel.lastIndexOf('/'); return i < 0 ? '' : rel.slice(0, i); };
const extOf = name => path.extname(name).slice(1).toLowerCase();

// a pool that runs `fn` over the items, `n` at a time, giving the event loop a turn between batches
async function pool(items, n, fn) {
  let i = 0;
  const worker = async () => { for (;;) { const k = i++; if (k >= items.length) return; await fn(items[k], k); if (k % 64 === 63) await tick(); } };
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, worker));
}

async function defaultIsNetwork(p) {
  if (process.platform === 'win32') return p.startsWith('\\\\');
  if (process.platform !== 'darwin') return false;
  return new Promise(resolve => {
    execFile('/sbin/mount', [], { timeout: 3000 }, (err, out) => {
      if (err) return resolve(false);
      const real = (() => { try { return realSync(p); } catch (_) { return p; } })();
      for (const line of String(out).split('\n')) {
        const m = /^(.*) on (\/.*?) \((\w+)/.exec(line);
        if (m && /^(smbfs|nfs|afpfs|webdav|cifs)$/.test(m[3]) && (real === m[2] || real.startsWith(m[2] + '/'))) return resolve(true);
      }
      resolve(false);
    });
  });
}

// opts: { roots, userData(), deviceId(), emit(channel, payload), now, concurrency, watch (fs.watch), isNetwork, timers: { setTimeout, clearTimeout, setInterval, clearInterval }, saveEvery }
function create(opts) {
  const o = Object.assign({ now: () => Date.now(), concurrency: 8, watch: fsSync.watch, isNetwork: defaultIsNetwork, emit: () => {}, saveEvery: SAVE_INDEX_EVERY, debounce: 300, maxWait: 2000, overflow: 2000, pollEvery: POLL_EVERY }, opts);
  const T = Object.assign({ setTimeout, clearTimeout, setInterval, clearInterval }, o.timers || {});
  const states = new Map();
  const stats = { scans: 0, fullRescans: 0 };
  const device8 = () => String(o.deviceId() || 'device').replace(/[^0-9a-f]/gi, '').slice(0, 8).padEnd(8, '0');
  const winPlaceholder = process.platform === 'win32';

  // ── what a directory entry is ──
  async function statOne(state, relDir, dirent) {
    const abs = path.join(state.path, relDir, dirent.name);
    let st, kind;
    try {
      if (dirent.isSymbolicLink()) {
        st = await fs.stat(abs);
        if (st.isDirectory()) return null;                                  // a linked folder is never followed
        if (!st.isFile()) return null;
        kind = 'file';
        let rl; try { rl = await fs.realpath(abs); } catch (_) { return null; }
        const r = path.relative(state.real, rl), inside = !!r && !r.startsWith('..') && !path.isAbsolute(r);
        if (!inside) return { name: dirent.name, rel: joinRel(relDir, dirent.name), kind, size: st.size, mtimeMs: st.mtimeMs, linkOutside: true };
      } else if (dirent.isDirectory()) { return { name: dirent.name, rel: joinRel(relDir, dirent.name), kind: 'dir', size: 0, mtimeMs: 0 }; }
      else if (dirent.isFile()) { st = await fs.stat(abs); kind = 'file'; }
      else return null;
    } catch (_) { return null; }
    // a file that is only a placeholder in a cloud folder (a size but no space on disk) is listed by name and never opened here
    const cloudOnly = st.size > 0 && st.blocks === 0 && (!winPlaceholder || st.size >= 4096);
    return { name: dirent.name, rel: joinRel(relDir, dirent.name), kind, size: st.size, mtimeMs: st.mtimeMs, cloudOnly };
  }
  // the names in one folder that should be listed, sorted (folders first), not yet statted
  async function readNames(state, relDir) {
    const abs = path.join(state.path, relDir);
    let items;
    try { items = await fs.readdir(abs, { withFileTypes: true }); } catch (_) { return null; }
    const out = items.filter(d => {
      const dir = d.isDirectory();
      if (!rules.listable(d.name, dir)) return false;
      if (d.isSymbolicLink() || d.isFile()) return WANTED.has(extOf(d.name));
      return dir;
    });
    out.sort((a, b) => (a.isDirectory() === b.isDirectory() ? collator.compare(a.name, b.name) : a.isDirectory() ? -1 : 1));
    return out;
  }
  async function statAll(state, relDir, dirents) {
    const out = new Array(dirents.length);
    await pool(dirents, 32, async (d, i) => { out[i] = await statOne(state, relDir, d); });
    return out.filter(Boolean);
  }

  // ── one root's state ──
  function cachePaths(state) {
    const sidecar = path.join(state.path, rules.SIDECAR, 'cache', 'index-' + device8() + '.jsonl');
    const key = sha(Buffer.from(state.real)).slice(0, 16);
    return { sidecar, appData: path.join(o.userData(), 'cache', 'index-' + key + '.jsonl') };
  }
  function loadIndex(state) {
    const { sidecar, appData } = cachePaths(state);
    for (const file of [sidecar, appData]) {
      try { const m = indexcache.parse(fsSync.readFileSync(file, 'utf8'), device8()); if (m) return m; } catch (_) { /* try the next place, or start fresh */ }
    }
    return new Map();
  }
  function saveIndex(state, force) {
    if (!state.dirty) return;
    if (!force && o.now() - state.lastSave < o.saveEvery) return;
    state.dirty = false; state.lastSave = o.now();
    const text = indexcache.serialise([...state.index.values()], { device: device8(), built: new Date(o.now()).toISOString() });
    const { sidecar, appData } = cachePaths(state);
    try {
      // inside the folder only when the app's own hidden folder is already there and can be written; otherwise in the app-data folder
      const side = path.dirname(path.dirname(sidecar));
      if (fsSync.existsSync(side)) { fsSync.accessSync(side, fsSync.constants.W_OK); fsSync.mkdirSync(path.dirname(sidecar), { recursive: true }); writeFileAtomic(sidecar, text); return; }
    } catch (_) { /* fall through to the app-data folder */ }
    try { fsSync.mkdirSync(path.dirname(appData), { recursive: true }); writeFileAtomic(appData, text); } catch (_) { /* the index is only a convenience */ }
  }

  // read the start of a file and keep what it says
  // the same file asked for twice at once (the first walk and a watcher event) is read once
  function scanFile(state, ent) {
    if (indexcache.isCurrent(state.index.get(ent.rel), ent)) return Promise.resolve(state.index.get(ent.rel));
    state.inflight = state.inflight || new Map();
    const key = ent.rel + '|' + ent.size + '|' + ent.mtimeMs;
    if (state.inflight.has(key)) return state.inflight.get(key);
    const p = scanFileNow(state, ent).finally(() => state.inflight.delete(key));
    state.inflight.set(key, p);
    return p;
  }
  async function scanFileNow(state, ent) {
    const abs = path.join(state.path, ent.rel);
    const have = state.index.get(ent.rel);
    if (indexcache.isCurrent(have, ent)) return have;
    stats.scans++;
    if (ent.cloudOnly || ent.linkOutside) {
      const e = { rel: ent.rel, size: ent.size, mtimeMs: ent.mtimeMs, format: 'unknown', name: path.basename(ent.rel).replace(/\.[A-Za-z0-9]+$/, ''), cloudOnly: !!ent.cloudOnly };
      state.index.set(ent.rel, e); state.dirty = true;
      return e;
    }
    let fh;
    try {
      fh = await fs.open(abs, 'r');
      let buf = Buffer.alloc(Math.min(HEAD, Math.max(ent.size, 0)));
      let n = (await fh.read(buf, 0, buf.length, 0)).bytesRead;
      let head = buf.subarray(0, n);
      let h = header.scanHead(head, ent.name || path.basename(ent.rel), { size: ent.size });
      if ((h.format === 'genbank' || h.format === 'embl') && ent.size > HEAD && !head.includes('FEATURES') && !head.includes('FT   ')) {
        buf = Buffer.alloc(Math.min(HEAD_MORE, ent.size));
        n = (await fh.read(buf, 0, buf.length, 0)).bytesRead; head = buf.subarray(0, n);
        h = header.scanHead(head, ent.name || path.basename(ent.rel), { size: ent.size });
      }
      const fp = sha(Buffer.concat([head.subarray(0, FP_BYTES), Buffer.from(':' + ent.size)])).slice(0, 32);
      const e = { rel: ent.rel, size: ent.size, mtimeMs: ent.mtimeMs, fp, format: h.format, name: h.name || path.basename(ent.rel).replace(/\.[A-Za-z0-9]+$/, ''), len: h.length, mol: h.molecule, circ: h.topology === 'circular', id: h.id || undefined, parent: h.parent || undefined, def: h.definition ? h.definition.slice(0, 300) : undefined };
      // when this folder's index first saw the file with this identifier (0: at the first look); it is how the original of two copies is told
      if (e.id) e.ft = have && have.id === e.id && have.ft !== undefined ? have.ft : (state.indexed ? o.now() : 0);
      state.index.set(ent.rel, e); state.dirty = true;
      return e;
    } catch (_) {
      return { rel: ent.rel, size: ent.size, mtimeMs: ent.mtimeMs, format: 'unknown', name: path.basename(ent.rel).replace(/\.[A-Za-z0-9]+$/, '') };
    } finally { if (fh) await fh.close().catch(() => {}); }
  }

  function getState(rootId) {
    let st = states.get(rootId);
    if (st) return st;
    const r = o.roots.folder(rootId);
    if (!r) return null;
    let real = r.path; try { real = realSync(r.path); } catch (_) { /* a folder that is not there is reported when it is listed */ }
    st = { rootId, path: r.path, real, index: null, dirSnap: new Map(), snaps: new Map(), listings: new Map(), nextListing: 1, dirty: false, lastSave: 0, lastRescan: 0, indexing: null, indexed: false, watcher: null, poll: null, batcher: null, own: new Map(), closed: false };
    st.index = loadIndex(st);
    states.set(rootId, st);
    return st;
  }

  // ── identifiers: files that carry the same one ──
  const sameId = (a, b) => !!a && !!b && String(a).toLowerCase() === String(b).toLowerCase();
  function entriesWithId(id) {
    const out = [];
    if (!id) return out;
    for (const r of o.roots.folders()) {
      const state = getState(r.rootId);
      if (!state) continue;
      for (const e of state.index.values()) if (e.id && sameId(e.id, id)) out.push({ rootId: state.rootId, rel: e.rel, abs: path.join(state.path, e.rel), real: realOf(path.join(state.path, e.rel)), ft: e.ft || 0 });
    }
    // one file reached by two folders (a folder inside another one, a link) is one file
    const seen = new Set();
    return out.filter(x => { if (seen.has(x.real)) return false; seen.add(x.real); return true; });
  }
  const realOf = p => { try { return realSync(p); } catch (_) { return p; } };
  function isDuplicate(state, e) { return entriesWithId(e.id).length > 1; }
  function duplicates(rootId) {
    const state = getState(rootId);
    if (!state) return [];
    const byId = new Map();
    for (const e of state.index.values()) if (e.id) { const k = String(e.id).toLowerCase(); byId.set(k, (byId.get(k) || 0) + 1); }
    const out = [];
    const cache = new Map();
    for (const e of state.index.values()) {
      if (!e.id) continue;
      const k = String(e.id).toLowerCase();
      let many = byId.get(k) > 1;
      if (!many) { if (!cache.has(k)) cache.set(k, entriesWithId(k).length > 1); many = cache.get(k); }
      if (many) out.push(e.rel);
    }
    return out;
  }
  // where a sequence is now, for a tab or a pin that remembers { seqId, path }: the identifier first (so a move is followed), then the path
  async function resolveId(q) {
    const seqId = q && typeof q.seqId === 'string' ? q.seqId : null, p = q && typeof q.path === 'string' ? q.path : null;
    const exists = file => { try { return fsSync.statSync(file).isFile(); } catch (_) { return false; } };
    const pick = list => {
      if (list.length === 1) return list[0];
      if (!list.length) return null;
      const here = p && list.find(x => x.real === realOf(p));
      if (here) return here;
      const r = identity.resolveDuplicates(list.map(x => ({ key: x.rootId + ':' + x.rel, ft: x.ft, x })), null);
      return r.status === 'resolved' && r.original ? r.original.x : null;
    };
    if (seqId) {
      const live = () => entriesWithId(seqId).filter(x => exists(x.abs));              // an index from the last run may name files that are gone
      let hit = pick(live());
      if (!hit && !(p && exists(p))) {                       // not in what is indexed yet and the file is not where it was: look through the folders
        for (const r of o.roots.folders()) { try { open(r.rootId); await Promise.race([indexReady(r.rootId), new Promise(res => T.setTimeout(res, 8000))]); } catch (_) { /* a folder that cannot be read */ } }
        hit = pick(live());
      }
      if (hit) return { path: hit.abs, via: 'id' };
    }
    if (p && exists(p)) return { path: p, via: 'path' };
    return null;
  }
  const indexReady = async rootId => { const s = getState(rootId); if (s) await s.indexing; };

  // ── listing ──
  async function listDir(rootId, relDir, cursor) {
    const state = getState(rootId);
    if (!state || !rules.checkRel(relDir || '')) return { error: 'That folder is not open.' };
    const abs = path.join(state.path, relDir || '');
    try { const rl = await fs.realpath(abs); const rel = path.relative(state.real, rl); if (rel.startsWith('..') || path.isAbsolute(rel)) return { error: 'That folder is outside the open folder.' }; } catch (_) { return { error: 'This folder could not be read.', missing: !relDir }; }
    if (!relDir && !state.started) open(rootId);
    let listing;
    let offset = 0;
    if (cursor) {
      const m = /^(\d+):(\d+)$/.exec(String(cursor));
      listing = m && state.listings.get(Number(m[1]));
      offset = m ? Number(m[2]) : 0;
      if (!listing) return { error: 'The list changed; open the folder again.', stale: true };
    } else {
      const dirents = await readNames(state, relDir || '');
      if (!dirents) return { error: 'This folder could not be read.' };
      listing = { id: state.nextListing++, dir: relDir || '', dirents };
      state.listings.set(listing.id, listing);
      while (state.listings.size > 6) state.listings.delete(state.listings.keys().next().value);
    }
    const slice = listing.dirents.slice(offset, offset + PAGE);
    const entries = await statAll(state, listing.dir, slice);
    // files that look like the extra copy a sync tool leaves when two machines changed a file at once are marked (by name, from the whole folder)
    if (!listing.conflicts) listing.conflicts = conflictnames.findConflicts(listing.dirents.filter(d => !d.isDirectory()).map(d => d.name));
    if (listing.conflicts.size) for (const e of entries) { const c = e.kind === 'file' && listing.conflicts.get(e.name); if (c) e.conflict = { kind: c.kind, original: c.original }; }
    const nextOffset = offset + PAGE;
    if (!cursor) snapshotInBackground(state, listing);
    return { entries, next: nextOffset < listing.dirents.length ? listing.id + ':' + nextOffset : null, total: listing.dirents.length, soft: listing.dirents.length > SOFT_LIMIT };
  }
  function snapshotInBackground(state, listing) {
    if (state.snaps.has(listing.dir) || state.dirSnap.has(listing.dir)) return;
    const p = statAll(state, listing.dir, listing.dirents).then(all => { if (!state.closed && !state.dirSnap.has(listing.dir)) state.dirSnap.set(listing.dir, new Map(all.map(e => [e.name, e]))); }).catch(() => {}).finally(() => state.snaps.delete(listing.dir));
    state.snaps.set(listing.dir, p);
  }

  // every file of the folder that looks like a sync-conflict copy, from what is indexed (so a large folder is not walked again)
  function conflicts(rootId) {
    const state = getState(rootId);
    if (!state) return [];
    const byDir = new Map();
    for (const rel of state.index.keys()) { const d = parentOf(rel); if (!byDir.has(d)) byDir.set(d, []); byDir.get(d).push(rel.slice(d ? d.length + 1 : 0)); }
    const out = [];
    for (const [dir, names] of byDir) for (const [name, c] of conflictnames.findConflicts(names)) out.push({ rel: joinRel(dir, name), original: c.original ? joinRel(dir, c.original) : null, kind: c.kind, strong: c.strong });
    return out.sort((a, b) => collator.compare(a.rel, b.rel));
  }

  async function details(rootId, rels) {
    const state = getState(rootId);
    if (!state || !Array.isArray(rels)) return [];
    const out = [];
    await pool(rels.filter(r => typeof r === 'string' && rules.checkRel(r)), o.concurrency, async rel => {
      let st; try { st = await fs.stat(path.join(state.path, rel)); } catch (_) { return; }
      if (!st.isFile()) return;
      const cloudOnly = st.size > 0 && st.blocks === 0 && (!winPlaceholder || st.size >= 4096);
      const e = await scanFile(state, { rel, name: path.basename(rel), size: st.size, mtimeMs: st.mtimeMs, cloudOnly });
      out.push({ rel, format: e.format, name: e.name, len: e.len, mol: e.mol, circ: e.circ, id: e.id, parent: e.parent, def: e.def, cloudOnly: !!e.cloudOnly, dup: !!(e.id && isDuplicate(state, e)) });
    });
    saveIndex(state);
    return out;
  }

  function find(rootId, query, limit) {
    const state = getState(rootId);
    if (!state) return { matches: [], indexing: false };
    const q = String(query || '').trim().toLowerCase();
    const matches = [];
    if (q) for (const e of state.index.values()) {
      if (e.rel.toLowerCase().includes(q) || (e.name && e.name.toLowerCase().includes(q)) || (e.def && e.def.toLowerCase().includes(q))) {
        matches.push({ rel: e.rel, name: path.basename(e.rel), seqName: e.name, len: e.len, format: e.format, cloudOnly: !!e.cloudOnly });
        if (matches.length >= (limit || 500)) break;
      }
    }
    matches.sort((a, b) => collator.compare(a.rel, b.rel));
    return { matches, indexing: !state.indexed };
  }

  function resolve(rootId, rel) {
    const state = getState(rootId);
    if (!state || typeof rel !== 'string' || !rel || !rules.checkRel(rel)) return null;
    const abs = path.join(state.path, rel);
    try {
      const rl = realSync(abs), r = path.relative(state.real, rl);
      if (!r || r.startsWith('..') || path.isAbsolute(r)) return null;
    } catch (_) { return null; }
    return abs;
  }

  // ── a full walk: builds the index in the background, and on later runs finds what changed ──
  async function walk(state, emitChanges) {
    const now = new Map();                           // relDir -> [entries]
    const queue = [''];
    let files = 0;
    while (queue.length && !state.closed) {
      const dir = queue.shift();
      const dirents = await readNames(state, dir);
      if (!dirents) continue;
      const all = await statAll(state, dir, dirents);
      now.set(dir, all);
      for (const e of all) { if (e.kind === 'dir') queue.push(e.rel); else files++; }
      await tick();
    }
    if (state.closed) return null;
    const result = { added: [], removed: [], changed: [] };
    // what was known before: the snapshots, or for folders never looked at, what the index holds
    const known = dir => {
      const s = state.dirSnap.get(dir);
      if (s) return [...s.values()];
      const out = [];
      for (const e of state.index.values()) if (parentOf(e.rel) === dir) out.push({ name: path.basename(e.rel), rel: e.rel, kind: 'file', size: e.size, mtimeMs: e.mtimeMs });
      return out;
    };
    const dirsBefore = new Set([...state.dirSnap.keys()]);
    for (const [dir, list] of now) {
      const d = state.indexed || state.dirSnap.has(dir) ? folderdiff.diffDir(known(dir), list) : { added: [], removed: [], changed: [] };
      result.added.push(...d.added); result.removed.push(...d.removed); result.changed.push(...d.changed);
      state.dirSnap.set(dir, new Map(list.map(e => [e.name, e])));
    }
    for (const dir of dirsBefore) if (!now.has(dir)) {                           // a folder that has gone
      for (const e of state.dirSnap.get(dir).values()) if (e.kind === 'file') result.removed.push(e);
      state.dirSnap.delete(dir);
    }
    // files in the index that are no longer anywhere
    const present = new Set(); for (const list of now.values()) for (const e of list) if (e.kind === 'file') present.add(e.rel);
    const already = new Set(result.removed.map(r => r.rel));
    for (const rel of [...state.index.keys()]) if (!present.has(rel) && state.indexed && !already.has(rel)) result.removed.push({ name: path.basename(rel), rel, kind: 'file' });
    // read the heads of whatever is new or changed (others come from the index), a few at a time
    const toScan = [];
    for (const list of now.values()) for (const e of list) if (e.kind === 'file' && !indexcache.isCurrent(state.index.get(e.rel), e)) toScan.push(e);
    const oldEntries = new Map(result.removed.map(r => [r.rel, state.index.get(r.rel) || r]));
    await pool(toScan, o.concurrency, async e => { if (!state.closed) await scanFile(state, e); });
    return { result, oldEntries, now, files };
  }

  // turns the raw differences into what the page is told: renamed entries matched by identifier or fingerprint, and own writes left out
  async function finish(state, raw, oldEntries) {
    const { added, removed, changed } = raw;
    const addedFiles = added.filter(e => e.kind === 'file').map(e => Object.assign({}, state.index.get(e.rel) || {}, e));
    const removedFiles = removed.filter(e => e.kind === 'file').map(e => Object.assign({}, oldEntries.get(e.rel) || {}, e));
    const m = folderdiff.matchRenames(removedFiles, addedFiles);
    // a renamed file keeps its place in the order the folder first saw copies in
    for (const r of m.renamed) { const to = state.index.get(r.to.rel); if (to && to.id && r.from.ft !== undefined) { to.ft = r.from.ft; state.dirty = true; } }
    crossMoves(state, m);
    for (const rel of removedFiles.map(e => e.rel)) state.index.delete(rel);
    for (const e of removed) if (e.kind === 'dir') for (const k of [...state.index.keys()]) if (k.startsWith(e.rel + '/')) state.index.delete(k);
    if (removed.length) state.dirty = true;
    // a change the app itself just made is not news to the page
    const realChanged = [];
    for (const e of changed) {
      const w = state.own.get(path.join(state.path, e.rel));
      if (w && w.until > o.now() && e.kind === 'file') {
        let same = false;
        try { same = sha(await fs.readFile(path.join(state.path, e.rel))) === w.hash; } catch (_) { /* not readable: report it */ }
        if (same) continue;
      }
      realChanged.push(e);
    }
    const strip = e => ({ rel: e.rel, kind: e.kind });
    return { added: m.added.map(strip).concat(added.filter(e => e.kind === 'dir').map(strip)), removed: m.removed.map(strip).concat(removed.filter(e => e.kind === 'dir').map(strip)), changed: realChanged.map(strip), renamed: m.renamed.map(x => ({ from: x.from.rel, to: x.to.rel })) };
  }
  // a file that left one folder and appeared in another (within a few seconds) is one file that was moved: matched by identifier, else by fingerprint
  const pending = { removed: [], added: [] };
  const MOVE_WINDOW = 10000;
  function crossMoves(state, m) {
    const t = o.now();
    pending.removed = pending.removed.filter(x => t - x.at < MOVE_WINDOW); pending.added = pending.added.filter(x => t - x.at < MOVE_WINDOW);
    for (const e of m.removed) if (e.id || e.fp) pending.removed.push({ at: t, root: state.rootId, e });
    for (const e of m.added) if (e.id || e.fp) pending.added.push({ at: t, root: state.rootId, e });
    if (!pending.removed.length || !pending.added.length) return;
    const tag = x => Object.assign({}, x.e, { _x: x });
    const r = folderdiff.matchRenames(pending.removed.map(tag), pending.added.map(tag));
    for (const pair of r.renamed) {
      const from = pair.from._x, to = pair.to._x;
      if (from.root === to.root) continue;
      pending.removed = pending.removed.filter(x => x !== from); pending.added = pending.added.filter(x => x !== to);
      const dest = states.get(to.root);
      const idx = dest && dest.index.get(to.e.rel);
      if (idx && idx.id && from.e.ft !== undefined) { idx.ft = from.e.ft; dest.dirty = true; }
      o.emit('folder:changed', { rootId: to.root, added: [], removed: [], changed: [], renamed: [{ from: from.e.rel, to: to.e.rel, fromRootId: from.root }], rescan: false, dups: duplicates(to.root) });
    }
  }
  const nothing = c => !c.added.length && !c.removed.length && !c.changed.length && !c.renamed.length;

  function emitChange(state, c, rescan) {
    // the marks for files that share an identifier are news even when the changes themselves were the app's own writes
    const dups = duplicates(state.rootId), dupKey = dups.slice().sort().join('\n');
    const dupsChanged = dupKey !== (state.lastDups || '');
    state.lastDups = dupKey;
    if (nothing(c) && !rescan && !dupsChanged) return;
    const big = c.added.length + c.removed.length + c.changed.length + c.renamed.length > MAX_CHANGE_LIST;
    o.emit('folder:changed', big ? { rootId: state.rootId, added: [], removed: [], changed: [], renamed: [], rescan: true, dups } : Object.assign({ rootId: state.rootId, rescan: !!rescan, dups }, c));
  }

  async function fullRescan(state, report) {
    if (state.scanning) { state.again = true; return; }
    state.scanning = true; stats.fullRescans++;
    try {
      const w = await walk(state, report);
      if (!w) return;
      state.lastRescan = o.now();
      if (!state.indexed) { state.indexed = true; o.emit('folder:indexed', { rootId: state.rootId }); }
      else if (report) emitChange(state, await finish(state, w.result, w.oldEntries), true);
      saveIndex(state);
    } finally { state.scanning = false; if (state.again) { state.again = false; fullRescan(state, true); } }
  }
  async function rescanDirs(state, dirs) {
    const raw = { added: [], removed: [], changed: [] }, oldEntries = new Map();
    for (const dir of dirs) {
      if (state.closed) return;
      await state.snaps.get(dir);
      const dirents = await readNames(state, dir);
      const before = state.dirSnap.get(dir) ? [...state.dirSnap.get(dir).values()] : [...state.index.values()].filter(e => parentOf(e.rel) === dir).map(e => ({ name: path.basename(e.rel), rel: e.rel, kind: 'file', size: e.size, mtimeMs: e.mtimeMs }));
      if (!dirents) {                                                              // the folder itself has gone
        for (const e of before) { raw.removed.push(e); oldEntries.set(e.rel, state.index.get(e.rel) || e); }
        state.dirSnap.delete(dir);
        continue;
      }
      const after = await statAll(state, dir, dirents);
      const d = folderdiff.diffDir(before, after);
      for (const e of d.removed) oldEntries.set(e.rel, state.index.get(e.rel) || e);
      raw.added.push(...d.added); raw.removed.push(...d.removed); raw.changed.push(...d.changed);
      state.dirSnap.set(dir, new Map(after.map(e => [e.name, e])));
      await pool(after.filter(e => e.kind === 'file' && !indexcache.isCurrent(state.index.get(e.rel), e)), o.concurrency, e => scanFile(state, e));
    }
    emitChange(state, await finish(state, raw, oldEntries), false);
    saveIndex(state);
  }

  // ── watching ──
  function onBatch(state, batch) {
    if (state.closed) return;
    if (batch.overflow || state.needsFull) { state.needsFull = false; fullRescan(state, true); return; }
    const dirs = new Set();
    for (const rel of batch.items) dirs.add(rel === '*' ? '' : rel);
    // a changed folder also needs its parents looked at only if it is new or gone; that shows up in the parent's own event
    rescanDirs(state, [...dirs]).catch(() => fullRescan(state, true));
  }
  function startPolling(state) {
    if (state.poll) return;
    state.poll = T.setInterval(() => fullRescan(state, true), o.pollEvery);
    if (state.poll && state.poll.unref) state.poll.unref();
  }
  async function startWatch(state) {
    state.batcher = createBatcher({ delay: o.debounce, maxWait: o.maxWait, overflow: o.overflow, setTimeout: T.setTimeout, clearTimeout: T.clearTimeout, now: o.now }, b => onBatch(state, b));
    if (await o.isNetwork(state.path).catch(() => false)) { startPolling(state); return; }
    try {
      state.watcher = o.watch(state.path, { recursive: true, persistent: false }, (evt, filename) => {
        if (state.closed) return;
        if (!filename) { state.needsFull = true; state.batcher.add('*'); return; }       // the system gave no name: look at everything
        const rel = String(filename).split(path.sep).join('/');
        const segs = rel.split('/');
        if (segs.some(s => rules.isAppName(s) || (s.startsWith('.') && s !== '.'))) return;      // the app's own folder and temporary files, and hidden names
        state.batcher.add(parentOf(rel));
      });
      state.watcher.on('error', () => { state.needsFull = true; try { state.watcher.close(); } catch (_) { /* gone */ } state.watcher = null; startPolling(state); state.batcher.add('*'); });
    } catch (_) { startPolling(state); }                                                        // no recursive watching here: look every 30 seconds
  }

  function open(rootId) {
    const state = getState(rootId);
    if (!state || state.started) return !!state;
    state.started = true;
    startWatch(state).catch(() => startPolling(state));
    state.indexing = fullRescan(state, false).catch(() => {});
    return true;
  }
  function close(rootId) {
    const state = states.get(rootId);
    if (!state) return;
    state.closed = true;
    saveIndex(state, true);
    if (state.batcher) state.batcher.cancel();
    if (state.watcher) { try { state.watcher.close(); } catch (_) { /* gone */ } }
    if (state.poll) T.clearInterval(state.poll);
    states.delete(rootId);
  }
  const closeAll = () => { for (const id of [...states.keys()]) close(id); };
  function rescanAll(minAgeMs) { for (const s of states.values()) if (s.started && o.now() - s.lastRescan > (minAgeMs == null ? 5000 : minAgeMs)) fullRescan(s, true); }
  function flush() { for (const s of states.values()) saveIndex(s, true); }
  function noteOwnWrite(file, hash) {
    for (const s of states.values()) {
      const r = path.relative(s.real, (() => { try { return realSync(file); } catch (_) { return file; } })());
      if (r && !r.startsWith('..') && !path.isAbsolute(r)) s.own.set(path.join(s.path, r), { hash, until: o.now() + 3000 });
    }
  }

  return { open, close, closeAll, listDir, details, find, resolve, rescanAll, flush, noteOwnWrite, indexReady, entriesWithId, duplicates, conflicts, resolveId, rootState: id => states.get(id), stats, PAGE };
}

module.exports = { create, pool };
