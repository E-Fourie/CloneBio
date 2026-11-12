// Type-check ratchet and gate (Wave 0 spec 03, section 5). Files opt in with // @ts-check; the list in types/typed-files.json only grows;
// and the checker itself must report nothing. Run the checker alone with: npm run typecheck
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..', '..');
const typed = JSON.parse(fs.readFileSync(path.join(ROOT, 'types', 'typed-files.json'), 'utf8'));
const L = require('../lib/layerscan.js');

test('every listed file still opts in on its first line, and the list never shrinks', () => {
  assert.ok(typed.files.length >= typed.minimum, 'the list holds ' + typed.files.length + ' files, fewer than the minimum ' + typed.minimum);
  for (const f of typed.files) {
    assert.ok(fs.existsSync(path.join(ROOT, f)), f + ' is listed but missing');
    assert.strictEqual(fs.readFileSync(path.join(ROOT, f), 'utf8').split('\n')[0].trim(), '// @ts-check', f + ' lost its // @ts-check first line');
  }
  assert.deepStrictEqual(typed.files.slice().sort(), typed.files, 'keep the list sorted');
});

test('a file that carries // @ts-check is on the list (so the list is the truth)', () => {
  const missing = L.listFiles().filter(f => fs.readFileSync(path.join(ROOT, f), 'utf8').split('\n')[0].trim() === '// @ts-check' && !typed.files.includes(f));
  assert.deepStrictEqual(missing, [], 'add these to types/typed-files.json: ' + missing.join(', '));
});

test('tsconfig.check.json is non-emitting and checks only opted-in files', () => {
  const c = JSON.parse(fs.readFileSync(path.join(ROOT, 'tsconfig.check.json'), 'utf8'));
  assert.strictEqual(c.compilerOptions.noEmit, true);
  assert.strictEqual(c.compilerOptions.checkJs, false);
  assert.ok(!c.include.some(g => /^app\/js\/(views|vendor)/.test(g)));
});

test('the type checker reports nothing', { timeout: 120000 }, () => {
  const tsc = path.join(ROOT, 'node_modules', 'typescript', 'bin', 'tsc');
  if (!fs.existsSync(tsc)) return;                                         // dev tools not installed: CI installs them and runs the same command
  const r = spawnSync(process.execPath, [tsc, '--noEmit', '-p', path.join(ROOT, 'tsconfig.check.json'), '--incremental', 'false'], { cwd: ROOT, encoding: 'utf8' });
  assert.strictEqual(r.status, 0, 'tsc reported problems:\n' + r.stdout + r.stderr);
});
