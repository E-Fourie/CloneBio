// Writing a small file so that a crash or a full disk never leaves it half written.
// The text goes to a hidden temporary file in the same folder, is flushed to disk, and only then
// replaces the real file in one step. If anything fails, the old file is still there untouched
// and the temporary file is removed. On Windows another program (a virus scanner, a sync tool) can hold
// the file for a moment, so the final step is tried again a few times before giving up.
const fs = require('node:fs');
const path = require('node:path');

const RETRY_CODES = new Set(['EPERM', 'EBUSY', 'EACCES']);
const sleepSync = ms => { try { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms); } catch (_) { /* no waiting available: try again at once */ } };

// opts (all optional, for tests): fsImpl, retries (default 8), delayMs (default 200), wait(ms)
function writeFileAtomic(file, data, opts) {
  const o = Object.assign({ fsImpl: fs, retries: 8, delayMs: 200, wait: sleepSync }, opts || {});
  const f = o.fsImpl;
  const tmp = path.join(path.dirname(file), '.' + path.basename(file) + '.' + process.pid + '.' + Date.now().toString(36) + '.tmp');
  let fd = null;
  try {
    fd = f.openSync(tmp, 'w');
    f.writeSync(fd, data);
    f.fsyncSync(fd);
    f.closeSync(fd); fd = null;
    for (let attempt = 0; ; attempt++) {
      try { f.renameSync(tmp, file); break; }
      catch (e) {
        if (!RETRY_CODES.has(e && e.code) || attempt >= o.retries) throw e;
        o.wait(o.delayMs * (attempt + 1));
      }
    }
  } catch (e) {
    if (fd !== null) { try { f.closeSync(fd); } catch (_) { /* already closed */ } }
    try { f.unlinkSync(tmp); } catch (_) { /* the temporary file was never made, or is gone */ }
    throw e;
  }
}

module.exports = { writeFileAtomic };
