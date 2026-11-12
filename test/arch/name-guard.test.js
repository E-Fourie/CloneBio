// The name guard (Wave 0 spec 03, section 13): the scanner finds plain, camelCase, spaced and joined forms, honours a path-scoped allow-list, notices a stale allow
// entry, skips binaries, and the repository itself is clean. The tests use an invented word, never a real name.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const G = require('../../scripts/scan-names.js');

const SALT = 'test-salt';
const hashes = { salt: SALT, entries: [{ hash: G.hashKey(SALT, 'zorblaxquibble'), kind: 'product' }] };
const ROOT = path.join(__dirname, '..', '..');

function withFiles(files, fn) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-guard-'));
  try {
    for (const [f, c] of Object.entries(files)) { fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true }); fs.writeFileSync(path.join(dir, f), c); }
    return fn(dir, Object.keys(files));
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
}
const run = (files, allow) => withFiles(files, (root, list) => G.scan({ root, files: list, hashes, allow: allow || { entries: [] } }));

test('plain, spaced, hyphenated, camelCase and joined forms are all found, with line and column', () => {
  const r = run({
    'a.txt': 'nothing here\nwe compare with Zorblax Quibble today\n',
    'b.js': '// uses zorblax-quibble\n',
    'c.js': 'const ZorblaxQuibbleClient = 1;\nconst x = zorblaxquibble;\n',
    'd.md': 'the word zorblax alone is fine, and so is quibble\n',
  });
  const where = r.findings.map(f => f.file + ':' + f.line).sort();
  assert.deepStrictEqual(where, ['a.txt:2', 'b.js:1', 'c.js:1', 'c.js:2']);
  assert.ok(r.findings.every(f => f.col > 0));
});

test('a name in a file path is found, and punctuation does not join words into a name', () => {
  assert.strictEqual(run({ 'docs/zorblax-quibble-notes.md': 'clean\n' }).findings.length, 1);
  assert.strictEqual(run({ 'e.js': 'a.zorblax(quibble)\nzorblax; quibble\n' }).findings.length, 0);
});

test('an allow entry covers only its hash in its listed paths; a new file with the name still fails', () => {
  const allow = { entries: [{ hash: hashes.entries[0].hash, label: 'invented factual use', paths: ['ok/*.txt', 'one.md'], kind: 'factual-source', reviewed: '2026-11-12' }] };
  const r = run({ 'ok/a.txt': 'zorblaxquibble\n', 'one.md': 'zorblaxquibble\n', 'other.md': 'zorblaxquibble\n', 'ok/sub/b.txt': 'zorblaxquibble\n' }, allow);
  assert.deepStrictEqual(r.findings.map(f => f.file).sort(), ['ok/sub/b.txt', 'other.md']);
  assert.deepStrictEqual(r.unusedAllow, []);
  assert.ok(r.findings.every(f => f.label === 'invented factual use'), 'the label is the neutral one');
});

test('an allow entry that matches nothing is reported as stale, and a bad kind or a ** path is rejected', () => {
  const stale = run({ 'x.txt': 'clean\n' }, { entries: [{ hash: hashes.entries[0].hash, label: 'l', paths: ['x.txt'], kind: 'factual-source', reviewed: '2026-11-12' }] });
  assert.strictEqual(stale.unusedAllow.length, 1);
  const bad = run({ 'x.txt': 'clean\n' }, { entries: [{ hash: 'h', label: 'l', paths: ['a/**'], kind: 'product', reviewed: '2026-11-12' }] });
  assert.ok(bad.badAllow.some(m => /kind "product"/.test(m)) && bad.badAllow.some(m => /\*\*/.test(m)));
});

test('binary files, node_modules and the lock file are skipped', () => {
  const r = run({ 'img.bin': Buffer.concat([Buffer.from([0, 1, 2]), Buffer.from('zorblaxquibble')]), 'node_modules/p/i.js': 'zorblaxquibble\n', 'package-lock.json': 'zorblaxquibble\n' });
  assert.strictEqual(r.findings.length, 0);
});

test('the failure message names the file, line, column and a neutral label, and says how to ask for an exception', () => {
  const r = run({ 'src/foo.js': 'x\n// zorblaxquibble here\n' });
  const text = G.format(r.findings[0]);
  assert.match(text, /^NAME GUARD: forbidden name \(label: \S.*\) in src\/foo\.js:2:\d+/);
  assert.match(text, /ci\/name-allow\.json/);
});

test('the hash file holds hashes only, and the allow file labels name no product', () => {
  const h = JSON.parse(fs.readFileSync(path.join(ROOT, 'ci', 'name-hashes.json'), 'utf8'));
  assert.ok(h.entries.length > 10);
  for (const e of h.entries) { assert.match(e.hash, /^[0-9a-f]{64}$/); assert.deepStrictEqual(Object.keys(e).sort(), ['added', 'hash', 'kind', 'ref']); }
  const a = JSON.parse(fs.readFileSync(path.join(ROOT, 'ci', 'name-allow.json'), 'utf8'));
  for (const e of a.entries) assert.ok(G.ALLOWED_KINDS.includes(e.kind), e.label);
});

test('the repository is clean: no listed name outside a reviewed allow entry, and no stale entry', () => {
  const { execFileSync } = require('node:child_process');
  const files = execFileSync('git', ['ls-files', '-z'], { cwd: ROOT, encoding: 'utf8' }).split('\0').filter(Boolean);
  const r = G.scan({ root: ROOT, files, hashes: JSON.parse(fs.readFileSync(path.join(ROOT, 'ci', 'name-hashes.json'), 'utf8')), allow: JSON.parse(fs.readFileSync(path.join(ROOT, 'ci', 'name-allow.json'), 'utf8')) });
  assert.deepStrictEqual(r.findings.map(G.format), [], 'name guard findings');
  assert.deepStrictEqual(r.unusedAllow.map(a => a.label), [], 'stale allow entries');
  assert.deepStrictEqual(r.badAllow, []);
});
