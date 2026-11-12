// The one-time rescue of what the old versions kept only in the browser's own storage (localStorage), before anything else happens.
//
// The page reads its old keys and hands them over in one snapshot; this writes everything. Every unsaved or path-less document becomes a
// GenBank file in Documents/CloneBio/Recovered/<bench name>/, verified by reading it back. The person's own files are never touched and
// nothing is ever deleted. The steps are journalled in migrations.json, so a crash at any point is picked up cleanly next start:
//   gate -> raw snapshot (legacy/localstorage-<time>.json) -> plan -> journal -> write the Recovered files -> verify -> device state -> commit
// A run that stops part-way is repeated from a fresh snapshot: a file that is already there with the expected content is skipped, one with
// different content gets the next free name, a missing one is written. Worst case is a surplus "(2)" file, which is visible and harmless.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { writeFileAtomic } = require('./atomic.js');
const savefile = require('./savefile.js');
const draftsLib = require('./drafts-host.js');
const formats = require('../app/js/core/formats.js');
const rules = require('../app/js/core/pathrules.js');
const drafts = require('../app/js/store/drafts.js');
const DS = require('../app/js/store/devicestate.js');
const LK = require('../app/js/store/legacy-keys.js');
const LP = require('../app/js/store/legacy-plan.js');

const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const readJson = f => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch (_) { return null; } };
const stats = doc => LP.docStats(doc, sha);
const sameStats = (a, b) => a && b && a.seqHash === b.seqHash && a.features === b.features && a.primers === b.primers;
function statsOfFile(file) {
  try {
    const r = formats.parse(path.basename(file), new Uint8Array(fs.readFileSync(file)));
    return r && r.docs && r.docs.length ? stats(r.docs[0]) : null;
  } catch (_) { return null; }
}

// o: { snapshot, userData, documents, appVersion, now(), mintId(), roots, platform, themeFile, beforeWrite(index) }
function run(o) {
  const journalFile = path.join(o.userData, 'migrations.json');
  const nowIso = new Date(o.now()).toISOString();
  const writeJournal = state => { fs.mkdirSync(o.userData, { recursive: true }); writeFileAtomic(journalFile, JSON.stringify(Object.assign(readJson(journalFile) || {}, { legacySession: state }), null, 2) + '\n'); };

  // 1. gate
  const prior = readJson(journalFile);
  if (prior && prior.legacySession && prior.legacySession.state === 'done') return { state: 'done', already: true, report: prior.legacySession.report || null };
  const keys = {};
  for (const [k, v] of Object.entries(o.snapshot || {})) if (/^clonebio\./.test(k) && typeof v === 'string') keys[k] = v;
  const parsed = LK.parse(keys);
  if (!parsed.present) { writeJournal({ state: 'done', at: nowIso, empty: true, counts: { recovered: 0 } }); return { state: 'done', empty: true }; }

  // 2. the raw snapshot, read back and compared; if this fails nothing has changed anywhere
  const backup = path.join(o.userData, 'legacy', 'localstorage-' + nowIso.replace(/:/g, '-') + '.json');
  try {
    const text = JSON.stringify({ appVersion: o.appVersion, exportedAt: nowIso, keys }, null, 2) + '\n';
    fs.mkdirSync(path.dirname(backup), { recursive: true });
    writeFileAtomic(backup, text);
    if (fs.readFileSync(backup, 'utf8') !== text) throw new Error('The copy did not match.');
  } catch (e) { return { state: 'aborted', error: 'The old settings and documents could not be copied first: ' + (e && e.message ? e.message : e) }; }

  // 3. plan
  const inspections = new Map();
  for (const p of LP.needsInspection(parsed)) {
    let st = null;
    try { if (fs.statSync(p).isFile()) st = statsOfFile(p); } catch (_) { st = null; }
    inspections.set(p, st);
  }
  const planned = LP.plan(parsed, inspections, { hash: sha, sanitise: n => rules.sanitiseName(n, { platform: o.platform, max: 100 }) });
  const toRecover = planned.items.filter(i => i.action === 'recover');

  // 4. journal
  writeJournal({ state: 'in-progress', startedAt: nowIso, backup, planned: toRecover.map(i => ({ index: i.index, space: i.item.space || null, target: i.target, sha256: sha(i.item.doc.seq || ''), reason: i.reason })), unmatchedPins: [] });

  // 5. the Recovered files, first of all
  const recoveredDir = path.join(o.documents, 'CloneBio', 'Recovered');
  const files = new Map(), written = [];
  const dateText = nowIso.slice(0, 10);
  const mint = o.mintId;
  toRecover.forEach((it, n) => {
    if (o.beforeWrite) o.beforeWrite(n);
    const doc = it.item.doc;
    const meta = Object.assign({}, doc.meta);
    meta.history = (Array.isArray(meta.history) ? meta.history.slice() : []).concat([{ at: nowIso, label: LP.historyText(it.item, it.reason, dateText) }]);
    const text = formats.writeGenBank(drafts.stampNew(Object.assign({}, doc, { meta }), mint(), nowIso));
    const expected = stats(doc);
    const [dirRel, ...rest] = it.target.split('/'), stem = rest.join('/').replace(/\.gb$/, '');
    fs.mkdirSync(path.join(recoveredDir, dirRel), { recursive: true });
    for (let k = 1; ; k++) {
      const candidate = path.join(recoveredDir, dirRel, stem + (k > 1 ? ' (' + k + ')' : '') + '.gb');
      if (fs.existsSync(candidate)) {
        if (sameStats(statsOfFile(candidate), expected)) { files.set(it.index, candidate); break; }      // already written by an earlier, interrupted run
        continue;                                                                                           // someone else's content: never touched, the next name is tried
      }
      writeFileAtomic(candidate, text);
      files.set(it.index, candidate); written.push(candidate);
      break;
    }
  });

  // 6. verify by reading every file back
  for (const it of toRecover) {
    const f = files.get(it.index);
    if (!f || !sameStats(statsOfFile(f), stats(it.item.doc))) {
      return { state: 'failed', error: 'A rescued document could not be checked after it was written. The files that were written have been left in ' + recoveredDir + ' and your old data is untouched.', recoveredDir };
    }
  }

  // 7. device state, settings, recovery copies of edits to files that are still there
  let recoveredRoot = null;
  if (toRecover.length && o.roots) { const r = o.roots.addFolder(recoveredDir); recoveredRoot = { rootId: r.rootId, path: r.path }; }
  const built = LP.buildState(parsed, planned, files, { mintId: mint, recoveredRoot });
  const stampOf = p => { try { const b = fs.readFileSync(p); const st = fs.statSync(p); return { stamp: { size: st.size, mtimeMs: st.mtimeMs, sha256: sha(b) }, style: savefile.styleOf(b) }; } catch (_) { return null; } };
  const host = draftsLib.create({ userData: () => o.userData, documents: () => o.documents, now: o.now, platform: o.platform, stampOf });
  for (const r of built.recoveries) {
    try { host.writeRecovery({ path: r.path, text: formats.writeGenBank(r.doc) }); if (o.roots) o.roots.addFile(r.path); } catch (_) { /* the Recovered file holds these edits too */ }
  }
  for (const tab of built.device.tabs) if (tab.path && o.roots && !o.roots.allows(tab.path)) o.roots.addFile(tab.path);
  const deviceFile = path.join(o.userData, 'device-state.json'), settingsFile = path.join(o.userData, 'settings.json');
  const existing = readJson(deviceFile);
  if (existing) {
    fs.mkdirSync(path.join(o.userData, 'legacy'), { recursive: true });
    try { fs.copyFileSync(deviceFile, path.join(o.userData, 'legacy', 'device-state-before-' + nowIso.replace(/:/g, '-') + '.json')); } catch (_) { /* best effort */ }
    if (existing.deviceId) built.device.deviceId = existing.deviceId;
  }
  writeFileAtomic(settingsFile, DS.stringify(built.settings));
  writeFileAtomic(deviceFile, DS.stringify(built.device));
  if (parsed.theme && o.themeFile && !fs.existsSync(o.themeFile)) writeFileAtomic(o.themeFile, JSON.stringify({ mode: parsed.theme }));

  // 8. commit
  const report = Object.assign(built.report, {
    recovered: toRecover.map(i => ({ name: i.item.name || i.item.doc.name, file: files.get(i.index), reason: i.reason, from: i.item.path || null })),
    backup, recoveredDir: toRecover.length ? recoveredDir : null,
    keptPaths: planned.items.filter(i => i.action === 'keep-path').length
  });
  writeJournal({ state: 'done', at: nowIso, backup, counts: { recovered: toRecover.length, emptyTools: planned.emptyTools.length, problems: planned.problems.length }, report });
  return { state: 'done', report };
}

module.exports = { run };
