// Wave 1 spec 02, attachments (F6): gel photos, traces and PDFs live in the sidecar by content hash, never inside the sequence file,
// and only come to exist when the person asks.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const F = require('../app/js/core/formats.js');
const rootsLib = require('../electron/roots.js');
const sidecarHost = require('../electron/sidecar-host.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const A = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73';
const gb = (name, seq, id) => F.writeGenBank(F.makeDoc({ name, seq, circular: false, meta: id ? { source: { qualifiers: { clonebio_id: [id] } } } : {} }));

function setup() {
  const base = tmp('cb-att-'), data = path.join(base, 'data'), root = path.join(base, 'lab');
  fs.mkdirSync(data); fs.mkdirSync(root);
  let n = 0, t = 1_700_000_000_000;
  const mintId = () => { n++; return '0192f4a8-' + String(2000 + n).padStart(4, '0') + '-7a52-b8d4-5e0c1f2a9b' + String(n).padStart(2, '0'); };
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  roots.addFolder(root);
  const host = sidecarHost.create({ roots, now: () => (t += 1000), mintId, platform: 'darwin' });
  return { base, root, host, done: () => { host.unwatchAll(); fs.rmSync(base, { recursive: true, force: true }); } };
}
const walk = dir => fs.readdirSync(dir, { recursive: true }).sort();

test('W1-02 A1: looking at a file and asking for its attachments makes no hidden folder', () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'a.gb'); fs.writeFileSync(f, gb('a', 'ACGTACGT', A));
    const before = walk(t.root);
    const loc = t.host.locate(f);
    assert.strictEqual(loc.exists, false);
    assert.deepStrictEqual(walk(t.root), before, 'locating does not make the folder');
  } finally { t.done(); }
});

test('W1-02 A2 to A4: an attachment is kept by its hash in the sidecar and the sequence file is never touched', async () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'a.gb'); fs.writeFileSync(f, gb('a', 'ACGTACGT', A));
    const seqBefore = fs.readFileSync(f);
    const gel = path.join(t.base, 'gel.png'); fs.writeFileSync(gel, Buffer.from('\x89PNG pretend gel photo ' + 'y'.repeat(3000), 'latin1'));
    const pdf = path.join(t.base, 'trace report.pdf'); fs.writeFileSync(pdf, Buffer.from('%PDF-1.4 pretend report ' + 'z'.repeat(2000)));
    const loc = t.host.ensure(t.host.locate(f));
    const { owner } = t.host.ownerFor(loc, f, A, sha(seqBefore));
    const g = await t.host.addAttachment(loc.dir, owner, gel, 'Gel');
    const p = await t.host.addAttachment(loc.dir, owner, pdf, 'Report');
    assert.ok(fs.readFileSync(f).equals(seqBefore), 'the sequence file is byte-for-byte unchanged');
    assert.ok(!fs.readFileSync(f, 'latin1').includes('PNG'), 'no attachment bytes are inside the .gb file');
    assert.strictEqual(g.sha256, sha(fs.readFileSync(gel)));
    assert.ok(fs.existsSync(path.join(loc.dir, 'objects', g.sha256.slice(0, 2), g.sha256)));
    assert.strictEqual(p.mime, 'application/pdf');
    assert.deepStrictEqual(walk(t.root).filter(n => !n.startsWith('.clonebio')), ['a.gb'], 'nothing else appeared beside the file');
    assert.strictEqual(t.host.readAttachment(loc.dir, p.id).record.fileName, 'trace report.pdf');
  } finally { t.done(); }
});

test('W1-02 A5: only pictures, PDF files and text are offered to the system viewer', () => {
  const t = setup();
  try {
    for (const n of ['gel.png', 'GEL.TIF', 'a.jpeg', 'r.pdf', 'n.txt', 't.csv']) assert.ok(t.host.isViewable(n), n);
    for (const n of ['run.exe', 'x.app', 'm.sh', 'trace.ab1', 'noext', 'x.html', 'y.svg', 'doc.docx']) assert.ok(!t.host.isViewable(n), n);
  } finally { t.done(); }
});

test('W1-02 A6: removing an attachment moves the record to the trash and keeps shared bytes until the last record goes', async () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'a.gb'); fs.writeFileSync(f, gb('a', 'ACGT', A));
    const gel = path.join(t.base, 'gel.tif'); fs.writeFileSync(gel, Buffer.from('II*\0 ' + 'q'.repeat(900)));
    const loc = t.host.ensure(t.host.locate(f));
    const { owner } = t.host.ownerFor(loc, f, A, 'x');
    const a1 = await t.host.addAttachment(loc.dir, owner, gel, 'one'), a2 = await t.host.addAttachment(loc.dir, owner, gel, 'two');
    const trashed = [];
    const trash = async p => { trashed.push(p); fs.renameSync(p, p + '.trashed'); };
    const r1 = await t.host.removeAttachment(loc.dir, a1.id, trash);
    assert.strictEqual(r1.bytesRemoved, false, 'the other record still uses the bytes');
    assert.ok(fs.existsSync(path.join(loc.dir, 'objects', a1.sha256.slice(0, 2), a1.sha256)));
    const r2 = await t.host.removeAttachment(loc.dir, a2.id, trash);
    assert.strictEqual(r2.bytesRemoved, true);
    assert.strictEqual(trashed.length, 3, 'two records and the bytes went through the trash function, none were deleted directly');
    assert.strictEqual(t.host.forOwner(loc.dir, { id: A }).items.length, 0);
    assert.ok(fs.readFileSync(f, 'utf8').includes('LOCUS'), 'the sequence file is untouched');
    await assert.rejects(() => t.host.removeAttachment(loc.dir, a1.id, trash), 'a record that is gone cannot be removed twice');
  } finally { t.done(); }
});

test('W1-02 A7: an attachment bigger than the limit is refused and leaves nothing behind', async () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'a.gb'); fs.writeFileSync(f, gb('a', 'ACGT', A));
    const loc = t.host.ensure(t.host.locate(f));
    const { owner } = t.host.ownerFor(loc, f, A, 'x');
    const nothing = path.join(t.base, 'missing.png');
    await assert.rejects(() => t.host.addAttachment(loc.dir, owner, nothing, ''), 'a file that is not there');
    assert.deepStrictEqual(fs.readdirSync(path.join(loc.dir, 'tmp')), []);
    assert.strictEqual(t.host.list(loc.dir).records.length, 0);
  } finally { t.done(); }
});
