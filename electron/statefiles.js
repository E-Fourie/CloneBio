// The Node side of the state store: reads and writes the app's own small files in its data folder, only under fixed names,
// each write atomic. The page never names a path; it can only ask for one of these names.
const fs = require('node:fs');
const path = require('node:path');
const { writeFileAtomic } = require('./atomic.js');
const { NAMES } = require('../app/js/store/statestore.js');

const MAX_BYTES = 8 * 1024 * 1024;

// dir: the data folder (or a function that returns it). Returns { read(name), write(name, text) } with the shape the store expects.
// opts: { names, mapOut(path), mapIn(text) }: for the portable exe, the paths in the saved arrangement are kept relative to the exe's folder
function create(dir, opts) {
  const mapOut = opts && opts.mapOut, mapIn = opts && opts.mapIn;
  const portable = require('./portable.js');
  const remap = (name, text, fn) => {
    if (!fn || name !== 'device-state.json') return text;
    try { return JSON.stringify(portable.mapDeviceState(JSON.parse(text), fn), null, 2) + '\n'; } catch (_) { return text; }
  };
  const where = () => (typeof dir === 'function' ? dir() : dir);
  const allowed = new Set((opts && opts.names) || NAMES);
  const check = name => { if (typeof name !== 'string' || !allowed.has(name)) throw new Error('That file is not one the app keeps.'); return path.join(where(), name); };
  return {
    async read(name) {
      const file = check(name);
      try { return remap(name, fs.readFileSync(file, 'utf8'), mapIn); } catch (e) { if (e.code === 'ENOENT') return null; throw e; }
    },
    async write(name, text) {
      const file = check(name);
      if (typeof text !== 'string' || Buffer.byteLength(text) > MAX_BYTES) throw new Error('That is too big to keep.');
      fs.mkdirSync(path.dirname(file), { recursive: true });
      writeFileAtomic(file, remap(name, text, mapOut));
    }
  };
}

module.exports = { create };
