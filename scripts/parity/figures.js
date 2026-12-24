'use strict';
// Parity fixtures for the figures group: scene, figures, layout, charts, qr, explain, benchreport, onboarding, examples, protocol, scripting, a11y,
// i18n, diagnostic. The Rust in crates/clonebio-core must give exactly what these modules give on the inputs written here.
// The work is split over the files in scripts/parity/figures/ (a folder, so the generator does not run them on their own).
const path = require('node:path');

module.exports = function figures(ctx) {
  const { write, makeRng, core, root } = ctx;
  const load = n => require(path.join(core, n + '.js'));
  const bits = x => { const b = Buffer.alloc(8); b.writeDoubleBE(x); return b.toString('hex'); };
  // FNV-1a (64 bit) of the bytes of a string (UTF-8, or one byte a character for `latin1`), written as "hash:length": a short stand-in for a whole SVG or PDF
  const hash = (text, enc) => { const buf = Buffer.from(text, enc || 'utf8'); let h = 0xcbf29ce484222325n; for (const b of buf) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16).padStart(16, '0') + ':' + buf.length; };
  for (const part of ['scene', 'drawing', 'bench']) require('./figures/' + part + '.js')({ write, makeRng, core, root, load, bits, hash });
};
