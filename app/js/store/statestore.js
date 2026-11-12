// Loads and saves device-state.json and settings.json through a small file interface that is given in:
//
//   files.read(name)        -> Promise<string | null>     null when there is no such file
//   files.write(name, text) -> Promise<void>              the whole file at once; the implementation writes it atomically
//
// The desktop gives an interface that goes through the main process; tests give an in-memory one. Nothing here touches the disk,
// the clock or a random source on its own. A newer-schema file is never rewritten, a damaged file is kept aside under another name
// (never deleted), and settings.json keeps its five previous versions as settings.1.json ... settings.5.json.
(function (root, factory) {
  const DS = (typeof module === 'object' && module.exports) ? require('./devicestate.js') : root.CloneBio.store.devicestate;
  const api = factory(DS);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).statestore = api;
})(typeof self !== 'undefined' ? self : this, function (DS) {
  const KEEP = 5, ROTATE_EVERY_MS = 10 * 60 * 1000;
  const NAMES = ['device-state.json', 'settings.json', 'device-state.bad.json', 'settings.bad.json'].concat([1, 2, 3, 4, 5].map(n => 'settings.' + n + '.json'));

  // opts: { ids: { next() }, now() -> ms, onProblem(text) }
  function create(files, opts) {
    const o = opts || {};
    if (typeof o.now !== 'function' || !o.ids) throw new Error('The state store needs { ids, now }.');
    const now = o.now;
    const ctx = { mintId: () => o.ids.next() };
    const problem = t => { if (o.onProblem) o.onProblem(t); };
    let device = null, settings = null, deviceRO = false, settingsRO = false, lastRotate = -Infinity;
    let queue = Promise.resolve();
    const serial = fn => { const p = queue.then(fn, fn); queue = p.catch(() => {}); return p; };

    async function readJson(name, bad) {
      const text = await files.read(name);
      if (text == null) return null;
      try { return JSON.parse(text); } catch (_) {
        try { await files.write(bad, text); } catch (_e) { /* keeping a copy is best effort */ }
        problem('The saved ' + (name === 'settings.json' ? 'settings' : 'arrangement') + ' could not be read; a copy was kept as ' + bad + '.');
        return { __unreadable: true };
      }
    }
    async function load() {
      const d = await readJson('device-state.json', 'device-state.bad.json');
      const dl = DS.loadDevice(d && d.__unreadable ? { kind: 'unreadable' } : d, ctx);
      device = dl.state; deviceRO = dl.readOnly;
      if (dl.problem && !(d && d.__unreadable)) problem(dl.problem);
      const s = await readJson('settings.json', 'settings.bad.json');
      const sl = DS.loadSettings(s && s.__unreadable ? { kind: 'unreadable' } : s, ctx);
      settings = sl.state; settingsRO = sl.readOnly;
      if (sl.problem && !(s && s.__unreadable)) problem(sl.problem);
      return { device, settings, deviceReadOnly: deviceRO, settingsReadOnly: settingsRO, freshDevice: !!dl.fresh, freshSettings: !!sl.fresh };
    }

    // settings: before a new version replaces the old one, the old one is kept (shifted down the five slots), at most every ten minutes
    async function rotateSettings() {
      if (now() - lastRotate < ROTATE_EVERY_MS) return;
      const current = await files.read('settings.json');
      if (current == null) return;
      for (let n = KEEP; n >= 2; n--) { const prev = await files.read('settings.' + (n - 1) + '.json'); if (prev != null) await files.write('settings.' + n + '.json', prev); }
      await files.write('settings.1.json', current);
      lastRotate = now();
    }

    const saveDevice = state => serial(async () => {
      if (deviceRO) return { skipped: true };
      device = state || device;
      await files.write('device-state.json', DS.stringify(device));
      return { ok: true };
    });
    const saveSettings = state => serial(async () => {
      if (settingsRO) return { skipped: true };
      settings = state || settings;
      const text = DS.stringify(settings);
      if ((await files.read('settings.json')) === text) return { ok: true, unchanged: true };
      try { await rotateSettings(); } catch (_) { /* the older copies are a convenience: the save itself goes on */ }
      await files.write('settings.json', text);
      return { ok: true };
    });

    return { load, saveDevice, saveSettings, get device() { return device; }, get settings() { return settings; }, get readOnly() { return { device: deviceRO, settings: settingsRO }; } };
  }

  return { create, NAMES, KEEP };
});
