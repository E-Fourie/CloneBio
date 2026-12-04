// Spec 01 step 8: the hidden .clonebio folder: made only when asked, canonical records, attachments by content hash, safe to delete.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const SC = require('../app/js/store/sidecar.js');
const rules = require('../app/js/core/pathrules.js');
const F = require('../app/js/core/formats.js');
const rootsLib = require('../electron/roots.js');
const folders = require('../electron/folders.js');
const sidecarHost = require('../electron/sidecar-host.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const A = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73', B = '0192f4a9-1111-7a52-b8d4-5e0c1f2a9b74';
const sleep = ms => new Promise(r => setTimeout(r, ms));
const waitUntil = async (fn, ms) => { for (let i = 0; i < (ms || 15000) / 20; i++) { if (fn()) return; await sleep(20); } if (!fn()) throw new Error('timed out'); };
const gb = (name, seq, id) => F.writeGenBank(F.makeDoc({ name, seq, circular: false, meta: id ? { source: { qualifiers: { clonebio_id: [id] } } } : {} }));

function setup(extra) {
  const base = tmp('cb-side-'), data = path.join(base, 'data'), root = path.join(base, 'lab');
  fs.mkdirSync(data); fs.mkdirSync(root);
  let n = 0, t = 1_700_000_000_000;
  const mintId = () => { n++; return '0192f4a8-' + String(1000 + n).padStart(4, '0') + '-7a52-b8d4-5e0c1f2a9b' + String(n).padStart(2, '0'); };
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  const r = roots.addFolder(root);
  const seen = [];
  const host = sidecarHost.create(Object.assign({ roots, now: () => (t += 1000), mintId, platform: 'darwin', onRecords: p => seen.push(p) }, extra || {}));
  return { base, data, root, roots, rootId: r.rootId, host, seen, done: () => { host.unwatchAll(); fs.rmSync(base, { recursive: true, force: true }); } };
}
const tree = dir => fs.readdirSync(dir, { recursive: true }).sort().map(n => n + ':' + (fs.statSync(path.join(dir, n)).isFile() ? sha(fs.readFileSync(path.join(dir, n))) : 'dir')).join('|');

test('records are canonical: sorted keys, two-space indent, LF, one final newline, the same bytes every time', () => {
  const note = SC.newNote({ id: A, owner: { id: B }, label: 'Result', text: 'Clone 3 is correct.\nSecond line', created: '2026-11-10T09:31:12.404Z' });
  const text = SC.canonical(note);
  assert.ok(text.endsWith('}\n') && !text.endsWith('\n\n') && !text.includes('\r'));
  assert.deepStrictEqual(Object.keys(JSON.parse(text)), Object.keys(JSON.parse(text)).slice().sort());
  assert.strictEqual(text.split('\n')[1], '  "created": "2026-11-10T09:31:12.404Z",');
  assert.strictEqual(SC.canonical(SC.parseStrict(text)), text, 'read and written again: the same bytes');
  assert.strictEqual(SC.canonical({ b: [], a: {}, c: [1, { z: 1, y: 2 }] }), '{\n  "a": {},\n  "b": [],\n  "c": [\n    1,\n    {\n      "y": 2,\n      "z": 1\n    }\n  ]\n}\n');
});

test('hostile JSON is refused: duplicate keys, __proto__, constructor, prototype, deep nesting, trailing text, bad escapes', () => {
  for (const bad of ['{"a":1,"a":2}', '{"__proto__":{"x":1}}', '{"constructor":1}', '{"prototype":1}', '{"a":"\\q"}', '{"a":1} x', '[' .repeat(40) + ']'.repeat(40), '{"a":01}', '{"a"}', '']) assert.throws(() => SC.parseStrict(bad), /valid record/, bad.slice(0, 20));
  assert.deepStrictEqual(SC.parseStrict('{"a":[1,2,{"b":null}],"c":"\\u00e9\\n"}'), { a: [1, 2, { b: null }], c: 'é\n' });
  const dup = SC.readRecord('{"kind":"note","kind":"note"}', 'note');
  assert.ok(dup.problem);
  assert.ok(Object.getPrototypeOf(SC.parseStrict('{"x":{"y":1}}')) === Object.prototype);
});

test('a record is type-checked; a newer schema is read but flagged so it is never rewritten; the wrong folder is refused', () => {
  const good = SC.newNote({ id: A, owner: { id: B }, label: 'L', text: 't', created: '2026-11-10T09:31:12.404Z' });
  assert.deepStrictEqual(SC.validate(good), []);
  assert.ok(SC.validate(Object.assign({}, good, { owner: { id: B, path: 'a.fa', sha256: 'a'.repeat(64) } })).length, 'two kinds of owner at once');
  assert.ok(SC.validate(Object.assign({}, good, { owner: { path: '../x.fa', sha256: 'a'.repeat(64) } })).length, 'a path that leaves the folder');
  assert.ok(SC.validate(Object.assign({}, good, { id: 'nope' })).length);
  assert.deepStrictEqual(SC.validate(Object.assign({}, good, { owner: { path: 'seq/a.fa', sha256: 'a'.repeat(64) } })), []);
  assert.ok(SC.readRecord(SC.canonical(good), 'attachment').problem, 'a note in the attachment folder');
  const newer = SC.readRecord(JSON.stringify({ kind: 'note', schema: 2, id: A, future: true }), 'note');
  assert.strictEqual(newer.newer, true);
  assert.ok(SC.readRecord('x'.repeat(SC.LIMITS.record + 1)).problem, 'over 1 MiB');
  assert.ok(SC.ownerMatches({ id: A.toUpperCase() }, { id: A }));
  assert.ok(!SC.ownerMatches({ id: A }, { id: B }));
  assert.ok(SC.ownerMatches({ path: 'a.fa', sha256: 'h' }, { id: null, sha256: 'h' }), 'a file with no identifier is known by its content');
  assert.ok(!SC.ownerMatches({ path: 'a.fa', sha256: 'h' }, { id: null, sha256: 'other' }), 'edited and moved at once: not followed');
  assert.ok(!SC.ownerMatches({ path: 'a.fa', sha256: 'h' }, { id: A, sha256: 'h' }));
  assert.ok(SC.isRecordName(A + '.json') && !SC.isRecordName('x (conflicted copy).json') && !SC.isRecordName(A + '.JSON'));
});

test('nothing is made by looking: no folder before something is attached, and a file outside every folder has no sidecar', () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const before = tree(t.root);
    const loc = t.host.locate(path.join(t.root, 'a.gb'));
    assert.strictEqual(loc.exists, false);
    assert.deepStrictEqual(t.host.list(loc.dir).records, []);
    assert.deepStrictEqual(t.host.forOwner(loc.dir, { id: A }).items, []);
    assert.strictEqual(t.host.touchAnchor(loc.dir, { id: A }, { lastRelPath: 'a.gb', lastSha256: sha('x') }), null);
    assert.strictEqual(tree(t.root), before);
    assert.ok(!fs.existsSync(path.join(t.root, '.clonebio')));
    const outside = path.join(t.base, 'elsewhere.gb'); fs.writeFileSync(outside, gb('o', 'ACGT'));
    assert.strictEqual(t.host.locate(outside), null);
  } finally { t.done(); }
});

test('the first attachment or note makes the folder with its README, info file, git ignore list and record folders; the file is hidden on Windows', () => {
  const hidden = [];
  const t = setup({ platform: 'win32', hide: d => hidden.push(d) });
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    const dir = path.join(t.root, '.clonebio');
    assert.deepStrictEqual(hidden, [path.join(fs.realpathSync.native(t.root), '.clonebio')], 'the hidden attribute is asked for when the folder is made');
    assert.deepStrictEqual(fs.readdirSync(dir).sort(), ['.gitignore', 'README.txt', 'objects', 'records', 'sidecar.json', 'tmp']);
    assert.deepStrictEqual(fs.readdirSync(path.join(dir, 'records')).sort(), ['anchor', 'attachment', 'history', 'note', 'run', 'version']);
    assert.strictEqual(fs.readFileSync(path.join(dir, '.gitignore'), 'utf8'), 'cache/\ntmp/\n');
    assert.match(fs.readFileSync(path.join(dir, 'README.txt'), 'utf8'), /What is safe to delete/);
    const info = SC.parseStrict(fs.readFileSync(path.join(dir, 'sidecar.json'), 'utf8'));
    assert.deepStrictEqual([info.kind, info.schema, info.minReaderSchema], ['sidecar', 1, 1]);
    assert.ok(/^[0-9a-f-]{36}$/.test(info.sidecarId));
    assert.strictEqual(t.host.ensure(loc).exists, true, 'a second call leaves it as it is');
    assert.strictEqual(hidden.length, 1);
  } finally { t.done(); }
});

// The part that must hold on every system: it refuses, and it leaves nothing behind. An ordinary file stands where the
// folder has to go, which no system can make a folder out of. (chmod cannot do this: it does nothing to a folder on
// Windows, so there the folder was simply made and nothing was thrown.)
test('a folder that cannot be made refuses cleanly and leaves nothing behind', () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const inTheWay = path.join(t.root, '.clonebio');
    fs.writeFileSync(inTheWay, 'a file, so no folder of that name can be made here');
    assert.throws(() => t.host.ensure(t.host.locate(path.join(t.root, 'a.gb'))), e => e.reason === 'failed');
    assert.ok(fs.statSync(inTheWay).isFile(), 'what stood in the way is untouched');
  } finally { t.done(); }
});

// Which refusal it is, when the folder itself is read-only, can only be set up where chmod means something.
test('a read-only folder is refused as read-only', {
  skip: process.platform === 'win32' ? 'chmod does not make a folder read-only on Windows'
    : process.getuid && process.getuid() === 0 ? 'running as the superuser' : false,
}, () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    fs.chmodSync(t.root, 0o555);
    assert.throws(() => t.host.ensure(t.host.locate(path.join(t.root, 'a.gb'))), e => e.reason === 'readonly');
    fs.chmodSync(t.root, 0o755);
    assert.ok(!fs.existsSync(path.join(t.root, '.clonebio')));
  } finally { fs.chmodSync(t.root, 0o755); t.done(); }
});

test('notes and attachments: stored by content hash once, found again by the sequence, verified when read', async () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    const gel = path.join(t.base, 'gel-2026-11-09.tif'); fs.writeFileSync(gel, Buffer.from('II*\0 pretend gel photo ' + 'x'.repeat(5000)));
    const { owner } = t.host.ownerFor(loc, path.join(t.root, 'a.gb'), A, 'ignored');
    assert.deepStrictEqual(owner, { id: A });
    const a1 = await t.host.addAttachment(loc.dir, owner, gel, 'Colony PCR gel');
    const a2 = await t.host.addAttachment(loc.dir, owner, gel, 'Same photo again');
    const n1 = t.host.addNote(loc.dir, owner, '', 'Clone 3 is correct.\nSequenced both ends.');
    assert.strictEqual(a1.sha256, a2.sha256);
    assert.strictEqual(fs.readdirSync(path.join(loc.dir, 'objects', a1.sha256.slice(0, 2))).length, 1, 'the same bytes are stored once');
    assert.strictEqual(fs.readdirSync(path.join(loc.dir, 'records', 'attachment')).length, 2);
    assert.deepStrictEqual([a1.fileName, a1.mime, a1.size], ['gel-2026-11-09.tif', 'image/tiff', fs.statSync(gel).size]);
    assert.strictEqual(n1.label, 'Clone 3 is correct.');
    assert.deepStrictEqual(fs.readdirSync(path.join(loc.dir, 'tmp')), [], 'nothing left in the work folder');
    const mine = t.host.forOwner(loc.dir, { id: A });
    assert.strictEqual(mine.items.length, 3);
    assert.strictEqual(t.host.forOwner(loc.dir, { id: B }).items.length, 0, 'another sequence sees none of it');
    const got = t.host.readAttachment(loc.dir, a1.id);
    assert.strictEqual(sha(got.bytes), a1.sha256);
    // a flipped byte is caught: reported, and the bytes are never used
    const obj = path.join(loc.dir, 'objects', a1.sha256.slice(0, 2), a1.sha256);
    const bytes = fs.readFileSync(obj); bytes[10] ^= 0xff; fs.writeFileSync(obj, bytes);
    assert.throws(() => t.host.readAttachment(loc.dir, a1.id), /does not match its hash/);
    const rep = t.host.report(loc, () => true);
    assert.ok(rep.problems.some(p => /do not match their hash/.test(p.text)));
    // a record written again is the same bytes, so nothing is touched
    const f = path.join(loc.dir, 'records', 'note', n1.id + '.json');
    const m0 = fs.statSync(f).mtimeMs, h0 = sha(fs.readFileSync(f));
    await sleep(15);
    t.host.putRecord(loc.dir, SC.parseStrict(fs.readFileSync(f, 'utf8')));
    assert.deepStrictEqual([fs.statSync(f).mtimeMs, sha(fs.readFileSync(f))], [m0, h0]);
    assert.throws(() => t.host.addNote(loc.dir, owner, '', '   '), /needs some text/);
    await assert.rejects(t.host.addAttachment(loc.dir, owner, path.join(t.base, 'missing.tif'), ''));
    assert.deepStrictEqual(fs.readdirSync(path.join(loc.dir, 'tmp')), []);
  } finally { t.done(); }
});

test('a file with no identifier (FASTA) is known by its content: attachments follow it when it moves unedited, not when it is edited', async () => {
  const t = setup();
  try {
    const fa = path.join(t.root, 'plain.fa'); fs.writeFileSync(fa, '>seq\nACGTACGTAC\n');
    const loc = t.host.ensure(t.host.locate(fa));
    const h = sha(fs.readFileSync(fa));
    const o = t.host.ownerFor(loc, fa, null, h);
    assert.deepStrictEqual(o.owner, { path: 'plain.fa', sha256: h });
    t.host.addNote(loc.dir, o.owner, 'N', 'a note on a plain file');
    fs.mkdirSync(path.join(t.root, 'sub')); fs.renameSync(fa, path.join(t.root, 'sub', 'moved.fa'));
    assert.strictEqual(t.host.forOwner(loc.dir, t.host.ownerFor(loc, path.join(t.root, 'sub', 'moved.fa'), null, h).who).items.length, 1, 'moved, not edited: found');
    fs.writeFileSync(path.join(t.root, 'sub', 'moved.fa'), '>seq\nACGTACGTACGG\n');
    assert.strictEqual(t.host.forOwner(loc.dir, { id: null, sha256: sha(fs.readFileSync(path.join(t.root, 'sub', 'moved.fa'))) }).items.length, 0, 'edited and moved: not followed');
    assert.strictEqual(t.host.locate(path.join(t.root, 'sub', 'moved.fa')).dir, loc.dir, 'a file in a sub-folder uses the folder at the top');
  } finally { t.done(); }
});

test('strays, hostile records and records of a newer version are listed and kept, never read, never deleted; a newer folder is never written', () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    const notes = path.join(loc.dir, 'records', 'note');
    const owner = { id: A };
    const good = t.host.addNote(loc.dir, owner, 'ok', 'fine');
    fs.writeFileSync(path.join(notes, 'x (conflicted copy).json'), SC.canonical(good));
    fs.writeFileSync(path.join(notes, '0192f4a8-9999-7a52-b8d4-5e0c1f2a9b99.json'), '{"kind":"note","kind":"note"}');
    fs.writeFileSync(path.join(notes, '0192f4a8-9998-7a52-b8d4-5e0c1f2a9b98.json'), '{"__proto__":{"polluted":true}}');
    fs.writeFileSync(path.join(notes, '0192f4a8-9997-7a52-b8d4-5e0c1f2a9b97.json'), JSON.stringify({ kind: 'note', schema: 7, id: '0192f4a8-9997-7a52-b8d4-5e0c1f2a9b97', future: 'x' }));
    fs.writeFileSync(path.join(notes, '0192f4a8-9996-7a52-b8d4-5e0c1f2a9b96.json'), SC.canonical(good));      // a name that is not the record's identifier
    const before = tree(loc.dir);
    const l = t.host.list(loc.dir);
    assert.deepStrictEqual(l.strays, ['note/x (conflicted copy).json']);
    assert.strictEqual(l.records.filter(x => !x.record.newer).length, 1, 'only the good one is a record');
    assert.strictEqual(({}).polluted, undefined);
    assert.ok(l.problems.some(p => /twice/.test(p.text)) && l.problems.some(p => /not allowed/.test(p.text)) && l.problems.some(p => /newer CloneBio/.test(p.text)) && l.problems.some(p => /name is not its identifier/.test(p.text)));
    assert.deepStrictEqual(t.host.forOwner(loc.dir, { id: A }).items.map(x => x.id), [good.id]);
    assert.strictEqual(tree(loc.dir), before, 'listing changed nothing');
    // a folder made by a newer version is read, not written
    fs.writeFileSync(path.join(loc.dir, 'sidecar.json'), JSON.stringify({ kind: 'sidecar', schema: 5, sidecarId: 'x' }));
    assert.throws(() => t.host.addNote(loc.dir, owner, '', 'more'), e => e.reason === 'newer');
    assert.strictEqual(tree(loc.dir).includes('more'), false);
  } finally { t.done(); }
});

test('the place marker exists only for a sequence that has records, and is rewritten only when it changed', async () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    const facts = { lastRelPath: 'a.gb', lastSha256: sha('one'), label: 'a' };
    assert.strictEqual(t.host.touchAnchor(loc.dir, { id: A }, facts), null, 'no records yet, no marker');
    assert.deepStrictEqual(fs.readdirSync(path.join(loc.dir, 'records', 'anchor')), []);
    t.host.addNote(loc.dir, { id: A }, '', 'x');
    const first = t.host.touchAnchor(loc.dir, { id: A }, facts);
    assert.strictEqual(first.id, A);
    const f = path.join(loc.dir, 'records', 'anchor', A + '.json'), m0 = fs.statSync(f).mtimeMs;
    await sleep(15);
    t.host.touchAnchor(loc.dir, { id: A }, facts);
    assert.strictEqual(fs.statSync(f).mtimeMs, m0, 'nothing changed: the file is left alone');
    t.host.touchAnchor(loc.dir, { id: A }, { lastRelPath: 'moved/a.gb', lastSha256: sha('two') });
    const a = t.host.anchorOf(loc.dir, A);
    assert.deepStrictEqual([a.lastRelPath, a.firstSeen], ['moved/a.gb', first.firstSeen], 'the first sighting is kept');
  } finally { t.done(); }
});

test('a copy that is given its own identifier can take copies of the original\'s notes and attachments', async () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    t.host.addNote(loc.dir, { id: A }, '', 'note on the original');
    const f = path.join(t.base, 'p.png'); fs.writeFileSync(f, 'png bytes');
    await t.host.addAttachment(loc.dir, { id: A }, f, '');
    assert.strictEqual(t.host.hasRecords(loc.dir, A), true);
    assert.strictEqual(t.host.hasRecords(loc.dir, B), false);
    assert.strictEqual(t.host.copyRecords(loc.dir, A, B), 2);
    assert.strictEqual(t.host.forOwner(loc.dir, { id: B }).items.length, 2);
    assert.strictEqual(t.host.forOwner(loc.dir, { id: A }).items.length, 2, 'the original keeps its own');
    assert.strictEqual(fs.readdirSync(path.join(loc.dir, 'objects', sha(Buffer.from('png bytes')).slice(0, 2))).length, 1, 'the bytes are still stored once');
  } finally { t.done(); }
});

test('the report counts what is inside, lists items whose sequence is gone, and removing them is a separate step that goes to the trash', async () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    t.host.addNote(loc.dir, { id: A }, 'kept', 'alive');
    const gone = t.host.addNote(loc.dir, { id: B }, 'lonely', 'its sequence was deleted');
    fs.writeFileSync(path.join(loc.dir, 'records', 'note', 'stray.json'), '{}');
    const rep = t.host.report(loc, owner => owner.id === A);
    assert.deepStrictEqual(rep.counts, { attachment: 0, note: 2, run: 0, anchor: 0, version: 0, history: 0 });
    assert.deepStrictEqual(rep.orphans.map(o => o.file), ['note/' + gone.id + '.json']);
    assert.ok(rep.lines.some(l => /^2 notes/.test(l)) && rep.lines.some(l => /1 item whose sequence is gone/.test(l)) && rep.lines.some(l => /1 file that is not a record/.test(l)));
    const trashed = [];
    const n = await t.host.removeOrphans(loc.dir, rep.orphans, async f => { trashed.push(f); fs.unlinkSync(f); });
    assert.strictEqual(n, 1);
    assert.deepStrictEqual(trashed, [path.join(loc.dir, 'records', 'note', gone.id + '.json')]);
    assert.ok(fs.existsSync(path.join(loc.dir, 'records', 'note', 'stray.json')), 'a stray is never removed');
    assert.strictEqual(await t.host.removeOrphans(loc.dir, [{ file: '../../../etc/passwd' }, { file: 'note/stray.json' }], async () => { throw new Error('no'); }), 0, 'only record names can be removed');
  } finally { t.done(); }
});

test('the sidecar is safe to delete: sequences are untouched, nothing breaks, and it is made again when needed', async () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'a.gb'); fs.writeFileSync(f, gb('a', 'ACGT', A));
    const h = sha(fs.readFileSync(f));
    let loc = t.host.ensure(t.host.locate(f));
    t.host.addNote(loc.dir, { id: A }, '', 'x');
    fs.rmSync(loc.dir, { recursive: true, force: true });
    assert.strictEqual(sha(fs.readFileSync(f)), h, 'the sequence file is unaffected');
    loc = t.host.locate(f);
    assert.strictEqual(loc.exists, false);
    assert.deepStrictEqual(t.host.forOwner(loc.dir, { id: A }).items, [], 'nothing to list, nothing fails');
    loc = t.host.ensure(loc);
    assert.deepStrictEqual(fs.readdirSync(loc.dir).sort(), ['.gitignore', 'README.txt', 'objects', 'records', 'sidecar.json', 'tmp'], 'made again');
    // the folder service keeps working with and without it, and the cache lives inside it once it exists
    let n = 0;
    const svc = folders.create({ roots: t.roots, userData: () => t.data, deviceId: () => 'abcd1234ffff', emit() {}, saveEvery: 0, isNetwork: async () => false });
    await svc.listDir(t.rootId, '', null); await svc.indexReady(t.rootId); svc.flush(); svc.closeAll();
    assert.ok(fs.existsSync(path.join(loc.dir, 'cache')), 'the index cache is kept inside the sidecar when it is there');
    fs.rmSync(loc.dir, { recursive: true, force: true });
    const again = folders.create({ roots: t.roots, userData: () => t.data, deviceId: () => 'abcd1234ffff', emit() {}, saveEvery: 0, isNetwork: async () => false });
    const r = await again.listDir(t.rootId, '', null); await again.indexReady(t.rootId); again.closeAll();
    assert.deepStrictEqual(r.entries.map(e => e.name), ['a.gb']);
    assert.ok(!fs.existsSync(path.join(t.root, '.clonebio')), 'viewing did not bring it back');
  } finally { t.done(); }
});

test('the sidecar never appears in a listing or in the file list events, even if the dot rule were removed; its records have their own watcher', async () => {
  assert.strictEqual(rules.isAppName('.clonebio'), true);
  assert.strictEqual(rules.listable('.clonebio', true), false);
  assert.strictEqual(rules.listable('.~clonebio-ab12cd34.tmp', false), false);
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a', 'ACGT', A));
    const events = [];
    const svc = folders.create({ roots: t.roots, userData: () => t.data, deviceId: () => 'abcd1234ffff', emit: (ch, p) => events.push([ch, p]), debounce: 40, maxWait: 300, saveEvery: 0, isNetwork: async () => false });
    const loc = t.host.ensure(t.host.locate(path.join(t.root, 'a.gb')));
    fs.mkdirSync(path.join(loc.dir, 'sub')); fs.writeFileSync(path.join(loc.dir, 'sub', 'inside.gb'), gb('in', 'ACGT', B));
    const r = await svc.listDir(t.rootId, '', null); await svc.indexReady(t.rootId);
    assert.deepStrictEqual(r.entries.map(e => e.name), ['a.gb']);
    assert.deepStrictEqual(svc.entriesWithId(B), [], 'a sequence file inside the sidecar is not indexed');
    assert.strictEqual(t.host.watch(t.root, p => t.seen.push(p)), true);
    // the system can report the set-up writes late; only what happens from here on is under test
    await sleep(800); events.length = 0;
    t.host.addNote(loc.dir, { id: A }, '', 'from another machine');
    await waitUntil(() => t.seen.length > 0, 6000);
    await sleep(500);
    assert.deepStrictEqual(events.filter(e => e[0] === 'folder:changed'), [], 'the file list heard nothing about the records');
    svc.closeAll();
  } finally { t.done(); }
});
