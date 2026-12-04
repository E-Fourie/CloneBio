// One resolver for real paths in the desktop shell (the Windows bug of 2026-12-04). node:fs's realpathSync is written in
// JavaScript and node:fs/promises' realpath is the operating system's. On Windows they disagree: the system one turns a short
// 8.3 component, such as RUNNER~1, into its long name, and the JavaScript one leaves it. The shell resolves a folder when it
// is opened and again when it is listed, and compares the two, so mixing them made every folder look as though it sat outside
// itself: nothing could be listed, no backup folder was found, and no file could be followed by its identifier.
// realpathSync.native is the same resolver the promise version uses, so every path in electron/ goes through it.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '..', '..');
const walk = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? (e.name === 'node_modules' ? [] : walk(path.join(d, e.name))) : [path.join(d, e.name)]);

// The tests are held to the rule as well: a test that works out where the shell put something has to resolve the path the
// same way the shell did, or it looks in a folder with a different name and finds nothing. That is what happened on Windows
// to the backup tests and to the one about hiding the sidecar folder.
test('the shell and its tests resolve real paths with realpathSync.native, never the JavaScript realpathSync', () => {
  const bad = [];
  for (const dir of ['electron', 'test']) {
    for (const file of walk(path.join(ROOT, dir))) {
      if (!file.endsWith('.js')) continue;
      const rel = path.relative(ROOT, file).split(path.sep).join('/');
      for (const line of fs.readFileSync(file, 'utf8').split('\n')) {
        if (/^\s*\/\//.test(line)) continue;                            // the rule is explained in comments; those are not calls
        if (/(?<!\.native)\brealpathSync\s*\(/.test(line)) bad.push(rel + ': ' + line.trim());
      }
    }
  }
  assert.deepStrictEqual(bad, [], 'use realpathSync.native so a path resolved here matches one resolved by fs/promises realpath:\n' + bad.join('\n'));
});
