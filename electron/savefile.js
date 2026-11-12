// Saving over a person's own file without ever losing it.
//
// The rules, in order (this is what the storage specification calls the atomic write):
//   1. the real file is found (a link is followed, so a link is never replaced by a plain file);
//   2. a read-only file, or a folder that cannot be written, stops the save and says why;
//   3. if the file on disk changed since the app read or last wrote it, nothing is written and the caller is told;
//   4. the version on disk is copied to a backup folder the first time it would be replaced;
//   5. the new text is written to a hidden temporary file in the same folder and flushed to disk;
//   6. the file is checked once more, then the temporary file replaces it in one step (tried again for a moment
//      if a virus scanner or sync tool is holding the file);
//   7. the result is read back and compared with what was meant to be written.
// Every outcome is a plain object with a `status`, so the caller can ask the person what to do.
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFile } = require('node:child_process');
const rules = require('../app/js/core/pathrules.js');

const MiB = 1024 * 1024;
const LARGE = 32 * MiB;                 // above this the size and time are trusted before reading the whole file
const BACKUP_MAX_FILE = 64 * MiB;       // bigger files are not backed up
const BACKUP_KEEP = 10, BACKUP_DAYS = 90, BACKUP_TOTAL = 1024 * MiB;
const RETRY_CODES = new Set(['EPERM', 'EBUSY', 'EACCES']);
const RETRY_DELAYS = [10, 20, 40, 80, 160, 320, 500, 500];

const sha256 = buf => crypto.createHash('sha256').update(buf).digest('hex');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const stampOf = (st, hash) => ({ size: st.size, mtimeMs: st.mtimeMs, sha256: hash });

// ── the file's own style: a byte-order mark and the kind of line ends, kept when it is saved again ──
function styleOf(bytes) {
  const b = Buffer.isBuffer(bytes) ? bytes : Buffer.from(bytes);
  const bom = b.length >= 3 && b[0] === 0xEF && b[1] === 0xBB && b[2] === 0xBF;
  let crlf = 0, lf = 0, cr = 0;
  const end = Math.min(b.length, 1 << 20);
  for (let i = 0; i < end; i++) {
    if (b[i] === 0x0D) { if (b[i + 1] === 0x0A) { crlf++; i++; } else cr++; } else if (b[i] === 0x0A) lf++;
  }
  const eol = crlf > lf && crlf >= cr ? '\r\n' : cr > lf && cr > crlf ? '\r' : '\n';
  return { bom, eol };
}
// text -> bytes, with the file's own line ends and byte-order mark (the page always produces '\n')
function applyStyle(text, style) {
  const s = style || {};
  let t = String(text);
  if (s.eol && s.eol !== '\n') t = t.replace(/\r\n|\r|\n/g, s.eol);
  const body = Buffer.from(t, 'utf8');
  return s.bom ? Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF]), body]) : body;
}

// ── backups: a copy of what was on disk before it was replaced ──
const fileKey = real => sha256(Buffer.from(real, 'utf8')).slice(0, 16);
const stamp14 = d => d.toISOString().replace(/[-:]/g, '').replace(/\.\d+Z$/, 'Z');

async function makeBackup(real, bytes, hash, backupDir, now, platform) {
  const L = p => rules.longPath(p, platform || process.platform);
  const dir = path.join(backupDir, fileKey(real));
  await fs.mkdir(L(dir), { recursive: true });
  const ext = path.extname(real);
  const name = stamp14(now()) + '-' + hash.slice(0, 8) + ext;
  await fs.writeFile(L(path.join(dir, name)), bytes, { flag: 'wx' }).catch(e => { if (e.code !== 'EEXIST') throw e; });
  await pruneBackups(backupDir, dir, now());
  return path.join(dir, name);
}
// keep the newest 10 of each file, nothing older than 90 days, and no more than 1 GiB in all (oldest go first)
async function pruneBackups(backupDir, dir, nowDate) {
  try {
    const list = async d => {
      const out = [];
      for (const n of await fs.readdir(d)) { const p = path.join(d, n); const st = await fs.stat(p); if (st.isFile()) out.push({ p, mtime: st.mtimeMs, size: st.size }); }
      return out.sort((a, b) => b.mtime - a.mtime);
    };
    const mine = await list(dir);
    for (const [i, f] of mine.entries()) if (i >= BACKUP_KEEP || nowDate.getTime() - f.mtime > BACKUP_DAYS * 86400000) await fs.rm(f.p, { force: true });
    const all = [];
    for (const d of await fs.readdir(backupDir)) { try { all.push(...await list(path.join(backupDir, d))); } catch (_) { /* not a folder */ } }
    all.sort((a, b) => a.mtime - b.mtime);
    let total = all.reduce((t, f) => t + f.size, 0);
    for (const f of all) { if (total <= BACKUP_TOTAL) break; await fs.rm(f.p, { force: true }); total -= f.size; }
  } catch (_) { /* pruning is housekeeping: a failure here never blocks a save */ }
}

// ── the temporary file: a copy of the original's attributes where the system can do it, so tags and permissions survive ──
function copyAttributes(from, to) {
  return new Promise(resolve => {
    if (process.platform === 'darwin') execFile('/bin/cp', ['-p', from, to], err => resolve(!err));
    else if (process.platform === 'win32') fs.copyFile(from, to).then(() => resolve(true), () => resolve(false));
    else resolve(false);
  });
}

// opts: { baseline, force, skipBackup, backupDir, session, fsHooks, now, platformCopy }
//   baseline   { size, mtimeMs, sha256 } the app last saw on disk, or null when there is none to compare with
//   force      write even though the file changed (the person chose to replace it)
//   session    { known: Map(realpath -> Set(sha256)) } versions already safe in this run (backed up or written by us)
//   afterCheck  test hook, called once the file has been checked and before it is replaced
async function saveFileSafely(target, data, opts) {
  const o = Object.assign({ baseline: null, force: false, skipBackup: false, backupDir: null, session: { known: new Map() }, now: () => new Date(), afterCheck: null, retryDelays: RETRY_DELAYS }, opts || {});
  const bytes = Buffer.isBuffer(data) ? data : Buffer.from(String(data), 'utf8');
  // a path that Windows cannot write is said plainly, before anything is tried
  const longEnough = rules.checkLength(target, o.platform || process.platform);
  if (!longEnough.ok) return { status: 'error', message: longEnough.message, code: 'ENAMETOOLONG' };
  let real = target, st = null;
  try { real = await fs.realpath(target); st = await fs.stat(real); } catch (e) { if (e.code !== 'ENOENT') return { status: 'error', message: e.message, code: e.code }; real = target; st = null; }
  if (st && !st.isFile()) return { status: 'error', message: 'This is not a file.' };
  const dir = path.dirname(real);

  // 2. can it be written?
  if (st) {
    const readOnly = (st.mode & 0o200) === 0 || await fs.access(real, fsSync.constants.W_OK).then(() => false, () => true);
    if (readOnly) return { status: 'readonly', path: real };
  }
  if (await fs.access(dir, fsSync.constants.W_OK).then(() => false, () => true)) return { status: 'nodirwrite', path: real };

  // 3. did it change since it was read?
  let diskBytes = null, diskHash = null;
  if (st) {
    const b = o.baseline;
    if (b && !o.force) {
      let same = false;
      if (st.size === b.size) {
        if (st.size >= LARGE && Math.abs(st.mtimeMs - b.mtimeMs) < 1) same = true;
        else { diskBytes = await fs.readFile(real); diskHash = sha256(diskBytes); same = diskHash === b.sha256; }
      }
      if (!same) {
        if (diskHash === null && st.size <= LARGE) { try { diskHash = sha256(await fs.readFile(real)); } catch (_) { /* unreadable */ } }
        return { status: 'conflict', path: real, theirs: { size: st.size, mtimeMs: st.mtimeMs, sha256: diskHash } };
      }
    }
  }

  // 4. keep what is there before replacing it (once per version)
  let backup = null;
  if (st && o.backupDir && !o.skipBackup && st.size <= BACKUP_MAX_FILE) {
    try {
      if (diskBytes === null) { diskBytes = await fs.readFile(real); diskHash = sha256(diskBytes); }
      const known = o.session.known.get(real) || new Set();
      if (!known.has(diskHash)) { backup = await makeBackup(real, diskBytes, diskHash, o.backupDir, o.now, o.platform); known.add(diskHash); o.session.known.set(real, known); }
    } catch (e) { return { status: 'backup-failed', path: real, message: e.message }; }
  }

  // 5. write the temporary file next to it
  const tmp = path.join(dir, '.~clonebio-' + crypto.randomBytes(4).toString('hex') + '.tmp');
  const cleanup = () => fs.rm(tmp, { force: true }).catch(() => {});
  let handle = null;
  try {
    if (st) {
      const copied = await (o.platformCopy ? o.platformCopy(real, tmp) : copyAttributes(real, tmp));
      handle = await fs.open(tmp, copied ? 'r+' : 'w');
      if (copied) await handle.truncate(0);
    } else handle = await fs.open(tmp, 'wx');
    await handle.write(bytes, 0, bytes.length, 0);
    await handle.sync();
    await handle.close(); handle = null;
    if (st) await fs.chmod(tmp, st.mode & 0o7777).catch(() => {});

    // 6. check again, then replace in one step
    if (st) {
      if (o.afterCheck) await o.afterCheck(real);
      const st2 = await fs.stat(real).catch(() => null);
      if (!st2 || st2.size !== st.size || st2.mtimeMs !== st.mtimeMs) {
        await cleanup();
        return { status: 'conflict', path: real, theirs: st2 ? { size: st2.size, mtimeMs: st2.mtimeMs, sha256: null } : null };
      }
    }
    let renamed = false, lastErr = null;
    for (let attempt = 0; attempt <= o.retryDelays.length; attempt++) {
      try { await fs.rename(tmp, real); renamed = true; break; }
      catch (e) {
        lastErr = e;
        if (!RETRY_CODES.has(e.code) || attempt === o.retryDelays.length) break;
        await sleep(o.retryDelays[attempt] * (1 + Math.random() * 0.25));
      }
    }
    if (!renamed) {
      await cleanup();
      if (RETRY_CODES.has(lastErr && lastErr.code)) return { status: 'locked', path: real, code: lastErr.code };
      return { status: 'error', path: real, message: lastErr && lastErr.message, code: lastErr && lastErr.code };
    }
  } catch (e) {
    if (handle) { try { await handle.close(); } catch (_) { /* already closed */ } }
    await cleanup();
    return { status: 'error', path: real, message: e.message, code: e.code };
  }

  // flush the folder entry where the system allows it
  if (process.platform !== 'win32') { try { const d = await fs.open(dir, 'r'); await d.sync().catch(() => {}); await d.close(); } catch (_) { /* best effort */ } }

  // 7. read it back
  const wroteHash = sha256(bytes);
  let back;
  try { back = await fs.readFile(real); } catch (e) { return { status: 'verify-failed', path: real, message: e.message, backup }; }
  if (sha256(back) !== wroteHash) return { status: 'verify-failed', path: real, message: 'The saved file does not match what was written.', backup };
  const known = o.session.known.get(real) || new Set(); known.add(wroteHash); o.session.known.set(real, known);
  const st3 = await fs.stat(real);
  return { status: 'ok', path: real, stamp: stampOf(st3, wroteHash), backup };
}

// the stamp of a file's bytes as just read from disk
async function stampFile(file, bytes) {
  const st = await fs.stat(file);
  return stampOf(st, sha256(bytes));
}

module.exports = { saveFileSafely, styleOf, applyStyle, stampFile, sha256, fileKey, BACKUP_KEEP, BACKUP_DAYS };
