// Unsaved work kept as real files, on the main-process side.
//
//   Drafts     a new document with content is an ordinary file in Documents/CloneBio/Drafts, visible to the person. It is the app's own
//              file (the person never chose to put anything there), so it is rewritten after each burst of edits.
//   Recovery   unsaved edits to an existing file are kept as a copy in the app-data folder (recovery/<key>.gb and .json) and offered back
//              at the next start. The person's own file is never touched by this.
//
// Everything is confined: a draft is only written, read back or discarded inside the Drafts folder; recovery files only under recovery/.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { writeFileAtomic } = require('./atomic.js');
const drafts = require('../app/js/store/drafts.js');
const rules = require('../app/js/core/pathrules.js');

const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const SHELF_DAYS = 30, TEMP_MIN_AGE = 10 * 60 * 1000;

// opts: { userData(), documents(), now(), platform, trash(path) -> Promise (moves to the system trash), stampOf(path) -> { stamp, style } | null, realpath(path) }
function create(opts) {
  // realpathSync.native, not realpathSync: the JavaScript resolver and the operating system's disagree on Windows (the system one
  // turns a short 8.3 component such as RUNNER~1 into its long name). A path resolved by one is compared with, or keyed against,
  // paths resolved by the other, node:fs/promises' realpath among them, which is the system one.
  const o = Object.assign({ now: () => Date.now(), platform: process.platform, trash: null, stampOf: () => null, realpath: p => { try { return fs.realpathSync.native(p); } catch (_) { return p; } } }, opts);
  const recDir = () => path.join(o.userData(), 'recovery');
  // the key stays the same when the file is later moved away or deleted: it is built from the folder's real path and the file's name
  const key = p => { const full = path.resolve(String(p)); return sha(Buffer.from(rules.pathKey(path.join(o.realpath(path.dirname(full)), path.basename(full)), o.platform))).slice(0, 32); };

  // ── the visible Drafts folder ──
  let dirCache = null;
  function draftsDir() {
    if (dirCache) return dirCache;
    const want = path.join(o.documents(), 'CloneBio', 'Drafts');
    try { fs.mkdirSync(want, { recursive: true }); fs.accessSync(want, fs.constants.W_OK); dirCache = want; }
    catch (_) { dirCache = path.join(o.userData(), 'Drafts'); fs.mkdirSync(dirCache, { recursive: true }); }     // Documents cannot be written: the app-data folder
    return dirCache;
  }
  const inDrafts = p => { const r = path.relative(o.realpath(draftsDir()), o.realpath(path.resolve(String(p)))); return !!r && !r.startsWith('..') && !path.isAbsolute(r); };

  // text is the whole GenBank text of the document. A new draft gets its file name here; an existing one is rewritten in place.
  function writeDraft({ path: existing, name, text }) {
    if (typeof text !== 'string' || !text) throw new Error('Nothing to keep.');
    let target = existing;
    if (target) { if (!inDrafts(target)) throw new Error('That is not a draft.'); }
    else {
      const dir = draftsDir();
      for (let i = 0; ; i++) {
        target = path.join(dir, drafts.draftName(name, new Date(o.now()), crypto.randomBytes(2).toString('hex'), o.platform));
        if (!fs.existsSync(target)) break;
        if (i > 50) throw new Error('Could not find a free name for the draft.');
      }
    }
    writeFileAtomic(target, text);
    return { path: target, dir: draftsDir(), name: path.basename(target) };
  }
  // the draft's content now lives in a saved file: the draft goes to the trash (or is deleted when the system has none)
  async function discardDraft(p) {
    if (!p || !inDrafts(p) || !fs.existsSync(p)) return false;
    try { if (o.trash) await o.trash(p); else fs.unlinkSync(p); } catch (_) { try { fs.unlinkSync(p); } catch (_e) { return false; } }
    return true;
  }

  // ── recovery copies of unsaved edits to an existing file ──
  function writeRecovery({ path: file, text, dirtySince }) {
    if (typeof file !== 'string' || typeof text !== 'string') throw new Error('Nothing to keep.');
    const k = key(file), st = o.stampOf(file) || {};
    fs.mkdirSync(recDir(), { recursive: true });
    const meta = { schema: 1, path: path.resolve(file), base: st.stamp || null, style: st.style || null, savedAt: new Date(o.now()).toISOString(), dirtySince: dirtySince || new Date(o.now()).toISOString() };
    const old = readJson(path.join(recDir(), k + '.json'));
    if (old && old.dirtySince && !dirtySince) meta.dirtySince = old.dirtySince;
    if (old && old.base && !meta.base) meta.base = old.base;
    writeFileAtomic(path.join(recDir(), k + '.gb'), text);                       // the text first: a meta file never describes text that is not there
    writeFileAtomic(path.join(recDir(), k + '.json'), JSON.stringify(meta, null, 2) + '\n');
    return { key: k };
  }
  function clearRecovery(file) {
    const k = key(file);
    for (const ext of ['.json', '.gb']) { try { fs.unlinkSync(path.join(recDir(), k + ext)); } catch (_) { /* already gone */ } }
  }
  // "take theirs": the edits stay for 30 days in a shelf instead of being kept as live recovery
  function shelve(file) {
    const k = key(file), dir = path.join(recDir(), 'shelved');
    try {
      fs.mkdirSync(dir, { recursive: true });
      const stamp = new Date(o.now()).toISOString().replace(/[:.]/g, '-');
      for (const ext of ['.gb', '.json']) fs.renameSync(path.join(recDir(), k + ext), path.join(dir, k + '-' + stamp + ext));
      return true;
    } catch (_) { return false; }
  }
  function pruneShelf() {
    const dir = path.join(recDir(), 'shelved');
    try { for (const n of fs.readdirSync(dir)) { const f = path.join(dir, n); if (o.now() - fs.statSync(f).mtimeMs > SHELF_DAYS * 86400000) fs.unlinkSync(f); } } catch (_) { /* no shelf yet */ }
  }
  function readJson(f) { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch (_) { return null; } }

  // At start: what each recovery copy means now. Completed saves are cleaned up; the rest are returned for the page to open.
  //   [{ key, path, name, status: 'restore' | 'conflict' | 'restore-missing', text, base, style }]
  function scan() {
    const out = [];
    let names = [];
    try { names = fs.readdirSync(recDir()).filter(n => n.endsWith('.json')); } catch (_) { return out; }
    for (const n of names) {
      const meta = readJson(path.join(recDir(), n));
      const gbFile = path.join(recDir(), n.slice(0, -5) + '.gb');
      if (!meta || meta.schema !== 1 || typeof meta.path !== 'string' || !fs.existsSync(gbFile)) continue;
      let text; try { text = fs.readFileSync(gbFile, 'utf8'); } catch (_) { continue; }
      let diskHash = null;
      try { diskHash = sha(fs.readFileSync(meta.path)); } catch (_) { /* gone */ }
      const styled = (() => { try { const st = meta.style || {}; let t = text; if (st.eol && st.eol !== '\n') t = t.replace(/\r\n|\r|\n/g, st.eol); const b = Buffer.from(t, 'utf8'); return sha(st.bom ? Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF]), b]) : b); } catch (_) { return null; } })();
      const status = drafts.planRecovery({ diskHash, baseHash: meta.base && meta.base.sha256, draftHash: sha(Buffer.from(text, 'utf8')), draftStyledHash: styled });
      if (status === 'complete') { clearRecovery(meta.path); continue; }
      out.push({ key: n.slice(0, -5), path: meta.path, name: path.basename(meta.path), status, text, base: meta.base, style: meta.style });
    }
    return out;
  }

  // temporary files left by a save that was interrupted, older than ten minutes, in the folders given
  function cleanTemps(dirs) {
    let n = 0;
    for (const d of new Set(dirs)) {
      let names; try { names = fs.readdirSync(d); } catch (_) { continue; }
      for (const name of names) {
        if (!/^\.~clonebio-[0-9a-f]{8}\.tmp$/.test(name)) continue;
        const f = path.join(d, name);
        try { if (o.now() - fs.statSync(f).mtimeMs > TEMP_MIN_AGE) { fs.unlinkSync(f); n++; } } catch (_) { /* gone already */ }
      }
    }
    return n;
  }

  return { draftsDir, inDrafts, writeDraft, discardDraft, writeRecovery, clearRecovery, shelve, pruneShelf, scan, cleanTemps, key };
}

module.exports = { create };
