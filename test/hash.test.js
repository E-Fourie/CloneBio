// R-B1.1: SHA-256 equals the published vectors (FIPS 180-4 examples) and node:crypto.
const test = require('node:test');
const assert = require('node:assert');
const crypto = require('node:crypto');
const H = require('../app/js/core/hash.js');
const enc = s => new TextEncoder().encode(s);

test('R-B1.1 published SHA-256 test vectors', () => {
  assert.strictEqual(H.sha256Hex(enc('')), 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855');
  assert.strictEqual(H.sha256Hex(enc('abc')), 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');
  assert.strictEqual(H.sha256Hex(enc('abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq')), '248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1');
});

test('R-B1.1 agrees with node:crypto at every padding boundary and on a large input', () => {
  for (const n of [1, 54, 55, 56, 57, 63, 64, 65, 119, 120, 1000, 100003]) {
    const b = crypto.randomBytes(n);
    assert.strictEqual(H.sha256Hex(b), crypto.createHash('sha256').update(b).digest('hex'), 'length ' + n);
  }
});
