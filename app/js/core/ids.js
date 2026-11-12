// Identifiers: time-ordered UUIDs (version 7, RFC 9562 section 5.7), written as lowercase text.
// This is the one place that makes identifiers. The clock and the random source can be given, so tests are exact.
//
//   const gen = CloneBio.ids.create({ now, random });   // now() -> milliseconds, random(n) -> n secure random bytes (both are required)
//   gen.next()   -> 'xxxxxxxx-xxxx-7xxx-[89ab]xxx-xxxxxxxxxxxx'; strictly increasing as text, even if the clock repeats or goes back
//   CloneBio.ids.isValid(text), CloneBio.ids.normalise(text)
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).ids = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const VALID = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
  const ANY = /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

  const hex = (n, width) => n.toString(16).padStart(width, '0');

  function create(opts) {
    // the clock and a secure random source are given by the caller (never Math.random): the browser passes crypto.getRandomValues, the desktop crypto.randomBytes
    if (!opts || typeof opts.now !== 'function' || typeof opts.random !== 'function') throw new Error('ids.create needs { now, random }.');
    const now = opts.now, random = opts.random;
    let lastMs = -1, counter = 0;
    const seed = () => { const r = random(2); return ((r[0] << 8) | r[1]) & 0x7ff; };    // 11 random bits: the top bit stays clear, so there is room to count
    function next() {
      let ms = Math.max(Math.floor(now()), lastMs);                              // a clock that goes back is held where it was
      if (ms > lastMs) { lastMs = ms; counter = seed(); }
      else { counter += 1; if (counter > 0xfff) { lastMs += 1; ms = lastMs; counter = seed(); } }
      const b = random(8);
      const hi = hex(Math.floor(ms / 0x10000), 8), lo = hex(ms % 0x10000, 4);
      const randB = [(0x80 | (b[0] & 0x3f)), b[1], b[2], b[3], b[4], b[5], b[6], b[7]].map(x => hex(x, 2));
      return hi + '-' + lo + '-7' + hex(counter, 3) + '-' + randB[0] + randB[1] + '-' + randB.slice(2).join('');
    }
    return { next };
  }

  const isValid = t => typeof t === 'string' && VALID.test(t);
  // a hand-edited file may carry any version and any case; compare in lowercase
  const normalise = t => (typeof t === 'string' && ANY.test(t.trim()) ? t.trim().toLowerCase() : null);

  return { create, isValid, normalise, VALID };
});
