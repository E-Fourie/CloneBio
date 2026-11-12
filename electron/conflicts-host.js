// Sync conflicts, on the main-process side. When a sync tool or a shared drive finds two versions of one file, it leaves an extra copy beside
// it ("x (conflicted copy).gb", "x-DESKTOP-ABC.gb", "x (1).gb"). This finds such pairs (the name rules are in app/js/store/conflictnames.js),
// describes how the two differ (app/js/store/seqcompare.js) and carries out the person's choice. It decides nothing by itself and never merges:
//
//   host.siblings(file)               -> { original: {path, name, kind, strong} | null, copies: [{ path, name, kind, strong }] }
//                                        original: what `file` is a copy of (when it is one); copies: the copies made of `file`
//   host.describe(original, copy)     -> { a, b: { name, size, mtimeMs }, lines: [text], comparable, identical }
//   host.keepOriginal(copy)           the copy goes to the trash; the original is not touched
//   host.useCopy(original, copy)      the original is replaced by the copy's bytes (the old version is first kept as a backup, and the
//                                     replacement checks that the original is still what was just read), then the copy goes to the trash
// Only files in folders the person has granted are looked at; the page passes paths and the host checks them with `allows`.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const CN = require('../app/js/store/conflictnames.js');
const SC = require('../app/js/store/seqcompare.js');
const formats = require('../app/js/core/formats.js');

const COMPARE_MAX = 50 * 1024 * 1024;
const sha256 = b => crypto.createHash('sha256').update(b).digest('hex');
const fold = s => String(s).normalize('NFC').toLowerCase();

// o: { allows(path) -> bool, trash(path) -> Promise, save(target, bytes, opts) -> Promise<{status,...}> (savefile.saveFileSafely), backupDir(), session, fsImpl }
function create(o) {
  const f = o.fsImpl || fs;
  const ok = p => typeof p === 'string' && p && (!o.allows || o.allows(p));

  function namesIn(dir) {
    let list = []; try { list = f.readdirSync(dir, { withFileTypes: true }); } catch (_) { return []; }
    return list.filter(d => d.isFile() || d.isSymbolicLink()).map(d => d.name);
  }

  function siblings(file) {
    if (!ok(file)) return { original: null, copies: [] };
    const dir = path.dirname(file), name = path.basename(file);
    const found = CN.findConflicts(namesIn(dir));
    const mine = [...found.entries()].find(([n]) => fold(n) === fold(name));
    const original = mine && mine[1].original ? { path: path.join(dir, mine[1].original), name: mine[1].original, kind: mine[1].kind, strong: mine[1].strong } : null;
    const copies = [];
    for (const [n, c] of found) if (c.original && fold(c.original) === fold(name) && fold(n) !== fold(name)) copies.push({ path: path.join(dir, n), name: n, kind: c.kind, strong: c.strong });
    copies.sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
    return { original, copies };
  }

  function stat(p) { try { const st = f.statSync(p); return st.isFile() ? { size: st.size, mtimeMs: st.mtimeMs } : null; } catch (_) { return null; } }

  function describe(original, copy) {
    const a = stat(original), b = stat(copy);
    const out = { a: a && { name: path.basename(original), size: a.size, mtimeMs: a.mtimeMs }, b: b && { name: path.basename(copy), size: b.size, mtimeMs: b.mtimeMs }, lines: [], comparable: false, identical: false };
    if (!a || !b) { out.lines.push('One of the two files is no longer there.'); return out; }
    if (a.size > COMPARE_MAX || b.size > COMPARE_MAX) { out.lines.push('The files are too big to compare here.'); return out; }
    let ba, bb;
    try { ba = f.readFileSync(original); bb = f.readFileSync(copy); } catch (_) { out.lines.push('One of the two files could not be read.'); return out; }
    if (sha256(ba) === sha256(bb)) { out.identical = true; out.comparable = true; out.lines.push('The two files are exactly the same, byte for byte.'); return out; }
    try {
      const pa = formats.parse(path.basename(original), new Uint8Array(ba)), pb = formats.parse(path.basename(copy), new Uint8Array(bb));
      if (pa.docs && pa.docs.length && pb.docs && pb.docs.length) {
        const cmp = SC.compareDocs(pa.docs[0], pb.docs[0]);
        out.comparable = true; out.identical = cmp.identical;
        out.lines.push(...SC.describe(cmp, { a: 'the original', b: 'the copy' }));
        if (pa.docs.length !== pb.docs.length) out.lines.push('They hold different numbers of records (' + pa.docs.length + ' and ' + pb.docs.length + '); only the first record is compared.');
        else if (pa.docs.length > 1) out.lines.push('Only the first of the ' + pa.docs.length + ' records is compared.');
        if (cmp.identical) out.lines.push('The files differ only in how they are written (spacing, line ends or header text).');
        return out;
      }
    } catch (_) { /* falls through to the plain statement */ }
    out.lines.push('One of the files could not be read as a sequence, so they cannot be compared here. You can open both and look.');
    return out;
  }

  async function keepOriginal(copy) {
    if (!ok(copy) || !stat(copy)) throw new Error('That file is not available.');
    await o.trash(copy);
    return { trashed: copy };
  }

  async function useCopy(original, copy) {
    if (!ok(original) || !ok(copy) || !stat(original) || !stat(copy)) throw new Error('Those files are not available.');
    const bytes = f.readFileSync(copy);
    const cur = f.readFileSync(original), st = f.statSync(original);
    const r = await o.save(original, bytes, { baseline: { size: st.size, mtimeMs: st.mtimeMs, sha256: sha256(cur) }, backupDir: o.backupDir ? o.backupDir() : null, session: o.session });
    if (r.status !== 'ok') { const e = new Error(r.status === 'conflict' ? 'The original changed while you were choosing, so nothing was replaced.' : (r.message || 'The original could not be replaced (' + r.status + ').')); e.status = r.status; throw e; }
    await o.trash(copy);
    return { replaced: original, backup: r.backup || null, stamp: r.stamp, trashed: copy };
  }

  return { siblings, describe, keepOriginal, useCopy };
}

module.exports = { create };
