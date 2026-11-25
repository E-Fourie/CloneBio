// The Wave 2 slice C specification and the accessibility statement stay honest (G7.3), and the new modules are wired in.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f), 'utf8');

test('L5.4 inventory host: lists a folder once, reads each file, caps the scan, counts what could not be read, writes nothing', async () => {
  const F = require('../app/js/core/formats.js'), host = require('../electron/inventory-host.js');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-inv-')), sub = path.join(dir, 'sub'); fs.mkdirSync(sub);
  const doc = n => F.writeGenBank(F.makeDoc({ name: n, seq: 'ATGAAACCC', circular: false, features: [], meta: { definition: 'd ' + n } }));
  fs.writeFileSync(path.join(dir, 'a.gb'), doc('a')); fs.writeFileSync(path.join(sub, 'b.gb'), doc('b')); fs.writeFileSync(path.join(dir, 'bad.gb'), 'this is not a sequence file \u0000\u0001'); fs.writeFileSync(path.join(dir, 'notes.txt'), 'ignored');
  const before = fs.readdirSync(dir).sort().join();
  const svc = {
    listDir: async (_id, rel) => { const abs = path.join(dir, rel || ''); return { entries: fs.readdirSync(abs).map(n => { const st = fs.statSync(path.join(abs, n)); return { name: n, rel: rel ? rel + '/' + n : n, kind: st.isDirectory() ? 'dir' : 'file', size: st.size }; }), next: null }; },
    resolve: (_id, rel) => path.join(dir, rel)
  };
  const inv = host.create({ folderSvc: svc }), r = await inv.run('r', {});
  assert.deepStrictEqual(r.entries.map(e => e.file).sort(), ['a.gb', 'sub/b.gb']); assert.strictEqual(r.unreadable.length, 1); assert.strictEqual(r.unreadable[0].rel, 'bad.gb'); assert.strictEqual(r.capped, false); assert.strictEqual(r.scanned, 3);
  const capped = await inv.run('r', { limit: 1 }); assert.strictEqual(capped.capped, true); assert.strictEqual(capped.scanned, 1);
  assert.strictEqual(fs.readdirSync(dir).sort().join(), before, 'nothing was written');
  fs.rmSync(dir, { recursive: true, force: true });
});
