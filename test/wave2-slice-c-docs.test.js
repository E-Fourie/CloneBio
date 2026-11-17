// The Wave 2 slice C specification and the accessibility statement stay honest (G7.3), and the new modules are wired in.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f), 'utf8');
const spec = read('docs/specs/wave2/03-bench-plates-inventory.md');

test('every file the slice C specification names exists, or is a file this change creates under test/', () => {
  let n = 0;
  for (const m of spec.matchAll(/`((?:app|test|docs|scripts|electron)\/[\w./-]+\.(?:js|md|json))`/g)) { assert.ok(fs.existsSync(path.join(root, m[1])), m[1]); n++; }
  assert.ok(n >= 12);
});
test('the new core modules are in index.html (or the worker) and in the typed-files list, and the specification names them', () => {
  const html = read('app/index.html'), typed = JSON.parse(read('types/typed-files.json')).files;
  for (const f of ['repstats', 'benchreport', 'imagecal', 'curves', 'assays', 'plate', 'inventory', 'protocol', 'fastqreport', 'scripting']) {
    assert.ok(html.includes('js/core/' + f + '.js'), f + ' in index.html'); assert.ok(typed.includes('app/js/core/' + f + '.js'), f + ' typed');
    assert.ok(spec.includes('`core/' + f + '.js`') || spec.includes('`' + f + '.js`'), f + ' in the specification');
  }
  for (const v of ['plate-tab', 'inventory-dialog']) assert.ok(html.includes('js/views/' + v + '.js'), v);
  assert.ok(fs.existsSync(path.join(root, 'app/js/workers/fastq-worker.js')));
});
test('every requirement heading of the specification is a MUST with an identifier, unique, and each has a test with that identifier in its name', () => {
  const reqs = [...spec.matchAll(/^- \*\*([A-Z]\d+\.\d+) MUST\*\*/gm)].map(m => m[1]);
  assert.ok(reqs.length >= 50, 'found ' + reqs.length); assert.strictEqual(new Set(reqs).size, reqs.length);
  const tests = fs.readdirSync(__dirname).filter(f => f.endsWith('.js')).map(f => read('test/' + f)).join('\n') + read('test/e2e/scenarios/wave2-slice-c.js') + read('test/e2e/scenarios/a11y-audit.js');
  const missing = reqs.filter(id => !new RegExp("(test|it)\\('" + id.replace('.', '\\.') + "[ ,.]").test(tests) && !tests.includes("'" + id + " ") && !tests.includes(id + ' '));
  assert.deepStrictEqual(missing, [], 'requirements with no test named for them');
});
test('G7.1 and G7.3 the accessibility statement exists, names every rule the audit checks, says what was not tested and does not claim conformance', () => {
  const doc = read('docs/ACCESSIBILITY.md'), checks = read('test/e2e/a11y-checks.js');
  for (const rule of new Set([...checks.matchAll(/\b(A[1-9])\b/g)].map(m => m[1]))) assert.ok(doc.includes('| ' + rule + ' |'), 'rule ' + rule + ' in the statement');
  assert.match(doc, /does not claim to meet any accessibility standard/); assert.match(doc, /screen reader has not been used/); assert.match(doc, /## 4 Known findings/);
  assert.ok(!/\bconforms?\b|\bcompli(es|ant)\b|WCAG\s*2\.\d\s*(AA|AAA)\s*(compliant|conform)/i.test(doc.replace(/does not claim[^.]*\./, '')), 'no claim of conformance');
  // the audit scenario's reviewed list matches the table of known findings
  const known = [...read('test/e2e/scenarios/a11y-audit.js').matchAll(/^\s+'([A-Z]\d [^']+)',?/gm)].map(m => m[1]);
  assert.ok(known.length >= 1); for (const k of known) assert.ok(doc.includes(k.split(' ')[0]), k);
});
test('the unverified rule: assay templates, the countable range and protocol cards are marked, and the specification lists them', () => {
  const A = require('../app/js/core/assays.js'), P = require('../app/js/core/protocol.js'), C = require('../app/js/core/cellstats.js');
  assert.deepStrictEqual(A.check(), []); assert.strictEqual(C.COUNTABLE_RANGE.status, 'UNVERIFIED'); for (const c of P.CARDS) assert.strictEqual(c.status, 'UNVERIFIED');
  for (const w of ['ELISA, Bradford and BCA templates', 'Countable colony range', 'Protocol card amounts', 'Header synonyms']) assert.ok(spec.includes(w), w);
});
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
