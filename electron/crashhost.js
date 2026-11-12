// Crash reports, written on this computer and nowhere else. When the program hits an unexpected error it writes one small readable text
// file into <app data>/CrashReports (see app/js/store/crashreport.js for what the text holds and what it leaves out). Nothing is sent:
// there is no network code in this file. The person can open the folder from the Help menu and attach a file to a message if they choose.
//
//   const host = create({ dir, now, app: { name, version, packaged, portable }, versions, platform, scrub: { appRoot, home }, fsImpl, maxReports, notify })
//   host.record({ kind, message, stack, detail })   -> { file } | null       writes one report (never throws; limited per run)
//   host.list()                                      -> [{ name, file, time }]  newest first
//   host.unseen()                                    -> the newest report that the person has not been told about, or null
//   host.markSeen(name)
//   host.install(proc, electronApp)                  hooks uncaught errors and rejections, and the render and child process gone events
//   host.folder()                                    the folder (made when first needed)
const fs = require('node:fs');
const path = require('node:path');
const { writeFileAtomic } = require('./atomic.js');
const CR = require('../app/js/store/crashreport.js');

const KEEP = 20, PER_RUN = 5, SEEN_FILE = '.seen';
// a render process that was ended on purpose, or by the system closing the app, is not a crash
const IGNORED_GONE = new Set(['clean-exit', 'killed']);

function create(o) {
  const f = o.fsImpl || fs;
  const now = o.now || (() => Date.now());
  const keep = o.maxReports || KEEP;
  let written = 0;
  const lastKinds = new Map();

  const folder = () => { try { f.mkdirSync(o.dir, { recursive: true }); } catch (_) { /* reported when a write fails */ } return o.dir; };

  function list() {
    let names = [];
    try { names = f.readdirSync(o.dir); } catch (_) { return []; }
    return names.filter(CR.isReportName).sort().reverse().map(name => ({ name, file: path.join(o.dir, name), time: (/^crash-(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)(\d\d)-/.exec(name) || []).slice(1).join('') }));
  }
  function prune() {
    for (const r of list().slice(keep)) { try { f.unlinkSync(r.file); } catch (_) { /* it stays */ } }
  }

  // the same error repeating in a loop is written once, and a run never writes more than PER_RUN files
  function record(q) {
    try {
      if (written >= PER_RUN) return null;
      const key = (q.kind || '') + '|' + String(q.message || '').slice(0, 120);
      if (lastKinds.has(key)) return null;
      lastKinds.set(key, true);
      const rep = CR.build({ kind: q.kind, time: now(), message: q.message, stack: q.stack, detail: q.detail, app: o.app, versions: o.versions, platform: o.platform, scrub: o.scrub });
      folder();
      let name = rep.name, n = 1;
      while (f.existsSync(path.join(o.dir, name))) name = rep.name.replace(/\.txt$/, '-' + (++n) + '.txt');
      const file = path.join(o.dir, name);
      writeFileAtomic(file, rep.text, { fsImpl: f });
      written++;
      prune();
      return { file, name };
    } catch (_) { return null; }                                  // a crash report must never be the cause of another crash
  }

  const seenName = () => { try { return String(f.readFileSync(path.join(o.dir, SEEN_FILE), 'utf8')).trim(); } catch (_) { return ''; } };
  function unseen() {
    const all = list();
    if (!all.length) return null;
    const seen = seenName();
    return all[0].name > seen ? all[0] : null;
  }
  function markSeen(name) { try { folder(); writeFileAtomic(path.join(o.dir, SEEN_FILE), String(name) + '\n', { fsImpl: f }); } catch (_) { /* told again next time */ } }

  function install(proc, electronApp) {
    const msgOf = e => (e && e.message) || String(e);
    const stackOf = e => (e && e.stack) || '';
    proc.on('uncaughtException', e => { const r = record({ kind: 'uncaught-exception', message: msgOf(e), stack: stackOf(e) }); if (o.notify && r) o.notify(r); });
    proc.on('unhandledRejection', e => { record({ kind: 'unhandled-rejection', message: msgOf(e), stack: stackOf(e) }); });
    if (electronApp && electronApp.on) {
      electronApp.on('render-process-gone', (_ev, _wc, d) => { if (d && !IGNORED_GONE.has(d.reason)) { const r = record({ kind: 'renderer-gone', message: 'The window\'s process ended: ' + d.reason, detail: 'exit code ' + d.exitCode }); if (o.notify && r) o.notify(r); } });
      electronApp.on('child-process-gone', (_ev, d) => { if (d && !IGNORED_GONE.has(d.reason)) record({ kind: 'child-gone', message: 'A ' + (d.type || 'helper') + ' process ended: ' + d.reason, detail: 'exit code ' + d.exitCode }); });
    }
  }

  return { record, list, unseen, markSeen, install, folder };
}

module.exports = { create, KEEP, PER_RUN };
