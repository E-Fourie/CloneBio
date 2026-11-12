// Unit tests do not assert elapsed time (Wave 0 spec 03, R10 and R20). Timing belongs in test/perf/ and goes through test/lib/timing.js.
// A file may read a clock for another reason (for example to set a file's modified time) only if it is listed here with the reason.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const TEST = path.join(__dirname, '..');
const REVIEWED = {
  'savefile.test.js': 'builds file modified-times and an injected clock for the backup names; asserts nothing about elapsed time',
  'arch/no-clock.test.js': 'this file',
  'arch/imports.test.js': 'the scanner self-test mentions Date.now as text to be detected',
  'lib/fuzz.js': 'a hang is a time event: the fuzz harness measures per-input time ceilings, never behaviour',
};
const walk = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);

test('no test file outside test/perf reads a clock, except the reviewed ones', () => {
  const bad = [];
  for (const f of walk(TEST)) {
    const rel = path.relative(TEST, f).split(path.sep).join('/');
    if (!/\.js$/.test(rel) || rel.startsWith('perf/') || rel === 'lib/timing.js' || rel === 'lib/layerscan.js' || REVIEWED[rel]) continue;
    if (/\bDate\.now\s*\(|\bhrtime\b|performance\.now\s*\(/.test(fs.readFileSync(f, 'utf8'))) bad.push(rel);
  }
  assert.deepStrictEqual(bad, [], 'these files read a clock; move the timing to test/perf or inject a clock: ' + bad.join(', '));
});

test('every reviewed exception still exists', () => {
  for (const rel of Object.keys(REVIEWED)) assert.ok(fs.existsSync(path.join(TEST, rel)), rel + ' is listed but missing');
});
