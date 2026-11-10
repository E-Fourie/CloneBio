const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { writeFileAtomic } = require('../electron/atomic.js');

const tmpDir = () => fs.mkdtempSync(path.join(os.tmpdir(), 'cb-atomic-'));
const leftovers = dir => fs.readdirSync(dir).filter(n => n.endsWith('.tmp'));

test('writes a new file and replaces an existing one, leaving no temporary file', () => {
  const dir = tmpDir(), file = path.join(dir, 'recent.json');
  try {
    writeFileAtomic(file, '["a"]');
    assert.strictEqual(fs.readFileSync(file, 'utf8'), '["a"]');
    writeFileAtomic(file, '["b","c"]');
    assert.strictEqual(fs.readFileSync(file, 'utf8'), '["b","c"]');
    assert.deepStrictEqual(leftovers(dir), []);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('when the final step fails, the old file is untouched and the temporary file is removed', () => {
  const dir = tmpDir(), file = path.join(dir, 'theme.json');
  try {
    fs.writeFileSync(file, 'OLD');
    const failing = Object.assign({}, fs, { renameSync() { const e = new Error('nope'); e.code = 'EXDEV'; throw e; } });
    assert.throws(() => writeFileAtomic(file, 'NEW', { fsImpl: failing }), /nope/);
    assert.strictEqual(fs.readFileSync(file, 'utf8'), 'OLD');
    assert.deepStrictEqual(leftovers(dir), []);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('a file held by another program for a moment is retried and then written', () => {
  const dir = tmpDir(), file = path.join(dir, 'recent.json');
  try {
    let fails = 3; const waits = [];
    const locked = Object.assign({}, fs, { renameSync(a, b) { if (fails-- > 0) { const e = new Error('busy'); e.code = 'EBUSY'; throw e; } return fs.renameSync(a, b); } });
    writeFileAtomic(file, 'DONE', { fsImpl: locked, wait: ms => waits.push(ms) });
    assert.strictEqual(fs.readFileSync(file, 'utf8'), 'DONE');
    assert.strictEqual(waits.length, 3);
    assert.deepStrictEqual(leftovers(dir), []);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('a file that stays locked gives up after the retries, with the old file intact', () => {
  const dir = tmpDir(), file = path.join(dir, 'recent.json');
  try {
    fs.writeFileSync(file, 'OLD');
    const locked = Object.assign({}, fs, { renameSync() { const e = new Error('locked'); e.code = 'EPERM'; throw e; } });
    assert.throws(() => writeFileAtomic(file, 'NEW', { fsImpl: locked, retries: 2, wait() {} }), /locked/);
    assert.strictEqual(fs.readFileSync(file, 'utf8'), 'OLD');
    assert.deepStrictEqual(leftovers(dir), []);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});
