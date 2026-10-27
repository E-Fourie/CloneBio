// Settings and the PCR conditions, kept in this app profile (localStorage), with a plain in-memory fallback
// if storage is unavailable.
(function (root) {
  const COND_KEY = 'clonebio.pcrConditions';
  const memory = {};
  const listeners = [];

  function read(key, fallback) {
    try { const v = localStorage.getItem(key); if (v) return JSON.parse(v); } catch (_) { /* fall through to memory */ }
    return memory[key] !== undefined ? memory[key] : fallback;
  }
  function write(key, value) {
    memory[key] = value;
    try { localStorage.setItem(key, JSON.stringify(value)); } catch (_) { /* kept in memory for this session */ }
  }
  const emit = () => listeners.forEach(cb => { try { cb(); } catch (_) { /* a listener's problem is its own */ } });

  root.CloneBio.libraryStore = {
    // small yes/no and number settings, such as whether to ask before editing
    getSetting(key, fallback) { return read('clonebio.setting.' + key, fallback); },
    setSetting(key, value) { write('clonebio.setting.' + key, value); emit(); },
    getConditions() { return Object.assign({}, root.CloneBio.primers.DEFAULT_CONDITIONS, read(COND_KEY, {})); },
    setConditions(c) { write(COND_KEY, c); emit(); },
    onChange(cb) { listeners.push(cb); return () => { const i = listeners.indexOf(cb); if (i >= 0) listeners.splice(i, 1); }; }
  };
})(self);
