// SHA-256 of a byte array, in plain JavaScript so the same code runs in the window and under node. Used to identify an original picture (spec W1-06, B1).
// The constants are not typed in: they are the fractional parts of the cube roots (round constants) and square roots (start values) of the first primes,
// as FIPS 180-4 defines them, and the tests check the result against the published vectors and against node:crypto.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).hash = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  const primes = []; for (let n = 2; primes.length < 64; n++) if (primes.every(p => n % p)) primes.push(n);
  const frac32 = x => Math.floor((x - Math.floor(x)) * 4294967296) >>> 0;
  const K = Uint32Array.from(primes, p => frac32(Math.cbrt(p)));
  const H0 = Uint32Array.from(primes.slice(0, 8), p => frac32(Math.sqrt(p)));
  const rotr = (x, n) => (x >>> n) | (x << (32 - n));

  function sha256(bytes) {
    const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    const n = data.length, total = (((n + 9 + 63) >> 6) << 6), buf = new Uint8Array(total);
    buf.set(data); buf[n] = 0x80;
    const dv = new DataView(buf.buffer), bits = n * 8;
    dv.setUint32(total - 8, Math.floor(bits / 4294967296)); dv.setUint32(total - 4, bits >>> 0);
    const h = Uint32Array.from(H0), w = new Uint32Array(64);
    for (let off = 0; off < total; off += 64) {
      for (let i = 0; i < 16; i++) w[i] = dv.getUint32(off + i * 4);
      for (let i = 16; i < 64; i++) {
        const a = w[i - 15], b = w[i - 2];
        w[i] = (w[i - 16] + (rotr(a, 7) ^ rotr(a, 18) ^ (a >>> 3)) + w[i - 7] + (rotr(b, 17) ^ rotr(b, 19) ^ (b >>> 10))) >>> 0;
      }
      let a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
      for (let i = 0; i < 64; i++) {
        const t1 = (hh + (rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) >>> 0;
        const t2 = ((rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) >>> 0;
        hh = g; g = f; f = e; e = (d + t1) >>> 0; d = c; c = b; b = a; a = (t1 + t2) >>> 0;
      }
      h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
    }
    return h;
  }
  function sha256Hex(bytes) { return Array.from(sha256(bytes), v => (v >>> 0).toString(16).padStart(8, '0')).join(''); }
  return { sha256Hex };
});
