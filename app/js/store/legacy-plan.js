// The one-time rescue of what the old versions kept only in the browser's own storage, planned as pure functions (no files, no clock, no
// randomness of their own). The main process does the writing; this decides what to write and what the new device state should hold.
//
//   needsInspection(parsed)                    the paths of saved, unchanged documents whose files have to be looked at (to see if the file is the truth)
//   plan(parsed, inspections, ctx)             -> { items: [{ index, item, action, reason?, target? }], emptyTools, problems }
//        inspections  Map(path -> null | { seqHash, features, primers })   null: the file is missing or unreadable
//        ctx          { hash(text) -> hex, sanitise(name) -> safe file name }
//        action       'recover' (write a file in Recovered) | 'keep-path' (the file is the truth) | 'tool' (an empty tool tab)
//        reason       'path-less' | 'unsaved-edits' | 'file-missing' | 'differs'
//        target       'Space name/Document name.gb' under the Recovered folder, collision-free in this plan
//   historyText(item, reason, dateText)        the history line written into a recovered file
//   buildState(parsed, plan, files, ctx)       -> { device, settings, recoveries, report }
//        files        Map(index -> absolute path of the recovered file)
//        ctx          { mintId(), recoveredRoot: { rootId, path } | null }
//   Nothing in the old data is ever deleted by this.
(function (root, factory) {
  const LK = (typeof module === 'object' && module.exports) ? require('./legacy-keys.js') : root.CloneBio.store.legacykeys;
  const api = factory(LK);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else ((root.CloneBio = root.CloneBio || {}).store = (root.CloneBio.store || {})).legacyplan = api;
})(typeof self !== 'undefined' ? self : this, function (LK) {
  // what is compared to tell two copies of a document apart: the sequence, the number of annotations and the number of primers (primers
  // are kept in a GenBank file as primer_bind annotations, so that is what is counted)
  const docStats = (doc, hash) => ({ seqHash: hash(doc.seq || ''), features: (doc.features || []).length, primers: (doc.features || []).filter(f => f.type === 'primer_bind').length });
  const docs = parsed => (parsed.session ? parsed.session.items.filter(it => it.k === 'doc') : []);

  // every document that has a file: to see whether the file is still there and, for an unchanged document, whether it still says the same thing
  const needsInspection = parsed => docs(parsed).filter(it => it.path).map(it => it.path);

  function plan(parsed, inspections, ctx) {
    const out = { items: [], emptyTools: [], problems: parsed.problems.slice() };
    if (!parsed.session) return out;
    const spaceName = id => { const z = parsed.spaces.find(x => x.id === id); return z ? z.name : 'Bench'; };
    const used = new Set();
    const nameFor = (item, index) => {
      const dir = ctx.sanitise(spaceName(item.space || 's1')), stem = ctx.sanitise(item.name || item.doc.name || 'Untitled');
      let n = 1, rel;
      do { rel = dir + '/' + stem + (n > 1 ? ' (' + n + ')' : '') + '.gb'; n++; } while (used.has(rel.toLowerCase()));
      used.add(rel.toLowerCase());
      return rel;
    };
    for (const item of parsed.session.items) {
      if (item.k !== 'doc') { out.emptyTools.push({ index: item.index, kind: item.k, name: item.name }); out.items.push({ index: item.index, item, action: 'tool' }); continue; }
      let reason = null, missing = false;
      if (item.path) missing = !inspections.get(item.path);
      if (!item.path) reason = 'path-less';
      else if (item.dirty) reason = 'unsaved-edits';
      else {
        const f = inspections.get(item.path);
        if (!f) reason = 'file-missing';
        else { const w = docStats(item.doc, ctx.hash); if (f.seqHash !== w.seqHash || f.features !== w.features || f.primers !== w.primers) reason = 'differs'; }
      }
      out.items.push(reason ? { index: item.index, item, action: 'recover', reason, missing, target: nameFor(item, item.index) } : { index: item.index, item, action: 'keep-path' });
    }
    return out;
  }

  function historyText(item, reason, dateText) {
    const base = 'Recovered from the previous version of CloneBio on ' + dateText;
    return reason === 'unsaved-edits' || reason === 'differs' || reason === 'file-missing' ? base + ' (from ' + item.path + ')' : base;
  }

  function buildState(parsed, planned, files, ctx) {
    const built = LK.buildState(parsed, ctx);
    const device = built.device, settings = built.settings;
    const spaceOf = id => built.spaceIds.get(id) || device.spaces[0].id;
    let recoveredSpace = null;
    if (ctx.recoveredRoot && planned.items.some(i => i.action === 'recover')) {
      recoveredSpace = { id: ctx.mintId(), name: 'Recovered', color: 'hsl(40 78% 54%)', folders: [{ rootId: ctx.recoveredRoot.rootId, path: ctx.recoveredRoot.path }] };
      device.spaces.push(recoveredSpace);
    }
    const tabs = [], recoveries = [], byItem = new Map();
    for (const it of planned.items) {
      const space = spaceOf(it.item.space || 's1');
      let tab = null;
      if (it.action === 'tool') tab = { kind: it.item.k, name: it.item.name, space };
      else if (it.action === 'keep-path') tab = { kind: 'doc', path: it.item.path, space };
      else {
        const file = files.get(it.index);
        if (!file) continue;                                                      // it could not be written: the report says so
        // edits to a file that is still there come back as the familiar unsaved tab on the original file; everything else on its recovered file
        if (it.reason === 'unsaved-edits' && it.item.path && !it.missing) { tab = { kind: 'doc', path: it.item.path, space }; recoveries.push({ path: it.item.path, doc: it.item.doc }); }
        else tab = { kind: 'doc', path: file, space };
      }
      tabs.push(tab); byItem.set(it.index, tab);
    }
    device.tabs = tabs;
    const sessionItems = parsed.session ? parsed.session.items : [];
    const activeItem = parsed.session ? sessionItems.find(x => x.index === parsed.session.active) : null;
    device.activeTab = activeItem && byItem.has(activeItem.index) ? tabs.indexOf(byItem.get(activeItem.index)) : -1;
    if (parsed.session && parsed.session.activeSpace && built.spaceIds.has(parsed.session.activeSpace)) device.activeSpace = spaceOf(parsed.session.activeSpace);
    if (device.activeTab >= 0) device.activeSpace = tabs[device.activeTab].space;
    device.tabsSaved = true; device.legacyImported = true;
    // pins: a pin by path stays; a pin by name needs exactly one tab of that name, otherwise it is listed and not made
    const unmatchedPins = [];
    for (const name of parsed.namePins) {
      const hits = planned.items.filter(i => i.item.name === name && byItem.has(i.index));
      if (hits.length !== 1) { unmatchedPins.push(name); continue; }
      const tab = byItem.get(hits[0].index);
      if (tab.path) device.pins.push({ path: tab.path }); else tab.pinned = true;
    }
    const report = { unmatchedPins, emptyTools: planned.emptyTools.map(t => t.name || t.kind), problems: planned.problems.map(p => p.key + ' ' + p.message), recovered: [] };
    return { device, settings, recoveries, report, spaceIds: built.spaceIds, recoveredSpace };
  }

  return { docStats, needsInspection, plan, historyText, buildState };
});
