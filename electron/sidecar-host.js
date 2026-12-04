// The hidden .clonebio folder beside a person's files, on the main-process side (the pure rules are in app/js/store/sidecar.js).
//
//   <folder the person chose>/.clonebio/
//     README.txt  sidecar.json  .gitignore
//     records/attachment|note|run|anchor|version|history/<uuid>.json      one small file per item
//     objects/<aa>/<sha256>                                the bytes of each attachment, stored once
//     cache/  tmp/                                         can always be deleted
//
// It is made only when the person first attaches a file or writes a note for a sequence; looking at a folder never makes it. Everything
// is confined to the folders the person granted, written atomically, and checked when read back. Nothing here deletes a record by itself.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFile } = require('node:child_process');
const { writeFileAtomic } = require('./atomic.js');
const SC = require('../app/js/store/sidecar.js');
const rules = require('../app/js/core/pathrules.js');
const { createBatcher } = require('../app/js/store/batcher.js');

const MIME = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', tif: 'image/tiff', tiff: 'image/tiff', gif: 'image/gif', bmp: 'image/bmp', webp: 'image/webp', pdf: 'application/pdf', txt: 'text/plain', csv: 'text/csv', ab1: 'application/octet-stream', gb: 'text/plain', gbk: 'text/plain', fa: 'text/plain', fasta: 'text/plain', xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document' };
// realpathSync.native, not realpathSync: the JavaScript resolver and the operating system's disagree on Windows (the system one
// turns a short 8.3 component such as RUNNER~1 into its long name). A path resolved by one is compared with, or keyed against,
// paths resolved by the other, node:fs/promises' realpath among them, which is the system one.
const real = p => { try { return fs.realpathSync.native(p); } catch (_) { return p; } };
const isDir = p => { try { return fs.statSync(p).isDirectory(); } catch (_) { return false; } };

// o: { roots, now() -> ms, mintId(), platform, hide(dir), longPath(p), rename, createBatcherTimers }
function create(o) {
  const L = o.longPath || (p => p);
  const platform = o.platform || process.platform;
  const nowIso = () => new Date(o.now()).toISOString();
  const watchers = new Map();

  // On Windows a leading dot does not hide a folder, so the hidden attribute is set too (a failure here changes nothing else).
  function hideFolder(dir) {
    if (o.hide) return o.hide(dir);
    if (platform === 'win32') { try { execFile('attrib', ['+h', dir], () => {}); } catch (_) { /* stays visible */ } }
  }

  // which .clonebio serves this file: the nearest one at or above the file's folder, up to the folder the person chose; if there is none
  // yet, the one that would be made in that folder. null when the file is not inside any granted folder.
  function locate(file) {
    const root = o.roots.rootOf(file);
    if (!root) return null;
    const rootReal = real(root.path);
    let d = path.dirname(real(path.resolve(String(file))));
    for (;;) {
      if (isDir(path.join(d, rules.SIDECAR))) return { rootPath: d, dir: path.join(d, rules.SIDECAR), exists: true, grantedRoot: rootReal };
      if (d === rootReal) break;
      const up = path.dirname(d);
      if (up === d || !o.roots.insideOf(rootReal, up) && up !== rootReal) break;
      d = up;
    }
    return { rootPath: rootReal, dir: path.join(rootReal, rules.SIDECAR), exists: false, grantedRoot: rootReal };
  }

  // makes the folder if it is not there. Throws with `reason` when it cannot (a read-only folder): nothing is left half made.
  function ensure(loc, space) {
    if (isDir(L(loc.dir))) { loc.exists = true; return loc; }
    const dir = loc.dir;
    // Whether a folder can be written is only learned by writing in it. access(W_OK) was asked here first, and it is no
    // guide on Windows: it looks at the read-only attribute, not at the permissions that decide a folder, so it says yes
    // about a read-only share and the clean refusal below never happened there. Making the folder is the test, and when
    // it fails nothing has been made.
    try { fs.mkdirSync(L(dir), { recursive: true }); }
    catch (e) {
      const readonly = e && (e.code === 'EACCES' || e.code === 'EPERM' || e.code === 'EROFS');
      const err = new Error(readonly ? 'CloneBio cannot write in the folder that holds this file.' : 'The folder for notes and attachments could not be made: ' + e.message);
      err.reason = readonly ? 'readonly' : 'failed';
      throw err;
    }
    try {
      hideFolder(dir);
      writeFileAtomic(L(path.join(dir, 'README.txt')), SC.README_TEXT);
      writeFileAtomic(L(path.join(dir, '.gitignore')), SC.GITIGNORE_TEXT);
      for (const k of SC.KINDS) fs.mkdirSync(L(path.join(dir, 'records', k)), { recursive: true });
      fs.mkdirSync(L(path.join(dir, 'objects')), { recursive: true });
      fs.mkdirSync(L(path.join(dir, 'tmp')), { recursive: true });
      writeFileAtomic(L(path.join(dir, 'sidecar.json')), SC.canonical(SC.sidecarInfo({ sidecarId: o.mintId(), created: nowIso(), space: space || {} })));
    } catch (e) { const err = new Error('The folder for notes and attachments could not be made: ' + e.message); err.reason = 'failed'; throw err; }
    loc.exists = true;
    watch(loc.rootPath, o.onRecords);
    return loc;
  }

  // sidecar.json: a newer schema is read, never written
  function readInfo(dir) {
    try { const j = SC.parseStrict(fs.readFileSync(L(path.join(dir, 'sidecar.json')), 'utf8')); return j; } catch (_) { return null; }
  }
  const writable = dir => { const j = readInfo(dir); return !(j && Number.isInteger(j.schema) && j.schema > SC.SCHEMA); };

  async function hashFile(file) {
    const h = crypto.createHash('sha256');
    let size = 0;
    await new Promise((resolve, reject) => { const s = fs.createReadStream(L(file)); s.on('data', c => { h.update(c); size += c.length; }); s.on('end', resolve); s.on('error', reject); });
    return { sha256: h.digest('hex'), size };
  }
  const hashBytes = b => crypto.createHash('sha256').update(b).digest('hex');

  // who a record can belong to: a file with an identifier by that; any other file by its content hash and its place under the folder
  function ownerFor(loc, file, id, sha256) {
    if (id) return { owner: { id: String(id).toLowerCase() }, who: { id: String(id).toLowerCase(), sha256 } };
    const rel = path.relative(loc.rootPath, real(path.resolve(String(file)))).split(path.sep).join('/');
    return { owner: { path: rel, sha256 }, who: { id: null, sha256 }, weak: true };
  }

  // ── reading ──
  function list(dir, opts) {
    const out = { records: [], strays: [], problems: [], objects: { count: 0, bytes: 0 }, missingObjects: [] };
    const verify = !!(opts && opts.verify);
    for (const kind of SC.KINDS) {
      const kdir = path.join(dir, 'records', kind);
      let names; try { names = fs.readdirSync(L(kdir)); } catch (_) { continue; }
      for (const name of names) {
        const rel = kind + '/' + name;
        if (/^\..*\.tmp$/.test(name)) continue;                              // an interrupted write: it is not a record and not a surprise
        if (!SC.isRecordName(name)) { out.strays.push(rel); continue; }
        const f = path.join(kdir, name);
        let text;
        try { const st = fs.statSync(L(f)); if (!st.isFile()) { out.strays.push(rel); continue; } if (st.size > SC.LIMITS.record) { out.problems.push({ file: rel, text: 'it is too big to be a record' }); continue; } text = fs.readFileSync(L(f), 'utf8'); }
        catch (e) { out.problems.push({ file: rel, text: 'it could not be read' }); continue; }
        const r = SC.readRecord(text, kind);
        if (r.problem) { out.problems.push({ file: rel, text: r.problem.replace(/^Not a valid record: /, '') }); continue; }
        if (r.newer) { out.records.push({ record: { kind: r.record.kind, id: r.record.id, newer: true }, file: rel }); out.problems.push({ file: rel, text: 'made by a newer CloneBio, left as it is' }); continue; }
        if (name !== r.record.id + '.json') { out.problems.push({ file: rel, text: 'its name is not its identifier' }); continue; }
        out.records.push({ record: r.record, file: rel });
      }
    }
    const odir = path.join(dir, 'objects');
    let subs = []; try { subs = fs.readdirSync(L(odir)); } catch (_) { /* none yet */ }
    for (const a of subs) {
      let names; try { names = fs.readdirSync(L(path.join(odir, a))); } catch (_) { continue; }
      for (const n of names) { try { out.objects.count++; out.objects.bytes += fs.statSync(L(path.join(odir, a, n))).size; } catch (_) { /* gone */ } }
    }
    for (const { record } of out.records) {
      if ((record.kind !== 'attachment' && record.kind !== 'version') || record.newer) continue;
      const f = path.join(dir, SC.objectRel(record.sha256));
      if (!fs.existsSync(L(f))) { out.missingObjects.push(record.sha256); continue; }
      if (verify) {
        let ok = false; try { ok = hashBytes(fs.readFileSync(L(f))) === record.sha256; } catch (_) { /* unreadable */ }
        if (!ok) out.problems.push({ file: SC.objectRel(record.sha256).slice(0, 20) + '…', text: 'the stored bytes do not match their hash, so they are not used' });
      }
    }
    return out;
  }
  // the items of one sequence, newest first
  function forOwner(dir, who) {
    const l = list(dir);
    const mine = l.records.filter(x => !x.record.newer && x.record.kind !== 'anchor' && x.record.kind !== 'run' && SC.ownerMatches(x.record.owner, who));
    const runs = l.records.filter(x => !x.record.newer && x.record.kind === 'run' && who.id && (x.record.inputs || []).some(i => String(i.id).toLowerCase() === who.id));
    const items = mine.concat(runs).map(x => x.record).sort((a, b) => String(b.created).localeCompare(String(a.created)));
    return { items, strays: l.strays, problems: l.problems };
  }

  // ── writing ──
  function putRecord(dir, record) {
    if (!writable(dir)) { const e = new Error('This folder was made by a newer CloneBio, so it is read but not changed.'); e.reason = 'newer'; throw e; }
    const text = SC.canonical(record);
    if (text.length > SC.LIMITS.record) throw new Error('That is too big to keep as a record.');
    const f = path.join(dir, SC.recordRel(record.kind, record.id));
    fs.mkdirSync(L(path.dirname(f)), { recursive: true });
    let same = false; try { same = fs.readFileSync(L(f), 'utf8') === text; } catch (_) { /* new */ }
    if (!same) writeFileAtomic(L(f), text);                                // the same record is the same bytes: nothing is touched
    return record;
  }
  function addNote(dir, owner, label, text) {
    const t = String(text == null ? '' : text);
    if (!t.trim()) throw new Error('A note needs some text.');
    const now = nowIso();
    return putRecord(dir, SC.newNote({ id: o.mintId(), owner, label: String(label || t.split('\n')[0]).replace(/[\u0000-\u001f]/g, ' ').slice(0, SC.LIMITS.label).trim() || 'Note', text: t.slice(0, SC.LIMITS.note), created: now, modified: now }));
  }
  // the file is copied into objects/ by its hash (the same bytes attached twice are stored once) and a record names it
  async function addAttachment(dir, owner, src, label) {
    if (!writable(dir)) { const e = new Error('This folder was made by a newer CloneBio, so it is read but not changed.'); e.reason = 'newer'; throw e; }
    const st = fs.statSync(L(src));
    if (!st.isFile()) throw new Error('That is not a file.');
    if (st.size > SC.LIMITS.attachment) throw new Error('That file is bigger than the 256 MB limit for attachments.');
    const tmp = path.join(dir, 'tmp', '.attach-' + crypto.randomBytes(6).toString('hex') + '.tmp');
    fs.mkdirSync(L(path.dirname(tmp)), { recursive: true });
    const h = crypto.createHash('sha256');
    let size = 0;
    try {
      await new Promise((resolve, reject) => {
        const rs = fs.createReadStream(L(src)), ws = fs.createWriteStream(L(tmp), { flags: 'wx' });
        rs.on('data', c => { h.update(c); size += c.length; });
        rs.on('error', reject); ws.on('error', reject); ws.on('finish', resolve);
        rs.pipe(ws);
      });
      const sha256 = h.digest('hex');
      const dest = path.join(dir, SC.objectRel(sha256));
      fs.mkdirSync(L(path.dirname(dest)), { recursive: true });
      if (fs.existsSync(L(dest))) fs.unlinkSync(L(tmp)); else fs.renameSync(L(tmp), L(dest));
      const fileName = path.basename(src).normalize('NFC').replace(/[\\/\u0000-\u001f]/g, '_').slice(0, 255);
      const ext = (/\.([A-Za-z0-9]+)$/.exec(fileName) || [])[1];
      return putRecord(dir, SC.newAttachment({ id: o.mintId(), owner, label: String(label || fileName).slice(0, SC.LIMITS.label), fileName, mime: MIME[(ext || '').toLowerCase()] || 'application/octet-stream', size, sha256, created: nowIso() }));
    } catch (e) { try { fs.unlinkSync(L(tmp)); } catch (_) { /* never made */ } throw e; }
  }
  // the bytes of an attachment, only if they still match their hash
  function readAttachment(dir, id) {
    const text = fs.readFileSync(L(path.join(dir, SC.recordRel('attachment', id))), 'utf8');
    const r = SC.readRecord(text, 'attachment');
    if (!r.record || r.newer) throw new Error('That attachment record cannot be read.');
    const bytes = fs.readFileSync(L(path.join(dir, SC.objectRel(r.record.sha256))));
    if (hashBytes(bytes) !== r.record.sha256) throw new Error('The stored copy of "' + r.record.fileName + '" does not match its hash, so it was not used.');
    return { record: r.record, bytes };
  }
  // A named version: the whole document as text (GenBank, written by the page) stored by its hash in objects/, and a small record that names it.
  // Made only when the person asks for it. The same text saved twice under two names is stored once.
  function addVersion(dir, owner, v) {
    if (!writable(dir)) { const e = new Error('This folder was made by a newer CloneBio, so it is read but not changed.'); e.reason = 'newer'; throw e; }
    const name = String(v.name == null ? '' : v.name).replace(/[\u0000-\u001f]/g, ' ').trim().slice(0, SC.LIMITS.label);
    if (!name) throw new Error('A version needs a name.');
    const bytes = Buffer.from(String(v.text), 'utf8');
    if (!bytes.length) throw new Error('There is nothing to keep as a version.');
    if (bytes.length > SC.LIMITS.attachment) throw new Error('That sequence is too big to keep as a version.');
    const sha256 = hashBytes(bytes);
    const dest = path.join(dir, SC.objectRel(sha256));
    fs.mkdirSync(L(path.dirname(dest)), { recursive: true });
    if (!fs.existsSync(L(dest))) writeFileAtomic(L(dest), bytes);
    const note = v.note ? String(v.note).slice(0, SC.LIMITS.note) : undefined;
    return putRecord(dir, SC.newVersion({ id: o.mintId(), owner, name, note, format: 'genbank', size: bytes.length, sha256, length: Number(v.length) || 0, features: Number(v.features) || 0, created: nowIso() }));
  }
  // The operation log of a sequence, kept only when the person asks for it. One record per sequence: saving again replaces the steps in the
  // same record (the same file name), so there is never a pile of old copies. `ops` and `at` come from oplog's snapshot().
  function saveHistory(dir, owner, h) {
    if (!writable(dir)) { const e = new Error('This folder was made by a newer CloneBio, so it is read but not changed.'); e.reason = 'newer'; throw e; }
    const ops = Array.isArray(h && h.ops) ? h.ops : [];
    if (!ops.length) throw new Error('There are no steps to keep yet.');
    if (ops.length > SC.LIMITS.historyOps) throw new Error('There are more than ' + SC.LIMITS.historyOps + ' steps; the oldest are folded away as you keep editing.');
    const have = list(dir).records.find(x => !x.record.newer && x.record.kind === 'history' && SC.ownerMatches(x.record.owner, owner.id ? { id: owner.id } : { id: null, sha256: owner.sha256 }));
    const now = nowIso();
    const rec = SC.newHistory({ id: have ? have.record.id : o.mintId(), owner, ops, at: Number(h.at), seqSha256: h.seqSha256, created: have ? have.record.created : now, modified: now });
    const bad = SC.validate(rec);
    if (bad.length) throw new Error('The history could not be kept: ' + bad[0] + '.');
    return putRecord(dir, rec);
  }
  // the saved history of a sequence, or null
  function loadHistory(dir, who) {
    const l = list(dir);
    const mine = l.records.filter(x => !x.record.newer && x.record.kind === 'history' && SC.ownerMatches(x.record.owner, who)).map(x => x.record).sort((a, b) => String(b.modified).localeCompare(String(a.modified)));
    return mine[0] || null;
  }
  // the text of a named version, only if it still matches its hash
  function readVersion(dir, id) {
    const r = SC.readRecord(fs.readFileSync(L(path.join(dir, SC.recordRel('version', id))), 'utf8'), 'version');
    if (!r.record || r.newer) throw new Error('That version cannot be read.');
    const bytes = fs.readFileSync(L(path.join(dir, SC.objectRel(r.record.sha256))));
    if (hashBytes(bytes) !== r.record.sha256) throw new Error('The stored copy of "' + r.record.name + '" does not match its hash, so it was not used.');
    return { record: r.record, text: bytes.toString('utf8') };
  }
  // Taking one attachment away is always the person's own act (the page asks first). The record goes to the trash, not into thin air, and
  // the stored bytes go with it only when no other attachment record uses the same bytes. The sequence file is never touched.
  async function removeAttachment(dir, id, trash) {
    if (!writable(dir)) { const e = new Error('This folder was made by a newer CloneBio, so it is read but not changed.'); e.reason = 'newer'; throw e; }
    const recFile = path.join(dir, SC.recordRel('attachment', id));
    const r = SC.readRecord(fs.readFileSync(L(recFile), 'utf8'), 'attachment');
    if (!r.record || r.newer) throw new Error('That attachment record cannot be read.');
    const sha256 = r.record.sha256;
    const gone = p => (trash ? trash(p) : Promise.resolve(fs.unlinkSync(L(p))));
    await gone(recFile);
    const stillUsed = list(dir).records.some(x => !x.record.newer && x.record.kind === 'attachment' && x.record.sha256 === sha256);
    let bytesRemoved = false;
    if (!stillUsed) { const obj = path.join(dir, SC.objectRel(sha256)); if (fs.existsSync(L(obj))) { try { await gone(obj); bytesRemoved = true; } catch (_) { /* the bytes stay; the report lists them */ } } }
    return { removed: true, bytesRemoved, fileName: r.record.fileName };
  }
  // kinds of file that are safe to hand to the system's own viewer: pictures, PDF and plain text. Anything else is only ever saved as a copy.
  const VIEWABLE = new Set(['png', 'jpg', 'jpeg', 'tif', 'tiff', 'gif', 'bmp', 'webp', 'pdf', 'txt', 'csv']);
  const isViewable = fileName => VIEWABLE.has(((/\.([A-Za-z0-9]+)$/.exec(String(fileName)) || [])[1] || '').toLowerCase());
  function addRun(dir, run) {
    return putRecord(dir, SC.newRun({ id: o.mintId(), tool: run.tool, inputs: run.inputs, params: run.params, result: run.result, attachments: run.attachments, created: nowIso() }));
  }
  // where a sequence with notes was last seen and what it looked like: rewritten only when the file is saved or a move is confirmed, only
  // for a sequence that already has other records, and not at all when nothing in it changed
  function touchAnchor(dir, who, facts) {
    if (!who.id || !isDir(L(dir))) return null;
    const l = list(dir);
    if (!l.records.some(x => !x.record.newer && x.record.kind !== 'anchor' && SC.ownerMatches(x.record.owner, who))) return null;
    if (!writable(dir)) return null;
    const have = (l.records.find(x => x.record.kind === 'anchor' && x.record.id === who.id) || {}).record;
    if (have && have.newer) return null;
    const rec = SC.newAnchor({ id: who.id, lastRelPath: facts.lastRelPath, lastSha256: facts.lastSha256, label: facts.label || (have && have.label) || 'sequence', firstSeen: (have && have.firstSeen) || nowIso() });
    return putRecord(dir, Object.assign({}, have || {}, rec));
  }
  function anchorOf(dir, id) {
    try { const r = SC.readRecord(fs.readFileSync(L(path.join(dir, SC.recordRel('anchor', id))), 'utf8'), 'anchor'); return r.record && !r.newer ? r.record : null; } catch (_) { return null; }
  }
  // a copy of a file with its own identifier takes copies of the notes and attachments of the original, if the person chose that
  function copyRecords(dir, fromId, toId) {
    const l = list(dir);
    let n = 0;
    for (const { record } of l.records) {
      if (record.newer || !record.owner || record.owner.id !== fromId) continue;
      if (record.kind !== 'note' && record.kind !== 'attachment') continue;
      putRecord(dir, Object.assign({}, record, { id: o.mintId(), owner: { id: toId }, created: nowIso() }, record.kind === 'note' ? { modified: nowIso() } : {})); n++;
    }
    return n;
  }
  function hasRecords(dir, id) {
    try { return list(dir).records.some(x => !x.record.newer && x.record.owner && x.record.owner.id === id); } catch (_) { return false; }
  }

  // ── the report ──
  // isLive(owner) -> bool says whether the sequence a record belongs to can still be found
  function report(loc, isLive) {
    const l = list(loc.dir, { verify: true });
    const rep = SC.buildReport({ records: l.records, strays: l.strays, problems: l.problems, objects: l.objects, missingObjects: l.missingObjects, isLive });
    rep.dir = loc.dir;
    return rep;
  }
  // removes the orphans the report listed, to the trash first (the folder is never emptied by anything else)
  async function removeOrphans(dir, orphans, trash) {
    let n = 0;
    for (const x of orphans) {
      if (!/^(attachment|note|run|anchor|history)\/[0-9a-f-]{36}\.json$/.test(x.file)) continue;
      const f = path.join(dir, 'records', x.file);
      try { if (trash) await trash(f); else fs.unlinkSync(L(f)); n++; } catch (_) { /* it stays */ }
    }
    return n;
  }

  // ── a narrow watcher for the records, so a note added by another machine appears; the file list never sees the folder ──
  function watch(rootPath, cb) {
    if (!cb || watchers.has(rootPath)) return !!watchers.get(rootPath);
    const rec = path.join(rootPath, rules.SIDECAR, 'records');
    if (!isDir(L(rec))) return false;
    const batcher = createBatcher({ delay: 300, maxWait: 2000, overflow: 2000, now: o.now }, () => cb(rootPath));
    let w = null;
    try { w = fs.watch(L(rec), { recursive: true, persistent: false }, () => batcher.add('r')); }
    catch (_) { try { w = fs.watch(L(rec), { persistent: false }, () => batcher.add('r')); } catch (_e) { return false; } }    // no recursive watching here: the top level is watched
    w.on('error', () => { try { w.close(); } catch (_) { /* gone */ } watchers.delete(rootPath); });
    watchers.set(rootPath, { w, batcher });
    return true;
  }
  function unwatchAll() { for (const { w, batcher } of watchers.values()) { try { w.close(); } catch (_) { /* gone */ } batcher.cancel(); } watchers.clear(); }

  return { locate, ensure, readInfo, hashFile, hashBytes, ownerFor, list, forOwner, addNote, addAttachment, readAttachment, addVersion, readVersion, saveHistory, loadHistory, removeAttachment, isViewable, addRun, touchAnchor, anchorOf, copyRecords, hasRecords, report, removeOrphans, watch, unwatchAll, putRecord };
}

module.exports = { create };
