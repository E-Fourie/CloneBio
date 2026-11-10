// What the old versions kept in the browser's own storage, read by each key's own codec (they are not all JSON) and turned into the
// new device state and settings. Pure: the raw keys are given in, nothing is read or written here.
//
// Every shape that ever existed in a release is understood:
//   clonebio.spaces       [{ id, name, hue }] (the first releases) or [{ id, name, color }]
//   clonebio.session      { items: [{ k:'doc', name, path|null, space?, dirty?, doc } | { k:'gel'|'gelimage'|'alignment'|'cloning'|'cellcount', name, space? }], active, activeSpace? }
//                         `space` is missing in the first release; 'cellcount' came later
//   clonebio.pinned       ['/path/file.gb' | 'name:Some name']
//   clonebio.clean        a number (the old start-up wipe's marker; never acted on)
//   clonebio.sidebar      JSON true or false
//   clonebio.theme        the raw text 'system', 'light' or 'dark'
//   clonebio.setting.<k>  JSON, one per setting
//   clonebio.pcrConditions JSON object
//   clonebio.cellcount    { st, conc } (first release of the counter) or { v: 2, st, conc }
//   clonebio.mapAbove, .spaced, .layout, .split, .dockH   raw text written by the workbench
(function (root, factory) {
  const DS = (typeof module === 'object' && module.exports) ? require('./devicestate.js') : root.CloneBio.store.devicestate;
  const api = factory(DS);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).legacykeys = api;
})(typeof self !== 'undefined' ? self : this, function (DS) {
  const isObj = v => v && typeof v === 'object' && !Array.isArray(v);
  const ITEM_KINDS = ['doc', 'gel', 'gelimage', 'alignment', 'cloning', 'cellcount'];

  // keys: { 'clonebio.session': '<raw text>', ... }. Returns what could be read, plus `problems` for keys that could not.
  function parse(keys) {
    const out = { spaces: [], pins: [], namePins: [], session: null, settings: {}, pcrConditions: {}, cellcount: {}, ui: {}, window: {}, theme: null, clean: null, problems: [], present: 0 };
    for (const k of Object.keys(keys || {})) if (/^clonebio\./.test(k) && keys[k] != null && keys[k] !== '') out.present++;
    const get = name => (keys && keys['clonebio.' + name] != null && keys['clonebio.' + name] !== '' ? keys['clonebio.' + name] : undefined);
    const json = name => {
      const raw = get(name);
      if (raw === undefined) return undefined;
      try { return JSON.parse(raw); } catch (_) { out.problems.push({ key: 'clonebio.' + name, message: 'could not be read and was skipped' }); return undefined; }
    };

    const sp = json('spaces');
    if (Array.isArray(sp)) out.spaces = sp.filter(z => isObj(z) && typeof z.name === 'string' && z.name && typeof z.id === 'string' && z.id).map(z => ({ id: z.id, name: z.name, color: typeof z.color === 'string' && z.color ? z.color : 'hsl(' + (typeof z.hue === 'number' ? z.hue : 172) + ' 58% 56%)' }));
    else if (sp !== undefined) out.problems.push({ key: 'clonebio.spaces', message: 'was not a list and was skipped' });

    const pins = json('pinned');
    if (Array.isArray(pins)) for (const p of pins) { if (typeof p !== 'string' || !p) continue; if (p.startsWith('name:')) out.namePins.push(p.slice(5)); else out.pins.push(p); }

    const se = json('session');
    if (isObj(se) && Array.isArray(se.items)) {
      const items = [];
      se.items.forEach((it, index) => {
        if (!isObj(it) || !ITEM_KINDS.includes(it.k)) { out.problems.push({ key: 'clonebio.session', message: 'item ' + (index + 1) + ' was not understood and was skipped' }); return; }
        if (it.k === 'doc' && !(isObj(it.doc) && typeof it.doc.seq === 'string')) { out.problems.push({ key: 'clonebio.session', message: 'the document "' + String(it.name || '') + '" had no readable content' }); return; }
        items.push(Object.assign({ index }, it));
      });
      out.session = { items, active: Number.isInteger(se.active) ? se.active : -1, activeSpace: typeof se.activeSpace === 'string' ? se.activeSpace : null, originalCount: se.items.length };
    } else if (se !== undefined) out.problems.push({ key: 'clonebio.session', message: 'could not be read as a session' });

    for (const k of Object.keys(keys || {})) {
      const m = /^clonebio\.setting\.(.+)$/.exec(k);
      if (!m || keys[k] == null || keys[k] === '') continue;
      try { out.settings[m[1]] = JSON.parse(keys[k]); } catch (_) { out.problems.push({ key: k, message: 'could not be read and was skipped' }); }
    }
    const cond = json('pcrConditions');
    if (isObj(cond)) out.pcrConditions = cond;
    const cc = json('cellcount');
    if (isObj(cc)) out.cellcount = { v: 2, st: isObj(cc.st) ? cc.st : {}, conc: cc.v === 2 && isObj(cc.conc) ? cc.conc : {} };

    for (const k of ['mapAbove', 'spaced']) { const raw = get(k); if (raw !== undefined) out.ui[k] = String(raw); }
    for (const k of ['layout', 'split']) { const raw = get(k); if (raw !== undefined) out.window[k] = String(raw); }
    const dock = get('dockH'); if (dock !== undefined && Number.isFinite(Number(dock))) out.window.dockH = Number(dock);
    const sb = json('sidebar'); if (typeof sb === 'boolean') out.window.sidebar = sb;
    const th = get('theme'); if (th === 'system' || th === 'light' || th === 'dark') out.theme = th;
    const cl = get('clean'); if (cl !== undefined && Number.isFinite(Number(cl))) out.clean = Number(cl);
    return out;
  }

  // The new device state and settings from what was read. ctx.mintId makes the new identifiers.
  // opts.keepIds keeps the old bench identifiers (used while the old session is still what restores the tabs).
  // Returns { device, settings, spaceIds: Map(oldId -> newId) }. Folders are never in the old data, so no space has one.
  function buildState(parsed, ctx, opts) {
    const keep = !!(opts && opts.keepIds);
    const device = DS.defaultDevice(ctx), settings = DS.defaultSettings();
    const spaceIds = new Map();
    if (parsed.spaces.length) {
      device.spaces = parsed.spaces.map(z => { const id = keep ? z.id : ctx.mintId(); spaceIds.set(z.id, id); return { id, name: z.name, color: z.color, folders: [] }; });
    } else spaceIds.set('s1', device.spaces[0].id);
    device.activeSpace = device.spaces[0].id;
    device.pins = parsed.pins.map(p => ({ path: p }));
    Object.assign(device.window, parsed.window);
    Object.assign(settings.settings, parsed.settings);
    settings.pcrConditions = Object.assign({}, parsed.pcrConditions);
    settings.cellcount = Object.assign({}, parsed.cellcount);
    Object.assign(settings.ui, parsed.ui);
    return { device, settings, spaceIds };
  }

  return { parse, buildState, ITEM_KINDS };
});
