const test = require('node:test');
const assert = require('node:assert');
const crypto = require('node:crypto');
const { sha256Hex } = require('../app/js/core/sha256.js');

test('the plain SHA-256 agrees with the platform one for text of every padding length and for bytes', () => {
  for (const len of [0, 1, 3, 54, 55, 56, 57, 63, 64, 65, 119, 120, 1000]) {
    const t = 'ab'.repeat(len).slice(0, len);
    assert.strictEqual(sha256Hex(t), crypto.createHash('sha256').update(t).digest('hex'), 'length ' + len);
  }
  const bytes = crypto.randomBytes(777);
  assert.strictEqual(sha256Hex(new Uint8Array(bytes)), crypto.createHash('sha256').update(bytes).digest('hex'));
  const text = 'GATTACA ′ é 😀';
  assert.strictEqual(sha256Hex(text), crypto.createHash('sha256').update(text, 'utf8').digest('hex'));
});
