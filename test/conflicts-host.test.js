// Wave 1 spec 02, L2: finding the extra copies a sync tool leaves, comparing them, and carrying out the person's choice safely.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const F = require('../app/js/core/formats.js');
const savefile = require('../electron/savefile.js');
const conflicts = require('../electron/conflicts-host.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const gb = (name, seq, extra) => F.writeGenBank(F.makeDoc(Object.assign({ name, seq, circular: true }, extra || {})));

function setup(allows) {
  const dir = tmp('cb-conf-'), trashDir = path.join(dir, '.trash'), backups = path.join(dir, 'backups');
  fs.mkdirSync(trashDir); fs.mkdirSync(path.join(dir, 'lab'));
  const lab = path.join(dir, 'lab');
  const trashed = [];
  const host = conflicts.create({
    allows: allows || (p => p.startsWith(lab)),
    trash: async p => { trashed.push(p); fs.renameSync(p, path.join(trashDir, path.basename(p))); },
    save: (t, b, o) => savefile.saveFileSafely(t, b, o), backupDir: () => backups, session: { known: new Map() }
  });
  return { dir, lab, host, trashed, backups, done: () => fs.rmSync(dir, { recursive: true, force: true }) };
}

test('W1-02 L10: the original and its copies are found from either file, in the same folder only', () => {
  const t = setup();
  try {
    const x = path.join(t.lab, 'pUC19.gb'), c1 = path.join(t.lab, 'pUC19 (conflicted copy).gb'), c2 = path.join(t.lab, 'pUC19-DESKTOP-ABC123.gb');
    for (const f of [x, c1, c2, path.join(t.lab, 'other.gb')]) fs.writeFileSync(f, gb('a', 'ACGT'));
    fs.mkdirSync(path.join(t.lab, 'sub')); fs.writeFileSync(path.join(t.lab, 'sub', 'pUC19 (conflicted copy).gb'), gb('a', 'ACGT'));
    const fromOriginal = t.host.siblings(x);
    assert.strictEqual(fromOriginal.original, null);
    assert.deepStrictEqual(fromOriginal.copies.map(c => c.name), ['pUC19 (conflicted copy).gb', 'pUC19-DESKTOP-ABC123.gb']);
    const fromCopy = t.host.siblings(c1);
    assert.strictEqual(fromCopy.original.path, x);
    assert.deepStrictEqual(t.host.siblings(path.join(t.lab, 'other.gb')), { original: null, copies: [] });
    assert.deepStrictEqual(t.host.siblings('/not/granted/pUC19.gb'), { original: null, copies: [] }, 'a path outside the granted folders is not looked at');
  } finally { t.done(); }
});

test('W1-02 L11: the comparison says what differs and changes nothing', () => {
  const t = setup();
  try {
    const x = path.join(t.lab, 'p.gb'), c = path.join(t.lab, 'p (conflicted copy).gb');
    const feat = (type, from, to, name) => ({ type, name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: {} });
    fs.writeFileSync(x, gb('p', 'ACGTACGTACGT', { features: [feat('CDS', 1, 6, 'one')] }));
    fs.writeFileSync(c, gb('p', 'ACGTACGAACGT', { features: [feat('CDS', 1, 6, 'one'), feat('gene', 7, 12, 'two')] }));
    const before = [fs.readFileSync(x), fs.readFileSync(c)];
    const d = t.host.describe(x, c);
    assert.strictEqual(d.comparable, true);
    const text = d.lines.join(' ');
    assert.ok(/first differ at position 8/.test(text), text);
    assert.ok(/Only in the copy: two/.test(text), text);
    assert.ok(fs.readFileSync(x).equals(before[0]) && fs.readFileSync(c).equals(before[1]));
    // identical bytes
    fs.writeFileSync(c, fs.readFileSync(x));
    assert.deepStrictEqual(t.host.describe(x, c).lines, ['The two files are exactly the same, byte for byte.']);
    // not a sequence
    fs.writeFileSync(c, 'just some words\n');
    assert.ok(/could not be read as a sequence/.test(t.host.describe(x, c).lines.join(' ')) || /sequence/.test(t.host.describe(x, c).lines.join(' ')));
    assert.ok(/no longer there/.test(t.host.describe(x, path.join(t.lab, 'gone.gb')).lines[0]));
  } finally { t.done(); }
});

test('W1-02 L12: keep the original moves only the copy to the trash', async () => {
  const t = setup();
  try {
    const x = path.join(t.lab, 'p.gb'), c = path.join(t.lab, 'p (1).gb');
    fs.writeFileSync(x, gb('p', 'AAAA')); fs.writeFileSync(c, gb('p', 'CCCC'));
    const orig = fs.readFileSync(x);
    await t.host.keepOriginal(c);
    assert.deepStrictEqual(t.trashed, [c]);
    assert.ok(!fs.existsSync(c) && fs.readFileSync(x).equals(orig));
    await assert.rejects(() => t.host.keepOriginal(c), 'a file that is gone');
    await assert.rejects(() => t.host.keepOriginal('/elsewhere/x (1).gb'), 'a file outside the granted folders');
  } finally { t.done(); }
});

test('W1-02 L13: use the copy backs the original up first, replaces it with the copy\'s exact bytes, then trashes the copy', async () => {
  const t = setup();
  try {
    const x = path.join(t.lab, 'p.gb'), c = path.join(t.lab, 'p (conflicted copy).gb');
    fs.writeFileSync(x, gb('p', 'AAAA')); fs.writeFileSync(c, gb('p', 'CCCC'));
    const origBytes = fs.readFileSync(x), copyBytes = fs.readFileSync(c);
    const r = await t.host.useCopy(x, c);
    assert.ok(fs.readFileSync(x).equals(copyBytes), 'the original now holds the copy, byte for byte');
    assert.ok(r.backup && fs.readFileSync(r.backup).equals(origBytes), 'the old version is kept as a backup');
    assert.ok(r.backup.startsWith(t.backups));
    assert.deepStrictEqual(t.trashed, [c]);
    assert.ok(!fs.existsSync(c));
    assert.strictEqual(r.stamp.size, copyBytes.length);
  } finally { t.done(); }
});

test('W1-02 L14: if the original changes while the person is choosing, nothing is replaced or trashed', async () => {
  const t = setup();
  try {
    const x = path.join(t.lab, 'p.gb'), c = path.join(t.lab, 'p (conflicted copy).gb');
    fs.writeFileSync(x, gb('p', 'AAAA')); fs.writeFileSync(c, gb('p', 'CCCC'));
    const cBytes = fs.readFileSync(c);
    const host = conflicts.create({
      allows: p => p.startsWith(t.lab), trash: async p => { t.trashed.push(p); },
      save: (target, bytes, o) => savefile.saveFileSafely(target, bytes, Object.assign({}, o, { afterCheck: () => fs.writeFileSync(x, gb('p', 'GGGGGG')) })),
      backupDir: () => t.backups, session: { known: new Map() }
    });
    await assert.rejects(() => host.useCopy(x, c), /changed|replaced/);
    assert.deepStrictEqual(t.trashed, [], 'the copy is not trashed');
    assert.ok(fs.readFileSync(c).equals(cBytes));
    assert.ok(fs.readFileSync(x, 'utf8').includes('gggggg'),'the other program\'s newer version is still there');
  } finally { t.done(); }
});
