// Lint for the regression corpus (Wave 0 spec 03, section 11, R17): every input file has an index entry and a sidecar, every entry has a test whose name
// carries its id, every test name carries an id that is in the index, and inputs stay small.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const idx = JSON.parse(fs.readFileSync(path.join(__dirname, 'index.json'), 'utf8'));
const walk = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
const rel = f => path.relative(__dirname, f).split(path.sep).join('/');
const inputs = walk(__dirname).map(rel).filter(f => f.includes('/') && !/\.(js|md)$/.test(f) && f !== 'index.json');

test('every input file is listed in index.json with its SHA-256, and every entry has its file', () => {
  const listed = new Set(idx.entries.map(e => e.file));
  for (const f of inputs) assert.ok(listed.has(f), 'file not in index.json: ' + f);
  for (const e of idx.entries) {
    assert.ok(fs.existsSync(path.join(__dirname, e.file)), 'missing: ' + e.file);
    assert.strictEqual(crypto.createHash('sha256').update(fs.readFileSync(path.join(__dirname, e.file))).digest('hex'), e.sha256, e.file + ' changed (run node scripts/regress-index.js after minimising)');
    assert.ok(e.file.startsWith(e.area + '/'), e.file + ' is not in its area folder');
  }
});

test('each input has a .why.md sidecar with symptom, root cause and fix, and is small (2 KB aimed for, 50 KB hard limit)', () => {
  for (const e of idx.entries) {
    const why = path.join(__dirname, e.file.replace(/\.[^.]+$/, '') + '.why.md');
    assert.ok(fs.existsSync(why), 'no sidecar for ' + e.file);
    const t = fs.readFileSync(why, 'utf8');
    assert.match(t, /^Symptom: .+\nRoot cause: .+\nFix: .+/);
    assert.ok(fs.statSync(path.join(__dirname, e.file)).size <= 50000, e.file + ' is over 50 KB');
  }
});

test('every index id has a test named "regress <id>: ..." and every such test name has an id in the index', () => {
  const names = [];
  for (const f of fs.readdirSync(__dirname).filter(x => /\.test\.js$/.test(x) && x !== 'index.test.js')) {
    for (const m of fs.readFileSync(path.join(__dirname, f), 'utf8').matchAll(/test\('regress ([^:]+): /g)) names.push({ id: m[1], file: f });
  }
  const ids = new Set(idx.entries.map(e => e.id));
  for (const id of ids) assert.ok(names.some(n => n.id === id), 'no test names the id ' + id);
  for (const n of names) assert.ok(ids.has(n.id), n.file + ' has a test for an id that is not in the index: ' + n.id);
  for (const e of idx.entries) assert.ok(names.some(n => n.id === e.id && n.file === e.area + '.test.js'), e.id + ' has no test in test/regress/' + e.area + '.test.js');
});
