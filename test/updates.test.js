const test = require('node:test');
const assert = require('node:assert');
const up = require('../electron/updates.js');

const reply = (status, body) => async () => ({ status, ok: status >= 200 && status < 300, json: async () => body });

test('versions compare numerically', () => {
  assert.strictEqual(up.compare('0.9.0', '0.10.0'), -1);
  assert.strictEqual(up.compare('v1.2.0', '1.2'), 0);
  assert.strictEqual(up.compare('2.0.0', '1.9.9'), 1);
});

test('a newer release is offered, with a link on CloneBio\'s own GitHub only', async () => {
  const r = await up.check('0.1.0', reply(200, { tag_name: 'v0.2.0', html_url: 'https://github.com/E-Fourie/CloneBio/releases/tag/v0.2.0', body: 'notes' }));
  assert.strictEqual(r.state, 'available');
  assert.strictEqual(r.version, '0.2.0');
  const evil = await up.check('0.1.0', reply(200, { tag_name: 'v0.2.0', html_url: 'https://evil.example/x' }));
  assert.ok(evil.url.startsWith(up.PAGE_PREFIX));
});

test('the same or an older release means up to date; problems are reported', async () => {
  assert.strictEqual((await up.check('0.2.0', reply(200, { tag_name: 'v0.2.0' }))).state, 'latest');
  assert.strictEqual((await up.check('0.1.0', reply(404, {}))).state, 'error');
  assert.strictEqual((await up.check('0.1.0', async () => { throw new Error('offline'); })).state, 'error');
});
