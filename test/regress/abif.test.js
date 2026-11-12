// Regression tests for the trace reader. Convention: test/regress/README.md.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const abif = require('../../app/js/core/abif.js');

test('regress fuzz-abif-truncated: a trace cut off inside its header gives a plain Error, not a raw RangeError', { todo: 'not fixed yet: core/abif.js reads fixed offsets without checking the length' }, () => {
  const bytes = new Uint8Array(fs.readFileSync(path.join(__dirname, 'abif/fuzz-abif-truncated-header-cut.ab1')));
  try { abif.parse(bytes); } catch (e) { assert.ok(!(e instanceof RangeError), 'raw ' + e.name + ': ' + e.message); }
});
