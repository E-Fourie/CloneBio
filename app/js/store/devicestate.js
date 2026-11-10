// What this computer remembers between runs: the benches (spaces) and the folders they show, the open tabs, the pins, the window's
// layout and the settings. None of it is anyone's data: the sequences are the person's own files. All the logic here is pure
// (no files, no clock, no randomness): new identifiers come from `ctx.mintId()`.
//
//   device-state.json  { kind: 'device-state', schema, deviceId, spaces, activeSpace, tabs, activeTab, pins, window }
//   settings.json      { kind: 'settings', schema, settings, pcrConditions, cellcount, ui }
//
// A file with a newer `schema` than this version knows is opened read-only and never rewritten. Fields this version does not know are kept.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).devicestate = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const DEVICE_SCHEMA = 1, SETTINGS_SCHEMA = 1;
  const DEFAULT_COLOUR = 'hsl(172 55% 52%)';
  const TAB_KINDS = ['doc', 'gel', 'gelimage', 'alignment', 'cloning', 'cellcount'];

  // forward steps: MIGRATIONS[n] turns a schema-n object into schema n+1. None is needed yet (schema 1 is the first), but the table
  // and the runner are here so that a later release only adds a function and a fixture.
  const DEVICE_MIGRATIONS = {};
  const SETTINGS_MIGRATIONS = {};

  const isObj = v => v && typeof v === 'object' && !Array.isArray(v);
  const clone = v => JSON.parse(JSON.stringify(v));

  function runMigrations(state, table, current, ctx) {
    let s = clone(state), from = Number.isInteger(s.schema) ? s.schema : 0;
    while (from < current) {
      const step = table[from];
      if (!step) throw new Error('No step from schema ' + from);
      s = step(s, ctx || {}) || s;
      s.schema = ++from;
    }
    return s;
  }

  function defaultDevice(ctx) {
    const id = ctx.mintId;
    return { kind: 'device-state', schema: DEVICE_SCHEMA, deviceId: id(), spaces: [{ id: id(), name: 'Bench', color: DEFAULT_COLOUR, folders: [] }], activeSpace: null, tabs: [], activeTab: -1, pins: [], window: {} };
  }
  function defaultSettings() {
    return { kind: 'settings', schema: SETTINGS_SCHEMA, settings: {}, pcrConditions: {}, cellcount: {}, ui: {} };
  }

  // a stored space, made safe: a name, a colour (old entries had a hue), folders as [{ rootId, path }]
  function cleanSpace(z, ctx) {
    if (!isObj(z) || typeof z.name !== 'string' || !z.name) return null;
    const out = Object.assign({}, z);
    out.id = typeof z.id === 'string' && z.id ? z.id : ctx.mintId();
    out.color = typeof z.color === 'string' && z.color ? z.color : 'hsl(' + (typeof z.hue === 'number' ? z.hue : 172) + ' 58% 56%)';
    delete out.hue;
    out.folders = (Array.isArray(z.folders) ? z.folders : []).filter(f => isObj(f) && typeof f.path === 'string' && f.path).map(f => Object.assign({}, f, { path: f.path }));
    return out;
  }
  function cleanTab(t) {
    if (!isObj(t) || !TAB_KINDS.includes(t.kind)) return null;
    return Object.assign({}, t);
  }
  function cleanPin(p) {
    if (typeof p === 'string') return p && !p.startsWith('name:') ? { path: p } : null;       // a pin by name is never made again
    if (isObj(p) && (typeof p.path === 'string' || typeof p.seqId === 'string')) return Object.assign({}, p);
    return null;
  }

  // raw is whatever was in the file (already parsed), or null. Returns { state, readOnly, problem }.
  function loadDevice(raw, ctx) {
    if (raw == null) return { state: defaultDevice(ctx), readOnly: false, fresh: true };
    if (!isObj(raw) || raw.kind !== 'device-state' || !Number.isInteger(raw.schema)) return { state: defaultDevice(ctx), readOnly: false, fresh: true, problem: 'The saved arrangement could not be read and was set aside.' };
    if (raw.schema > DEVICE_SCHEMA) return { state: clone(raw), readOnly: true, problem: 'The saved arrangement was made by a newer CloneBio, so it is read but not changed.' };
    let s;
    try { s = runMigrations(raw, DEVICE_MIGRATIONS, DEVICE_SCHEMA, ctx); } catch (e) { return { state: defaultDevice(ctx), readOnly: false, fresh: true, problem: 'The saved arrangement could not be updated and was set aside.' }; }
    s.deviceId = typeof s.deviceId === 'string' && s.deviceId ? s.deviceId : ctx.mintId();
    s.spaces = (Array.isArray(s.spaces) ? s.spaces : []).map(z => cleanSpace(z, ctx)).filter(Boolean);
    if (!s.spaces.length) s.spaces = defaultDevice(ctx).spaces;
    if (!s.spaces.some(z => z.id === s.activeSpace)) s.activeSpace = s.spaces[0].id;
    s.tabs = (Array.isArray(s.tabs) ? s.tabs : []).map(cleanTab).filter(Boolean);
    s.activeTab = Number.isInteger(s.activeTab) && s.activeTab >= 0 && s.activeTab < s.tabs.length ? s.activeTab : -1;
    s.pins = (Array.isArray(s.pins) ? s.pins : []).map(cleanPin).filter(Boolean);
    s.window = isObj(s.window) ? s.window : {};
    return { state: s, readOnly: false };
  }

  function loadSettings(raw, ctx) {
    if (raw == null) return { state: defaultSettings(), readOnly: false, fresh: true };
    if (!isObj(raw) || raw.kind !== 'settings' || !Number.isInteger(raw.schema)) return { state: defaultSettings(), readOnly: false, fresh: true, problem: 'The saved settings could not be read and were set aside.' };
    if (raw.schema > SETTINGS_SCHEMA) return { state: clone(raw), readOnly: true, problem: 'The saved settings were made by a newer CloneBio, so they are read but not changed.' };
    let s;
    try { s = runMigrations(raw, SETTINGS_MIGRATIONS, SETTINGS_SCHEMA, ctx); } catch (e) { return { state: defaultSettings(), readOnly: false, fresh: true, problem: 'The saved settings could not be updated and were set aside.' }; }
    for (const k of ['settings', 'pcrConditions', 'cellcount', 'ui']) if (!isObj(s[k])) s[k] = {};
    return { state: s, readOnly: false };
  }

  // the text written to disk: stable key order inside what we own, two-space indent, a final newline
  function stringify(state) { return JSON.stringify(state, null, 2) + '\n'; }

  return { DEVICE_SCHEMA, SETTINGS_SCHEMA, DEFAULT_COLOUR, TAB_KINDS, DEVICE_MIGRATIONS, SETTINGS_MIGRATIONS, runMigrations, defaultDevice, defaultSettings, cleanSpace, cleanTab, cleanPin, loadDevice, loadSettings, stringify };
});
