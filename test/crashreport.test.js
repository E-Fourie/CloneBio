// Wave 1 spec 02, F13: a crash report is a local readable file with no sequence data, and nothing in it or around it sends anything.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { EventEmitter } = require('node:events');
const CR = require('../app/js/store/crashreport.js');
const crashhost = require('../electron/crashhost.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const SEQ = 'ATGGCTAGCTAGCTAGGATCGATCGATCGTAGCTAGCTAGCATCG';
const PROTEIN = 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQAPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVV';
const base = { time: Date.UTC(2026, 10, 12, 9, 30, 5), app: { version: '0.3.0', packaged: true }, versions: { electron: '44.9.2', chrome: '140', node: '22' }, platform: { os: 'darwin', arch: 'arm64', release: '27.2.0' }, scrub: { appRoot: '/Applications/CloneBio.app/Contents/Resources/app', home: '/Users/jsmith' } };

test('W1-02 C1: the report says what, when and where, and that it stays on this computer', () => {
  const r = CR.build(Object.assign({ kind: 'uncaught-exception', message: 'Cannot read properties of undefined', stack: 'TypeError: Cannot read properties of undefined\n    at f (/Applications/CloneBio.app/Contents/Resources/app/electron/main.js:10:5)' }, base));
  assert.strictEqual(r.name, 'crash-20261112-093005-uncaught-exception.txt');
  assert.ok(CR.isReportName(r.name));
  for (const want of ['2026-11-12T09:30:05.000Z', 'CloneBio:  0.3.0', 'darwin 27.2.0 arm64', 'Electron:  44.9.2', 'has not sent it anywhere', 'Cannot read properties of undefined', 'app/electron/main.js:10:5']) assert.ok(r.text.includes(want), want);
  assert.ok(!r.text.includes('/Applications/'), 'a path inside the program is shortened');
});

test('W1-02 C2: no sequence letters, protein runs or numbered sequence lines survive in a message or stack', () => {
  const msgs = [
    'Bad sequence ' + SEQ + ' at 12',
    'Bad protein ' + PROTEIN,
    'ORIGIN\n        1 atggctagct agctaggatc gatcgatcgt\n       31 agctagctag catcg',
    'tiles: atggctagct agctaggatc gatcgatcgt agc',
    'lower ' + SEQ.toLowerCase(),
    'RNA ' + SEQ.replace(/T/g, 'U')
  ];
  for (const m of msgs) {
    const r = CR.build(Object.assign({ kind: 'page-error', message: m, stack: 'Error: ' + m + '\n    at x (app.js:1:1)', detail: m }, base));
    assert.ok(!/[ACGTUacgtu]{12,}/.test(r.text), 'no long run of sequence letters: ' + m.slice(0, 30));
    assert.ok(!/[ACDEFGHIKLMNPQRSTVWY]{20,}/.test(r.text), 'no protein run: ' + m.slice(0, 30));
    assert.ok(!/\b\d+ [acgt]{8,10} [acgt]{8,10}/i.test(r.text), 'no numbered lines');
    assert.ok(r.text.includes(CR.OMITTED), 'the place is marked');
  }
  assert.ok(CR.scrub('x ' + SEQ + ' y').includes(CR.OMITTED));
  assert.strictEqual(CR.scrub('Cannot read properties of undefined (reading \'length\')'), 'Cannot read properties of undefined (reading \'length\')', 'ordinary words are kept');
});

test('W1-02 C3: file paths outside the program and the home folder name are removed', () => {
  const msg = "ENOENT: no such file or directory, open '/Users/jsmith/Lab Notebook/Project X/pUC19.gb' and 'C:\\Users\\jsmith\\Desktop\\gel.tif' and '\\\\server\\share\\x.fa'";
  const r = CR.build(Object.assign({ kind: 'uncaught-exception', message: msg, stack: '    at open (file:///Users/jsmith/code/a.js:3:4)' }, base));
  assert.ok(!r.text.includes('jsmith'), 'the user name does not appear');
  assert.ok(r.text.includes('<path>.tif') && r.text.includes('<path>.fa'));
  assert.ok(!/pUC19/.test(r.text), 'a file name from the person\'s folders is not kept');
});

test('W1-02 C4: a message and a stack are cut to a fixed size', () => {
  const r = CR.build(Object.assign({ kind: 'uncaught-exception', message: 'm'.repeat(5000), stack: Array.from({ length: 200 }, (_, i) => 'at frame' + i + ' ' + 'z'.repeat(1000)).join('\n') }, base));
  const lines = r.text.split('\n');
  assert.ok(lines.find(l => l.startsWith('Message:')).length <= 'Message:   '.length + CR.MAX_MESSAGE + 1);
  assert.ok(lines.filter(l => l.startsWith('at frame')).length <= CR.MAX_LINES);
  assert.ok(lines.every(l => l.length <= CR.MAX_LINE + 20 || l.startsWith('Message:') || l.startsWith('This file') || l.startsWith('It holds') || l.startsWith('If you want')));
  assert.ok(r.text.length < 20000);
  assert.strictEqual(CR.build(Object.assign({ kind: 'nonsense', message: '' }, base)).name.endsWith('-uncaught-exception.txt'), true, 'an unknown kind is not used in a file name');
});

function makeHost(extra) {
  const dir = path.join(tmp('cb-crash-'), 'CrashReports');
  let t = Date.UTC(2026, 10, 12, 9, 0, 0);
  const notes = [];
  const host = crashhost.create(Object.assign({ dir, now: () => (t += 1000), app: base.app, versions: base.versions, platform: base.platform, scrub: base.scrub, notify: r => notes.push(r) }, extra || {}));
  return { host, dir, notes, done: () => fs.rmSync(path.dirname(dir), { recursive: true, force: true }) };
}

test('W1-02 C5: a report is one file in the app folder; the same error twice is written once; a run writes at most five', () => {
  const h = makeHost();
  try {
    const r = h.host.record({ kind: 'uncaught-exception', message: 'boom', stack: 'Error: boom\n at a (b.js:1:1)' });
    assert.ok(r && fs.existsSync(r.file) && path.dirname(r.file) === h.dir);
    assert.strictEqual(h.host.record({ kind: 'uncaught-exception', message: 'boom' }), null, 'a repeat is not written again');
    for (let i = 0; i < 10; i++) h.host.record({ kind: 'page-error', message: 'different ' + i });
    assert.strictEqual(h.host.list().length, 5);
    assert.deepStrictEqual(fs.readdirSync(h.dir).filter(n => /\.tmp$/.test(n)), [], 'no half-written files');
    assert.ok(fs.readFileSync(r.file, 'utf8').includes('boom'));
  } finally { h.done(); }
});

test('W1-02 C6: old reports are pruned to the newest few, and a report is told about once', () => {
  const h = makeHost({ maxReports: 3 });
  try {
    // five separate runs: new host objects over the same folder
    let t = Date.UTC(2026, 10, 12, 10, 0, 0);
    for (let i = 0; i < 5; i++) crashhost.create({ dir: h.dir, now: () => (t += 60000), app: base.app, versions: base.versions, platform: base.platform, scrub: base.scrub, maxReports: 3 }).record({ kind: 'page-error', message: 'run ' + i });
    const names = h.host.list().map(r => r.name);
    assert.strictEqual(names.length, 3);
    assert.ok(names[0] > names[2], 'newest first');
    assert.strictEqual(h.host.unseen().name, names[0]);
    h.host.markSeen(names[0]);
    assert.strictEqual(h.host.unseen(), null);
    crashhost.create({ dir: h.dir, now: () => Date.UTC(2026, 10, 13), app: base.app, versions: base.versions, platform: base.platform, scrub: base.scrub, maxReports: 3 }).record({ kind: 'uncaught-exception', message: 'later one' });
    assert.ok(h.host.unseen(), 'a newer report is new again');
  } finally { h.done(); }
});

test('W1-02 C7: the hooks write a report for an uncaught error, a rejection and a gone window process, and ignore a clean exit', () => {
  const h = makeHost();
  try {
    const proc = new EventEmitter(), app = new EventEmitter();
    h.host.install(proc, app);
    proc.emit('uncaughtException', new Error('fatal thing'));
    proc.emit('unhandledRejection', new Error('promise thing'));
    app.emit('render-process-gone', {}, {}, { reason: 'crashed', exitCode: 11 });
    app.emit('render-process-gone', {}, {}, { reason: 'clean-exit', exitCode: 0 });
    app.emit('render-process-gone', {}, {}, { reason: 'killed', exitCode: 9 });
    app.emit('child-process-gone', {}, { type: 'GPU', reason: 'oom', exitCode: 1 });
    const kinds = h.host.list().map(r => /-(\d{6})-(.+)\.txt$/.exec(r.name)[2]).sort();
    assert.deepStrictEqual(kinds, ['child-gone', 'renderer-gone', 'uncaught-exception', 'unhandled-rejection']);
    assert.strictEqual(h.notes.length, 2, 'the person is told at once about the fatal ones only');
  } finally { h.done(); }
});

test('W1-02 C8: writing a report never throws, even when the folder cannot be written', () => {
  const blocker = path.join(tmp('cb-crash-'), 'file');
  fs.writeFileSync(blocker, 'x');
  const host = crashhost.create({ dir: path.join(blocker, 'CrashReports'), now: () => base.time, app: base.app, versions: base.versions, platform: base.platform, scrub: base.scrub });
  assert.strictEqual(host.record({ kind: 'uncaught-exception', message: 'x' }), null);
  assert.deepStrictEqual(host.list(), []);
  fs.rmSync(path.dirname(blocker), { recursive: true, force: true });
});

test('W1-02 C9: nothing in the crash code can send anything (no network modules, no web requests)', () => {
  for (const f of ['electron/crashhost.js', 'app/js/store/crashreport.js']) {
    const text = fs.readFileSync(path.join(__dirname, '..', f), 'utf8').replace(/\/\/.*$/gm, '');
    assert.ok(!/require\(['"](node:)?(https?|net|dgram|tls|dns|http2)['"]\)|\bfetch\(|XMLHttpRequest|WebSocket|sendBeacon|net\.request|electron['"]\)/.test(text), f);
  }
  // the page side hands the error to the main program only
  const host = fs.readFileSync(path.join(__dirname, '..', 'app/js/host.js'), 'utf8');
  assert.ok(/reportPageError/.test(host));
  const main = fs.readFileSync(path.join(__dirname, '..', 'electron/main.js'), 'utf8');
  assert.ok(!/crashReporter/.test(main), 'Electron\'s own uploading crash reporter is never started');
});
