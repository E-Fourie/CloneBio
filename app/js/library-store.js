// Settings and the PCR conditions. They live in this computer's app-data folder (settings.json), through the state store; the window
// layout lives in device-state.json. Nothing is kept in the browser's own storage any more.
//
//   CloneBio.libraryStore.init({ store, device, settings })   once at start, before the first setting is read
//   getSetting(key, fallback) / setSetting(key, value)       small yes/no and number settings, lists and the like
//   getConditions() / setConditions(c)                       the PCR conditions
//   getCellcount() / setCellcount(obj)                       the Cell Counter's remembered choices
//   local.get(key, fallback) / local.set(key, value)         layout choices ('layout', 'split', 'dockH', 'sidebar' go with the device's
//                                                            window; 'mapAbove', 'spaced' go with the settings); a leading 'clonebio.' is ignored
//   touchDevice()                                            the device state was changed by the caller and should be saved
(function (root) {
  const WINDOW_KEYS = new Set(['layout', 'split', 'dockH', 'sidebar']);
  const listeners = [];
  let store = null, device = null, settings = null, sync = null, timer = 0, dirtyDevice = false, dirtySettings = false;
  // before init (or in a plain browser with no store) values live in memory only
  const memory = { settings: {}, pcrConditions: {}, cellcount: {}, ui: {}, window: {} };

  const S = () => (settings || memory);
  const W = () => (device ? (device.window = device.window || {}) : memory.window);
  const emit = () => listeners.forEach(cb => { try { cb(); } catch (_) { /* a listener's problem is its own */ } });

  function flush() {
    clearTimeout(timer); timer = 0;
    if (!store) return Promise.resolve();
    const jobs = [];
    if (dirtySettings) { dirtySettings = false; jobs.push(store.saveSettings(settings).catch(() => { /* kept for this run */ })); }
    if (dirtyDevice) { dirtyDevice = false; jobs.push(store.saveDevice(device).catch(() => { /* kept for this run */ })); }
    return Promise.all(jobs);
  }
  const later = () => { clearTimeout(timer); timer = setTimeout(flush, 400); };
  const key = k => String(k).replace(/^clonebio\./, '');

  root.CloneBio.libraryStore = {
    init(o) { store = o.store; device = o.device; settings = o.settings; sync = o.sync || null; },
    flush,
    // the window is closing: what is waiting goes out now, in one step the page does not wait for
    flushSync() {
      clearTimeout(timer); timer = 0;
      if (!store || !sync) return;
      const text = x => (root.CloneBio.store.devicestate.stringify(x));
      try { if (dirtyDevice && !store.readOnly.device) { sync('device-state.json', text(device)); dirtyDevice = false; } } catch (_) { /* closing anyway */ }
      try { if (dirtySettings && !store.readOnly.settings) { sync('settings.json', text(settings)); dirtySettings = false; } } catch (_) { /* closing anyway */ }
    },
    touchDevice() { dirtyDevice = true; later(); },
    touchSettings() { dirtySettings = true; later(); },
    // small yes/no and number settings, such as whether to ask before editing
    getSetting(k, fallback) { const v = S().settings[k]; return v !== undefined ? v : fallback; },
    setSetting(k, value) { S().settings[k] = value; dirtySettings = true; later(); emit(); },
    getConditions() { return Object.assign({}, root.CloneBio.primers.DEFAULT_CONDITIONS, S().pcrConditions); },
    setConditions(c) { if (settings) settings.pcrConditions = Object.assign({}, c); else memory.pcrConditions = Object.assign({}, c); dirtySettings = true; later(); emit(); },
    getCellcount() { return S().cellcount; },
    setCellcount(v) { if (settings) settings.cellcount = v; else memory.cellcount = v; dirtySettings = true; later(); },
    local: {
      get(k, fallback) { const n = key(k); const v = WINDOW_KEYS.has(n) ? W()[n] : S().ui[n]; return v === undefined ? fallback : v; },
      set(k, value) { const n = key(k); if (WINDOW_KEYS.has(n)) { W()[n] = value; dirtyDevice = true; } else { S().ui[n] = value; dirtySettings = true; } later(); }
    },
    onChange(cb) { listeners.push(cb); return () => { const i = listeners.indexOf(cb); if (i >= 0) listeners.splice(i, 1); }; }
  };
})(self);
