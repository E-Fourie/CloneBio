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

const DIR = path.join(__dirname, '..', '..', 'electron');

test('the desktop shell resolves real paths with realpathSync.native, never the JavaScript realpathSync', () => {
  const bad = [];
  for (const name of fs.readdirSync(DIR).filter(n => n.endsWith('.js'))) {
    const text = fs.readFileSync(path.join(DIR, name), 'utf8');
    for (const line of text.split('\n')) {
      if (/^\s*\/\//.test(line)) continue;                              // the rule is explained in comments; those are not calls
      if (/realpathSync\s*\(/.test(line)) bad.push(name + ': ' + line.trim());
    }
  }
  assert.deepStrictEqual(bad, [], 'use realpathSync.native so a path resolved here matches one resolved by fs/promises realpath:\n' + bad.join('\n'));
});
