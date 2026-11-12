// Regression tests for the update check. Convention: test/regress/README.md.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const up = require('../../electron/updates.js');

test('regress 4a14b39: a release outranks its own pre-releases, and pre-releases compare part by part', () => {
  const { order } = JSON.parse(fs.readFileSync(path.join(__dirname, 'updates/4a14b39-prerelease-order.json'), 'utf8'));
  for (let i = 0; i + 1 < order.length; i++) {
    assert.strictEqual(up.compare(order[i], order[i + 1]), -1, order[i] + ' < ' + order[i + 1]);
    assert.strictEqual(up.compare(order[i + 1], order[i]), 1);
  }
});
