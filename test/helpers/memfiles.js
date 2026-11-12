// An in-memory stand-in for the file interface the state store uses, with faults that can be switched on.
function create(initial) {
  const files = new Map(Object.entries(initial || {}));
  const api = {
    files, writes: [], failWrites: 0, failAfter: Infinity,
    async read(name) { return files.has(name) ? files.get(name) : null; },
    async write(name, text) {
      if (api.failWrites > 0) { api.failWrites--; throw new Error('disk full'); }
      if (api.writes.length >= api.failAfter) throw new Error('killed');
      api.writes.push(name);
      files.set(name, text);
    }
  };
  return api;
}
module.exports = { create };
