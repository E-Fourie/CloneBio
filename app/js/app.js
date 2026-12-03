(async function () {
  const $ = id => document.getElementById(id);
  const Host = window.CloneBioHost;
  const CB = window.CloneBio;

  // On the desktop the top bar doubles as the window's title bar; the CSS needs to know which system it is.
  if (Host.isDesktop) document.documentElement.classList.add('platform-' + Host.platform);

  // ── the one-time rescue ───────────────────────────────────
  // The old version kept the open documents (including unsaved ones) only in the browser's own storage. Before anything else, whatever is
  // there is handed to the desktop, which writes every unsaved or path-less document as a file in Documents/CloneBio/Recovered and
  // checks it. The old keys are left as they are. After this, nothing here reads or writes the browser's storage.
  let rescue = null;
  if (Host.legacy) {
    try { rescue = await Host.legacy.import(); } catch (e) { rescue = { state: 'failed', error: 'The old documents could not be copied: ' + (e && e.message ? e.message : e) }; }
  }

  // ── what this computer remembers ──────────────────────────
  // Benches, folders, pins, layout and settings are kept in the app-data folder (device-state.json, settings.json); the browser's own
  // storage is no longer written. The files are read once, here, before anything is drawn.
  const ids = CB.ids.create({ now: () => Date.now(), random: n => crypto.getRandomValues(new Uint8Array(n)) });
  const bootNotes = [];
  const stateStore = CB.store.statestore.create(Host.stateFiles, { ids, now: () => Date.now(), onProblem: t => bootNotes.push(t) });
  const loaded = await stateStore.load();
  const device = loaded.device;
  let hostInfo = {};
  try { hostInfo = (await Host.info()) || {}; } catch (_) { /* the version and theme are niceties */ }
  CB.libraryStore.init({ store: stateStore, device, settings: loaded.settings, sync: (n, t) => Host.stateFiles.flush(n, t) });
  if (loaded.freshDevice) CB.libraryStore.touchDevice();
  if (loaded.freshSettings) CB.libraryStore.touchSettings();

  // ── theme ────────────────────────────────────────────────
  // System follows the computer's light or dark setting; Light and Dark override it. The choice is
  // remembered (theme.json, kept by the desktop shell), and the shell is told too so its own menus and dialogs match.
  function applyTheme(mode) {
    if (mode === 'light' || mode === 'dark') document.documentElement.dataset.theme = mode;
    else delete document.documentElement.dataset.theme;
    Host.setTheme(mode);
  }
  // The theme is chosen in Settings.
  let themeMode = 'system';
  function setTheme(mode) {
    if (!['system', 'light', 'dark'].includes(mode)) mode = 'system';
    themeMode = mode;
    applyTheme(mode);
  }
  (function initTheme() {
    themeMode = hostInfo.theme || 'system';

    if (!['system', 'light', 'dark'].includes(themeMode)) themeMode = 'system';
    applyTheme(themeMode);
  })();

  async function openSettings(page) {
    let version = '';
    try { version = (await Host.info()).version || ''; } catch (_) { /* the version is a nicety */ }
    const cite = 'Fourie E (' + new Date().getFullYear() + '). CloneBio (version ' + (version || '1.0.0') + ') [Computer software]. https://github.com/E-Fourie/CloneBio';
    let oldData = null;
    try { if (Host.legacy && Host.legacy.cleanup) oldData = await Host.legacy.cleanup.info(); } catch (_) { /* the cleanup section is simply not shown */ }
    CB.views.openSettings({ oldData, cleanupOld: () => Host.legacy.cleanup.run(), store: CB.libraryStore, theme: { get: () => themeMode, set: setTheme }, showLicense, checkUpdates: () => checkUpdates(true), version, cite, page: typeof page === 'string' ? page : undefined });
  }

  // icons for every top-bar button that names one
  for (const b of document.querySelectorAll('[data-icon]')) b.innerHTML = window.CloneBioIcons[b.dataset.icon] || '';

  // ── license ──────────────────────────────────────────────
  // The licence (Apache License 2.0, see LICENSE) and the notices (RESPONSIBILITIES.md) are
  // shown here for reference.
  function showLicense() {
    $('license-text').textContent = window.CloneBioLicense.text;
    $('dlg-license').showModal();
  }

  // ── tabs ─────────────────────────────────────────────────
  // One tab per sequence. Each has its own workbench, kept alive while the tab is open so selection,
  // scroll position and enzyme choices survive switching tabs.
  const tabs = [];      // { id, key, name, path, doc, error, note, host, bench }
  let activeId = null;
  let nextId = 1;

  // ── spaces ──
  // A space is a named group of open items, like a project. The sidebar shows the items of the space you are in, and each space has a
  // colour that tints the sidebar so you can tell where you are. Spaces and pins are remembered between sessions.
  const BENCH_COLOURS = [
    'hsl(0 62% 60%)', 'hsl(20 70% 57%)', 'hsl(40 78% 54%)', 'hsl(60 62% 50%)', 'hsl(85 45% 52%)', 'hsl(120 36% 52%)', 'hsl(150 42% 48%)', 'hsl(172 55% 52%)',
    'hsl(190 60% 50%)', 'hsl(205 66% 56%)', 'hsl(225 62% 62%)', 'hsl(245 58% 66%)', 'hsl(265 52% 66%)', 'hsl(290 46% 62%)', 'hsl(310 52% 62%)', 'hsl(330 62% 62%)',
    'hsl(0 0% 100%)', 'hsl(0 0% 86%)', 'hsl(0 0% 66%)', 'hsl(215 12% 52%)', 'hsl(30 12% 44%)', 'hsl(0 0% 32%)', 'hsl(215 14% 20%)', 'hsl(0 0% 6%)'];
  // The benches, their folders and the pins come from device-state.json; a first start after the upgrade adopts what the old version
  // kept in the browser's storage (the full one-time rescue of unsaved work comes first, before this runs).
  let spaces = device.spaces;
  let activeSpace = device.spaces.some(z => z.id === device.activeSpace) ? device.activeSpace : spaces[0].id;
  const pins = new Set(device.pins.map(p => p.path).filter(x => typeof x === 'string'));
  const pinIds = new Map(device.pins.filter(p => typeof p.path === 'string' && typeof p.seqId === 'string').map(p => [p.path, p.seqId]));      // a pinned file's identifier, so a pin follows a moved file
  function saveDevice() {
    device.spaces = spaces.map(z => { const o = Object.assign({}, z); delete o.folder; delete o.last; return o; });      // what is listed in a folder is looked up again at each start
    device.activeSpace = activeSpace;
    device.pins = [...pins].map(p => (pinIds.get(p) ? { path: p, seqId: pinIds.get(p) } : { path: p }));
    CB.libraryStore.touchDevice();
  }
  const saveSpaces = saveDevice;
  const pinKey = t => t.path || null;       // a bench item that is not a file cannot be pinned for the next start
  const spaceOf = id => spaces.find(x => x.id === id) || spaces[0];

  const activeIndex = () => tabs.findIndex(t => t.id === activeId);
  const activeTab = () => tabs.find(t => t.id === activeId) || null;

  // Files CloneBio cannot read are not opened at all (no empty tab); one note says which.
  let refused = [];
  // a record with no real name (empty, or a stand-in like 'plasmid' or 'unknown') takes its file's name: XXX.gbk becomes XXX
  function nameFromFile(doc, fileName, count) {
    const fromFile = fileName.replace(/\.[A-Za-z0-9]+$/, '');
    const generic = n => !n || /^(plasmid|unknown|unnamed|untitled|exported|dna|sequence|seq|new|none|na|\.|-)$/i.test(String(n).trim());
    if (count === 1 && generic(doc.name) && fromFile) doc.name = fromFile;
  }
  function addFile(f) {
    if (f.path && tabs.some(t => t.path === f.path)) { activeId = tabs.find(t => t.path === f.path).id; return; }
    if (f.error) { refused.push(f.name); return; }                 // a file that cannot be read is not given a tab
    if (/\.(tiff?|png|jpe?g|bmp|webp)$/i.test(f.name) && f.bytes) { openGelImage({ name: f.name, bytes: f.bytes, path: f.path }); return; }       // a gel photograph
    // a file with many records, or a big one, goes to the record picker instead of opening every record at once (core/records.js)
    if (f.bytes && f.bytes.length > 65536 && CB.records && CB.views.askRecords && !/\.(ab1|abi|dna|bam)$/i.test(f.name)) {
      let text = null, scan = null;
      try { text = new TextDecoder('utf-8').decode(f.bytes); scan = CB.records.scan(text); } catch (e) { scan = null; }
      if (scan && scan.records.length > PICK_AT) { pendingPicks.push({ f, entries: scan.records, getDoc: i => CB.records.read(text, scan.records[i], f.name) }); return; }
    }
    let result;
    try { result = CB.formats.parse(f.name, f.bytes); } catch (e) { refused.push(f.name); return; }
    if (result.format !== 'trace' && result.docs.length > PICK_AT && CB.views.askRecords) { pendingPicks.push({ f, entries: result.docs.map(d => ({ name: d.name || f.name, length: d.seq.length })), getDoc: i => result.docs[i] }); return; }
    if (result.format === 'trace') {
      let trace;
      try { trace = CB.abif.parse(f.bytes); } catch (e) { refused.push(f.name); return; }
      const name = trace.name || f.name.replace(/\.[A-Za-z0-9]+$/, '');
      push({ name, path: f.path, trace, callDoc: { name, molecule: 'DNA', circular: false, seq: trace.bases.replace(/[^ACGTRYSWKMBDHVN]/g, 'N'), features: [], primers: [], meta: {} } }, 0);
      return;
    }
    // a FASTA or plain-text sequence too short to tell DNA from protein: the person is asked (see resolveAsks); without the question, it opens with the note
    if ((result.format === 'fasta' || result.format === 'text') && CB.views.askMolecule && result.docs.some(CB.formats.needsMoleculeAnswer)) { pendingAsks.push({ f, result }); return; }
    openDocs(f, result);
  }
  function openDocs(f, result) {
    result.docs.forEach((doc, i) => {
      nameFromFile(doc, f.name, result.docs.length);
      noteFromReading(f.name, doc);
      push({ name: doc.name || f.name, path: result.docs.length === 1 ? f.path : null, doc }, i);
    });
  }
  let pendingAsks = [];
  async function resolveAsks() {
    const list = pendingAsks; pendingAsks = [];
    readingNotes = [];
    for (const p of list) {
      const unsure = p.result.docs.map((d, i) => i).filter(i => CB.formats.needsMoleculeAnswer(p.result.docs[i]));
      let docs = p.result.docs.slice();
      for (const i of unsure) {
        const d = p.result.docs[i];
        const answer = await CB.views.askMolecule({ name: d.name || p.f.name, letters: d.seq, fileName: p.f.name });
        if (answer === 'DNA' || answer === 'protein') {
          try { docs[i] = CB.formats.reparseAs(p.f.name, p.f.bytes, answer).docs[i] || d; } catch (_) { /* the guess stays, with its note */ }
        }
      }
      openDocs(p.f, { format: p.result.format, docs });
    }
    render();
    if (readingNotes.length) say(readingNotes.slice(0, 2).join(' '));
  }
  // What the reader had to change or could not keep is said once, in plain words, after the files open.
  let readingNotes = [];
  function noteFromReading(fileName, doc) {
    const m = doc.meta || {};
    const w = m.warnings || [];
    if (w.length) readingNotes.push('"' + fileName + '": ' + (m.warningCount || w.length) + (((m.warningCount || w.length) === 1) ? ' thing' : ' things') + ' in this file could not be kept exactly. ' + String(w[0].message || '').replace(/\s+$/, ''));
    else if (m.guess === 'low') readingNotes.push('"' + fileName + '" was read as ' + (doc.molecule === 'protein' ? 'a protein' : 'DNA') + ', which is a guess because it is very short.');
  }

  function push(t, i) {
    t.id = nextId++;
    t.space = activeSpace;
    if (t.doc && !t.callDoc) { const known = CB.docid.read(t.doc); t.seqId = known.id; t.parentId = known.parent; }       // the identifier the file carries, if any (opening never writes one)
    if (pinKey(t) && pins.has(pinKey(t))) t.pinned = true;
    tabs.push(t);
    activeId = t.id;
  }

  const PICK_AT = 8;                       // more records than this in one file: ask which to open
  let pendingPicks = [];
  async function resolvePicks() {
    const list = pendingPicks; pendingPicks = [];
    for (const p of list) {
      const r = await CB.views.askRecords({ fileName: p.f.name, records: p.entries });
      if (!r) continue;
      let opened = 0;
      for (const i of r.indices) {
        try {
          let doc = p.getDoc(i);
          nameFromFile(doc, p.f.name, p.entries.length === 1 ? 1 : 2);
          if (r.window && r.indices.length === 1) doc = CB.records.windowOf(doc, r.window.from, r.window.to);
          noteFromReading(p.f.name, doc);
          push({ name: doc.name || p.f.name, path: null, doc }, i); opened++;
        } catch (e) { refused.push(p.entries[i].name); }
      }
      if (opened) say(opened === 1 ? 'Opened 1 record from "' + p.f.name + '".' : 'Opened ' + opened + ' records from "' + p.f.name + '".');
    }
    render();
  }
  function addFiles(files) {
    refused = []; readingNotes = [];
    for (const f of files) addFile(f);
    if (pendingPicks.length) setTimeout(resolvePicks, 0);
    if (pendingAsks.length) setTimeout(resolveAsks, 0);
    render();
    if (readingNotes.length && !refused.length) say(readingNotes.slice(0, 2).join(' ') + (readingNotes.length > 2 ? ' (and ' + (readingNotes.length - 2) + ' more files with notes)' : ''));
    if (refused.length) say((refused.length === 1 ? '"' + refused[0] + '" is not a file CloneBio can open.' : refused.length + ' files are not ones CloneBio can open: ' + refused.slice(0, 3).map(n => '"' + n + '"').join(', ') + (refused.length > 3 ? '…' : '') + '.'));
  }

  // Right-click on a tab. Closing several at once leaves tabs with unsaved changes alone, except "Close all", which asks about each.
  function closeMany(list, askAboutUnsaved) {
    for (const t of list) {
      if (!tabs.includes(t)) continue;
      if (t.dirty && !askAboutUnsaved) continue;
      const before = tabs.length;
      closeTab(t.id);
      if (tabs.length === before) return;      // the person said no to one: stop there
    }
  }
  function pickMenu(x, y) {
    const list = pickedTabs(), n = list.length;
    CB.contextMenu.show([
      { label: 'Close ' + n + ' tabs', onClick: () => { picked.clear(); closeMany(list, true); } },
      ...(spaces.length > 1 ? [{ separator: true }, ...benchItems(list)] : []),
      { separator: true },
      { label: 'Clear selection', onClick: () => { picked.clear(); renderTabs(); } }
    ], x, y);
  }
  // Renaming edits the name in the tab itself. It is the sequence's own name, so it is saved with the file.
  let lastTabClick = { id: null, at: 0 };   // a second click on the same tab, soon after, renames it (a redraw can swallow 'dblclick')
  function renameTab(t) {
    const row = [...document.querySelectorAll('.sb-item')].find(r => r.querySelector('.sb-name') && r.title === (t.path || t.name));
    const label = row && row.querySelector('.sb-name');
    if (!label || label.querySelector('input')) return;
    const input = el('input', { className: 'sb-rename', type: 'text', value: t.name, maxLength: 60 });
    input.setAttribute('aria-label', 'Sequence name');
    label.textContent = ''; label.appendChild(input);
    input.focus(); input.select();
    let finished = false;
    const done = ok => {
      if (finished) return; finished = true;
      const name = input.value.trim();
      if (ok && name && name !== t.name) {
        t.name = name;
        if (t.bench && t.bench.setName) t.bench.setName(name); else if (t.doc) t.doc = Object.assign({}, t.doc, { name });
      }
      render();
    };
    input.onkeydown = e => { if (e.key === 'Enter') done(true); else if (e.key === 'Escape') done(false); e.stopPropagation(); };
    input.onblur = () => done(true);
    input.onclick = e => e.stopPropagation();
    input.ondblclick = e => e.stopPropagation();
  }
  function tabMenu(t, x, y) {
    const i = tabs.indexOf(t), saved = x => !x.dirty;
    CB.contextMenu.show([
      { label: 'Close', onClick: () => closeTab(t.id) },
      { label: 'Close Other Tabs', disabled: tabs.length < 2, onClick: () => closeMany(tabs.filter(x => x !== t), false) },
      { label: 'Close Tabs to the Right', disabled: i >= tabs.length - 1, onClick: () => closeMany(tabs.slice(i + 1), false) },
      { label: 'Close Saved Tabs', disabled: !tabs.some(saved), onClick: () => closeMany(tabs.filter(saved), false) },
      { separator: true },
      { label: 'Close All Tabs', onClick: () => closeMany(tabs.slice(), true) },
      ...(spaces.length > 1 ? [{ separator: true }, ...benchItems([t])] : []),
      { separator: true },
      { label: t.pinned ? 'Unpin' : 'Pin to the top', onClick: () => { t.pinned = !t.pinned; if (pinKey(t)) { if (t.pinned) { pins.add(pinKey(t)); if (t.seqId) pinIds.set(pinKey(t), t.seqId); } else { pins.delete(pinKey(t)); pinIds.delete(pinKey(t)); } saveDevice(); } render(); } },
      ...(t.doc ? [{ separator: true }, { label: 'Rename…', onClick: () => renameTab(t) }, { label: 'Save', hint: MOD + ' ⌥ S', onClick: () => saveActive(false) }, { label: 'Save As…', hint: MOD + ' ⇧ S', onClick: () => saveActive(true) }] : [])
    ], x, y);
  }
  function closeTab(id) {
    const i = tabs.findIndex(t => t.id === id);
    if (i < 0) return;
    const t = tabs[i];
    const empty = t.doc && !fileOf(t) && CB.store.drafts.isEmptyDoc(docOf(t));
    if (t.dirty && !empty && !window.confirm('"' + t.name + '" has changes that are not saved. Close it anyway?' + (t.draft ? '\n\nA copy stays in your Drafts folder.' : ''))) return;
    draftScheduler.cancel(t.id);
    if (Host.recovery && t.doc && t.dirty && fileOf(t)) Host.recovery.clear(fileOf(t));        // closed on purpose: the edits are let go
    if (Host.drafts && t.draft && empty) { Host.drafts.discard(t.draft); t.draft = null; }      // nothing was left in it
    reloadTimers.delete(t);
    if (t.bench) t.bench.destroy();
    if (t.host) t.host.remove();
    const space = t.space;
    tabs.splice(i, 1);
    picked.delete(id);
    if (activeId === id) {
      // the next tab on the SAME bench (never one from another bench, which would flick you across); none left means an empty bench
      const here = tabs.filter(x => x.space === space);
      const after = tabs.slice(i).find(x => x.space === space), before = tabs.slice(0, i).reverse().find(x => x.space === space);
      activeId = (after || before || here[0] || { id: null }).id;
      activeSpace = space;
    }
    render();
  }

  function step(delta) {
    if (tabs.length < 2) return;
    activeId = tabs[(activeIndex() + delta + tabs.length) % tabs.length].id;
    render();
  }

  function el(tag, props, children) {
    const n = document.createElement(tag);
    Object.assign(n, props || {});
    for (const c of children || []) n.appendChild(typeof c === 'string' ? document.createTextNode(c) : c);
    return n;
  }

  // ── the sidebar ──
  const ITEM_ICON = t => (t.gel ? 'gel' : t.cellcount ? 'cells' : t.gelimage ? 'gelimg' : t.alignment ? 'align' : t.cloning ? 'cloning' : t.sanger || t.trace ? 'trace' : t.doc && t.doc.molecule === 'protein' ? 'protein' : t.doc && t.doc.circular ? 'ring' : 'bar');
  const metaOf = t => {
    const d = t.doc ? (t.bench && t.bench.getDoc ? t.bench.getDoc() : t.doc) : t.callDoc;       // the open copy, so the length follows your edits
    if (d) return CloneBio.numfmt.format(d.seq.length) + (d.molecule === 'protein' ? ' aa' : ' bp');
    return t.gelimage && t.meta ? t.meta : t.gel ? 'simulation' : t.cellcount ? 'counter' : t.gelimage ? 'gel image' : t.alignment ? 'alignment' : t.cloning ? 'cloning' : t.sanger ? 'sanger reads' : '';
  };
  // Several tabs can be picked (Shift-click for a stretch, Cmd/Ctrl-click one at a time) to move or close them together.
  const picked = new Set(); let pickAnchor = null;
  const pickedTabs = () => tabs.filter(t => picked.has(t.id));
  const moveTabs = (list, spaceId) => { for (const t of list) { t.space = spaceId; if (activeId === t.id && spaceId !== activeSpace) activeId = null; } picked.clear(); render(); };
  const benchItems = (list) => spaces.filter(z => !list.every(t => t.space === z.id)).map(z => ({ label: 'Move to ' + z.name, onClick: () => moveTabs(list, z.id) }));
  function pickClick(t, e) {
    const here = tabs.filter(x => x.space === activeSpace && !x.pinned);
    if (e.shiftKey && pickAnchor != null && tabs.some(x => x.id === pickAnchor)) {
      const a = here.findIndex(x => x.id === pickAnchor), b = here.findIndex(x => x.id === t.id);
      if (a >= 0 && b >= 0) { picked.clear(); for (const x of here.slice(Math.min(a, b), Math.max(a, b) + 1)) picked.add(x.id); }
    } else {
      if (!picked.size && activeId != null) picked.add(activeId);        // the tab you are on joins the pick
      if (picked.has(t.id)) picked.delete(t.id); else picked.add(t.id);
      pickAnchor = t.id;
    }
    renderTabs();
  }
  // dropping tabs on the empty part of a bench's list moves them to the end of that bench
  const listDrop = $('tabbar');
  listDrop.addEventListener('dragover', e => { if ([...e.dataTransfer.types].includes('text/x-clonebio-tab')) e.preventDefault(); });
  listDrop.addEventListener('drop', e => {
    const list = e.dataTransfer.getData('text/x-clonebio-tab').split(',').map(Number).map(id => tabs.find(x => x.id === id)).filter(Boolean);
    if (!list.length) return;
    e.preventDefault();
    for (const m of list) { tabs.splice(tabs.indexOf(m), 1); m.space = activeSpace; }
    tabs.push(...list); picked.clear(); render();
  });
  function itemRow(t, compact) {
    const selected = t.id === activeId;
    const row = el('div', { className: (compact ? 'sb-pin' : 'sb-item') + (selected ? ' active' : ''), role: 'tab', tabIndex: selected ? 0 : -1, title: t.path || t.name, draggable: !compact });
    row.setAttribute('aria-selected', String(selected));
    row.appendChild(el('span', { className: 'sb-ico', innerHTML: window.CloneBioIcons[ITEM_ICON(t)] || '' }));
    row.appendChild(el('span', { className: 'sb-name', textContent: t.name }));
    if (!compact) {
      if (metaOf(t)) row.appendChild(el('span', { className: 'sb-meta', textContent: metaOf(t) }));
      if (t.dirty) { const dot = el('span', { className: 'dirty-dot', title: 'Unsaved changes' }); dot.setAttribute('aria-label', 'Unsaved changes'); row.appendChild(dot); }
      const x = el('button', { className: 'tab-close', type: 'button' });
      x.innerHTML = '<svg viewBox="0 0 12 12" width="9" height="9" aria-hidden="true"><path d="M2 2l8 8M10 2l-8 8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>';
      x.setAttribute('aria-label', 'Close ' + t.name);
      x.onclick = e => { e.stopPropagation(); closeTab(t.id); };
      row.appendChild(x);
    } else if (t.dirty) row.classList.add('dirty');
    if (picked.has(t.id) && picked.size > 1) row.classList.add('picked');
    row.onclick = e => { if (!compact && (e.shiftKey || e.metaKey || e.ctrlKey)) { pickClick(t, e); return; } picked.clear(); pickAnchor = t.id; activeId = t.id; const again = t.doc && !compact && lastTabClick.id === t.id && Date.now() - lastTabClick.at < 450 && !e.target.closest('.tab-close'); lastTabClick = { id: t.id, at: Date.now() }; render(); if (again) { lastTabClick = { id: null, at: 0 }; renameTab(t); } };
    row.onauxclick = e => { if (e.button === 1) closeTab(t.id); };
    // the keyboard: arrows move between the rows, Enter or Space opens one, Delete closes it
    row.onkeydown = e => {
      if (e.target !== row) return;
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); row.click(); }
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        const rows = [...document.querySelectorAll('.sb-item, .sb-pin')], k = rows.indexOf(row), nx = rows[k + (e.key === 'ArrowDown' ? 1 : -1)];
        if (nx) { rows.forEach(r => { r.tabIndex = -1; }); nx.tabIndex = 0; nx.focus(); }
      } else if ((e.key === 'Delete' || e.key === 'Backspace') && !compact) { e.preventDefault(); closeTab(t.id); }
    };
    row.oncontextmenu = e => {
      e.preventDefault();
      if (picked.size > 1 && picked.has(t.id)) { pickMenu(e.clientX, e.clientY); return; }
      picked.clear(); activeId = t.id; render(); tabMenu(t, e.clientX, e.clientY);
    };
    if (!compact) {
      row.ondragstart = e => { const ids = picked.has(t.id) && picked.size > 1 ? [...picked] : [t.id]; e.dataTransfer.setData('text/x-clonebio-tab', ids.join(',')); e.dataTransfer.effectAllowed = 'move'; };
      row.ondragover = e => { if ([...e.dataTransfer.types].includes('text/x-clonebio-tab')) { e.preventDefault(); row.classList.add('over'); } };
      row.ondragleave = () => row.classList.remove('over');
      row.ondrop = e => {
        row.classList.remove('over');
        const moving = e.dataTransfer.getData('text/x-clonebio-tab').split(',').map(Number).map(id => tabs.find(x => x.id === id)).filter(Boolean).filter(x => x !== t);
        if (!moving.length) return;
        e.preventDefault(); e.stopPropagation();
        for (const m of moving) tabs.splice(tabs.indexOf(m), 1);
        tabs.splice(tabs.indexOf(t), 0, ...moving);
        for (const m of moving) m.space = t.space;
        render();
      };
    }
    return row;
  }

  // ── the open tabs, and unsaved work kept as files ──
  // The list of open tabs is kept in device-state.json (which file each one is, not what is in it). A saved file is read again from where it
  // is at the next start. Unsaved work is never only in memory: a new document with content is a real file in the Drafts folder, and edits
  // to an existing file are kept as a recovery copy (see electron/drafts-host.js); both come back at the next start.
  const fileOf = t => t.savePath || t.path || null;
  const docOf = t => (t.bench && t.bench.getDoc ? t.bench.getDoc() : t.doc);
  const STUB_KINDS = ['gel', 'gelimage', 'alignment', 'cloning', 'cellcount', 'sanger'];
  let tabsTimer = 0;
  function tabRecords() {
    const records = [], kept = [];
    for (const t of tabs) {
      let rec = null;
      if (t.doc && !t.callDoc) {
        const file = fileOf(t), d = docOf(t);
        if (file) { rec = { kind: 'doc', path: file }; if (t.seqId) rec.seqId = t.seqId; }
        else if (t.draft) rec = { kind: 'doc', draft: t.draft };
        else if (!t.dirty && CB.store.drafts.isEmptyDoc(d)) rec = { kind: 'doc', blank: true, molecule: d.molecule, name: t.name };      // a new, empty sequence
      } else if (t.gelimage && (t.pending || (t.bench && t.bench.hasImage()))) rec = null;             // a picture is too big to keep here
      else { const k = STUB_KINDS.find(x => t[x]); if (k) rec = { kind: k, name: t.name }; }
      if (!rec) continue;
      rec.space = t.space; if (t.pinned && !rec.path) rec.pinned = true;
      records.push(rec); kept.push(t);
    }
    return { records, kept };
  }
  function saveTabs() {
    const { records, kept } = tabRecords();
    device.tabs = records; device.activeTab = kept.indexOf(activeTab()); device.tabsSaved = true;
    device.activeSpace = activeSpace;
    CB.libraryStore.touchDevice();
  }
  const scheduleTabs = () => { clearTimeout(tabsTimer); tabsTimer = setTimeout(saveTabs, 500); };

  const draftScheduler = CB.store.drafts.createScheduler({ now: () => Date.now() }, id => { const t = tabs.find(x => x.id === id); if (t) writeUnsaved(t); });
  let draftWarned = false;
  async function writeUnsaved(t) {
    if (!t.doc || !t.dirty || !Host.drafts || !Host.recovery || t.callDoc) return;
    const cur = docOf(t), file = fileOf(t);
    try {
      if (file) await Host.recovery.write({ path: file, text: CB.formats.writeGenBank(cur), dirtySince: t.dirtySince });
      else if (!CB.store.drafts.isEmptyDoc(cur)) {
        if (!t.draftId) t.draftId = t.seqId || ids.next();
        if (!t.seqId) t.seqId = t.draftId;                   // the draft file carries it, and a Save As keeps it
        const res = await Host.drafts.write({ path: t.draft || null, name: cur.name, text: CB.formats.writeGenBank(CB.store.drafts.stampNew(cur, t.draftId, new Date().toISOString())) });
        const first = !t.draft;
        t.draft = res.path;
        if (first) { scheduleTabs(); offerDraftsFolder(); }
      }
      draftWarned = false;
    } catch (e) {
      if (!draftWarned) { draftWarned = true; say('CloneBio could not keep a copy of "' + t.name + '" for the next start. Save it to a file so nothing is lost.'); }
    }
  }
  // the first time a draft exists, its folder is shown beside the bench so the person sees it
  async function offerDraftsFolder() {
    if (device.window.draftsOffered || !Host.drafts || !Host.folderModel) return;
    device.window.draftsOffered = true; CB.libraryStore.touchDevice();
    try {
      const r = await Host.drafts.folder();
      const sp = spaceOf(activeSpace);
      if (r && !spaces.some(z => (z.folders || []).some(x => x.rootId === r.rootId))) { setFolders(sp, folderRoots(sp).concat([r])); saveDevice(); currentFolder = null; render(); }
    } catch (_) { /* the draft is still a file; it just is not listed */ }
  }
  // what the desktop needs to know for the question at quit: how many existing files have edits that are not saved
  let lastDirty = '';
  function reportDirty() {
    const list = tabs.filter(t => t.doc && t.dirty && fileOf(t));
    const key = JSON.stringify([list.length, list.map(t => t.name)]);
    if (key !== lastDirty) { lastDirty = key; Host.setDirty({ count: list.length, names: list.map(t => t.name) }); }
  }
  function touchUnsaved() {
    for (const t of tabs) { if (t.doc && t.dirty) { if (!t.dirtySince) t.dirtySince = new Date().toISOString(); draftScheduler.touch(t.id, (docOf(t).seq || '').length); } else if (t.dirtySince) t.dirtySince = null; }
    reportDirty();
  }
  async function flushUnsavedNow() {
    draftScheduler.flushAll();
    await Promise.all(tabs.filter(t => t.doc && t.dirty).map(writeUnsaved));
    saveTabs();
    await CB.libraryStore.flush();
  }
  async function saveAll() {
    for (const t of tabs.filter(x => x.doc && x.dirty && fileOf(x))) { activeId = t.id; render(); await saveActive(false); }
    return tabs.filter(t => t.doc && t.dirty && fileOf(t)).length;
  }
  Host.onFlushDrafts(async () => { try { await flushUnsavedNow(); } finally { Host.reportFlushed(); } });
  Host.onSaveAll(async () => { let left = 1; try { left = await saveAll(); } finally { Host.reportSavedAll(left); } });

  // A saved file that was open at the last quit is read again from where it is, not from a stored copy, so a change made by another
  // program in the meantime is what the tab shows. A copy kept with unsaved edits stays as it was. If the file is gone, the stored copy
  // is the only one left, so the tab comes back marked unsaved.
  async function docFromDisk(path, fileName) {
    if (!Host.reopenFile) return null;
    try {
      const f = await Host.reopenFile(path);
      if (!f || f.error || !f.bytes) return null;
      const r = CB.formats.parse(f.name || fileName, f.bytes);
      if (r.format === 'trace' || !r.docs || r.docs.length !== 1) return null;
      nameFromFile(r.docs[0], f.name || fileName, 1);
      return r.docs[0];
    } catch (_) { return null; }
  }
  const stubName = k => ({ gel: 'Simulate Gel', gelimage: 'Gel image', alignment: 'Alignment', cloning: 'Cloning wizards', cellcount: 'Cell Counter', sanger: 'Sanger reads' }[k] || k);
  const baseName = p => String(p).split(/[\\/]/).pop();
  const validSpace = id => (spaces.some(z => z.id === id) ? id : spaces[0].id);
  // a tab from a recovery copy: the edits, unsaved, on the file they belong to
  function tabFromRecovery(rc) {
    const r = CB.formats.parse('x.gb', new TextEncoder().encode(rc.text));
    const doc = r.docs[0];
    nameFromFile(doc, baseName(rc.path), 1);
    return { name: doc.name, path: rc.path, doc, dirty: true, startDirty: true, restoredEdits: true };
  }
  async function restoreTabs() {
    const recs = Host.recovery ? await Host.recovery.scan().catch(() => []) : [];
    const byPath = new Map(recs.map(r => [r.path, r])), used = new Set(), made = [];
    let revived = 0;
    for (const r of device.tabs) {
      let t = null;
      try {
        if (r.kind === 'doc' && r.path) {
          const rc = byPath.get(r.path);
          if (rc) {
            used.add(rc.path); t = tabFromRecovery(rc); revived++;
            if (rc.choice === 'both') { const disk = await docFromDisk(r.path, baseName(r.path)); if (disk) { const o = { name: disk.name + ' (on disk)', path: null, doc: disk }; push(o, 0); o.space = validSpace(r.space); made.push({ rec: null, tab: o }); } }
          } else {
            let at = r.path, doc = await docFromDisk(at, baseName(at));
            // the file is not where it was: if it carries an identifier, it may have been moved or renamed while the app was closed
            if (!doc && r.seqId && Host.identity) {
              const m = await Host.identity.resolve({ seqId: r.seqId, path: r.path }).catch(() => null);
              if (m && m.path && m.path !== r.path) { const d2 = await docFromDisk(m.path, baseName(m.path)); if (d2) { doc = d2; at = m.path; movePin(r.path, m.path); } }
            }
            if (doc) t = { name: doc.name, path: at, doc }; else lostFiles.push(baseName(r.path));
          }
        } else if (r.kind === 'doc' && r.draft) {
          const doc = await docFromDisk(r.draft, baseName(r.draft));
          if (doc) { t = { name: doc.name, path: null, doc, draft: r.draft, dirty: true, startDirty: true }; revived++; } else lostFiles.push(baseName(r.draft));
        } else if (r.kind === 'doc' && r.blank) {
          const protein = r.molecule === 'protein', nm = r.name || (protein ? 'Untitled protein' : 'Untitled');
          t = { name: nm, path: null, doc: CB.formats.makeDoc({ name: nm.replace(/\s+/g, '_'), molecule: protein ? 'protein' : 'DNA', seq: '', circular: false }) };
        } else if (STUB_KINDS.includes(r.kind)) t = { name: r.name || stubName(r.kind), path: null, [r.kind]: true };
      } catch (_) { t = null; }
      if (!t) continue;
      push(t, 0);
      t.space = validSpace(r.space); if (r.pinned) t.pinned = true;
      made.push({ rec: r, tab: t });
    }
    // edits that were kept for files no tab was open on (a crash before the tab list was written)
    for (const rc of recs) if (!used.has(rc.path)) { const t = tabFromRecovery(rc); push(t, 0); t.space = activeSpace; revived++; made.push({ rec: null, tab: t }); }
    const want = device.activeTab >= 0 ? device.tabs[device.activeTab] : null;
    const a = want ? (made.find(m => m.rec === want) || {}).tab : null;
    if (a) { activeId = a.id; activeSpace = a.space; } else activeId = null;
    if (revived) restoredNote = revived === 1 ? 'Your unsaved work from last time is back.' : revived + ' documents with unsaved work from last time are back.';
  }
  let restoredNote = '';
  // a pinned file that was moved while the app was closed is found again by its identifier
  function movePin(from, to) {
    if (!pins.has(from)) return false;
    pins.delete(from); pins.add(to);
    if (pinIds.has(from)) { pinIds.set(to, pinIds.get(from)); pinIds.delete(from); }
    saveDevice();
    return true;
  }
  async function resolvePins() {
    if (!Host.identity || !pinIds.size) return;
    let changed = false;
    for (const [p, id] of [...pinIds].slice(0, 30)) {
      const m = await Host.identity.resolve({ seqId: id, path: p }).catch(() => null);
      if (m && m.via === 'id' && m.path !== p && movePin(p, m.path)) { changed = true; for (const t of tabs) if (t.path === p) { t.path = m.path; t.pinned = true; } }
    }
    if (changed) { saveDevice(); render(); }
  }
  // If the one-time rescue could not finish (it changed nothing), the old session is still read as before, so nothing is hidden from the person.
  async function restoreLegacySession() {
    const st = Host.legacy && Host.legacy.session ? Host.legacy.session() : null;
    if (!st || !Array.isArray(st.items)) return;
    for (const it of st.items) {
      let t;
      if (it.k === 'doc') {
        t = { name: it.name, path: it.path, doc: it.doc, dirty: !!it.dirty, startDirty: !!it.dirty };
        if (it.path && !it.dirty) {
          const fresh = await docFromDisk(it.path, it.name);
          if (fresh) { t.doc = fresh; t.name = fresh.name || it.name; }
          else if (Host.reopenFile) { t.dirty = true; t.startDirty = true; lostFiles.push(it.name); }     // the file is gone: this copy is all there is
        }
      } else t = { name: it.name, path: null, [it.k]: true };
      push(t, 0);
      t.space = spaces.some(z => z.id === it.space) ? it.space : spaces[0].id;
    }
    const a = tabs[st.active];
    if (a) { activeId = a.id; activeSpace = a.space; } else { activeId = null; if (spaces.some(z => z.id === st.activeSpace)) activeSpace = st.activeSpace; }
  }
  const lostFiles = [];
  // a folder bench is listed again at each start; a folder that has gone keeps its bench, with the folder remembered and a way to find it again
  async function restoreFolders() {
    if (!Host.reopenFolders || !Host.folderModel) return;
    for (const z of spaces) {
      if (!z.folders || !z.folders.length) continue;
      try {
        const roots = await Host.reopenFolders(z.folders);
        z.folder = Host.folderModel(roots);
        z.folders = roots.map(r => ({ rootId: r.rootId, path: r.path }));
      } catch (_) { /* the bench opens without its folder */ }
    }
  }
  function renderTabs() {
    scheduleTabs(); touchUnsaved();
    const sp = spaceOf(activeSpace);
    $('sidebar').style.setProperty('--space-c', sp.color);
    syncFolderPane();
    $('sb-space-name').textContent = sp.name;
    $('topbar').classList.toggle('no-tabs', tabs.length === 0);
    const here = tabs.filter(t => t.space === sp.id);
    const bar = $('tabbar'), pinBox = $('sb-pinned');
    bar.textContent = ''; pinBox.textContent = '';
    const pinnedHere = here.filter(t => t.pinned);
    pinBox.hidden = !pinnedHere.length;
    for (const t of pinnedHere) pinBox.appendChild(itemRow(t, true));
    for (const t of here.filter(t => !t.pinned)) {
      const row = itemRow(t, false);
      bar.appendChild(row);
      if (t.id === activeId) requestAnimationFrame(() => row.scrollIntoView({ block: 'nearest' }));
    }
    if (!here.length) bar.appendChild(el('p', { className: 'sb-empty', textContent: 'Nothing open on this bench yet. Open a file or press + to start a sequence.' }));
    renderSpaces();
  }

  // the dots at the bottom of the sidebar switch between spaces
  function renderSpaces() {
    const box = $('sb-spaces');
    box.textContent = '';
    for (const sp of spaces) {
      const b = el('button', { className: 'sb-dot' + (sp.id === activeSpace ? ' on' : ''), type: 'button', title: sp.name, role: 'tab' });
      b.setAttribute('aria-label', 'Bench ' + sp.name); b.setAttribute('aria-selected', String(sp.id === activeSpace));
      b.style.setProperty('--c', sp.color);
      const count = tabs.filter(t => t.space === sp.id).length;
      if (count) b.dataset.count = count;
      b.onclick = () => switchSpace(sp.id);
      b.oncontextmenu = e => { e.preventDefault(); spaceMenu(sp, e.clientX, e.clientY); };
      // dragging tabs over a bench's dot: hold for a moment and that bench opens under them, so they can be dropped into its list
      b.ondragover = e => {
        if (![...e.dataTransfer.types].includes('text/x-clonebio-tab')) return;
        e.preventDefault(); b.classList.add('drop');
        if (sp.id !== activeSpace && !b._hover) b._hover = setTimeout(() => { b._hover = 0; if (b.classList.contains('drop')) switchSpace(sp.id); }, 380);
      };
      b.ondragleave = () => { b.classList.remove('drop'); clearTimeout(b._hover); b._hover = 0; };
      b.ondrop = e => { b.classList.remove('drop'); clearTimeout(b._hover); b._hover = 0; const list = e.dataTransfer.getData('text/x-clonebio-tab').split(',').map(Number).map(id => tabs.find(x => x.id === id)).filter(Boolean); if (list.length) { e.preventDefault(); moveTabs(list, sp.id); } };
      box.appendChild(b);
    }
    const add = el('button', { className: 'sb-dot add', type: 'button', title: 'New bench', textContent: '+' });
    add.setAttribute('aria-label', 'New bench');
    add.onclick = newBench;
    box.appendChild(add);
  }
  // Two-finger swipe (or a sideways mouse wheel) over the sidebar moves between benches.
  //  - A trackpad gesture is the run of wheel events up to a 0.2 s pause. The bench it started on is fixed for the whole gesture. The
  //    lists follow your fingers side by side and the whole sidebar's colour fades from one bench's to the other's; when you let go,
  //    past a third of the way the new bench is chosen at once and slides the rest of the way in (it is usable straight away).
  //  - Making a bench takes TWO separate swipes past the LAST bench. The first only shows the lab-bench card ("Swipe again", it resists and
  //    springs back, and stays armed for ARM_MS). The second, a new gesture inside that window, fills the bench by distance; when full a new
  //    bench is made. A gesture is told from the momentum tail of the one before it (see `lock`), so one flick can never do both.
  //  - A mouse wheel does not drag anything: one notch, one bench.
  const PUSH_PX = 700, PUSH_CAP = 25;
  const SW = { phase: 'idle', i0: 0, px: 0, push: null, done: false, last: 0, timer: 0, gen: 0, lock: false, prevAbs: 0, prevSign: 0, fill: false, armedUntil: 0, armTimer: 0 };
  const ARM_MS = 3000;
  const armed = () => Date.now() < SW.armedUntil;
  let noSlide = false;
  const sidebarEl = () => document.getElementById('sidebar');
  const scrollEl = () => document.querySelector('#sidebar .sb-scroll:not(.bench-peek-clone)');
  const EASE = 'cubic-bezier(.2,.8,.2,1)';
  function chargeUi() {
    let box = document.getElementById('bench-charge');
    if (!box) {
      box = el('div', { id: 'bench-charge', className: 'bench-charge' });
      // a little lab bench: a table with a round flask, a conical flask and a test tube on it
      const bench = '<rect x="3" y="36" width="58" height="6" rx="2.5"/><rect x="9" y="42" width="5" height="11" rx="1.5"/><rect x="50" y="42" width="5" height="11" rx="1.5"/><rect x="14" y="47" width="36" height="3" rx="1.5"/><circle cx="17" cy="27" r="8"/><rect x="14.2" y="14" width="5.6" height="7" rx="1.5"/><path d="M34 22l-6.5 14h21L42 22z"/><rect x="33.5" y="13" width="8.5" height="9" rx="1.5"/><rect x="52" y="10" width="7" height="26" rx="3.5"/>';
      box.innerHTML = '<span class="bc-badge" aria-hidden="true"></span><svg class="bc-bench" viewBox="0 0 64 54" aria-hidden="true"><defs><clipPath id="bc-clip"><rect class="bc-clip" x="0" y="0" width="0" height="54"/></clipPath></defs><g class="bc-base">' + bench + '</g><g class="bc-on" clip-path="url(#bc-clip)">' + bench + '</g></svg><span class="bc-text">Keep swiping for a new bench</span>';
      sidebarEl().appendChild(box);
    }
    return box;
  }
  function hideCharge(done) {
    const box = document.getElementById('bench-charge'), sc = scrollEl();
    if (sc) { sc.style.transition = 'transform .3s ' + EASE; sc.style.transform = ''; }
    if (box) { box.style.transform = box.style.opacity = ''; box.classList.toggle('done', !!done); box.classList.remove('on'); setTimeout(() => box.classList.remove('done'), 600); }
    SW.push = null;
  }
  const ARM_TEXT = 'Swipe again to add a bench';
  // the card at rest: "armed", waiting for the second swipe (the list springs back). `extend` restarts the window.
  function showArmed(extend) {
    const box = chargeUi(), sc = scrollEl();
    if (extend) SW.armedUntil = Date.now() + ARM_MS;
    clearTimeout(SW.armTimer); SW.armTimer = setTimeout(expireArm, Math.max(0, SW.armedUntil - Date.now()));
    box.classList.add('on'); box.classList.remove('full', 'done');
    const clip = box.querySelector('.bc-clip'); if (clip) clip.setAttribute('width', '0');
    const txt = box.querySelector('.bc-text'); if (txt) txt.textContent = ARM_TEXT;
    box.style.transform = box.style.opacity = '';
    if (sc) { sc.style.transition = 'transform .3s ' + EASE; sc.style.transform = ''; }
    SW.push = null;
  }
  function expireArm() {
    if (SW.phase === 'drag' && SW.push) { SW.armTimer = setTimeout(expireArm, 500); return; }          // never pull the card away mid-swipe
    disarm();
  }
  function disarm() { clearTimeout(SW.armTimer); SW.armedUntil = 0; if (!SW.push) hideCharge(false); }
  function pushPastEnd(dx, cap, fill) {
    const box = chargeUi();
    if (!SW.push) { if (dx <= 0) return; box.classList.add('on'); SW.push = { amount: 0 }; }
    SW.push.amount = Math.max(0, SW.push.amount + Math.max(-cap, Math.min(cap, dx)));
    const amt = SW.push.amount, sc = scrollEl(), clip = box.querySelector('.bc-clip'), txt = box.querySelector('.bc-text');
    if (!fill) {                                                      // first swipe: only the card, and the list resists
      const r = Math.min(1, amt / 150);
      if (clip) clip.setAttribute('width', '0'); if (txt) txt.textContent = ARM_TEXT; box.classList.remove('full');
      if (sc) { sc.style.transition = 'none'; sc.style.transform = 'translateX(' + (-r * 24) + 'px)'; }
      box.style.transform = 'translateX(' + ((1 - r) * 60) + 'px)'; box.style.opacity = String(0.3 + 0.7 * r);
      return;
    }
    if (amt === 0) { showArmed(false); return; }
    const frac = Math.min(1, amt / PUSH_PX);
    if (clip) clip.setAttribute('width', String(frac * 64));
    box.classList.toggle('full', frac >= 1);
    if (txt) txt.textContent = frac >= 1 ? 'New bench!' : 'Keep swiping for a new bench';
    if (sc) { sc.style.transition = 'none'; sc.style.transform = 'translateX(' + (-frac * 56) + 'px)'; }
    box.style.transform = 'translateX(' + ((1 - frac) * 60) + 'px)'; box.style.opacity = String(0.3 + 0.7 * frac);
    if (frac >= 1 && !SW.done) { SW.done = true; hideCharge(true); newBench(); }
  }
  // the other bench's list, a copy of the real one (so type, spacing and heights match exactly), laid out as renderTabs lays out a bench
  function peekFor(nb) {
    const sc = scrollEl();
    let pk = document.getElementById('bench-peek');
    if (pk && pk.dataset.k === nb.id) return pk;
    if (pk) pk.remove();
    pk = sc.cloneNode(true); pk.id = 'bench-peek'; pk.className = 'sb-scroll bench-peek-clone'; pk.dataset.k = nb.id; pk.setAttribute('aria-hidden', 'true');
    pk.querySelectorAll('[id]').forEach(n => n.removeAttribute('id'));
    pk.querySelectorAll('.folder-pane, .bench-charge').forEach(n => n.remove());
    const label = pk.querySelector('.sb-label'); if (label) label.textContent = nb.name;
    const here = tabs.filter(t => t.space === nb.id), pinBox = pk.querySelector('.sb-pinned'), list = pk.querySelector('.sb-list');
    if (pinBox) { pinBox.textContent = ''; const pinned = here.filter(t => t.pinned); pinBox.hidden = !pinned.length; for (const t of pinned) pinBox.appendChild(itemRow(t, true)); }
    if (list) {
      list.textContent = '';
      for (const t of here.filter(t => !t.pinned)) list.appendChild(itemRow(t, false));
      if (!here.length) list.appendChild(el('p', { className: 'sb-empty', textContent: 'Nothing open on this bench yet. Open a file or press + to start a sequence.' }));
    }
    sc.after(pk);
    return pk;
  }
  function placeLike(node, sc) { node.style.left = sc.offsetLeft + 'px'; node.style.top = sc.offsetTop + 'px'; node.style.width = sc.offsetWidth + 'px'; node.style.height = sc.offsetHeight + 'px'; }
  // the whole sidebar's colour (its top row, tint and dots included) fades between the two benches' colours as the lists slide
  function tint(a, b, p) { const sb = sidebarEl(); sb.style.transition = 'none'; sb.style.setProperty('--space-c', 'color-mix(in srgb, ' + a + ' ' + Math.round((1 - p) * 100) + '%, ' + b + ')'); }
  function dragTo(i, px) {
    const sc = scrollEl(), W = sc.offsetWidth, side = Math.sign(px), nb = spaces[i + side];
    sc.style.transition = 'none';
    if (!nb) { sc.style.transform = 'translateX(' + (-side * Math.min(30, Math.abs(px) * 0.25)) + 'px)'; return; }     // nothing further that way
    const pk = peekFor(nb); placeLike(pk, sc);
    pk.style.transition = 'none'; sc.style.transform = 'translateX(' + (-px) + 'px)'; pk.style.transform = 'translateX(' + (side * W - px) + 'px)';
    tint(spaces[i].color, nb.color, Math.min(1, Math.abs(px) / W));
  }
  function resetLook() {
    const pk = document.getElementById('bench-peek'), sc = scrollEl(), sb = sidebarEl();
    if (pk) pk.remove();
    const old = document.getElementById('bench-old'); if (old) old.remove();
    if (sc) { sc.style.transition = ''; sc.style.transform = ''; sc.style.background = ''; sc.classList.remove('slide-next', 'slide-prev'); }
    sb.style.transition = ''; sb.style.setProperty('--space-c', spaceOf(activeSpace).color);
  }
  function springBack() {
    const sc = scrollEl(), pk = document.getElementById('bench-peek'), sb = sidebarEl();
    sc.style.transition = 'transform .3s ' + EASE; sc.style.transform = '';
    if (pk) { pk.style.transition = 'transform .3s ' + EASE; pk.style.transform = 'translateX(' + (Math.sign(SW.px) * sc.offsetWidth) + 'px)'; }
    sb.style.transition = 'background .3s'; sb.style.setProperty('--space-c', spaceOf(activeSpace).color);
    const g = SW.gen;
    setTimeout(() => { if (g === SW.gen && SW.phase === 'settle') { resetLook(); SW.phase = 'idle'; } }, 330);
  }
  // the new bench is chosen right now (its dots and list are live at once) and its list finishes sliding in over the old one
  function commit(i, px) {
    const sc = scrollEl(), W = sc.offsetWidth, side = Math.sign(px), nb = spaces[i + side], sb = sidebarEl();
    const old = sc.cloneNode(true); old.id = 'bench-old'; old.className = 'sb-scroll bench-peek-clone';
    old.querySelectorAll('[id]').forEach(n => n.removeAttribute('id')); old.querySelectorAll('.bench-charge').forEach(n => n.remove());
    placeLike(old, sc); old.style.transition = 'none'; old.style.transform = 'translateX(' + (-px) + 'px)';
    sc.after(old);
    const pk = document.getElementById('bench-peek'); if (pk) pk.remove();
    sc.style.transition = 'none'; sc.style.transform = 'translateX(' + (side * W - px) + 'px)';
    noSlide = true; switchSpace(nb.id); noSlide = false;
    void sc.offsetWidth;
    sc.style.transition = old.style.transition = 'transform .3s ' + EASE;
    sc.style.transform = ''; old.style.transform = 'translateX(' + (-side * W) + 'px)';
    sb.style.transition = 'background .3s'; sb.style.setProperty('--space-c', nb.color);
    const g = SW.gen;
    setTimeout(() => { old.remove(); if (g !== SW.gen) return; sc.style.transition = ''; if (SW.phase === 'settle') SW.phase = 'idle'; sb.style.transition = ''; }, 330);
  }
  function release() {
    const i = SW.i0, px = SW.px, W = scrollEl().offsetWidth, g = ++SW.gen;
    SW.phase = 'settle'; SW.lock = true;                                                 // whatever still arrives is the tail of this swipe until proven otherwise
    if (SW.pushing && SW.push) {
      if (SW.fill) showArmed(false);                                                     // an unfinished second swipe: card stays, bar empties
      else if (SW.push.amount >= 40) showArmed(true);                                    // a real first swipe: armed
      else hideCharge(false);
    }
    clearTimeout(SW.watchdog); SW.watchdog = setTimeout(() => { if (g === SW.gen) { resetLook(); SW.phase = 'idle'; } }, 900);       // whatever happens, nothing stays stuck
    const nb = spaces[i + Math.sign(px)];
    if (SW.pushing) setTimeout(() => { if (g === SW.gen && SW.phase === 'settle') { resetLook(); SW.phase = 'idle'; } }, 320);
    else if (nb && Math.abs(px) >= W * 0.33) commit(i, px);
    else if (Math.abs(px) > 0 || document.getElementById('bench-peek')) springBack();
    else { resetLook(); SW.phase = 'idle'; }
    SW.px = 0; SW.pushing = false;
  }
  sidebarEl().addEventListener('scroll', e => { e.currentTarget.scrollLeft = 0; });
  let mouseAt = 0, mouseSpent = false;
  sidebarEl().addEventListener('wheel', e => {
    // shift + wheel is a sideways wheel too
    const dx = e.deltaX || (e.shiftKey ? e.deltaY : 0);
    if (!dx || (e.deltaX && Math.abs(e.deltaX) <= Math.abs(e.deltaY))) return;
    e.preventDefault();
    const now = Date.now();
    const mouse = e.deltaMode !== 0 || e.shiftKey || (e.wheelDeltaX && e.wheelDeltaX % 120 === 0);
    if (mouse) {
      const i = spaces.findIndex(z => z.id === activeSpace), step = Math.sign(dx) * 120;
      if (now - mouseAt > 400) mouseSpent = false; mouseAt = now;
      if (mouseSpent || SW.phase === 'settle') return;
      if (i === spaces.length - 1 && step > 0) {
        clearTimeout(SW.timer);
        if (!armed()) { showArmed(true); mouseSpent = true; return; }                  // first burst only arms; it needs a pause and a second burst
        SW.fill = true; pushPastEnd(step, 120, true); if (SW.done) { SW.done = false; mouseSpent = true; }
        SW.timer = setTimeout(() => { if (SW.push) showArmed(false); }, 900); return;
      }
      if (SW.push) hideCharge(false);
      disarm();
      const k = i + Math.sign(step);
      if (k >= 0 && k < spaces.length) { mouseSpent = true; switchSpace(spaces[k].id); setTimeout(() => { mouseSpent = false; }, 250); }
      return;
    }
    const abs = Math.abs(dx), gap = now - SW.last, prev = SW.prevAbs, flipped = Math.sign(dx) !== SW.prevSign;
    SW.prevAbs = abs; SW.prevSign = Math.sign(dx);
    if (SW.lock) {                                                                       // the tail of the last swipe: events that only fade, with no pause, are momentum
      if (gap >= 110 || (flipped && abs >= 4)) SW.lock = false;                          // only a real pause (the tail has died and fingers came back) or a clear reversal is a new swipe; jitter in a long flick never is
      else { SW.last = now; return; }
    }
    if (SW.phase === 'settle') {                                                         // a new swipe while the last bench is still sliding in: finish that at once, so you can swipe straight back
      clearTimeout(SW.watchdog); resetLook(); SW.phase = 'idle'; SW.last = 0;
    }
    if (SW.phase === 'idle') {                                                         // a new gesture starts here
      SW.gen++; clearTimeout(SW.watchdog);
      SW.phase = 'drag'; SW.i0 = spaces.findIndex(z => z.id === activeSpace); SW.px = 0; SW.done = false;
      SW.pushing = SW.i0 === spaces.length - 1 && dx > 0;                               // started on the last bench, going on past it
      SW.fill = SW.pushing && armed();                                                   // second swipe fills, first only arms
      if (!SW.pushing) disarm();
    }
    SW.last = now;
    const W = scrollEl().offsetWidth;
    if (SW.pushing) { if (!SW.done) pushPastEnd(dx, PUSH_CAP, SW.fill); }
    else { SW.px = Math.max(-W, Math.min(W, SW.px + dx)); dragTo(SW.i0, SW.px); }
    // Lifting your fingers sends no event, only the trailing flick dies away. So the swipe is over a moment after the last event: very soon
    // once the flick has faded to almost nothing, a little later while it is still moving. Pushing past the last bench holds its progress longer.
    // (once it is past the point where the new bench will be chosen there is no reason to wait for the tail of the flick)
    const past = !SW.pushing && spaces[SW.i0 + Math.sign(SW.px)] && Math.abs(SW.px) >= W * 0.33;
    clearTimeout(SW.timer);
    if (past) { release(); return; }                                                     // far enough: choose the bench now, the rest of the flick is ignored
    SW.timer = setTimeout(release, SW.pushing ? (SW.fill ? 260 : 130) : Math.abs(dx) <= 4 ? 70 : 150);
  }, { passive: false });
  function switchSpace(id) {
    if (id === activeSpace) { renameSpace(id); return; }
    disarm();
    spaceOf(activeSpace).last = activeId;
    const dir = spaces.findIndex(z => z.id === id) > spaces.findIndex(z => z.id === activeSpace) ? 'next' : 'prev';
    activeSpace = id;
    const sp = spaceOf(id);
    const mine = tabs.filter(t => t.space === id);
    activeId = (mine.find(t => t.id === sp.last) || mine[0] || { id: null }).id;
    render();
    // the list slides in from the side you moved towards
    const sc = document.querySelector('#sidebar .sb-scroll');
    if (sc && !noSlide) { sc.classList.remove('slide-next', 'slide-prev'); void sc.offsetWidth; sc.classList.add('slide-' + dir); }
  }
  function newBench() {
    clearTimeout(SW.armTimer); SW.armedUntil = 0;
    const id = ids.next();
    spaces.push({ id, name: 'Bench ' + (spaces.length + 1), color: BENCH_COLOURS[(spaces.length * 3 + 7) % 16], folders: [] });
    saveSpaces();
    spaceOf(activeSpace).last = activeId;
    activeSpace = id; activeId = null;
    render();
    renameSpace(id);
  }
  // the space's name is edited where it is shown
  function renameSpace(id) {
    const sp = spaceOf(id), label = $('sb-space-name');
    if (label.querySelector('input')) return;
    const input = el('input', { className: 'sb-rename', type: 'text', value: sp.name, maxLength: 28 });
    input.setAttribute('aria-label', 'Bench name');
    label.textContent = ''; label.appendChild(input);
    input.focus(); input.select();
    let finished = false;
    const done = ok => { if (finished) return; finished = true; if (ok && input.value.trim()) { sp.name = input.value.trim(); saveSpaces(); } renderTabs(); };
    input.onkeydown = e => { if (e.key === 'Enter') done(true); else if (e.key === 'Escape') done(false); e.stopPropagation(); };
    input.onblur = () => done(true);
  }
  // a small palette of colours, light to dark, for the bench
  function pickSpaceColour(sp, x, y) {
    const old = document.getElementById('space-colour'); if (old) old.remove();
    const box = el('div', { id: 'space-colour', className: 'space-colour' });
    box.style.left = Math.min(x, innerWidth - 230) + 'px'; box.style.top = Math.min(y, innerHeight - 140) + 'px';
    const sw = el('div', { className: 'sc-swatches' });
    for (const c of BENCH_COLOURS) {
      const b = el('button', { type: 'button', className: 'sc-sw' + (sp.color === c ? ' on' : '') });
      b.style.background = c; b.setAttribute('aria-label', 'Colour ' + c);
      b.onclick = () => { sp.color = c; saveSpaces(); renderTabs(); box.remove(); }; sw.appendChild(b);
    }
    box.appendChild(sw); document.body.appendChild(box);
    setTimeout(() => document.addEventListener('mousedown', function off(e) { if (!box.contains(e.target)) { box.remove(); document.removeEventListener('mousedown', off); } }), 0);
  }
  function spaceMenu(sp, x, y) {
    CB.contextMenu.show([
      { label: 'Rename bench', onClick: () => { if (sp.id !== activeSpace) switchSpace(sp.id); renameSpace(sp.id); } },
      { label: 'Change colour', onClick: () => pickSpaceColour(sp, x, y) },
      { label: 'Add a folder…', onClick: () => addFolderToBench(sp) },
      { separator: true },
      { label: 'Delete bench', disabled: spaces.length < 2, onClick: () => deleteSpace(sp) }
    ], x, y);
  }
  function deleteSpace(sp) {
    if (spaces.length < 2) return;
    const rest = spaces.filter(z => z.id !== sp.id);
    for (const t of tabs) if (t.space === sp.id) t.space = rest[0].id;      // its items move to the first bench
    spaces = rest; saveSpaces();
    if (activeSpace === sp.id) { activeSpace = rest[0].id; activeId = (tabs.find(t => t.space === activeSpace) || { id: null }).id; }
    render();
  }

  function setSidebar(open) {
    $('app').classList.toggle('sb-closed', !open);
    CB.libraryStore.local.set('sidebar', open);
  }
  const sidebarOpen = () => !$('app').classList.contains('sb-closed');

  // ── folder pane ──
  // A bench can show one or more folders of the person's own files. What is in them is listed by the main process, a page at a time, and
  // changes made by other programs arrive as events.
  let currentFolder = null;
  const folderAside = $('folder-pane');
  const entryIsTab = (e, t) => (e.path ? t.path === e.path || t.savePath === e.path : t.name === e.name.replace(/\.[A-Za-z0-9]+$/, '') || t.name === e.name);
  const readEntry = (model, e) => model.read(e.rootId, e.rel);
  function folderRoots(sp) { return (sp && sp.folder ? sp.folder.roots : []); }
  const absPath = (rootId, rel) => { for (const z of spaces) for (const r of folderRoots(z)) if (r.rootId === rootId) return r.path + (rel ? (Host.platform === 'win32' ? '\\' : '/') + rel.split('/').join(Host.platform === 'win32' ? '\\' : '/') : ''); return null; };
  function setFolders(sp, roots) {
    sp.folders = roots.map(r => ({ rootId: r.rootId, path: r.path }));
    sp.folder = roots.length && Host.folderModel ? Host.folderModel(roots) : (sp.folder && roots.length ? sp.folder : null);
    if (sp.folder && !Host.folderModel) sp.folder.roots = roots.map(r => Object.assign({ missing: false }, r));
  }
  const folderUi = CB.folderPane(folderAside, {
    isOpen: (e, f) => tabs.some(t => entryIsTab(e, t)),
    onClose: () => {
      const sp = spaces.find(z => z.folder && z.folder === currentFolder);
      currentFolder = null; folderAside.hidden = true;
      if (!sp) return;
      const model = sp.folder, gone = folderRoots(sp).slice();
      if (spaces.length > 1) deleteSpace(sp); else { delete sp.folder; sp.folders = []; saveDevice(); render(); }
      // a folder no other bench shows stops being watched and is no longer granted
      for (const r of gone) if (model && !spaces.some(z => (z.folders || []).some(x => x.rootId === r.rootId))) Promise.resolve(model.remove(r.rootId)).catch(() => {});
    },
    onOpen: async (e, model) => {
      const file = await readEntry(model, e);
      addFiles([file]);
      folderUi.refreshMarks();
    },
    onInventory: model => CB.views.openInventory({ roots: model.roots.filter(r => !r.missing), run: (rootId, opts) => (model.inventory ? model.inventory(rootId, opts) : Promise.resolve({ entries: [], scanned: 0, unreadable: [], capped: false, limit: 0, unavailable: true })), saveText: (name, text) => Host.saveBinary(name, new TextEncoder().encode(text), 'csv'), saveSvg: (name, bytes) => Host.saveBinary(name, bytes, 'svg') }),
    onLocate: async r => {
      const sp = spaceOf(activeSpace);
      const found = sp.folder && await sp.folder.locate(r.rootId);
      if (found) { setFolders(sp, folderRoots(sp).map(x => (x.rootId === r.rootId ? found : x))); saveDevice(); currentFolder = null; render(); }
    },
    onRemoveRoot: async r => {
      const sp = spaceOf(activeSpace), model = sp.folder, rest = folderRoots(sp).filter(x => x.rootId !== r.rootId);
      if (model) await model.remove(r.rootId);
      currentFolder = null;
      if (rest.length) setFolders(sp, rest); else { delete sp.folder; sp.folders = []; }
      saveDevice(); render();
    },
    // right-click a file: open it, or open it and put it on the gel straight away (no need to have it open first)
    onContext: (e, model, x, y) => CB.contextMenu.show([
      { label: 'Open', onClick: async () => { const file = await readEntry(model, e); addFiles([file]); folderUi.refreshMarks(); } },
      { label: 'Open and add to gel', onClick: async () => {
        const file = await readEntry(model, e);
        await addFiles([file]);
        folderUi.refreshMarks();
        const t = tabs.find(z => z.doc && entryIsTab(e, z));
        if (t) sendToGel(t, { enzymes: [], partial: false, docName: t.name }); else if (activeTab() && activeTab().bench) activeTab().bench.say('Only DNA sequences can go on the gel.');
      } }
    ], x, y)
  });
  async function openFolder() {
    const picked = await Host.openFolder();
    if (!picked) return;
    const f = picked.root;
    // a folder already on a bench is shown again, not added twice
    const existing = spaces.find(z => (z.folders || []).some(x => x.rootId === f.rootId || x.path === f.path));
    if (existing) { if (existing.id !== activeSpace) switchSpace(existing.id); else render(); return; }
    spaceOf(activeSpace).last = activeId;
    const id = ids.next();
    const sp = { id, name: f.name || 'Folder', color: BENCH_COLOURS[(spaces.length * 3 + 7) % 16], folders: [{ rootId: f.rootId, path: f.path }], folder: picked.model };
    spaces.push(sp);
    saveDevice();
    activeSpace = id; activeId = null;
    render();
  }
  // a second folder on the bench you are on
  async function addFolderToBench(sp) {
    const picked = await Host.openFolder();
    if (!picked) return;
    if (spaces.some(z => (z.folders || []).some(x => x.rootId === picked.root.rootId))) return;
    const roots = folderRoots(sp).concat([Object.assign({ missing: false, exists: true }, picked.root)]);
    setFolders(sp, roots);
    if (!sp.folder) sp.folder = picked.model;
    saveDevice(); currentFolder = null; render();
  }
  // the folder pane shows the folders of the bench you are on
  function syncFolderPane() {
    const sp = spaceOf(activeSpace);
    // a folder's files and the 'Find a file' box sit right under the bench's name
    if (sp && sp.folder) {
      const head = document.querySelector('#sidebar .sb-head');
      if (head && folderAside.previousElementSibling !== head) head.after(folderAside);
      if (currentFolder !== sp.folder) { currentFolder = sp.folder; folderAside.hidden = false; folderUi.show(sp.folder); }
      folderAside.hidden = false; folderAside.classList.add('in-bench');
    } else { if (currentFolder) { currentFolder = null; folderUi.show(null); } folderAside.hidden = true; folderAside.classList.remove('in-bench'); }
  }

  // ── files changed by other programs ──
  // Moved or renamed files are followed by the tabs and pins that hold them. A clean tab whose file changed is read again after the file
  // has been quiet for half a second; a tab with unsaved edits is never touched: the person is asked, and Save checks the disk again anyway.
  const reloadTimers = new Map();
  function replaceDoc(t, doc) {
    if (t.bench) t.bench.destroy();
    if (t.host) t.host.remove();
    t.bench = null; t.host = null; t.doc = doc; t.startDirty = false; t.dirty = false;
    render();
  }
  async function reloadClean(t) {
    const doc = await docFromDisk(t.path, t.name);
    if (!doc || !tabs.includes(t) || t.dirty) return;
    const mine = t.bench && t.bench.getDoc ? t.bench.getDoc() : t.doc;
    if (JSON.stringify(mine.seq) === JSON.stringify(doc.seq) && JSON.stringify(mine.features) === JSON.stringify(doc.features) && mine.circular === doc.circular) return;
    replaceDoc(t, doc);
    say('Updated "' + t.name + '": it was changed by another program.');
  }
  function askAboutChange(t) {
    const bar = $('update-bar');
    $('update-text').textContent = '"' + t.name + '" changed on disk, and you have unsaved edits.';
    $('update-get').hidden = false; $('update-get').textContent = 'Take theirs'; $('update-later').textContent = 'Keep mine';
    const done = () => { bar.hidden = true; $('update-get').textContent = 'Update now'; $('update-later').textContent = 'Later'; };
    $('update-get').onclick = async () => { done(); if (Host.recovery) await Host.recovery.shelve(t.path); const doc = await docFromDisk(t.path, t.name); if (doc) replaceDoc(t, doc); };
    $('update-later').onclick = done;                                        // Keep mine: Save will ask before replacing their version
    bar.hidden = false;
  }
  // a file that moved or was renamed (found by its identifier, else by a fingerprint of its start): the tabs, the pins and the draft that
  // hold it follow, and the copy of unsaved edits is kept under the new name
  function followMove(from, to) {
    let moved = false;
    for (const t of tabs) {
      let here = false;
      if (t.path === from) { t.path = to; here = true; }
      if (t.savePath === from) { t.savePath = to; here = true; }
      if (t.draft === from) { t.draft = to; here = true; }
      if (here) {
        moved = true;
        if (t.doc && t.dirty) { if (Host.recovery) Host.recovery.clear(from); draftScheduler.touch(t.id, (docOf(t).seq || '').length); }
      }
    }
    if (movePin(from, to)) moved = true;
    return moved;
  }
  function onFolderChanged(msg) {
    const abs = rel => absPath(msg.rootId, rel);
    let moved = false;
    for (const r of msg.renamed || []) {
      const from = absPath(r.fromRootId || msg.rootId, r.from), to = abs(r.to);
      if (from && to && followMove(from, to)) moved = true;
    }
    const touched = new Set((msg.changed || []).filter(c => c.kind === 'file').map(c => abs(c.rel)));
    for (const t of tabs) {
      if (!t.doc || !t.path) continue;
      if (!(msg.rescan ? absPath(msg.rootId, '') && t.path.startsWith(absPath(msg.rootId, '')) : touched.has(t.path))) continue;
      clearTimeout(reloadTimers.get(t));
      reloadTimers.set(t, setTimeout(() => { reloadTimers.delete(t); if (t.dirty) askAboutChange(t); else reloadClean(t); }, 500));
    }
    if (moved) { saveDevice(); render(); }
  }
  if (Host.folderModel) Host.onFolderChanged(onFolderChanged);
  // A change event can be missed (a network share, a computer that slept), so when the window comes back every open file is checked
  // against what was read. A file that changed is handled just as a watcher event would; one asked about once is not asked about again.
  let checking = false;
  async function checkOpenFiles() {
    if (!Host.checkChanged || checking) return;
    const open = tabs.filter(t => t.doc && t.path);
    if (!open.length) return;
    checking = true;
    try {
      const res = await Host.checkChanged(open.map(t => t.path));
      for (const r of res || []) {
        for (const t of open.filter(x => x.path === r.path)) {
          const mark = r.state + ':' + (r.sha256 || '');
          if (t.diskMark === mark) continue;
          t.diskMark = mark;
          if (r.state === 'missing') say('"' + t.name + '" is no longer where it was on disk. Save it to keep your copy.');
          else if (t.dirty) askAboutChange(t);
          else reloadClean(t);
        }
      }
    } catch (_) { /* the check is a convenience: Save checks again */ } finally { checking = false; }
  }
  window.addEventListener('focus', () => { setTimeout(checkOpenFiles, 400); });

  // ── gel tab ──
  // the tools list only the sequences open on their own bench
  const sequencesForGel = space => tabs.filter(t => t.doc && t.doc.molecule === 'DNA' && t.space === space).map(t => ({ tabId: t.id, name: t.name, doc: t.bench ? t.bench.getDoc() : t.doc }));
  const gelTab = () => tabs.find(t => t.gel && t.space === activeSpace) || null;       // each bench has its own
  function openGel() {
    firstStep('gel');
    let t = gelTab();
    if (!t) { t = { name: 'Simulate Gel', gel: true, path: null }; push(t, 0); } else activeId = t.id;
    render();
    return t;
  }
  // ── Sanger reads: assemble traces, check them against an expected sequence, plan primers for gaps (one per bench) ──
  const sangerTab = () => tabs.find(t => t.sanger && t.space === activeSpace) || null;
  function openSanger() {
    let t = sangerTab();
    if (!t) { t = { name: 'Sanger reads', sanger: true, path: null }; push(t, 0); } else activeId = t.id;
    render();
    if (t.bench && t.bench.refresh) t.bench.refresh();
    return t;
  }
  // ── Cell Counter: count cells in pictures (one per bench) ──
  const cellTab = () => tabs.find(t => t.cellcount && t.space === activeSpace) || null;
  function openCellCounter() {
    let t = cellTab();
    if (!t) { t = { name: 'Cell Counter', cellcount: true, path: null }; push(t, 0); } else activeId = t.id;
    render();
    return t;
  }
  // ── Gel Image Editor: a picture opened from anywhere gets a tab of its own, like a sequence ──
  const imageName = n => String(n).replace(/\.[A-Za-z0-9]+$/, '');
  const gelImageSettings = () => {
    const D = CB.defaults, yes = k => { const v = D.get(k); return v === true || v === 'true'; };
    return { pol: D.get('gelImgPolarity'), sens: Number(D.get('gelImgSensitivity')), basePct: Number(D.get('gelImgBackground')), doBase: yes('gelImgSubtract'),
      labelAngle: Number(D.get('gelImgLabelAngle')), saveAs: D.get('gelImgSaveAs'), tiff: D.get('gelImgTiff'), dpi: Number(D.get('gelImgDpi')), markup: yes('gelImgMarkup'), outlines: yes('gelImgOutlines') };
  };
  const emptyEditor = () => tabs.find(x => x.gelimage && x.space === activeSpace && !x.pending && !(x.bench && x.bench.hasImage())) || null;
  function openGelImage(file) {
    let t = emptyEditor();
    if (t) activeId = t.id; else { t = { name: 'Gel Image Editor', gelimage: true, path: null }; push(t, 0); }
    if (file && file.bytes) {
      t.name = imageName(file.name); t.path = file.path || null; t.savePath = null;
      if (t.bench) t.bench.loadFile(file); else t.pending = file;
    }
    render();
    return t;
  }
  // every sequence that can be aligned or cloned from, including the called bases of an open trace
  const sequencesForAlign = space => tabs.filter(t => (t.doc || t.callDoc) && t.space === space).map(t => ({ tabId: t.id, name: t.name, doc: t.doc ? (t.bench ? t.bench.getDoc() : t.doc) : t.callDoc }));
  const alignTab = () => tabs.find(t => t.alignment && t.space === activeSpace) || null;
  function openAlignment(mode) {
    // the sequence that was showing becomes the reference to align against
    const cur = tabs.find(x => x.id === activeId), refId = cur && (cur.doc || cur.callDoc) ? cur.id : null;
    let t = alignTab();
    if (!t) { t = { name: 'Alignment', alignment: true, path: null, refTab: refId, startMode: typeof mode === 'string' ? mode : undefined }; push(t, 0); } else activeId = t.id;
    render();
    if (t.bench && t.bench.useReference) t.bench.useReference(refId, typeof mode === 'string' ? mode : undefined);
  }
  // ── the cloning wizards: a tab in the sidebar like the alignment tool, with the sequences that are open ready to use ──
  const cloneTab = () => tabs.find(t => t.cloning && t.space === activeSpace) || null;
  function openCloning(method, preset) {
    let t = cloneTab();
    if (!t) { t = { name: 'Cloning wizards', cloning: true, path: null }; push(t, 0); } else activeId = t.id;
    render();
    if (!t.bench) return;
    t.bench.refresh();
    if (preset) t.bench.usePreset(preset); else if (method && t.bench.setMethod) t.bench.setMethod(method);
  }
  // A new sequence made by a tool (a PCR product, a mutated copy). It starts unsaved, so closing it asks first.
  function openDocTab(d) {
    const doc = CB.formats.makeDoc(d);
    push({ name: doc.name, path: null, doc, startDirty: true, dirty: true }, 0);
    render();
  }
  function sendSizesToGel(setup) {
    firstStep('gel');
    const t = openGel();
    if (t.bench) t.bench.addSizes(setup);
  }

  function sendToGel(fromTab, setup) {
    firstStep('gel');
    const t = openGel();
    if (t.bench) t.bench.addDigest(Object.assign({ tabId: fromTab.id }, setup, { src: 'dock:' + fromTab.id }));
  }

  function showTab(t) {
    const ws = $('workspace');
    if (!t.host) {
      t.host = el('section', { className: 'doc', role: 'tabpanel' });
      ws.appendChild(t.host);
      if (t.sanger) {
        try { t.bench = CB.views.createSangerTab(t.host, { getTraces: () => tabs.filter(x => x.trace && x.space === t.space).map(x => ({ tabId: x.id, name: x.name, trace: x.trace, window: x.trim && x.trim.window })), getSequences: () => sequencesForAlign(t.space).filter(s => s.doc && s.doc.molecule !== 'protein'), importFiles: () => Host.openFiles(), openDoc: openDocTab, copyText: text => { try { navigator.clipboard.writeText(text); } catch (_) { /* clipboard not available */ } } }); }
        catch (e) { console.error(e); t.host.textContent = 'CloneBio could not start the Sanger reads tool.'; }
      } else if (t.trace) {
        t.trim = t.trim || { window: null };
        try { t.bench = CB.views.createTraceView(t.host, { trimState: t.trim, trace: t.trace, name: t.name, openDoc: openDocTab, compare: openAlignment, getReferences: () => tabs.filter(x => x.doc && x.doc.molecule === 'DNA').map(x => ({ label: x.name, seq: (x.bench ? x.bench.getDoc() : x.doc).seq })) }); }
        catch (e) { console.error(e); t.host.textContent = 'CloneBio could not draw this trace.'; }
      } else if (t.alignment) {
        try { t.bench = CB.views.createAlignmentTab(t.host, { getSequences: () => sequencesForAlign(t.space), openFile: openFilesBehind, referenceTab: t.refTab, startMode: t.startMode, showOnReference: ({ tabId, reads }) => { const rt = tabs.find(x => x.id === tabId); if (rt && rt.bench && rt.bench.addAligned) { activeId = rt.id; render(); rt.bench.addAligned(reads); } }, importFiles: () => Host.openFiles(), bam: Host.bam ? { choose: () => Host.bam.choose(), analyze: q => Host.bam.analyze(q) } : null, saveFile: (name, bytes, ext) => Host.saveBinary(name, bytes, ext) }); }
        catch (e) { console.error(e); t.host.textContent = 'CloneBio could not start alignment.'; }
      } else if (t.cloning) {
        try { t.bench = CB.views.createCloningTab(t.host, { recordRun: (tabId, run, quiet) => { const x = tabs.find(y => String(y.id) === String(tabId)); return x ? recordRunFor(x, run, quiet) : false; }, version: () => appVersion, getSequences: () => sequencesForAlign(t.space), openDoc: openDocTab, importFiles: () => Host.openFiles(), saveFile: (name, bytes, ext) => Host.saveBinary(name, bytes, ext) }); }
        catch (e) { console.error(e); t.host.textContent = 'CloneBio could not start cloning.'; }
      } else if (t.cellcount) {
        try { t.bench = CB.views.createCellCounter(t.host, { saveImage: (name, bytes) => Host.saveBinary(name, bytes, 'png'), saveCsv: (name, bytes) => Host.saveBinary(name, bytes, 'csv') }); }
        catch (e) { console.error(e); t.host.textContent = 'CloneBio could not start the cell counter.'; }
      } else if (t.gelimage) {
        try {
          t.bench = CB.views.createGelImageTab(t.host, {
            version: () => appVersion, chooseImage: (name, fmt) => Host.chooseImage(name, fmt), writeImage: (p, bytes) => Host.writeImage(p, bytes),
            saveBinary: (name, bytes, ext) => Host.saveBinary(name, bytes, ext), settings: gelImageSettings, openImage: f => openGelImage(f), chooseFiles: () => openFiles(),
            onChange: info => { t.dirty = info.dirty; t.meta = info.meta; renderTabs(); renderHeader(); document.title = titleFor(activeTab()); $('btn-save').disabled = !canSave(activeTab()); }
          });
          if (t.pending) { t.bench.loadFile(t.pending); t.pending = null; }
        } catch (e) { console.error(e); t.host.textContent = 'CloneBio could not start the gel image tool.'; }
      } else if (t.gel) {
        try { t.bench = CB.views.createGelTab(t.host, { getSequences: () => sequencesForGel(t.space), openFile: openFilesBehind, saveImage: (name, bytes) => Host.saveBinary(name, bytes, 'png'), saveBinary: (name, bytes, ext) => Host.saveBinary(name, bytes, ext) }); }
        catch (e) { t.host.textContent = 'CloneBio could not start the gel.'; }
      } else if (t.doc) {
        try { t.bench = CB.views.createWorkbench(t.host, t.doc, { startDirty: !!t.startDirty, getSequences: () => sequencesForGel(t.space).filter(x => x.tabId !== t.id), recordRun: (run, quiet) => recordRunFor(t, run, quiet), version: () => appVersion, onStep: firstStep, sidecar: sidecarApi(t), versions: versionsApi(t), onOpenDoc: openDocTab, onCloneFromSites: spec => openCloning(null, spec), importFiles: () => Host.openFiles(), onOpenAlignment: () => { activeId = t.id; openAlignment(); }, saveImage: (name, bytes) => Host.saveBinary(name, bytes, 'png'), saveBinary: (name, bytes, ext) => Host.saveBinary(name, bytes, ext), onSendSizesToGel: sendSizesToGel, onSendToGel: setup => sendToGel(t, setup), onChange: info => { t.dirty = info.dirty; if (info.name) t.name = info.name; renderTabs(); renderHeader(); document.title = titleFor(activeTab()); $('btn-save').disabled = false; } }); }
        catch (e) { console.error(e); t.host.textContent = ''; t.host.appendChild(el('p', { className: 'error', textContent: 'CloneBio could not display this sequence.' })); }
      } else {
        t.host.appendChild(el('h2', { textContent: t.name }));
        t.host.appendChild(el('p', t.error ? { className: 'error', textContent: t.error } : { textContent: t.note }));
      }
    }
    t.host.hidden = false;
    if (t.bench) t.bench.refresh();   // a gel re-reads the open sequences here
  }

  function render() {
    const cur = activeTab();
    if (cur && cur.space !== activeSpace) activeSpace = cur.space;
    renderTabs();
    if (currentFolder) folderUi.refreshMarks();
    const t = activeTab();
    $('welcome').hidden = !!t;
    for (const x of tabs) if (x.host && x !== t) x.host.hidden = true;
    if (t) { showTab(t); firstStep('open'); }
    $('btn-save').disabled = !canSave(t);
    renderHeader();
    $('workspace').classList.toggle('has-doc', !!(t && (t.doc || t.gel || t.cellcount || t.gelimage || t.cloning || t.alignment || t.sanger || t.trace)));
    document.title = titleFor(t);
  }

  // the name and size of what is open, at the top of the main area
  function renderHeader() {
    const t = activeTab(), d = t && (t.bench && t.doc ? t.bench.getDoc() : t && (t.doc || t.callDoc));
    $('tb-name').textContent = t ? t.name : '';
    $('tb-meta').textContent = t ? [d ? CloneBio.numfmt.format(d.seq.length) + (d.molecule === 'protein' ? ' aa' : ' bp') : metaOf(t), d && d.molecule !== 'protein' ? (d.circular ? 'circular' : 'linear') : ''].filter(Boolean).join(' · ') : '';
  }

  function titleFor(t) { return t ? (t.dirty ? '● ' : '') + t.name + ' — CloneBio' : 'CloneBio'; }

  // FASTA is read from any .fa/.fasta/.faa file (several records open as several tabs) and can be written from any sequence.
  // menu items that act on the sequence that is open
  const OPTION = { 'toggle-enzymes': 'Show enzyme sites', 'toggle-alts': 'Other names for the same site', 'toggle-annotations': 'Annotations', 'toggle-primers': 'Primers', 'toggle-aa': 'Amino acids under coding features', 'toggle-dna-annotations': 'Annotations on the DNA', 'toggle-dna-primers': 'Primers on the DNA' };
  const MENU_TO_BENCH = {
    'detect-features': b => b.detectFeatures(), 'toggle-topology': b => b.toggleTopology(), 'save-map-png': b => b.saveMapPng(), 'export-map-svg': b => b.exportFigure('map', 'svg'), 'export-map-pdf': b => b.exportFigure('map', 'pdf'), 'export-rows-svg': b => b.exportFigure('rows', 'svg'), 'export-rows-pdf': b => b.exportFigure('rows', 'pdf'), 'print-rows': b => b.printRows(),
    'view-map': b => b.showTab('map'), 'view-sequence': b => b.showTab('sequence'), 'view-enzymes': b => b.showTab('enzymes'), 'view-digest': b => b.showTab('digest'),
    'view-primers': b => b.showTab('primers'), 'view-protein': b => b.showTab('protein'), 'view-blast': b => b.showTab('blast'), 'view-features': b => b.showTab('features'), 'view-history': b => b.showTab('history')
  };
  for (const [id, label] of Object.entries(OPTION)) MENU_TO_BENCH[id] = b => b.toggleOption(label);

  async function exportFasta() {
    const t = activeTab();
    if (!t || !t.doc) return;
    const doc = t.bench ? t.bench.getDoc() : t.doc;
    await Host.saveBinary(doc.name, new TextEncoder().encode(CB.formats.writeFasta(doc)), 'fa');
  }

  // Every open sequence tab (or the ones the person ticks) in one GFF3 file. A protein cannot be written as GFF3 and is left out, with a note.
  async function saveAllGff3() {
    const list = tabs.filter(x => x.doc && !x.callDoc).map(x => ({ t: x, doc: x.bench ? x.bench.getDoc() : x.doc }));
    const dna = list.filter(x => x.doc.molecule !== 'protein'), skipped = list.length - dna.length;
    if (!dna.length) { say(list.length ? 'GFF3 describes nucleotide sequences, so the open proteins cannot be saved in it.' : 'Open a sequence first.'); return; }
    let chosen = dna;
    if (dna.length > 1 && CB.views.askRecords) {
      const r = await CB.views.askRecords({ id: 'dlg-save-records', title: 'Save as one GFF3 file', action: 'Save', allTicked: true, help: 'Tick the open sequences to write into one GFF3 file.', records: dna.map(x => ({ name: x.t.name, length: x.doc.seq.length })) });
      if (!r) return;
      chosen = r.indices.map(i => dna[i]);
    }
    const warnings = [];
    let text;
    try { text = CB.formats.writeGff3Records(chosen.map(x => x.doc), { warnings }); }
    catch (e) { say('Could not write GFF3: ' + (e && e.message ? e.message : 'unknown error')); return; }
    let res;
    try { res = await Host.saveText(chosen.length === 1 ? chosen[0].doc.name : 'sequences', text, { askWhere: true, texts: { gff3: text }, format: 'gff3' }); }
    catch (e) { say('Could not save: ' + (e && e.message ? e.message : 'unknown error')); return; }
    if (!res) return;
    const kept = warnings.filter(w => w && w.message);
    say('Saved ' + res.name + ' with ' + chosen.length + (chosen.length === 1 ? ' sequence' : ' sequences') + (skipped ? ' (' + skipped + (skipped === 1 ? ' protein' : ' proteins') + ' left out)' : '') +
      (kept.length ? '. ' + kept.length + (kept.length === 1 ? ' thing' : ' things') + ' could not be written exactly: ' + kept[0].message : ''));
  }

  // ── opening and saving ───────────────────────────────────
  async function openFiles() { addFiles(await Host.openFiles()); }
  // From the gel or alignment tab: the chosen files open as tabs in this bench, and the person stays where they were
  async function openFilesBehind() {
    const keep = activeId;
    addFiles(await Host.openFiles());
    if (tabs.some(t => t.id === keep)) { activeId = keep; render(); }
  }

  // Save writes back to the file the sequence came from or was last saved to, when that is an open format (GenBank .gb/.gbk, GenPept
  // .gp, EMBL, DDBJ, GFF3, FASTA, plain text). A .dna or .protein file belongs to other software, so Save asks where to put a GenBank
  // (or, for a protein, GenPept) copy instead. Save As always asks.
  const WRITABLE = /\.(gb|gbk|gbff|genbank|gp|embl|ddbj|gff3|gff|fa|fas|fasta|fna|faa|txt|seq)$/i;
  const canSave = t => !!(t && (t.doc || t.gel || (t.gelimage && t.bench && t.bench.hasImage())));
  async function saveActive(askWhere) {
    const t = activeTab();
    if (t && t.gel && t.bench) { t.bench.savePicture(); return; }
    if (t && t.gelimage && t.bench && t.bench.hasImage()) {
      // Save writes straight back to the picture's own file (or the one last saved to); only Save As asks where
      const own = t.savePath || (t.path && /\.(tiff?|png|jpe?g)$/i.test(t.path) ? t.path : null);
      try { const res = await t.bench.save({ askWhere: !!askWhere, path: own }); if (res) { t.savePath = res.path; t.dirty = false; renderTabs(); renderHeader(); document.title = titleFor(t); } }
      catch (e) { t.bench.say('Could not save: ' + (e && e.message ? e.message : 'unknown error')); }
      return;
    }
    if (!t || !t.doc) return;
    // The identifier is written by a Save the person asked for, never by opening: a sequence that has none gets one now; a file that
    // carries the same one as another file (a copy) is asked about first, and a saved copy gets an identifier of its own.
    const live = t.bench ? t.bench.getDoc() : t.doc;
    const target = t.savePath || (t.path && WRITABLE.test(t.path) ? t.path : null);
    const known = CB.docid.read(live), haveId = known.id || t.seqId || null;
    let decision = null, copyFrom = null;
    if (haveId && target && Host.identity && !askWhere && t.idChecked !== haveId) {
      const r = await Host.identity.check({ path: target, id: haveId }).catch(() => ({ decision: 'keep' }));
      if (r.decision === 'cancel') return;
      if (r.decision === 'new') { decision = 'new'; if (r.copyAttachments) copyFrom = haveId; } else t.idChecked = haveId;           // asked and kept: not asked again for this identifier
    }
    // Save As writes a second file from a file that stays where it is, so the new file is a copy; a draft or a new document just moves on
    if (!decision && askWhere && haveId && t.path && !t.draft) decision = 'new';
    const plan = CB.store.identity.planId({ current: known, remembered: t.seqId, rememberedParent: t.parentId, decision, name: target ? baseName(target) : t.name, mint: () => ids.next(), nowIso: new Date().toISOString() });
    // The text of every format that suits this sequence is made, and the file type picks the one written.
    const current = CB.docid.stamp(live, { id: plan.id, parent: plan.parent, history: plan.history });
    const texts = {};
    const writeWarnings = [];
    for (const f of CB.formats.saveFormatsFor(current)) { try { texts[f.id] = CB.formats.writeAs(f.id, current, { warnings: writeWarnings }); } catch (_) { /* a format that cannot hold this sequence is not offered */ } }
    const protein = current.molecule === 'protein', first = protein ? 'gp' : 'gbk';
    // when nothing but the identifier is new, only the identifier lines are added to the file (the host does it and falls back to the text above)
    const unchanged = t.bench ? !t.bench.isDirty() : !t.dirty;
    const idPatch = CB.store.identity.planPatchOrFull({ dirty: !unchanged, ownFile: !!target && !askWhere && target === t.path, carries: !!target && /\.(gb|gbk|gbff|genbank|gp|embl|ddbj|gff3|gff)$/i.test(target), sameFormat: true, multiRecord: false }) === 'patch'
      ? { id: plan.id, parent: plan.parent || undefined, history: plan.history } : undefined;
    let res;
    try { res = await Host.saveText(current.name, texts[first] || texts.gbk, { path: target, askWhere: !!askWhere, texts, format: t.saveFormat || first, idPatch, loses: ((current.features && current.features.length) || 0) + ((current.primers && current.primers.length) || 0) }); }
    catch (e) { if (t.bench) t.bench.say('Could not save: ' + (e && e.message ? e.message : 'unknown error')); return; }
    if (!res) return;
    // FASTA and plain text keep only the sequence. Writing back to the sequence's own FASTA / text file is a normal save; a FASTA copy of
    // something with annotations or primers is a copy, so the tab stays unsaved and keeps its own file and format.
    const flat = res.format === 'fa' || res.format === 'txt';
    const ownFile = res.path && (res.path === t.path || res.path === t.savePath);
    const loses = (current.features && current.features.length) || (current.primers && current.primers.length);
    if (flat && !ownFile && loses) { if (t.bench) t.bench.say('Saved ' + res.name + (res.format === 'fa' ? ' as FASTA' : ' as plain text') + ' (sequence only; annotations and primers are not kept).'); return; }
    // the sequence now carries the identifier the file was given (FASTA and plain text carry none)
    if (CB.docid.carriedBy(res.format)) {
      t.seqId = plan.id; t.parentId = plan.parent || t.parentId || null; t.idChecked = plan.id;
      if (res.path && pins.has(res.path)) { pinIds.set(res.path, t.seqId); saveDevice(); }
      // where the sequence now is is noted for its notes and attachments (only if it has some), and a copy may take its original's
      if (res.path && Host.sidecar) Host.sidecar.saved({ path: res.path, id: t.seqId, copyFrom }).catch(() => {});
    }
    // the tab takes the name of the file it was saved as
    const stem = res.name && res.name.replace(/\.[A-Za-z0-9]+$/, '');
    if (stem && stem !== t.name) t.name = stem;
    t.saveFormat = res.format || first;          // Save keeps using the format chosen last for this sequence
    const kept = writeWarnings.filter(w => w && w.message);
    const keptNote = kept.length ? '. ' + kept.length + (kept.length === 1 ? ' thing' : ' things') + ' could not be written exactly: ' + kept[0].message : '';
    const before = fileOf(t);
    t.savePath = res.path || null;
    // the draft of a new document, or the recovery copy of another file, is no longer needed: the content is in the saved file
    if (t.draft && Host.drafts && res.path !== t.draft) { const d = t.draft; t.draft = null; Host.drafts.discard(d); }
    if (before && res.path && res.path !== before && Host.recovery) Host.recovery.clear(before);
    scheduleTabs();
    firstStep('save');
    if (t.bench) { t.bench.markSaved(); t.bench.say('Saved ' + res.name + keptNote); }
  }

  // ── notes, attachments and run records, kept in the hidden .clonebio folder beside the file ──
  // They are made only by something the person asks for here. A file with no identifier is saved first (the person is asked), because the
  // identifier is what ties them to the sequence.
  async function sidecarAct(t, kind, extra) {
    const file = fileOf(t);
    if (!file) { say('Save this sequence to a file first, then you can add notes and files to it.'); return false; }
    const call = q => (kind === 'version' ? Host.versions.namedSave(q) : kind === 'history' ? Host.versions.historySave(q) : Host.sidecar[kind](q));
    let r = await call(Object.assign({ path: file, id: t.seqId }, extra));
    if (r && r.needsId) {
      activeId = t.id; render(); await saveActive(false);
      if (!t.seqId) return false;
      r = await call(Object.assign({ path: fileOf(t), id: t.seqId }, extra));
    }
    if (!r) return false;
    if (r.addedRoot) { const sp = spaceOf(activeSpace); if (!spaces.some(z => (z.folders || []).some(x => x.rootId === r.addedRoot.rootId))) { setFolders(sp, folderRoots(sp).concat([r.addedRoot])); saveDevice(); currentFolder = null; render(); } }
    if (r.error) { say(r.error); return false; }
    if (r.cancelled) return false;
    if (kind === 'note') firstStep('note');
    say((kind === 'history' ? 'Saved the history (' + r.steps + (r.steps === 1 ? ' step' : ' steps') + ') beside the file.' : kind === 'version' ? 'Saved the version "' + (r.record && r.record.name || '') + '".' : kind === 'note' ? 'Note added.' : kind === 'run' ? 'The run was recorded.' : 'Attached ' + (r.record && r.record.fileName || 'the file') + '.') + (r.warning ? ' ' + r.warning : ''));
    return true;
  }
  // The version recorded with every run; read once from the desktop.
  let appVersion = 'unknown';
  if (Host.info) Host.info().then(i => { if (i && i.version) appVersion = i.version; }).catch(() => {});
  // A record of a PCR, a wizard or an assembly. With `quiet` it is made only for a sequence that already has an identifier and a hidden folder, with
  // no question and nothing created; without it the person is asked, as for a note.
  async function recordRunFor(t, run, quiet) {
    if (!Host.sidecar || !t || !run) return false;
    if (!quiet) return sidecarAct(t, 'run', { tool: run.tool, params: run.params, result: run.result });
    const file = fileOf(t);
    if (!file || !t.seqId) return false;
    try { const r = await Host.sidecar.run({ path: file, id: t.seqId, tool: run.tool, params: run.params, result: run.result, quiet: true }); if (r && r.ok) { if (t.bench && t.bench.refreshSide) t.bench.refreshSide(); return true; } } catch (_) { /* a record that cannot be made never stops the work */ }
    return false;
  }
  function sidecarApi(t) {
    if (!Host.sidecar) return null;
    return {
      info: () => ({ id: t.seqId || null, parent: t.parentId || null }),
      list: () => (fileOf(t) ? Host.sidecar.list({ path: fileOf(t), id: t.seqId }) : Promise.resolve({ items: [], has: false, noFile: true })),
      note: text => sidecarAct(t, 'note', { text }),
      // run a recorded run again on the sequences that are open and say whether it comes out the same
      replay: run => { const open = tabs.filter(x => x.doc && x.doc.molecule === 'DNA').map(x => (x.bench ? x.bench.getDoc() : x.doc)); return CB.provenance.replay(run, open, { version: appVersion }).message; },
      attach: () => sidecarAct(t, 'attach', {}),
      open: async id => { const r = await Host.sidecar.open({ path: fileOf(t), attachment: id }); if (r && r.error) say(r.error); },
      remove: async id => { const r = await Host.sidecar.remove({ path: fileOf(t), attachment: id }); if (r && r.error) say(r.error); else if (r && r.ok) say('Removed ' + r.name + '. It is in the trash.'); },
      saveCopy: async id => { const r = await Host.sidecar.saveCopy({ path: fileOf(t), attachment: id }); if (r && r.error) say(r.error); else if (r && r.ok) say('Saved ' + r.name + '.'); }
    };
  }
  // ── versions: named ones kept in the hidden .clonebio folder when the person asks, automatic snapshots (before an edit that removes a lot) kept in app data ──
  const tabSession = Math.random().toString(36).slice(2, 8);
  function versionsApi(t) {
    if (!Host.versions) return null;
    const where = () => (fileOf(t) ? { path: fileOf(t) } : { tabKey: 's' + tabSession + '-' + t.id });
    const textOf = d => CB.formats.writeAs(d.molecule === 'protein' ? 'gp' : 'gbk', d);
    const docFrom = text => { const r = CB.formats.parse((t.name || 'version') + '.gb', new TextEncoder().encode(text)); return r.docs[0] || null; };
    return {
      auto: (d, reason, label) => {
        try { Host.versions.snapshot(Object.assign(where(), { text: textOf(d), reason, label, length: (d.seq || '').length, features: (d.features || []).length })).catch(() => {}); } catch (_) { /* a snapshot that cannot be written never stops an edit */ }
      },
      list: async () => {
        const file = fileOf(t);
        const [auto, named] = await Promise.all([Host.versions.autoList(where()), file && t.seqId ? Host.versions.namedList({ path: file, id: t.seqId }) : Promise.resolve({ items: [] })]);
        return { auto: (auto && auto.items) || [], named: (named && named.items) || [], noFile: !file };
      },
      saveLog: snap => sidecarAct(t, 'history', { ops: snap.ops, at: snap.at, seqSha256: snap.seqSha256 }),
      loadLog: async () => { const file = fileOf(t); if (!file || !t.seqId) return null; const r = await Host.versions.historyLoad({ path: file, id: t.seqId }); return r && !r.none && !r.error ? r : null; },
      save: (name, d) => sidecarAct(t, 'version', { name, text: textOf(d), length: (d.seq || '').length, features: (d.features || []).length }),
      read: async (kind, ref) => {
        const r = kind === 'named' ? await Host.versions.namedRead({ path: fileOf(t), version: ref }) : await Host.versions.autoRead(Object.assign(where(), { id: ref }));
        if (!r || r.error) { say(r && r.error ? r.error : 'That version could not be read.'); return null; }
        try { return docFrom(r.text); } catch (e) { say('That version could not be read: ' + e.message); return null; }
      }
    };
  }
  // File > Record Digest as a Run: the enzymes chosen in the Digest tab, and the fragments they make, kept with the sequence
  function recordDigest(t) {
    if (!t || !t.bench || !t.doc || !t.bench.getDigestSetup || docOf(t).molecule !== 'DNA') { say('Open a DNA sequence and choose enzymes in its Digest tab first.'); return; }
    const setup = t.bench.getDigestSetup();
    if (!setup.enzymes.length) { say('Choose some enzymes in the Digest tab first.'); return; }
    const r = CB.digest.digest(docOf(t), setup.enzymes, { partial: setup.partial });
    sidecarAct(t, 'run', { tool: 'digest', params: { enzymes: setup.enzymes, partial: !!setup.partial }, result: { fragments: r.fragments.map(f => f.length), cuts: r.cuts.length } });
  }
  if (Host.sidecar) Host.sidecar.onChanged(() => { const t = activeTab(); if (t && t.bench && t.bench.refreshSide) t.bench.refreshSide(); });

  // The + button and File > New Sequence make an empty nucleic acid sequence; File > New Protein Sequence makes an empty protein.
  // ── first run: the checklist on the welcome screen and the example benches (Wave 1 spec 07, G9) ──
  const OB_KEY = 'clonebio.firstSteps', OB_HIDE = 'clonebio.firstStepsHidden';
  const obLocal = () => (CB.libraryStore && CB.libraryStore.local) || { get: (k, d) => d, set: () => {} };
  const obRead = () => { try { return JSON.parse(obLocal().get(OB_KEY, 'null')); } catch (_) { return null; } };
  function firstStep(id) {
    try {
      if (!CB.onboarding) return;
      const before = CB.onboarding.progress(obRead()).done.length, next = CB.onboarding.mark(obRead(), id);
      if (next.done.length !== before) { obLocal().set(OB_KEY, JSON.stringify(next)); renderChecklist(); }
    } catch (_) { /* the checklist is a convenience: it never gets in the way */ }
  }
  function renderChecklist() {
    const box = $('checklist');
    if (!box || !CB.onboarding) return;
    const st = obRead(), done = CB.onboarding.progress(st).done;
    box.hidden = obLocal().get(OB_HIDE, '0') === '1' || CB.onboarding.finished(st);
    $('checklist-list').innerHTML = CB.onboarding.STEPS.map(s => '<li>' + (done.includes(s.id) ? '<span aria-hidden="true">\u2713</span><span class="wb-sr">Done: </span>' : '<span aria-hidden="true">\u25cb</span><span class="wb-sr">To do: </span>') + ' ' + s.text + '</li>').join('');
  }
  // opens a bench made for the example: its own bench, its sequences as new unsaved items
  function openExample(which) {
    const b = CB.onboarding && CB.onboarding.benches().find(x => x.id === which);
    if (!b) return;
    const id = ids.next();
    spaces.push({ id, name: b.name.slice(0, 28), color: BENCH_COLOURS[(spaces.length * 3 + 7) % 16], folders: [] });
    saveSpaces();
    spaceOf(activeSpace).last = activeId;
    activeSpace = id; activeId = null;
    b.items.forEach((it, k) => { if (k === 0 || which === 'transfer') push({ name: it.name, path: null, doc: it.doc }, k); });
    render();
    firstStep('open');
    CB.views.openHelp('examples');
  }
  if ($('btn-example-digest')) {
    $('btn-example-digest').onclick = () => openExample('digest');
    $('btn-example-transfer').onclick = () => openExample('transfer');
    $('btn-checklist-hide').onclick = () => { obLocal().set(OB_HIDE, '1'); renderChecklist(); };
    renderChecklist();
  }

  function newSequence(protein) {
    protein = protein === true;
    const stem = protein ? 'Untitled protein' : 'Untitled', used = tabs.filter(t => t.name === stem || t.name.indexOf(stem + ' ') === 0).length;
    const name = used ? stem + ' ' + (used + 1) : stem;
    push({ name, path: null, doc: CB.formats.makeDoc({ name: name.replace(/\s+/g, '_'), molecule: protein ? 'protein' : 'DNA', seq: '', circular: false }) }, 0);
    render();
    const t = activeTab();
    if (t && t.bench) t.bench.focusSequence();
  }

  // Dragging files over the window shows where to drop them; dropping opens them, each in its own tab.
  let dragDepth = 0;
  const hasFiles = e => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files');
  document.addEventListener('dragenter', e => { if (!hasFiles(e)) return; e.preventDefault(); dragDepth++; document.body.classList.add('dragging'); });
  document.addEventListener('dragover', e => { if (hasFiles(e)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
  document.addEventListener('dragleave', e => { if (!hasFiles(e)) return; dragDepth = Math.max(0, dragDepth - 1); if (!dragDepth) document.body.classList.remove('dragging'); });
  document.addEventListener('drop', async e => {
    e.preventDefault();
    dragDepth = 0;
    document.body.classList.remove('dragging');
    if (e.cloneBioHandled) return;                      // the Cell Counter tab took these pictures itself
    if (e.dataTransfer && e.dataTransfer.files.length) addFiles(await Host.readBrowserFiles(e.dataTransfer.files));
  });
  $('dropzone').addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openFiles(); } });

  // ── the command box ──
  function openPalette() {
    const t = activeTab(), icon = n => window.CloneBioIcons[n] || '';
    const items = [];
    for (const x of tabs) items.push({ label: x.name, group: 'Open items', icon: icon(ITEM_ICON(x)), hint: spaces.length > 1 ? spaceOf(x.space).name : '', run: () => { activeId = x.id; render(); } });
    const add = (label, run, extra) => items.push(Object.assign({ label, group: 'Actions', run }, extra || {}));
    add('New sequence', () => newSequence(false), { hint: MOD + ' N' }); add('New protein sequence', () => newSequence(true), { hint: MOD + ' ⇧ N' }); add('Open files…', openFiles, { hint: MOD + ' O' }); add('Open a folder…', openFolder, { hint: MOD + ' ⇧ O' });
    add('New Bench', newBench);
    if (t && t.bench && t.bench.copyAs) {
      const dna = t.doc && t.doc.molecule !== 'protein';
      if (!dna) { add('Copy as 1-letter amino acids', () => t.bench.copyAs('aa1')); add('Copy as 3-letter amino acids', () => t.bench.copyAs('aa3')); }
      else { add('Copy translation (1-letter)', () => t.bench.copyAs('tr1')); add('Copy translation (3-letter)', () => t.bench.copyAs('tr3')); }
    }
    add('Simulate Gel', () => openGel()); add('Cell Counter', () => openCellCounter()); add('Gel Image Editor', () => openGelImage()); add('Open a gel image…', openFiles); add('Alignment', () => openAlignment()); add('Cloning wizards', () => openCloning());
    add('Cloning: restriction cloning', () => openCloning('restriction')); add('Cloning: Golden Gate', () => openCloning('golden')); add('Cloning: overlap assembly', () => openCloning('overlap'));
    add('Cloning: TA / blunt', () => openCloning('ends')); add('Cloning: ligation calculator', () => openCloning('ligation'));
    if (t && t.doc) {
      add('Save', () => saveActive(false), { hint: MOD + ' ⌥ S' }); add('Save as…', () => saveActive(true), { hint: MOD + ' ⇧ S' }); add('Export as FASTA…', exportFasta); add('Save open sequences as one GFF3 file…', saveAllGff3);
      if (t.bench) {
        add('Find known features', () => t.bench.detectFeatures(), { hint: MOD + ' ⇧ D' });
        add('Find in sequence', () => t.bench.find(), { hint: MOD + ' F' });
        add('Insert bases…', () => t.bench.insertBases(), { hint: MOD + ' I' });
        add('New annotation from selection', () => t.bench.newAnnotation && t.bench.newAnnotation(), { hint: MOD + ' T' });
        add('New primer from selection', () => t.bench.newPrimer && t.bench.newPrimer(), { hint: MOD + ' R' });
        for (const [id, label] of [['enzymes', 'Cuts and enzymes'], ['digest', 'Digest'], ['primers', 'Primers'], ['features', 'Features list'], ['protein', 'Protein']]) add('Show ' + label, () => t.bench.showTab(id));
      }
    }
    add('Show or hide the sidebar', () => setSidebar(!sidebarOpen()), { hint: MOD + ' S' });
    add('Settings', () => openSettings(), { hint: MOD + ' ,' }); add('User guide', () => CB.views.openHelp(), { hint: 'F1' }); add('Keyboard shortcuts', showShortcuts, { hint: MOD + ' /' });
    add('Check for updates', () => checkUpdates(true));
    if (t && t.bench && t.bench.goToBase) items.goTo = n => t.bench.goToBase(n);
    return CB.palette.open(() => items);
  }

  function onMenu(id) {
    const t = activeTab();
    const inField = () => { const a = document.activeElement; return a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA'); };
    if (id === 'open') openFiles();
    else if (id === 'new') newSequence(false);
    else if (id === 'new-protein') newSequence(true);
    else if (id === 'open-folder') openFolder();
    else if (id === 'new-gel') openGel();
    else if (id === 'new-cellcount') openCellCounter();
    else if (id === 'new-sanger') openSanger();
    else if (id === 'new-gelimage') openGelImage();
    else if (id === 'new-cloning') openCloning();
    else if (/^cloning-(restriction|golden|overlap|ends)$/.test(id)) openCloning(id.slice(8));
    else if (id === 'new-alignment') openAlignment();
    else if (id === 'new-bam') openAlignment('bam');
    else if (id === 'close-tab' && (activeId !== null || picked.size)) {
      // Cmd/Ctrl-W closes every picked tab when several are picked, otherwise the one you are on
      if (picked.size > 1) { const list = pickedTabs(); picked.clear(); closeMany(list, true); }
      else closeTab(activeId);
    }
    else if (id === 'next-tab') step(1);
    else if (id === 'prev-tab') step(-1);
    else if (id === 'save') saveActive(false);
    else if (id === 'save-as') saveActive(true);
    else if (id === 'export-fasta') exportFasta();
    else if (id === 'save-all-gff3') saveAllGff3();
    else if (id === 'attach-file') { if (t && t.doc && Host.sidecar) sidecarAct(t, 'attach', {}); else say('Open a sequence first.'); }
    else if (id === 'add-note') { if (t && t.bench && t.doc && Host.sidecar) { if (fileOf(t)) t.bench.focusNote(); else say('Save this sequence to a file first, then you can add notes and files to it.'); } else say('Open a sequence first.'); }
    else if (id === 'record-run') recordDigest(t);
    else if (id === 'resolve-conflict') { if (Host.resolveConflict) Host.resolveConflict({ path: t && t.doc ? fileOf(t) : null }); else say('Sync conflicts are checked in the desktop app.'); }
    else if (id === 'sidecar-report') { if (Host.sidecar) Host.sidecar.report({ path: t && t.doc ? fileOf(t) : null }); }
    else if (MENU_TO_BENCH[id]) { const t = activeTab(); if (t && t.bench && t.doc) MENU_TO_BENCH[id](t.bench); }
    else if (id === 'shortcuts') showShortcuts();
    else if (id === 'help') CB.views.openHelp();
    else if (id === 'example-digest' || id === 'example-transfer') openExample(id.slice(8));
    else if (id === 'palette') openPalette();
    else if (id === 'toggle-sidebar') setSidebar(!sidebarOpen());
    else if (id === 'new-bench') newBench();
    else if (id === 'find') { if (t && t.bench) t.bench.find(); }
    else if (id === 'settings') openSettings();
    else if (id === 'about') openAbout();
    else if (id === 'check-updates') checkUpdates(true);
    else if (id === 'license') showLicense();
    else if (id === 'insert-bases') { if (t && t.bench && t.bench.insertBases) t.bench.insertBases(); }
    else if (id === 'new-primer') { if (t && t.bench && t.bench.newPrimer) t.bench.newPrimer(); }
    else if (id === 'new-annotation') { if (t && t.bench && t.bench.newAnnotation) t.bench.newAnnotation(); }
    else if (/^copy-(aa1|aa3|tr1|tr3)$/.test(id)) {
      // one pair of commands for both: a protein's own letters, or the translation of selected DNA
      if (t && t.bench && t.bench.copyAs) t.bench.copyAs((t.doc && t.doc.molecule === 'protein' ? 'aa' : 'tr') + id.slice(-1));
    }
    else if (id === 'copy-rc') { if (t && t.bench && t.bench.copyReverseComplement) t.bench.copyReverseComplement(); }
    else if (id === 'select-all') { if (inField()) document.activeElement.select(); else if (t && t.bench) t.bench.selectAll(); }
    else if (id === 'undo' || id === 'redo') {
      // in a search box the browser's own undo applies; elsewhere it is the sequence's history
      // a box with something typed in it keeps the browser's own undo; an empty one (the focus was just left there) does not
      const a = document.activeElement;
      if (inField() && a.value !== '') { document.execCommand(id); return; }
      if (t && t.bench && t.bench[id]) t.bench[id]();
    } else if (/^tab-\d$/.test(id)) {
      const k = Number(id.slice(4));
      const target = k === 9 ? tabs[tabs.length - 1] : tabs[k - 1];   // the last one, as in most tabbed programs
      if (target) { activeId = target.id; render(); }
    }
  }

  // ── shortcuts window ──
  const MAC = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent || '');
  const MOD = MAC ? '⌘' : 'Ctrl';
  const SHORTCUTS = [
    ['Files', [['New sequence', MOD + ' N'], ['New protein sequence', MOD + ' Shift N'], ['New gel', MOD + ' Shift G'], ['Cloning', MOD + ' Shift K'], ['Alignment', MOD + ' Shift A'], ['New annotation from selection', MOD + ' T'], ['New primer (check where it binds)', MOD + ' R'], ['Insert bases (type or paste a sequence)', MOD + ' I'], ['Settings', MOD + ' ,'], ['Open files', MOD + ' O'], ['Open a folder', MOD + ' Shift O'], ['Save (to the file you last saved)', MOD + (MAC ? ' Option S' : ' Alt S')], ['Save as…', MOD + (MAC ? ' Shift S' : ' Shift S')], ['Export as FASTA', MOD + ' Shift E'], ['Close tab', MOD + ' W']]],
    ['Around the app', [['Search or run a command', MOD + ' K'], ['Show or hide the sidebar', MOD + ' S']]],
    ['Tabs', [['Next tab', 'Ctrl Tab'], ['Previous tab', 'Ctrl Shift Tab'], ['Go to tab 1–8 (9 is the last)', (Host.isDesktop ? MOD : 'Alt') + ' 1…9']]],
    ['Editing the sequence', [['Type bases at the cursor', 'A C G T …'], ['Delete before / after the cursor', 'Backspace / Delete'], ['Undo / redo', MOD + ' Z / ' + (MAC ? '⇧⌘Z' : 'Ctrl Y')], ['Cut, copy, paste (copy is plain DNA letters; annotations come along when pasted into CloneBio)', MOD + ' X / C / V'], ['Copy the reverse complement', MOD + ' Shift C']]],
    ['Moving and selecting', [['Move the cursor', 'Arrow keys'], ['Select with the keyboard', 'Shift + arrows'], ['Start / end of row', 'Home / End'], ['Select everything', MOD + ' A'], ['Find (or type a base number to go to it)', MOD + ' F'], ['Next / previous match', 'Enter / Shift Enter']]],
    ['Help', [['This list', MOD + ' /']]]
  ];
  function showShortcuts() {
    const body = $('keys-body');
    body.textContent = '';
    for (const [title, rows] of SHORTCUTS) {
      const table = el('table');
      table.appendChild(el('thead', {}, [el('tr', {}, [el('th', { colSpan: 2, textContent: title })])]));
      const tb = el('tbody');
      for (const [what, keys] of rows) tb.appendChild(el('tr', {}, [el('td', { textContent: what }), el('td', {}, [el('kbd', { textContent: keys })])]));
      table.appendChild(tb);
      body.appendChild(table);
    }
    if (!Host.isDesktop) body.appendChild(el('p', { className: 'hint', textContent: 'In a web browser some keys (New, New annotation, Close tab, Ctrl+Tab) belong to the browser, so use the buttons or the desktop app for those.' }));
    $('dlg-keys').showModal();
  }

  // In the browser there is no menu bar, so the same shortcuts are handled here.
  if (!Host.isDesktop) {
    document.addEventListener('keydown', e => {
      const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
      const inField = e.target && (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') && e.target.value !== '';
      let id = null;
      if (mod && !e.shiftKey && k === 'o') id = 'open';
      else if (mod && e.shiftKey && k === 'o') id = 'open-folder';
      else if (mod && !e.shiftKey && e.altKey && k === 's') id = 'save';
      else if (mod && !e.shiftKey && !e.altKey && k === 's') id = 'toggle-sidebar';
      else if (mod && e.shiftKey && k === 's') id = 'save-as';
      else if (mod && e.shiftKey && k === 'e') id = 'export-fasta';
      else if (mod && !e.shiftKey && k === 'n') id = 'new';
      else if (mod && e.shiftKey && k === 'n') id = 'new-protein';
      else if (mod && e.shiftKey && k === 'g') id = 'new-gel';
      else if (mod && e.shiftKey && k === 'k') id = 'new-cloning';
      else if (mod && e.shiftKey && k === 'a') id = 'new-alignment';
      else if (mod && !e.shiftKey && k === 'f') id = 'find';
      else if (mod && e.shiftKey && k === 'c') id = 'copy-rc';
      else if (mod && !e.shiftKey && k === 'r') id = 'new-primer';
      else if (mod && !e.shiftKey && k === 't') id = 'new-annotation';
      else if (mod && !e.shiftKey && k === 'i') id = 'insert-bases';
      else if (mod && !e.shiftKey && k === 'k') id = 'palette';
      else if (mod && !e.shiftKey && k === 'b') id = 'toggle-sidebar';
      else if (mod && k === '/') id = 'shortcuts';
      else if (e.key === 'F1') id = 'help';
      else if (mod && k === ',') id = 'settings';
      else if (mod && k === 'z' && !inField) id = e.shiftKey ? 'redo' : 'undo';
      else if (mod && k === 'y' && !inField) id = 'redo';
      else if (e.ctrlKey && e.key === 'Tab') id = e.shiftKey ? 'prev-tab' : 'next-tab';
      else if (e.altKey && /^[1-9]$/.test(e.key)) id = 'tab-' + e.key;
      if (id) { e.preventDefault(); onMenu(id); }
    });
  }

  $('btn-new').onclick = () => newSequence(false);
  $('btn-cmd').onclick = openPalette;
  $('btn-sidebar').onclick = () => setSidebar(false);
  $('btn-sidebar-open').onclick = () => setSidebar(true);
  $('cmd-kbd').textContent = MOD === '⌘' ? '⌘ K' : 'Ctrl K';
  if (CB.libraryStore.local.get('sidebar', true) === false) setSidebar(false);
  else if (innerWidth < 720) $('app').classList.add('sb-closed');      // a narrow window starts with the sidebar tucked away
  $('btn-gel').onclick = openGel;
  $('btn-cells').onclick = openCellCounter;
  $('btn-gelimg').onclick = () => openGelImage();
  $('btn-cloning').onclick = () => openCloning();
  $('btn-align').onclick = () => openAlignment();
  $('btn-open').onclick = openFiles;
  $('btn-folder').onclick = openFolder;
  $('btn-folder-big').onclick = openFolder;
  $('btn-open-big').onclick = openFiles;
  $('btn-save').onclick = () => saveActive(false);
  $('btn-keys').onclick = showShortcuts;
  $('btn-help').onclick = () => CB.views.openHelp();
  $('btn-settings').onclick = openSettings;
  $('btn-keys-close').onclick = () => $('dlg-keys').close();
  // ── updates (desktop): looks for a newer release on GitHub; the person downloads it themselves ──
  async function checkUpdates(manual) {
    if (!Host.checkForUpdates) { if (manual) say('Update checks work in the desktop app.'); return; }
    const r = await Host.checkForUpdates();
    try { CB.libraryStore.setSetting('lastUpdateCheck', Date.now()); } catch (_) { /* ignore */ }
    const bar = $('update-bar');
    if (r.state === 'available') {
      $('update-text').textContent = 'CloneBio ' + r.version + ' is available.';
      $('update-get').textContent = r.canInstall && Host.installUpdate ? 'Update now' : r.download ? 'Download' : 'Open page';
      $('update-get').onclick = r.canInstall && Host.installUpdate
        ? async () => { $('update-text').textContent = 'Downloading CloneBio ' + r.version + '…'; $('update-get').hidden = true; const x = await Host.installUpdate(); if (x && x.error) { $('update-text').textContent = x.error; $('update-get').hidden = false; $('update-get').textContent = 'Open page'; $('update-get').onclick = () => Host.openUpdatePage(r.url); } }
        : () => Host.openUpdatePage(r.download || r.url);
      $('update-later').onclick = () => { bar.hidden = true; };
      bar.hidden = false;
    } else if (manual) {
      bar.hidden = false;
      $('update-text').textContent = r.state === 'latest' ? 'You have the newest version (' + r.version + ').' : r.message;
      $('update-get').hidden = true; $('update-later').textContent = 'OK';
      $('update-later').onclick = () => { bar.hidden = true; $('update-get').hidden = false; $('update-later').textContent = 'Later'; };
    }
  }
  function say(t) { const bar = $('update-bar'); bar.hidden = false; $('update-get').hidden = true; $('update-text').textContent = t; $('update-later').textContent = 'OK'; $('update-later').onclick = () => { bar.hidden = true; $('update-get').hidden = false; $('update-later').textContent = 'Later'; }; }
  const dayMs = 86400000;
  setTimeout(() => {
    const st = CB.libraryStore;
    if (Host.checkForUpdates && st.getSetting('checkUpdates', true) && Date.now() - Number(st.getSetting('lastUpdateCheck', 0)) > dayMs) checkUpdates(false);
  }, 4000);

  const openAbout = () => openSettings('about');
  $('btn-license-close').onclick = () => $('dlg-license').close();

  // Closing the window with unsaved edits asks first (the desktop shell shows the question).
  // Unsaved edits are kept in the session, so closing or updating never throws them away and no question is needed.
  window.addEventListener('beforeunload', () => { draftScheduler.flushAll(); saveTabs(); saveDevice(); CB.libraryStore.flushSync(); });

  Host.onFilesOpened(addFiles);
  Host.onMenu(onMenu);
  await restoreFolders();
  if (rescue && rescue.state !== 'done') await restoreLegacySession(); else await restoreTabs();
  resolvePins();
  render();
  for (const n of bootNotes) say(n);
  if (restoredNote) say(restoredNote);
  if (rescue && rescue.state !== 'done') say((rescue.error || 'The old session could not be copied.') + ' Your old documents were not changed, and are open as before.');
  else if (rescue && rescue.report && rescue.report.recovered && rescue.report.recovered.length && !rescue.already) {
    const n = rescue.report.recovered.length;
    say((n === 1 ? 'One document' : n + ' documents') + ' from the previous version of CloneBio that had never been saved to a file ' + (n === 1 ? 'was' : 'were') + ' saved in your Documents folder, in CloneBio/Recovered (shown in the Recovered bench).');
  }
  if (lostFiles.length) say((lostFiles.length === 1 ? '"' + lostFiles[0] + '" was not found where you left it' : lostFiles.length + ' files were not found where you left them') + ', so it is open as an unsaved copy.');
  Host.ready();   // last: files waiting from a double-click are delivered now
})();
