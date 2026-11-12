// Wave 1 spec 01 (F5): automatic snapshots before destructive edits, named versions in the sidecar, and their rules.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const V = require('../app/js/store/versions.js');
const SC = require('../app/js/store/sidecar.js');
const edit = require('../app/js/core/edit.js');
const F = require('../app/js/core/formats.js');
const rootsLib = require('../electron/roots.js');
const sidecarHost = require('../electron/sidecar-host.js');
const versionsHost = require('../electron/versions-host.js');

const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const feat = (name, from, to) => ({ type: 'misc_feature', name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: { label: [name] } });
const make = (seq, features, extra) => F.makeDoc(Object.assign({ name: 't', seq, circular: false, features }, extra));
const SEQ = 'ATGCGTACGTTAGCCGATCGATTACGGATCCGATTACAGGCTTAAGCTAGCATCGATCGGGATCCATATGCCGTAGCTAGGCTAATGCCGTA';
const ID = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73';

test('R-30 small edits and additions are not destructive; a long deletion, a replacement, or a lost feature or primer is', () => {
  const d = make(SEQ, [feat('f', 10, 20), feat('g', 60, 70)], { primers: [{ name: 'fw', seq: 'ACGT', binding: [{ from: 0, to: 4, strand: 1 }] }] });
  assert.strictEqual(V.isDestructive(d, edit.insert(d, 5, 'A'.repeat(500))).destructive, false, 'adding is never destructive');
  assert.strictEqual(V.isDestructive(d, edit.remove(d, 0, 3)).destructive, false, 'a few bases');
  const big = V.isDestructive(d, edit.remove(d, 20, 80));
  assert.strictEqual(big.destructive, true);
  assert.ok(big.reasons.some(r => /removes 60 bases/.test(r)));
  assert.ok(V.isDestructive(d, edit.replaceRange(d, 20, 80, 'ACGT')).reasons.some(r => /^replaces \d+ bases$/.test(r)));
  assert.deepStrictEqual(V.isDestructive(d, Object.assign({}, d, { features: [d.features[0]] })).reasons, ['removes a feature']);
  assert.deepStrictEqual(V.isDestructive(d, Object.assign({}, d, { primers: [] })).reasons, ['removes a primer']);
  const small = make('ACGTTGCAAC'.repeat(4), []);
  assert.strictEqual(V.isDestructive(small, edit.remove(small, 0, 12)).destructive, true, 'a third of a short sequence is a lot');
  assert.strictEqual(V.isDestructive(small, edit.remove(small, 0, 6)).destructive, false, 'a few bases of a short sequence are not');
});

test('R-31 snapshot names sort by time, carry the content hash, and are safe on every system', () => {
  const h = sha('x');
  const a = V.snapshotId('2026-11-12T09:32:00.123Z', h), b = V.snapshotId('2026-11-12T09:32:00.124Z', h);
  assert.ok(a < b);
  assert.match(a, /^20261112T093200123Z-[0-9a-f]{12}$/);
  assert.deepStrictEqual(V.parseSnapshotId(a), { iso: '2026-11-12T09:32:00.123Z', sha12: h.slice(0, 12) });
  assert.strictEqual(V.parseSnapshotId('../x'), null);
  assert.throws(() => V.snapshotId('not a time', h));
});

test('R-32 thinning keeps the newest few, drops what is old or beyond the count, and never touches names it does not know', () => {
  const now = Date.parse('2026-11-12T00:00:00Z'), day = 86400000;
  const ids = [];
  for (let i = 0; i < 12; i++) ids.push({ id: V.snapshotId(new Date(now - i * 5 * day).toISOString(), sha('a' + i)) });
  ids.push({ id: 'notes.txt' });
  const gone = V.planPrune(ids, now, { keepNewest: 3, days: 30, max: 40 });
  assert.ok(gone.length > 0 && !gone.includes('notes.txt'));
  for (const g of gone) assert.ok(now - Date.parse(V.parseSnapshotId(g).iso) > 30 * day);
  for (const e of ids.slice(0, 3)) assert.ok(!gone.includes(e.id), 'the newest are never removed');
  const many = [];
  for (let i = 0; i < 10; i++) many.push({ id: V.snapshotId(new Date(now - i * 1000).toISOString(), sha('b' + i)) });
  assert.strictEqual(V.planPrune(many, now, { keepNewest: 2, max: 6, days: 30 }).length, 4);
});

test('R-33 automatic snapshots are kept in app data, never beside the person\'s file; the same text is kept once', () => {
  const data = tmp('cb-ver-'), folder = tmp('cb-seqs-');
  try {
    let t = Date.parse('2026-11-12T09:00:00Z');
    const host = versionsHost.create({ userData: () => data, now: () => (t += 1000), platform: 'darwin' });
    const file = path.join(folder, 'pUC.gb');
    fs.writeFileSync(file, 'x');
    const before = fs.readdirSync(folder).sort();
    const text = F.writeGenBank(make(SEQ, [feat('f', 10, 20)]));
    const a = host.snapshot({ path: file, text, reason: 'removes 60 bases', label: 'Deleted 60 bp', length: SEQ.length, features: 1 });
    assert.strictEqual(a.kept, true);
    assert.strictEqual(host.snapshot({ path: file, text, reason: 'again' }).kept, false, 'the same text is not stored twice');
    assert.deepStrictEqual(fs.readdirSync(folder).sort(), before, 'nothing was created beside the file');
    assert.ok(!fs.existsSync(path.join(folder, '.clonebio')));
    assert.ok(fs.existsSync(path.join(data, 'versions')));
    const list = host.list({ path: file });
    assert.strictEqual(list.length, 1);
    assert.deepStrictEqual([list[0].reason, list[0].label, list[0].length, list[0].features], ['removes 60 bases', 'Deleted 60 bp', SEQ.length, 1]);
    assert.strictEqual(host.read({ path: file, id: a.id }).text, text);
    // a different text is a second snapshot
    assert.strictEqual(host.snapshot({ path: file, text: text + '\n', reason: 'r2' }).kept, true);
    assert.strictEqual(host.list({ path: file }).length, 2);
  } finally { fs.rmSync(data, { recursive: true, force: true }); fs.rmSync(folder, { recursive: true, force: true }); }
});

test('R-34 a snapshot that no longer matches its hash is refused, a bad id or key is refused, and an unsaved sequence has a place of its own', () => {
  const data = tmp('cb-ver-');
  try {
    let t = Date.parse('2026-11-12T09:00:00Z');
    const host = versionsHost.create({ userData: () => data, now: () => (t += 1000), platform: 'darwin' });
    const r = host.snapshot({ tabKey: 'sabc123-4', text: 'LOCUS x' });
    assert.strictEqual(host.list({ tabKey: 'sabc123-4' }).length, 1);
    assert.deepStrictEqual(host.list({ tabKey: 'other-tab-1' }), []);
    const f = path.join(data, 'versions', 'tab-sabc123-4', r.id + '.gb');
    fs.writeFileSync(f, 'LOCUS tampered');
    assert.throws(() => host.read({ tabKey: 'sabc123-4', id: r.id }), /hash/);
    assert.throws(() => host.read({ tabKey: 'sabc123-4', id: '../../etc/passwd' }), /not available/);
    assert.throws(() => host.snapshot({ tabKey: '../up', text: 'x' }), /nowhere/);
    assert.throws(() => host.snapshot({ path: '', text: 'x' }), /nowhere/);
  } finally { fs.rmSync(data, { recursive: true, force: true }); }
});

test('R-35 thinning runs as snapshots are written: past the limit only the newest few and the recent ones stay', () => {
  const data = tmp('cb-ver-');
  try {
    let t = Date.parse('2026-11-12T09:00:00Z');
    const host = versionsHost.create({ userData: () => data, now: () => (t += 1000), platform: 'darwin' });
    for (let i = 0; i < V.DEFAULTS.max + 6; i++) host.snapshot({ tabKey: 'sabc123-9', text: 'LOCUS ' + i });
    assert.strictEqual(host.list({ tabKey: 'sabc123-9' }).length, V.DEFAULTS.max);
  } finally { fs.rmSync(data, { recursive: true, force: true }); }
});

function sidecarFixture() {
  const base = tmp('cb-named-'), data = path.join(base, 'data'), root = path.join(base, 'seqs');
  fs.mkdirSync(data); fs.mkdirSync(root);
  let n = 0, t = 1_700_000_000_000;
  const mintId = () => { n++; return '0192f4a8-' + String(1000 + n).padStart(4, '0') + '-7a52-b8d4-5e0c1f2a9b' + String(n).padStart(2, '0'); };
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  roots.addFolder(root);
  const host = sidecarHost.create({ roots, now: () => (t += 1000), mintId, platform: 'darwin', onRecords: () => {} });
  return { base, root, host, done: () => { host.unwatchAll(); fs.rmSync(base, { recursive: true, force: true }); } };
}

test('R-36 a named version is made only on request, is a small record plus the text stored by hash, and reads back whole', () => {
  const fx = sidecarFixture();
  try {
    const file = path.join(fx.root, 'a.gb');
    fs.writeFileSync(file, 'x');
    assert.ok(!fs.existsSync(path.join(fx.root, '.clonebio')), 'nothing exists before a request');
    const loc = fx.host.locate(file);
    fx.host.ensure(loc);
    const text = F.writeGenBank(make(SEQ, [feat('f', 10, 20)]));
    const rec = fx.host.addVersion(loc.dir, { id: ID }, { name: 'Before cloning', note: 'clean copy', text, length: SEQ.length, features: 1 });
    assert.strictEqual(rec.kind, 'version');
    assert.deepStrictEqual(SC.validate(rec), []);
    assert.strictEqual(rec.sha256, sha(Buffer.from(text)));
    assert.ok(fs.existsSync(path.join(loc.dir, SC.objectRel(rec.sha256))));
    const back = fx.host.readVersion(loc.dir, rec.id);
    assert.strictEqual(back.text, text);
    assert.strictEqual(back.record.name, 'Before cloning');
    // the same text under a second name is stored once
    fx.host.addVersion(loc.dir, { id: ID }, { name: 'Same again', text, length: 0, features: 0 });
    assert.strictEqual(fx.host.list(loc.dir).objects.count, 1);
    // it belongs to its sequence, by identifier
    const mine = fx.host.forOwner(loc.dir, { id: ID }).items.filter(x => x.kind === 'version');
    assert.deepStrictEqual(mine.map(x => x.name).sort(), ['Before cloning', 'Same again']);
    assert.strictEqual(fx.host.forOwner(loc.dir, { id: '0192f4a8-9999-7a52-b8d4-5e0c1f2a9b99' }).items.length, 0);
    // the report counts it and finds nothing wrong
    const rep = fx.host.report(loc, () => true);
    assert.ok(rep.lines.some(l => /2 named versions/.test(l)));
    assert.deepStrictEqual(rep.problems, []);
  } finally { fx.done(); }
});

test('R-37 a stored version that was changed on disk is refused; a missing one is reported', () => {
  const fx = sidecarFixture();
  try {
    const file = path.join(fx.root, 'a.gb');
    fs.writeFileSync(file, 'x');
    const loc = fx.host.locate(file);
    fx.host.ensure(loc);
    const rec = fx.host.addVersion(loc.dir, { id: ID }, { name: 'v', text: 'LOCUS a', length: 1, features: 0 });
    const obj = path.join(loc.dir, SC.objectRel(rec.sha256));
    fs.writeFileSync(obj, 'LOCUS changed');
    assert.throws(() => fx.host.readVersion(loc.dir, rec.id), /hash/);
    fs.unlinkSync(obj);
    assert.strictEqual(fx.host.list(loc.dir).missingObjects.length, 1);
    assert.throws(() => fx.host.addVersion(loc.dir, { id: ID }, { name: '  ', text: 'x' }), /needs a name/);
    assert.throws(() => fx.host.addVersion(loc.dir, { id: ID }, { name: 'ok', text: '' }), /nothing to keep/);
  } finally { fx.done(); }
});

test('R-40 the page loads the log and the comparison before the editing code and the views that use them', () => {
  const html = fs.readFileSync(path.join(__dirname, '..', 'app', 'index.html'), 'utf8');
  const at = n => html.indexOf('js/' + n + '"');
  for (const n of ['core/oplog.js', 'core/docdiff.js', 'store/versions.js']) assert.ok(at(n) > 0, n + ' is loaded');
  assert.ok(at('core/oplog.js') < at('core/edit.js'));
  assert.ok(at('store/versions.js') < at('views/workbench.js'));
  assert.ok(at('core/docdiff.js') < at('views/workbench.js'));
});

test('R-38 a version record from a hostile folder is checked like any other record', () => {
  const good = SC.newVersion({ id: ID, owner: { id: ID }, name: 'v', format: 'genbank', size: 3, sha256: sha('abc'), length: 1, features: 0, created: '2026-11-12T00:00:00.000Z' });
  assert.deepStrictEqual(SC.validate(good), []);
  assert.ok(SC.validate(Object.assign({}, good, { name: '' })).length);
  assert.ok(SC.validate(Object.assign({}, good, { sha256: 'zz' })).length);
  assert.ok(SC.validate(Object.assign({}, good, { owner: { id: ID, path: 'a.gb', sha256: sha('x') } })).length);
  const text = SC.canonical(good);
  assert.strictEqual(SC.readRecord(text, 'version').record.name, 'v');
  assert.ok(SC.readRecord(text, 'note').problem, 'a version in the notes folder is refused');
  assert.ok(SC.readRecord(text.replace('"schema": 1', '"schema": 9'), 'version').newer);
});
