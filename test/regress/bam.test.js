// Regression tests for the BAM reader. Convention: test/regress/README.md.
const test = require('node:test');
const assert = require('node:assert');
const path = require('node:path');
const B = require('../../electron/bam.js');

const file = f => path.join(__dirname, f);

test('regress 4a14b39: a damaged read size is an error with a plain message, not an endless loop', () => {
  assert.throws(() => B.analyze(file('bam/4a14b39-damaged-read-size.bam'), {}), /damaged|impossible/i);
});

test('regress fuzz-bam-truncated: a cut-off BAM header gives a plain Error, not a raw RangeError', { todo: 'not fixed yet: electron/bam.js reads the header without checking lengths' }, () => {
  try { B.header(file('bam/fuzz-bam-truncated-header-cut.bam')); } catch (e) { assert.ok(!(e instanceof RangeError), 'raw ' + e.name + ': ' + e.message); return; }
});
