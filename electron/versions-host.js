// Automatic snapshots, on the main-process side (Wave 1 spec 01). Before an edit that removes a lot (see app/js/store/versions.js), the page
// sends the sequence as it is, and a copy is kept in the app-data folder:
//
//   <userData>/versions/<key>/<id>.gb       the sequence as GenBank text
//   <userData>/versions/<key>/<id>.json     { reason, label, length, features, created }
//
// They live in app data and never in the person's folders: nothing is created beside a file, and nothing is synced. A named version is a
// separate thing the person asks for; it goes in the hidden .clonebio folder (see sidecar-host.js). The key comes from the file's real path (as
// a recovery copy's does) or, for a sequence with no file yet, from a name the page makes up for that tab. The same text is kept once, the
// newest few are always kept, and the rest are thinned by age and count.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { writeFileAtomic } = require('./atomic.js');
const V = require('../app/js/store/versions.js');
const rules = require('../app/js/core/pathrules.js');

const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const MAX_TEXT = 200 * 1024 * 1024;
const TAB_KEY = /^[a-z0-9-]{8,48}$/;

// opts: { userData(), now(), platform, realpath(path) }
function create(opts) {
  // realpathSync.native, not realpathSync: the JavaScript resolver and the operating system's disagree on Windows (the system one
  // turns a short 8.3 component such as RUNNER~1 into its long name). A path resolved by one is compared with, or keyed against,
  // paths resolved by the other, node:fs/promises' realpath among them, which is the system one.
  const o = Object.assign({ now: () => Date.now(), platform: process.platform, realpath: p => { try { return fs.realpathSync.native(p); } catch (_) { return p; } } }, opts);
  const base = () => path.join(o.userData(), 'versions');
  const keyOf = q => {
    if (q && typeof q.path === 'string' && q.path) { const full = path.resolve(q.path); return sha(Buffer.from(rules.pathKey(path.join(o.realpath(path.dirname(full)), path.basename(full)), o.platform))).slice(0, 32); }
    if (q && typeof q.tabKey === 'string' && TAB_KEY.test(q.tabKey)) return 'tab-' + q.tabKey;
    return null;
  };
  const dirOf = key => path.join(base(), key);

  function list(q) {
    const key = keyOf(q);
    if (!key) return [];
    let names; try { names = fs.readdirSync(dirOf(key)); } catch (_) { return []; }
    const out = [];
    for (const n of names) {
      const m = /^(.+)\.json$/.exec(n);
      if (!m || !V.parseSnapshotId(m[1]) || !fs.existsSync(path.join(dirOf(key), m[1] + '.gb'))) continue;
      try { const meta = JSON.parse(fs.readFileSync(path.join(dirOf(key), n), 'utf8')); out.push({ id: m[1], reason: String(meta.reason || ''), label: String(meta.label || ''), length: Number(meta.length) || 0, features: Number(meta.features) || 0, created: String(meta.created || V.parseSnapshotId(m[1]).iso) }); } catch (_) { /* unreadable: skipped */ }
    }
    return out.sort((a, b) => b.id.localeCompare(a.id));
  }

  function prune(key) {
    let names; try { names = fs.readdirSync(dirOf(key)); } catch (_) { return 0; }
    const ids = names.map(n => /^(.+)\.json$/.exec(n)).filter(m => m && V.parseSnapshotId(m[1])).map(m => ({ id: m[1] }));
    let n = 0;
    for (const id of V.planPrune(ids, o.now())) { for (const ext of ['.gb', '.json']) { try { fs.unlinkSync(path.join(dirOf(key), id + ext)); } catch (_) { /* gone */ } } n++; }
    return n;
  }

  // q: { path | tabKey, text, reason, label, length, features }. Returns { id, kept: false } when the newest snapshot already holds this text.
  function snapshot(q) {
    const key = keyOf(q);
    if (!key) throw new Error('There is nowhere to keep that snapshot.');
    if (typeof q.text !== 'string' || !q.text) throw new Error('Nothing to keep.');
    if (q.text.length > MAX_TEXT) throw new Error('That sequence is too big to snapshot.');
    const hash = sha(Buffer.from(q.text, 'utf8'));
    const existing = list(q);
    if (existing.length) {
      const newest = V.parseSnapshotId(existing[0].id);
      if (newest && newest.sha12 === hash.slice(0, 12)) return { id: existing[0].id, kept: false };
    }
    const iso = new Date(o.now()).toISOString();
    let id = V.snapshotId(iso, hash);
    const dir = dirOf(key);
    fs.mkdirSync(dir, { recursive: true });
    if (fs.existsSync(path.join(dir, id + '.gb'))) return { id, kept: false };
    writeFileAtomic(path.join(dir, id + '.gb'), q.text);
    const meta = { reason: String(q.reason || '').slice(0, 200), label: String(q.label || '').slice(0, 200), length: Number(q.length) || 0, features: Number(q.features) || 0, created: iso };
    writeFileAtomic(path.join(dir, id + '.json'), JSON.stringify(meta));
    prune(key);
    return { id, kept: true };
  }

  // the text of one snapshot, checked against the hash its name carries
  function read(q) {
    const key = keyOf(q);
    const id = q && q.id;
    const parsed = V.parseSnapshotId(id);
    if (!key || !parsed) throw new Error('That snapshot is not available.');
    const text = fs.readFileSync(path.join(dirOf(key), id + '.gb'), 'utf8');
    if (sha(Buffer.from(text, 'utf8')).slice(0, 12) !== parsed.sha12) throw new Error('That snapshot does not match its hash, so it was not used.');
    return { text };
  }

  // at start: folders of snapshots for sequences that were never saved, and untouched for a long time, are removed
  function sweep(days) {
    const limit = o.now() - (days || 60) * 86400000;
    let names; try { names = fs.readdirSync(base()); } catch (_) { return 0; }
    let n = 0;
    for (const key of names) {
      if (!key.startsWith('tab-')) continue;
      try {
        const files = fs.readdirSync(dirOf(key));
        const newest = Math.max(0, ...files.map(f => fs.statSync(path.join(dirOf(key), f)).mtimeMs));
        if (newest < limit) { for (const f of files) fs.unlinkSync(path.join(dirOf(key), f)); fs.rmdirSync(dirOf(key)); n++; }
      } catch (_) { /* left */ }
    }
    return n;
  }

  return { list, snapshot, read, sweep, keyOf };
}

module.exports = { create };
