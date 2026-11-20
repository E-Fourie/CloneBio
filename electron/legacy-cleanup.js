// The cleanup step of the move from browser storage (Wave 0 spec 01, step 10): after the one-time rescue is done, the person may delete the old
// copy. Only the folder `legacy/` inside the app-data folder is ever removed here, and only when the journal says the rescue finished; the
// recovered files in Documents and every file of the person's own are never touched. The old browser keys are removed by the page.
const fs = require('node:fs');
const path = require('node:path');

const readJson = f => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch (_) { return null; } };
const legacyDir = userData => path.join(userData, 'legacy');

function sizeOf(dir) {
  let total = 0, files = 0;
  const walk = d => {
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p); else if (e.isFile()) { total += fs.statSync(p).size; files++; }
    }
  };
  try { walk(dir); } catch (_) { /* a folder that cannot be read counts as what was read */ }
  return { bytes: total, files };
}

// -> { done: boolean, folder: path|null, bytes, files, recovered: [{ name, file }] }
function info(userData) {
  const j = readJson(path.join(userData, 'migrations.json'));
  const done = !!(j && j.legacySession && j.legacySession.state === 'done');
  const report = done && j.legacySession.report ? j.legacySession.report : null;
  const dir = legacyDir(userData);
  let exists = false, link = false;
  try { const st = fs.lstatSync(dir); link = st.isSymbolicLink(); exists = st.isDirectory(); } catch (_) { exists = false; }
  const sz = exists ? sizeOf(dir) : { bytes: 0, files: 0 };
  const recovered = report && Array.isArray(report.recovered) ? report.recovered.filter(r => r && r.file && fs.existsSync(r.file)).map(r => ({ name: String(r.name || path.basename(r.file)), file: r.file })) : [];
  return { done, link, folder: exists ? dir : null, bytes: sz.bytes, files: sz.files, recovered };
}

// Removes the folder. Refuses unless the rescue is done, and refuses a link (never followed).
function remove(userData) {
  const i = info(userData);
  if (!i.done) return { deleted: false, reason: 'The rescue of the old data has not finished, so nothing was removed.' };
  if (i.link) return { deleted: false, reason: 'The old-data folder is a link, so it was left alone.' };
  if (!i.folder) return { deleted: true, files: 0 };
  const st = fs.lstatSync(i.folder);
  if (st.isSymbolicLink() || !st.isDirectory()) return { deleted: false, reason: 'The old-data folder is not an ordinary folder, so it was left alone.' };
  fs.rmSync(i.folder, { recursive: true, force: true });
  return { deleted: true, files: i.files };
}

module.exports = { info, remove, legacyDir };
