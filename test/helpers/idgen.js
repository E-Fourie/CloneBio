// An identifier generator for tests: a made-up clock that moves forward one millisecond per call, and a real secure random source.
const crypto = require('node:crypto');
const ids = require('../../app/js/core/ids.js');

module.exports = function idgen() {
  let t = 1_700_000_000_000;
  return ids.create({ now: () => (t += 1), random: n => new Uint8Array(crypto.randomBytes(n)) });
};
module.exports.random = n => new Uint8Array(crypto.randomBytes(n));
