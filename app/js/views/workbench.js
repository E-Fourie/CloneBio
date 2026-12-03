// Workbench: one document's window. Tabs for Map, Sequence, Enzymes and Features, a properties panel,
// and a status bar, all sharing one selection.
//
//   const wb = CloneBio.views.createWorkbench(container, doc, { onChange(info) {}, onSendToGel(setup) {}, onSendSizesToGel(s) {}, onOpenDoc(doc) {}, startDirty });
//   wb.getDoc();  wb.undo();  wb.redo();  wb.markSaved();  wb.isDirty();  wb.selectAll();  wb.find();  wb.say(text);  wb.refresh();  wb.destroy();
// onChange is called after every edit, undo and redo with { dirty }.
(function (root) {
  const dna = root.CloneBio.dna, clip = root.CloneBio.clip, enz = root.CloneBio.enzymes, edit = root.CloneBio.edit, finder = root.CloneBio.find, digestLib = root.CloneBio.digest, gelLib = root.CloneBio.gel, layout = root.CloneBio.layout, V = root.CloneBio.views;
  const safeColour = c => (/^#[0-9a-f]{3,8}$|^[a-z]+$/i.test(String(c || '')) ? c : '#b8bec6');      // a colour from a file goes into a style, so only plain colours pass
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmtNum = n => CloneBio.numfmt.format(n);

  const EL = root.CloneBio.enzymelists;
  const GG_ENZYMES = EL.GG;

  function el(tag, cls, html) { const e = document.createElement(tag); if (cls) e.className = cls; if (html !== undefined) e.innerHTML = html; return e; }

  function createWorkbench(host, startDoc, options) {
    const container = el('div', 'wb');
    host.textContent = '';
    host.appendChild(container);
    let doc = startDoc;
    const isDna = doc.molecule === 'DNA';
    let n = doc.seq.length;
    let history = edit.createHistory(doc, null);
    // Every edit is recorded in the operation log (core/oplog.js). Before one that removes a lot, the sequence as it is now is kept as an
    // automatic snapshot (store/versions.js decides which edits; the desktop keeps the copy in its app-data folder).
    const verApi = options && options.versions;
    function commitOp(next, sel, before, label) {
      if (verApi && verApi.auto) { const v = root.CloneBio.store.versions.isDestructive(doc, next); if (v.destructive) verApi.auto(doc, v.reasons.join(', '), label); }
      history.commit(next, sel, before, label);
    }
    // What was done to this sequence in earlier sessions, read from the file; this session's steps are added on top when it is saved
    const persisted = ((startDoc.meta && startDoc.meta.history) || []).slice();
    const historyRecord = () => {
      const cur = history.list().findIndex(r => r.current);
      // steps that fell off the front of the undo list are kept, and the first entry only stands for "opened" while it is still that
      const iso = x => ({ at: new Date(x.at).toISOString(), label: x.label });
      return persisted.concat(history.archive().map(iso), history.list().filter(r => r.index <= cur && !(r.index === 0 && r.label === 'Opened')).map(iso));
    };
    const withHistory = d => { const h = historyRecord(); return h.length ? Object.assign({}, d, { meta: Object.assign({}, d.meta, { history: h }) }) : d; };
    let savedDoc = options && options.startDirty ? null : doc;
    // `name` is given when the sequence's own name changed (renamed, or the rename undone), so the tab can follow it
    let lastName = startDoc.name;
    const notifyChange = () => { const renamed = doc.name !== lastName; lastName = doc.name; if (options && options.onChange) options.onChange({ dirty: doc !== savedDoc, name: renamed ? doc.name : undefined }); };
    const state = { digest: { enzymes: [], partial: false, singles: false }, show: { enzymes: true, features: true, primers: true, alts: false, seqFeatures: true, seqPrimers: true }, selection: null, info: {}, mapAbove: false, spaced: true, tab: null, dockOpen: false, layout: 'both', filter: 'unique6', extra: new Set(), hide: new Set(), search: '', featSearch: '', translations: true, palette: 'standard', perRow: 0, mapSites: [] };
    { const pref = root.CloneBio.defaults.get('enzymeFilter'); if (pref && pref !== state.filter && EL.options(store() ? store().getSetting('hiddenLists', []) : [], store() ? store().getSetting('enzymeLists', []) : []).some(o => o[0] === pref)) state.filter = pref; }

    const presetSet = new Set(((root.CloneBioData.enzymeSets || []).find(s => s.id === 'common-lab') || { enzymes: [] }).enzymes);

    // One scan of every enzyme, done when first needed.
    let scanned = null;
    const scan = () => scanned || (scanned = isDna ? enz.scan(doc.seq, doc.circular, enz.catalog).filter(x => x.sites.length) : []);

    // The stage shows the map and the sequence together (or either one alone); the dock along the bottom holds the other tools,
    // and the Display button opens the choices for what is drawn. Details of whatever is selected float over the stage.
    const LS = (window.CloneBio && window.CloneBio.libraryStore && window.CloneBio.libraryStore.local) || { get: (k, d) => d, set: () => {} };      // layout choices: kept with the device's window and settings
    state.mapAbove = LS.get('clonebio.mapAbove', '') === '1'; state.spaced = LS.get('clonebio.spaced', '1') !== '0';
    const bar = el('div', 'wb-stagebar');
    const stage = el('div', 'wb-stage');
    const divider = el('div', 'wb-divider'); divider.setAttribute('role', 'separator'); divider.setAttribute('aria-label', 'Resize the map and the sequence');
    const dock = el('div', 'wb-dock');
    const grip = el('div', 'wb-grip'); grip.setAttribute('role', 'separator'); grip.setAttribute('aria-label', 'Resize the tools');
    const tabs = el('div', 'wb-tabs');
    tabs.setAttribute('role', 'tablist');
    const panes = el('div', 'wb-panes');
    const card = el('aside', 'wb-card'); card.hidden = true;
    const infoEl = card;
    const optsEl = el('div', 'wb-opts');          // what is drawn: opened by the Display button
    const pop = el('div', 'wb-pop'); pop.hidden = true; pop.append(optsEl);
    const status = el('footer', 'wb-status');
    dock.append(grip, tabs, panes);
    container.append(bar, stage, dock, status, pop);

    let transferPane = null;
    const DOCK_TABS = (isDna ? [['enzymes', 'Cuts'], ['digest', 'Digest'], ['primers', 'Primers'], ['align', 'Align']] : []).concat([['features', 'Features'], ['history', 'History'], ['protein', 'Protein'], ['blast', 'BLAST']]);
    const paneEls = {};
    for (const id of isDna ? ['map', 'sequence'] : ['sequence']) { paneEls[id] = el('section', 'wb-pane'); paneEls[id].setAttribute('role', 'region'); }
    if (isDna) stage.append(paneEls.map, divider);
    stage.append(paneEls.sequence, card);
    for (const [id, label] of DOCK_TABS) {
      const b = el('button', 'wb-tab');
      b.type = 'button'; b.setAttribute('role', 'tab'); b.dataset.tab = id; b.textContent = label;
      b.onclick = () => { if (state.dockOpen && state.tab === id) closeDock(); else showTab(id); };
      if (id === 'blast') b.hidden = true;       // reached from Tools > BLAST, not from a tab
      tabs.appendChild(b);
      paneEls[id] = el('section', 'wb-pane');
      paneEls[id].setAttribute('role', 'tabpanel');
      panes.appendChild(paneEls[id]);
    }
    const dockClose = el('button', 'wb-dock-x', '<svg viewBox="0 0 12 12" width="11" height="11" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>');
    dockClose.type = 'button'; dockClose.setAttribute('aria-label', 'Hide the tools'); dockClose.title = 'Hide the tools';
    dockClose.onclick = () => closeDock();
    tabs.appendChild(dockClose);

    // ── shared selection ──
    function select(range, info) {
      // clicking a primer selects the bases it pairs with, not the part of its site that is drawn as a tail
      if (info && info.feature && info.feature.type === 'primer_bind' && root.CloneBio.primerlist) { const br = root.CloneBio.primerlist.boundRange(doc, info.feature); if (br) range = br; }
      // Shift-click a feature to extend the selection to it, taking in everything between the two.
      if (info && info.feature && info.shift && range && state.selection) {
        range = { from: Math.min(range.from, state.selection.from), to: Math.max(range.to, state.selection.to) };
        info = {};
      }
      state.selection = range || null;
      state.info = info || {};
      if (info && info.feature && options && options.onStep) options.onStep('map');
      if (!(info && info.re)) state.reSel = null;
      if (!(info && info.site)) markSites([]);
      if (map) map.setSelection(state.selection);
      sv.setSelection(state.selection);
      renderProps();
      renderStatus();
      highlightRows();
      if (ppane) ppane.selectionChanged();
    }

    // ── what is drawn: the palette the person chose is applied to a copy, never to the document ──
    const viewDoc = d => (root.CloneBio.a11y ? root.CloneBio.a11y.recolour(d, state.palette) : d);

    // ── map and sequence ──
    const map = isDna ? V.createMapView(paneEls.map, { onEditFeature: id => editFeatureById(id), onSelect: (r, i) => (i && i.site ? visitSite(i.site.pos, i.site.name, i.shift) : select(r, i)) }) : null;
    const sv = V.createSequenceView(paneEls.sequence, { onSelect: (r, i) => (i && i.site ? visitSite(i.site.pos, i.site.name, i.shift) : select(r, i)), onEdit: a => handleEdit(a), onCopy: reverse => copyPayload(reverse), onEditFeature: id => editFeatureById(id) });
    // Copy, cut and paste work on the map too: click a feature (its bases are then selected), copy it, and paste it into another
    // sequence, where it goes in with its annotation, or over whatever you have selected there.
    if (map) {
      const mp = paneEls.map;
      mp.tabIndex = 0;
      mp.addEventListener('pointerdown', () => mp.focus({ preventScroll: true }));
      mp.setAttribute('role', 'group'); mp.setAttribute('aria-label', 'Map. Press the left and right arrow keys to move between annotations.');
      mp.addEventListener('keydown', ev => { if (!(ev.metaKey || ev.ctrlKey || ev.altKey) && ['ArrowRight', 'ArrowDown', 'ArrowLeft', 'ArrowUp'].includes(ev.key)) { ev.preventDefault(); stepFeature(ev.key === 'ArrowRight' || ev.key === 'ArrowDown' ? 1 : -1); return; } if ((ev.key === 'Delete' || ev.key === 'Backspace') && !(ev.metaKey || ev.ctrlKey || ev.altKey)) { ev.preventDefault(); handleEdit({ type: 'delete', dir: 0 }); } });
      const put = (ev, payload) => {
        ev.clipboardData.setData('text/plain', payload.text);
        try { ev.clipboardData.setData('application/x-clonebio-dna', JSON.stringify(payload)); } catch (_) { /* kept in memory instead */ }
        ev.preventDefault();
      };
      mp.addEventListener('copy', ev => { const payload = copyPayload(false); if (payload) put(ev, payload); else notify('Click a feature or select some bases first.'); });
      mp.addEventListener('cut', ev => { const payload = copyPayload(false); if (payload) { put(ev, payload); handleEdit({ type: 'delete', dir: 0 }); } });
      mp.addEventListener('paste', ev => {
        const text = ev.clipboardData && ev.clipboardData.getData('text/plain');
        let extra = '';
        try { extra = ev.clipboardData.getData('application/x-clonebio-dna') || ''; } catch (_) { /* not available */ }
        ev.preventDefault();
        if (text) handleEdit({ type: 'paste', text, payload: extra });
      });
    }

    // ── right-click menus ──
    function contextItems(target) {
      const items = [], me = root.CloneBio.contextMenu;
      const fe = target.closest && target.closest('[data-fid]'), ce = target.closest && target.closest('[data-cut]');
      const hasSel = () => state.selection && state.selection.from !== state.selection.to;
      const copyNow = rc => { const payload = copyPayload(rc); if (payload) writeClipboard(payload); else notify('Select some bases first.'); };
      if (fe) {
        const f = doc.features.find(x => x.id === Number(fe.getAttribute('data-fid')));
        if (f) {
          const parts = f.locations, range = parts.length === 1 ? { from: parts[0].from, to: parts[0].to } : { from: Math.min(...parts.map(p => p.from)), to: Math.max(...parts.map(p => p.to)) };
          const primer = f.type === 'primer_bind';
          items.push({ label: primer ? 'Edit primer…' : 'Edit annotation…', onClick: () => editFeatureById(f.id) },
            { label: 'Select its bases', onClick: () => { select(range, { feature: f }); sv.scrollTo(range.from); } },
            { label: 'Copy its sequence', onClick: () => { select(range, { feature: f }); copyNow(false); } },
            ...(isDna ? [{ label: 'Copy its reverse complement', onClick: () => { select(range, { feature: f }); copyNow(true); } }] : []),
            ...(isDna && f.type === 'CDS' ? [{ label: 'Copy its translation (1-letter)', onClick: () => { select(range, { feature: f }); api.copyAs('tr1'); } }, { label: 'Copy its translation (3-letter)', onClick: () => { select(range, { feature: f }); api.copyAs('tr3'); } }] : []),
            { separator: true },
            { label: primer ? 'Delete primer' : 'Delete annotation', onClick: () => { commitFeatures(doc.features.filter(x => x.id !== f.id)); notify('Deleted ' + f.name + '.', true); } });
        }
      } else if (ce) {
        const pos = Number(ce.getAttribute('data-cut')), name = (ce.getAttribute('data-name') || '').split(/[\s·]+/)[0].replace('*', '');
        items.push({ label: 'Go to this cut site', onClick: () => { select({ from: pos, to: pos }, {}); sv.scrollTo(pos); } },
          { label: 'Hide ' + name, disabled: !name, onClick: () => { state.hide.add(name); state.extra.delete(name); applyEnzymes(); } });
      }
      if (hasSel() && !fe) {
        items.push({ label: 'Copy', hint: MODKEY + ' C', onClick: () => copyNow(false) },
          ...(isDna ? [{ label: 'Copy reverse complement', onClick: () => copyNow(true) }, { label: 'Copy translation (1-letter)', onClick: () => api.copyAs('tr1') }, { label: 'Copy translation (3-letter)', onClick: () => api.copyAs('tr3') }] : [{ label: 'Copy as 1-letter codes', onClick: () => api.copyAs('aa1') }, { label: 'Copy as 3-letter codes', onClick: () => api.copyAs('aa3') }]),
          { label: 'Cut', hint: MODKEY + ' X', onClick: () => { copyNow(false); handleEdit({ type: 'delete', dir: 0 }); } });
      }
      if (!fe && !ce) {
        items.push({ label: 'Paste', hint: MODKEY + ' V', onClick: () => { sv.focus(); if (!document.execCommand('paste')) notify('Press Ctrl or Cmd V to paste.'); } });
        items.push({ separator: true }, { label: hasSel() ? 'New annotation from selection…' : 'New annotation…', hint: MODKEY + ' T', onClick: () => api.newAnnotation() });
        if (isDna) items.push({ label: hasSel() ? 'New primer from selection…' : 'New primer…', onClick: () => api.newPrimer() }, { label: 'Mutagenesis primers for selection…', onClick: () => api.mutate() });
        items.push({ separator: true }, { label: 'Insert bases…', hint: MODKEY + ' I', onClick: () => api.insertBases() }, { label: 'Select all', hint: MODKEY + ' A', onClick: () => select({ from: 0, to: n }, {}) }, { label: 'Find…', hint: MODKEY + ' F', onClick: () => showFind() });
        if (isDna) items.push({ label: 'Find known features', onClick: () => api.detectFeatures() });
        items.push({ separator: true }, { label: 'Undo', hint: MODKEY + ' Z', disabled: !history.canUndo || !history.canUndo(), onClick: () => api.undo() }, { label: 'Redo', onClick: () => api.redo() });
      }
      return items;
    }
    const MODKEY = /Mac|iPhone|iPad/.test(navigator.platform || '') ? '⌘' : 'Ctrl';
    container.addEventListener('contextmenu', e => {
      if (!(paneEls.sequence.contains(e.target) || (paneEls.map && paneEls.map.contains(e.target)))) return;
      e.preventDefault();
      root.CloneBio.contextMenu.show(contextItems(e.target), e.clientX, e.clientY);
    });

    // ── options (side panel) ──
    // every option is remembered by its label so the menus can switch it too
    const optionControls = {};
    const check = (label, checked, onchange) => { const l = el('label', 'wb-check', '<input type="checkbox"' + (checked ? ' checked' : '') + '> ' + label); const input = l.querySelector('input'); input.onchange = e => onchange(e.target.checked); optionControls[label] = input; return l; };
    const section = (title, ...items) => { const d = el('div', 'wb-opt-group'); d.append(el('h4', null, title), ...items); return d; };
    const findBar = el('div', 'wb-bar wb-find');
    findBar.hidden = true;
    findBar.innerHTML = '<input type="search" class="wb-search wb-find-input" placeholder="Find bases, or type a base number…" aria-label="Find in sequence"><span class="wb-find-count" aria-live="polite"></span><button type="button" data-find="prev" aria-label="Previous match">↑</button><button type="button" data-find="next" aria-label="Next match">↓</button>' + (isDna ? '<label class="wb-check"><input type="checkbox" class="wb-find-both" checked> Both strands</label>' : '') + '<label class="wb-check" title="Also find sequences that differ from this one in a few places">Differ in up to <input type="number" class="wb-find-mis" min="0" max="8" value="0" aria-label="Mismatches allowed"> places</label>' + '<button type="button" data-find="close" aria-label="Close find">×</button>';
    paneEls.sequence.prepend(findBar);
    let mapSection = null;
    if (isDna) {
      const png = el('button', 'wb-btn', 'Save map as PNG'); png.type = 'button';
      png.onclick = () => { map.toPng(2).then(bytes => (options && options.saveImage ? options.saveImage(doc.name + '-map', bytes) : null)).then(r => { if (r) notify('Saved ' + (r.name || 'the map') + '.', true); }, err => notify(err.message)); };
      const filterLabel = el('label', 'wb-field'); filterLabel.append(el('span', null, 'Which enzymes'), enzymeFilterSelect());
      const zoom = el('label', 'wb-field'); zoom.append(el('span', null, 'Zoom'), Object.assign(el('input'), { type: 'range', min: 1, max: 3, step: 0.25, value: 1 })); zoom.querySelector('input').oninput = e => map.setZoom(e.target.value);
      mapSection = section('Map', zoom, png);          // only shown while the map is
      optsEl.append(
        section('Enzymes', filterLabel,
          check('Show enzyme sites', state.show.enzymes, v => { state.show.enzymes = v; applyEnzymes(); }),
          check('Other names for the same site', state.show.alts, v => { state.show.alts = v; applyEnzymes(); })),
        section('Show', check('Annotations', state.show.features && state.show.seqFeatures, v => { state.show.features = state.show.seqFeatures = v; applyShow(); }), check('Primers', state.show.primers && state.show.seqPrimers, v => { state.show.primers = state.show.seqPrimers = v; applyShow(); }), check('Amino acids under coding features', state.translations, v => { state.translations = v; sv.setTranslations(v); }), check('Space the bases in tens', state.spaced, v => { state.spaced = v; LS.set('clonebio.spaced', v ? '1' : '0'); sv.setGrouping(v); }), check('Map above the sequence', state.mapAbove, v => { state.mapAbove = v; LS.set('clonebio.mapAbove', v ? '1' : '0'); stage.dataset.orient = v || stage.clientWidth < 880 ? 'stack' : 'side'; if (map) requestAnimationFrame(() => map.refit()); })),
        mapSection);
    } else {
      optsEl.append(section('Sequence', check('Annotations', state.show.seqFeatures, v => { state.show.seqFeatures = v; applyShow(); }), check('Space the bases in tens', state.spaced, v => { state.spaced = v; LS.set('clonebio.spaced', v ? '1' : '0'); sv.setGrouping(v); })));
    }


    // ── rows, colours and figures (Wave 1 spec 07) ──
    const CBr = root.CloneBio;
    state.palette = ['standard', 'safe'].includes(LS.get('clonebio.palette', 'standard')) ? LS.get('clonebio.palette', 'standard') : 'standard';
    state.perRow = Number(LS.get('clonebio.perRow', '0')) || 0;
    const live = el('div', 'wb-sr'); live.setAttribute('role', 'status'); live.setAttribute('aria-live', 'polite'); container.appendChild(live);
    const announce = text => { live.textContent = ''; setTimeout(() => { live.textContent = text; }, 30); };
    const palSel = el('select', 'wb-select'); palSel.setAttribute('aria-label', 'Annotation colours');
    for (const pl of CBr.a11y.PALETTES) { const o = el('option', null, pl.name); o.value = pl.id; palSel.appendChild(o); }
    palSel.value = state.palette; palSel.title = CBr.a11y.PALETTES.find(x => x.id === state.palette).note;
    palSel.onchange = () => { state.palette = palSel.value; LS.set('clonebio.palette', state.palette); palSel.title = CBr.a11y.PALETTES.find(x => x.id === state.palette).note; if (map) map.setDoc(viewDoc(doc)); sv.setDoc(viewDoc(doc), { keepView: true }); };
    const perRowInput = Object.assign(el('input', 'wb-search'), { type: 'number', min: CBr.rows.MIN_PER_ROW, max: CBr.rows.MAX_PER_ROW, step: 10, placeholder: 'fit window', value: state.perRow || '' });
    perRowInput.setAttribute('aria-label', 'Bases per line in the sequence view (empty fits the window)');
    perRowInput.onchange = () => { const v = perRowInput.value === '' ? 0 : CBr.rows.clampPerRow(perRowInput.value); perRowInput.value = v || ''; state.perRow = v; LS.set('clonebio.perRow', String(v)); sv.setPerRow(v); };
    const palField = el('label', 'wb-field'); palField.append(el('span', null, 'Annotation colours'), palSel);
    const rowField = el('label', 'wb-field'); rowField.append(el('span', null, 'Bases per line'), perRowInput);
    const figBtn = (label, fn) => { const b = el('button', 'wb-btn', label); b.type = 'button'; b.onclick = fn; return b; };
    optsEl.append(section('Colours and lines', palField, rowField, figBtn('Print the sequence rows…', () => api.printRows()), figBtn('Save rows as SVG…', () => api.exportFigure('rows', 'svg')), figBtn('Save rows as PDF…', () => api.exportFigure('rows', 'pdf'))));
    if (isDna) mapSection.append(figBtn('Save map as SVG…', () => api.exportFigure('map', 'svg')), figBtn('Save map as PDF…', () => api.exportFigure('map', 'pdf')));

    // a figure for saving: the map or the rows, drawn from the document's numbers (core/figures.js), as SVG or PDF with real text
    function figureFor(kind, format) {
      const F = CBr.figures, S = CBr.scene;
      let scenes;
      if (kind === 'map') scenes = [F.mapScene(doc, { sites: state.mapSites.map(x => ({ name: x.name, pos: x.pos, count: x.count })), palette: state.palette, primers: state.show.primers })];
      else scenes = F.rowsPages(doc, { perRow: state.perRow || 60, group: state.spaced ? 10 : 0, translations: state.translations, palette: state.palette, fit: format === 'svg' }).pages;
      return format === 'svg' ? new TextEncoder().encode(S.toSvg(scenes[0])) : S.toPdf(scenes);
    }
    // printing: the pages are put in the window for the print dialog and removed when it closes
    function printRowsNow() {
      const r = CBr.figures.rowsPages(doc, { perRow: state.perRow || 60, group: state.spaced ? 10 : 0, translations: state.translations, palette: state.palette });
      const holder = document.createElement('div'); holder.id = 'cb-print';
      holder.innerHTML = r.pages.map(pg => '<div class="cb-print-page">' + CBr.scene.toSvg(pg).replace(/^<\?xml[^>]*>\s*/, '') + '</div>').join('');
      document.body.appendChild(holder); document.body.classList.add('cb-printing');
      const done = () => { document.body.classList.remove('cb-printing'); holder.remove(); window.removeEventListener('afterprint', done); };
      window.addEventListener('afterprint', done);
      try { window.print(); } catch (_) { done(); }
    }

    // ── the keyboard: Left and Right (or Up and Down) walk the annotations on the map, the table follows ──
    function stepFeature(dir) {
      const f = CBr.a11y.neighbour(doc, state.info.feature && state.info.feature.id, dir);
      if (!f) return;
      const ps = f.locations, range = ps.length === 1 ? { from: ps[0].from, to: ps[0].to } : { from: Math.min(...ps.map(q => q.from)), to: Math.max(...ps.map(q => q.to)) };
      select(range, { feature: f });
      sv.scrollTo(range.from);
      announce(CBr.a11y.describeFeature(f, n, doc.molecule));
    }

    // ── the bar above the stage: layout, find, and the Display choices ──
    const shapeSeg = el('span', 'wb-seg'); shapeSeg.setAttribute('role', 'group'); shapeSeg.setAttribute('aria-label', 'Shape');
    function renderShape() {
      if (!isDna) return;
      shapeSeg.innerHTML = ['linear', 'circular'].map(v => '<button type="button" data-act="set-shape" data-shape="' + v + '" class="' + ((v === 'circular') === !!doc.circular ? 'on' : '') + '" aria-pressed="' + ((v === 'circular') === !!doc.circular) + '">' + (v === 'linear' ? 'Linear' : 'Circular') + '</button>').join('');
    }
    if (isDna) optsEl.prepend(section('Shape', shapeSeg));
    const layoutSeg = el('div', 'wb-seg wb-layout'); layoutSeg.setAttribute('role', 'group'); layoutSeg.setAttribute('aria-label', 'What the stage shows');
    if (isDna) {
      for (const [id, label] of [['map', 'Map'], ['both', 'Map and sequence'], ['sequence', 'Sequence']]) {
        const b = el('button', null, label); b.type = 'button'; b.dataset.layout = id;
        b.onclick = () => setLayout(id);
        layoutSeg.appendChild(b);
      }
      bar.appendChild(layoutSeg);
    }
    bar.appendChild(el('span', 'wb-spacer'));
    const findBtn = el('button', 'wb-chip', '<span class="wb-chip-ico">⌕</span> Find'); findBtn.type = 'button'; findBtn.title = 'Find in the sequence (Ctrl or Cmd F)'; findBtn.onclick = () => showFind();
    const dispBtn = el('button', 'wb-chip', 'Display <svg viewBox="0 0 12 12" width="11" height="11" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>'); dispBtn.type = 'button'; dispBtn.setAttribute('aria-haspopup', 'true'); dispBtn.setAttribute('aria-expanded', 'false');
    bar.append(findBtn, dispBtn);
    function closePop() { pop.hidden = true; dispBtn.setAttribute('aria-expanded', 'false'); document.removeEventListener('pointerdown', onPopOutside, true); }
    function onPopOutside(e) { if (!pop.contains(e.target) && !dispBtn.contains(e.target) && !e.target.closest('.dd-menu')) closePop(); }
    dispBtn.onclick = () => {
      if (!pop.hidden) { closePop(); return; }
      pop.hidden = false; dispBtn.setAttribute('aria-expanded', 'true');
      const r = dispBtn.getBoundingClientRect(), c = container.getBoundingClientRect();
      pop.style.top = (r.bottom - c.top + 6) + 'px'; pop.style.right = Math.max(8, c.right - r.right) + 'px';
      document.addEventListener('pointerdown', onPopOutside, true);
    };
    pop.addEventListener('keydown', e => { if (e.key === 'Escape') { closePop(); dispBtn.focus(); } });

    function enzymeFilterSelect() {
      const sel = document.createElement('select');
      sel.className = 'wb-select';
      sel.setAttribute('aria-label', 'Which enzymes to show');
      fillFilterOptions(sel);
      sel.value = state.filter;
      sel.onchange = () => { state.filter = sel.value; state.extra.clear(); state.hide.clear(); syncSelects(); applyEnzymes(); };
      return sel;
    }
    // The lists on offer come from Settings: the built-in ones that are on, then the person's own.
    function store() { return root.CloneBio.libraryStore; }
    function offered() { const st = store(); return EL.options(st ? st.getSetting('hiddenLists', []) : [], st ? st.getSetting('enzymeLists', []) : []); }
    function fillFilterOptions(sel) { sel.textContent = ''; for (const [v, label] of offered()) sel.appendChild(new Option(label, v)); }
    function syncSelects() { for (const s of container.querySelectorAll('select.wb-select[aria-label="Which enzymes to show"]')) { fillFilterOptions(s); s.value = state.filter; } }
    function customList() { const st = store(); return state.filter.startsWith('list:') && st ? st.getSetting('enzymeLists', []).find(l => 'list:' + l.id === state.filter) : null; }

    // The enzymes a list holds (those that cut, except for the Golden Gate list, where 'does not cut' is the useful answer).
    function baseEnzymes() {
      const all = scan();
      const one = all.filter(x => enz.protoNames.has(x.enzyme.name) && !enz.isModDependent(x.enzyme.name));   // one name per group of identical enzymes, none that need methylated DNA
      switch (state.filter) {
        case 'unique6': return one.filter(x => x.sites.length === 1 && x.enzyme.site.length >= 6);
        case 'unique': return one.filter(x => x.sites.length === 1);
        case 'dual': return one.filter(x => x.sites.length <= 2);
        case 'preset': return all.filter(x => presetSet.has(x.enzyme.name));
        case 'neb': return all.filter(x => x.enzyme.suppliers.includes('N'));
        default: { const l = customList(); if (l) return (l.enzymes || []).filter(nm => enz.byName[nm]).map(nm => all.find(x => x.enzyme.name === nm) || { enzyme: enz.byName[nm], sites: [] }); return []; }
        case 'gg': return GG_ENZYMES.filter(nm => enz.byName[nm]).map(nm => all.find(x => x.enzyme.name === nm) || { enzyme: enz.byName[nm], sites: [] });
      }
    }
    // What is shown: the list, plus enzymes the user ticked that are not in it, minus ones they unticked.
    function visibleEnzymes() {
      const base = baseEnzymes().filter(x => x.sites.length && !state.hide.has(x.enzyme.name));
      const have = new Set(base.map(x => x.enzyme.name));
      return base.concat(scan().filter(x => state.extra.has(x.enzyme.name) && !have.has(x.enzyme.name)));
    }

    // Sites an enzyme cannot cut because of Dam/Dcm methylation, per the settings: [{ ...site, blocked: ['Dam'] }]
    const methLib = root.CloneBio.methylation;
    function methOpts() { const st = store(); return st ? methLib.fromSettings((k, d) => st.getSetting(k, d)) : {}; }
    function annotated(x) { return methLib.annotate(doc.seq, doc.circular, x.sites, x.enzyme.name, methOpts()); }
    const BLOCK_TIP = 'Blocked by Dam/Dcm methylation if this DNA came from a dam+ / dcm+ strain';

    function applyShow() {
      if (!isDna) { sv.setFeatureShow({ features: state.show.seqFeatures, primers: true }); return; }
      map.setShow({ features: state.show.features, primers: state.show.primers });
      sv.setFeatureShow({ features: state.show.seqFeatures, primers: state.show.seqPrimers });
    }

    function applyEnzymes() {
      if (!isDna) return;
      const shown = state.show.enzymes ? visibleEnzymes() : [];
      const mapSites = [], seqSites = [];
      // Enzymes that cut in the same place share one label; other enzymes with the same site can be listed after them.
      const groups = new Map();
      for (const x of shown) for (const s of annotated(x)) {
        const key = s.cutTop + '/' + s.cutBottom;
        let g = groups.get(key);
        if (!g) groups.set(key, g = { pos: s.cutTop, bottom: s.cutBottom, from: s.from, to: s.to, names: [], others: new Set(), count: x.sites.length });
        g.names.push(x.enzyme.name + (s.blocked.length ? '*' : ''));
        if (state.show.alts) { const proto = enz.prototypes.find(p => p.name === x.enzyme.name); if (proto) for (const o of proto.others) g.others.add(o); }
      }
      for (const g of groups.values()) {
        const names = [...new Set(g.names)].sort();
        const plain = new Set(names.map(n => n.replace('*', '')));
        const others = [...g.others].filter(o => !plain.has(o)).slice(0, 4);
        mapSites.push({ name: names.join(' · '), others, pos: g.pos, count: g.count });
        seqSites.push({ name: names.join(' · '), others, cutTop: g.pos, cutBottom: g.bottom, from: g.from, to: g.to, unique: g.count === 1 });
      }
      mapSites.sort((a, b) => a.pos - b.pos);
      state.mapSites = mapSites;
      map.setSites(mapSites);
      if (typeof renderStatus === 'function') renderStatus();
      sv.setSites(seqSites);
      renderEnzymes();
    }

    // ── enzymes tab ──
    const enzPane = paneEls.enzymes;
    const enzSearch = isDna ? document.createElement('input') : null;
    if (isDna) {
      enzSearch.type = 'search'; enzSearch.placeholder = 'Find an enzyme or site…'; enzSearch.setAttribute('aria-label', 'Find an enzyme or site'); enzSearch.className = 'wb-search';
      enzSearch.oninput = () => { state.search = enzSearch.value.trim().toLowerCase(); renderEnzymes(); };
      const bar = el('div', 'wb-bar');
      bar.append(enzSearch, el('span', 'wb-bar-note', '* = blocked by Dam/Dcm methylation'));
      enzPane.append(bar);
    }
    const enzBody = el('div', 'wb-table-wrap');
    if (isDna) enzPane.append(enzBody);

    function renderEnzymes() {
      if (!isDna) return;
      const shown = new Set(visibleEnzymes().map(x => x.enzyme.name));
      const scanned = scan();
      let list;
      if (state.search) {
        list = scanned.filter(x => x.enzyme.name.toLowerCase().includes(state.search) || x.enzyme.site.toLowerCase().includes(state.search));
      } else {
        const byName = new Map(baseEnzymes().map(x => [x.enzyme.name, x]));
        for (const x of scanned) if (state.extra.has(x.enzyme.name) && !byName.has(x.enzyme.name)) byName.set(x.enzyme.name, x);
        list = [...byName.values()];
      }
      list.sort((a, b) => (a.sites.length || 99) - (b.sites.length || 99) || a.enzyme.name.localeCompare(b.enzyme.name));
      const noCut = state.search ? enz.catalog.filter(e => (e.name.toLowerCase().includes(state.search) || e.site.toLowerCase().includes(state.search)) && !scanned.some(x => x.enzyme === e)) : [];
      let h = '<table class="wb-table"><thead><tr><th>Show</th><th>Enzyme</th><th>Site</th><th>Cuts</th><th>Cut after base</th><th>Ends</th><th>Sold by</th><th>Same site, other names</th></tr></thead><tbody>';
      for (const x of list) {
        const e = x.enzyme, ann = annotated(x).sort((a, b) => a.cutTop - b.cutTop), pos = ann.map(s => s.cutTop + (s.blocked.length ? '*' : ''));
        const star = ann.some(s => s.blocked.length) ? '<span class="wb-star" title="' + BLOCK_TIP + '">*</span>' : '';
        h += '<tr data-enzyme="' + esc(e.name) + '"' + (x.sites.length ? '' : ' class="wb-nocut"') + '><td><input type="checkbox" ' + (shown.has(e.name) ? 'checked ' : '') + (x.sites.length ? '' : 'disabled ') + 'aria-label="Show ' + esc(e.name) + '"></td><td>' + esc(e.name) + star + '</td><td class="mono">' + esc(e.site) + '</td><td>' + (x.sites.length || '0 (does not cut)') + '</td><td>' + esc(pos.slice(0, 12).join(', ') + (pos.length > 12 ? ', …' : '')) + '</td><td>' + enz.overhangKind(e) + (enz.overhangOf(e) ? ' ' + Math.abs(enz.overhangOf(e)) + ' nt' : '') + '</td><td>' + esc(e.suppliers.split('').join(' ')) + '</td><td class="wb-others">' + esc(((enz.prototypes.find(p => p.name === e.name) || { others: [] }).others).slice(0, 6).join(', ')) + '</td></tr>';
      }
      for (const e of noCut) h += '<tr class="wb-nocut"><td></td><td>' + esc(e.name) + '</td><td class="mono">' + esc(e.site) + '</td><td>0 (does not cut)</td><td></td><td>' + enz.overhangKind(e) + '</td><td>' + esc(e.suppliers.split('').join(' ')) + '</td><td></td></tr>';
      if (!list.length && !noCut.length) h += '<tr><td colspan="8" class="wb-empty">No enzymes to show.</td></tr>';
      enzBody.innerHTML = h + '</tbody></table>';
    }
    if (isDna) {
      enzBody.addEventListener('change', e => {
        const row = e.target.closest('tr[data-enzyme]');
        if (!row || e.target.type !== 'checkbox') return;
        const name = row.dataset.enzyme;
        // Ticking or unticking changes only that enzyme; the list itself stays as chosen.
        const inList = baseEnzymes().some(x => x.enzyme.name === name);
        if (e.target.checked) { if (inList) state.hide.delete(name); else state.extra.add(name); }
        else if (inList) state.hide.add(name); else state.extra.delete(name);
        applyEnzymes();
      });
      enzBody.addEventListener('click', e => {
        const row = e.target.closest('tr[data-enzyme]');
        if (!row || e.target.type === 'checkbox') return;
        const x = scan().find(s => s.enzyme.name === row.dataset.enzyme);
        if (!x) return;
        // clicking the same enzyme again goes on to its next site
        const sorted = x.sites.slice().sort((a, b) => a.cutTop - b.cutTop);
        const k = ((siteCursor[x.enzyme.name] == null ? -1 : siteCursor[x.enzyme.name]) + 1) % sorted.length;
        siteCursor[x.enzyme.name] = k;
        visitSite(sorted[k].cutTop, x.enzyme.name + (sorted.length > 1 ? ' (' + (k + 1) + ' of ' + sorted.length + ')' : ''), e.shiftKey, { enzyme: x.enzyme, site: Object.assign({ name: x.enzyme.name }, sorted[k]) });
      });
    }

    // ── features tab ──
    // ── history tab ──
    // Every change made in this session, newest first: click one to go back (or forward) to the sequence as it was then.
    const histPane = paneEls.history;
    const histBar = el('div', 'wb-bar'), histList = el('div', 'wb-table-wrap');
    histBar.appendChild(el('span', 'wb-bar-note', 'Everything done to this sequence. Click a row from this session to go back to that point; the whole record is saved in GenBank and EMBL files and read back when they are opened again.'));
    // Notes and attachments live in the hidden .clonebio folder beside the file; the page asks the desktop for them (options.sidecar)
    const sideApi = options && options.sidecar, side = el('div', 'wb-side');
    histPane.append(histBar, histList);
    if (sideApi) {
      side.innerHTML = '<div class="wb-bar"><span class="wb-bar-note" data-side="ident"></span></div>' +
        '<div class="wb-bar"><strong>Notes and attachments</strong><button type="button" class="wb-btn" data-side="attach">Attach a file…</button></div>' +
        '<div class="wb-bar"><input type="text" class="wb-search" data-side="text" placeholder="Write a note about this sequence…" aria-label="A note about this sequence"><button type="button" class="wb-btn" data-side="note">Add note</button></div>' +
        (isDna && root.CloneBio.protocol ? '<div class="wb-bar"><strong>Protocol card</strong><select class="wb-select" data-side="card" aria-label="Protocol card"><option value="">choose a card…</option>' + root.CloneBio.protocol.CARDS.map(c => '<option value="' + c.id + '">' + esc(c.title.replace(/\{name\}/g, 'this sequence')) + '</option>').join('') + '</select><span class="wb-bar-note">Amounts are worked out from this sequence as it is now. Generic starting points, not a kit sheet.</span></div><div class="wb-bar" data-side="cardfields"></div><pre class="pp-dna" data-side="cardtext" hidden></pre><div class="wb-bar" data-side="cardbtns" hidden><button type="button" class="wb-btn" data-side="cardnote">Add as a note</button><button type="button" class="wb-btn" data-side="cardcopy">Copy</button></div>' : '') +
        '<div class="wb-table-wrap" data-side="list"></div>';
      histPane.appendChild(side);
    }
    const sideEl = k => side.querySelector('[data-side="' + k + '"]');
    let sideSeq = 0;
    // protocol cards (Wave 2 slice C, L4): fields typed here, amounts from the sequence as it is now, saved as an ordinary note beside the file
    const PR = root.CloneBio.protocol;
    let cardText = '';
    function drawCard() {
      const sel = sideEl('card'); if (!sel) return;
      const card = PR.CARDS.find(c => c.id === sel.value), box = sideEl('cardfields'), pre = sideEl('cardtext'), btns = sideEl('cardbtns');
      if (!card) { box.textContent = ''; pre.hidden = true; btns.hidden = true; cardText = ''; return; }
      if (box.dataset.card !== card.id) { box.dataset.card = card.id; box.innerHTML = card.inputs.map(i => '<label class="tv-zoom">' + esc(i.label) + (i.unit ? ' (' + esc(i.unit) + ')' : '') + ' <input class="wb-search" data-cf="' + i.key + '" ' + (i.type === 'number' ? 'type="number" min="0" step="any"' : 'type="text"') + ' aria-label="' + esc(i.label) + '"></label>').join(''); }
      const vals = {}; for (const i of box.querySelectorAll('input')) if (i.value.trim() !== '') vals[i.dataset.cf] = i.type === 'number' ? CloneBio.numfmt.fromInput(i) : i.value.trim();
      pre.hidden = false;
      try { const r = PR.render(card, PR.context(doc, vals)); cardText = r.text; pre.textContent = r.text; btns.hidden = false; }
      catch (e) { cardText = ''; btns.hidden = true; pre.textContent = e.code === 'MISSING_FIELD' ? 'Fill in the boxes above: this card needs "' + e.field + '".' : e.message; }
    }
    let runRows = [];
    async function renderSide() {
      if (!sideApi || histPane.hidden) return;
      const mine = ++sideSeq, info = sideApi.info();
      sideEl('ident').textContent = info.id ? 'Identifier ' + info.id + (info.parent ? ' · copied from ' + info.parent : '') : 'No identifier yet. One is added the first time you save.';
      let r = null;
      try { r = await sideApi.list(); } catch (_) { r = null; }
      if (mine !== sideSeq) return;
      const rows = ((r && r.items) || []).filter(x => x.kind !== 'version' && x.kind !== 'history'), list = sideEl('list');
      runRows = rows;
      const kind = x => (x.kind === 'attachment' ? 'File' : x.kind === 'note' ? 'Note' : 'Run');
      const when = x => esc(String(x.created || '').replace('T', ' ').replace(/\.\d+Z$/, 'Z'));
      const body = x => x.kind === 'attachment' ? esc(x.label || x.fileName) + ' <span class="wb-bar-note">' + esc(x.fileName) + ' · ' + fmtNum(Math.round((x.size || 0) / 1024)) + ' KB</span> ' + (/\.(png|jpe?g|tiff?|gif|bmp|webp|pdf|txt|csv)$/i.test(x.fileName || '') && sideApi.open ? '<button type="button" class="wb-btn" data-att="' + esc(x.id) + '" data-act="open">Open</button> ' : '') + '<button type="button" class="wb-btn" data-att="' + esc(x.id) + '">Save a copy…</button>' + (sideApi.remove ? ' <button type="button" class="wb-btn" data-att="' + esc(x.id) + '" data-act="remove">Remove…</button>' : '')
        : x.kind === 'note' ? esc(String(x.text || '').slice(0, 600)) : (x.run && x.run.params && x.run.params.method && root.CloneBio.provenance ? esc(root.CloneBio.provenance.describe(x.run)) + ' <button type="button" class="wb-btn" data-replay="' + runRows.indexOf(x) + '">Run again and compare</button>' : esc(x.tool || 'run') + ' <span class="wb-bar-note">recorded</span>');
      list.innerHTML = rows.length ? '<table class="wb-table"><thead><tr><th></th><th>What</th><th>Added</th></tr></thead><tbody>' + rows.map(x => '<tr><td>' + kind(x) + '</td><td>' + body(x) + '</td><td>' + when(x) + '</td></tr>').join('') + '</tbody></table>'
        : '<p class="wb-bar-note">' + (r && r.noFile ? 'Save this sequence to a file to keep notes and files with it.' : 'Nothing attached yet. Notes and files are kept in a hidden folder beside this file.') + '</p>';
    }
    if (sideApi) {
      side.addEventListener('click', async e => {
        const b = e.target.closest('[data-side],[data-att],[data-replay]');
        if (!b) return;
        if (b.dataset.replay !== undefined) { const run = runRows[Number(b.dataset.replay)]; if (run && sideApi.replay) notify(sideApi.replay(run.run), true); return; }
        if (b.dataset.att) {
          if (b.dataset.act === 'open') await sideApi.open(b.dataset.att);
          else if (b.dataset.act === 'remove') { await sideApi.remove(b.dataset.att); renderSide(); }
          else await sideApi.saveCopy(b.dataset.att);
          return;
        }
        if (b.dataset.side === 'cardnote') { if (cardText && await sideApi.note(cardText)) renderSide(); return; }
        if (b.dataset.side === 'cardcopy') { try { await navigator.clipboard.writeText(cardText); } catch (_) { /* clipboard not available */ } return; }
        if (b.dataset.side === 'attach') { await sideApi.attach(); renderSide(); }
        else if (b.dataset.side === 'note') { const box = sideEl('text'), text = box.value.trim(); if (!text) return; if (await sideApi.note(text)) box.value = ''; renderSide(); }
      });
      side.addEventListener('input', e => { if (e.target.dataset && e.target.dataset.cf !== undefined) drawCard(); });
      side.addEventListener('change', e => { if (e.target.matches && e.target.matches('[data-side="card"]')) drawCard(); });
      side.addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.matches('[data-side="text"]')) { e.preventDefault(); side.querySelector('[data-side="note"]').click(); } });
    }
    // ── versions: named versions and automatic snapshots, and a comparison of any two ──
    const verEl = el('div', 'wb-side');
    const verChecked = new Set();
    let verRows = [], verSeq = 0;
    if (verApi) {
      verEl.innerHTML = '<div class="wb-bar"><strong>Versions</strong><input type="text" class="wb-search" data-ver="name" placeholder="Name this version…" aria-label="A name for this version"><button type="button" class="wb-btn" data-ver="save">Save version</button><button type="button" class="wb-btn" data-ver="compare">Compare</button></div>' +
        '<div class="wb-table-wrap" data-ver="list"></div><div class="wb-table-wrap" data-ver="diff"></div>' +
        (verApi.saveLog ? '<div class="wb-bar"><strong>Steps</strong><button type="button" class="wb-btn" data-ver="savelog">Save the steps beside the file</button><button type="button" class="wb-btn" data-ver="loadlog">Load the saved steps</button></div><p class="wb-bar-note">The steps in the list above are kept only while this tab is open. Saving them puts a small record in the hidden folder beside the file, so Undo can come back after the tab is closed. Your file itself is not changed.</p>' : '');
      histPane.appendChild(verEl);
    }
    const verQ = k => verEl.querySelector('[data-ver="' + k + '"]');
    const whenText = iso => esc(String(iso || '').replace('T', ' ').replace(/\.\d+Z$/, 'Z'));
    async function renderVersions() {
      if (!verApi || histPane.hidden) return;
      const mine = ++verSeq;
      let r = null;
      try { r = await verApi.list(); } catch (_) { r = null; }
      if (mine !== verSeq || !r) return;
      verRows = (r.named || []).map(x => ({ kind: 'named', ref: x.id, title: x.name, note: x.note, created: x.created, length: x.length, features: x.features }))
        .concat((r.auto || []).map(x => ({ kind: 'auto', ref: x.id, title: 'Before an edit that ' + (x.reason || 'changed a lot'), note: x.label ? 'Edit: ' + x.label : '', created: x.created, length: x.length, features: x.features })))
        .sort((p, q) => String(q.created).localeCompare(String(p.created)));
      for (const k of [...verChecked]) if (!verRows.some(x => x.kind + ':' + x.ref === k)) verChecked.delete(k);
      verQ('list').innerHTML = verRows.length ? '<table class="wb-table"><thead><tr><th></th><th>Version</th><th>Kind</th><th>Saved</th><th>Length</th><th>Annotations</th><th></th></tr></thead><tbody>' + verRows.map(x => {
        const key = x.kind + ':' + x.ref;
        return '<tr><td><input type="checkbox" data-vk="' + esc(key) + '" aria-label="Choose to compare"' + (verChecked.has(key) ? ' checked' : '') + '></td><td>' + esc(x.title) + (x.note ? ' <span class="wb-bar-note">' + esc(x.note) + '</span>' : '') + '</td><td>' + (x.kind === 'named' ? 'Named' : 'Automatic') + '</td><td>' + whenText(x.created) + '</td><td>' + fmtNum(x.length || 0) + '</td><td>' + fmtNum(x.features || 0) + '</td><td><button type="button" class="wb-btn" data-vr="' + esc(key) + '">Restore</button></td></tr>';
      }).join('') + '</tbody></table><p class="wb-bar-note">Tick one version to compare it with the sequence as it is now, or two to compare them. Restoring is a step in the history and can be undone. Automatic snapshots are kept on this computer, before an edit that removes a lot.</p>'
        : '<p class="wb-bar-note">' + (r.noFile ? 'Automatic snapshots appear here before an edit that removes a lot. Save this sequence to a file to keep named versions with it.' : 'No versions yet. Name one above, or an automatic snapshot will appear here before an edit that removes a lot.') + '</p>';
    }
    // a version read back as a document
    async function versionDoc(key) {
      const row = verRows.find(x => x.kind + ':' + x.ref === key);
      if (!row) return null;
      const d = await verApi.read(row.kind, row.ref);
      return d ? { row, doc: d } : null;
    }
    const diffTable = (head, rows) => '<table class="wb-table"><thead><tr>' + head.map(h => '<th>' + h + '</th>').join('') + '</tr></thead><tbody>' + rows.map(r => '<tr>' + r.map(c => '<td>' + c + '</td>').join('') + '</tr>').join('') + '</tbody></table>';
    function showDiff(titleA, a, titleB, b) {
      const d = root.CloneBio.docdiff.diff(a, b, { maxText: 40 });
      const featText = f => (f ? esc((f.name || '(no name)') + ' · ' + f.type + ' · ' + f.locations.map(l => fmtNum(l.from + 1) + '..' + fmtNum(l.to)).join(', ')) : '');
      const KIND = { added: 'Added', removed: 'Removed', moved: 'Moved', changed: 'Changed' };
      const rows = d.features.filter(f => f.kind !== 'unchanged').map(f => [KIND[f.kind], featText(f.a), featText(f.b), esc(f.kind === 'moved' ? (f.by > 0 ? 'by +' : 'by ') + fmtNum(f.by) : f.changes.join(', '))]);
      const cut = (t, len) => esc(t) + (len > t.length ? '… (' + fmtNum(len) + ')' : '');
      const edits = d.sequence.edits.slice(0, 30).map(e => [fmtNum(e.at + 1), e.delLength ? cut(e.del, e.delLength) : '', e.insLength ? cut(e.ins, e.insLength) : '']);
      verQ('diff').innerHTML = '<div class="wb-bar"><strong>' + esc(titleA) + ' → ' + esc(titleB) + '</strong></div>' + d.lines.map(l => '<p class="wb-bar-note">' + esc(l) + '</p>').join('') +
        (rows.length ? diffTable(['Annotation', 'Before', 'After', 'What changed'], rows) : '') +
        (edits.length ? diffTable(['At base', 'Taken out', 'Put in'], edits) + (d.sequence.edits.length > 30 ? '<p class="wb-bar-note">…and ' + fmtNum(d.sequence.edits.length - 30) + ' more changes.</p>' : '') : '') +
        (d.primers.length ? diffTable(['Primer', 'Before', 'After'], d.primers.map(p => [esc((p.a || p.b).name || ''), p.a ? esc(p.a.seq || '') : '', p.b ? esc(p.b.seq || '') : ''])) : '');
    }
    async function compareChosen() {
      const keys = [...verChecked];
      if (!keys.length || keys.length > 2) { notify('Tick one version to compare it with now, or two versions to compare them.'); return; }
      const got = [];
      for (const k of keys) { const v = await versionDoc(k); if (!v) { notify('That version could not be read.'); return; } got.push(v); }
      got.sort((p, q) => String(p.row.created).localeCompare(String(q.row.created)));
      if (got.length === 1) showDiff(got[0].row.title, got[0].doc, 'now', doc);
      else showDiff(got[0].row.title, got[0].doc, got[1].row.title, got[1].doc);
    }
    async function restoreVersion(key) {
      const v = await versionDoc(key);
      if (!v) { notify('That version could not be read.'); return; }
      // what is here now is kept as a snapshot first, then the version goes in as one step of the history
      if (verApi.auto) verApi.auto(doc, 'was replaced by restoring "' + v.row.title + '"', 'Restored a version');
      const d = v.doc;
      const next = Object.assign({}, doc, { seq: d.seq, features: d.features, primers: d.primers || [], circular: d.circular, name: d.name || doc.name });
      history.commit(next, null, state.selection, 'Restored version "' + v.row.title + '"');
      installDoc(next, null);
      notify('Restored "' + v.row.title + '". Undo brings back what was here.', true);
    }
    if (verApi) {
      verEl.addEventListener('click', async e => {
        const b = e.target.closest('[data-ver],[data-vr]');
        if (!b) return;
        if (b.dataset.vr) { await restoreVersion(b.dataset.vr); return; }
        if (b.dataset.ver === 'compare') { await compareChosen(); return; }
        if (b.dataset.ver === 'savelog') { const snap = history.snapshot(); snap.seqSha256 = root.CloneBio.sha256.sha256Hex(doc.seq || ''); if (!snap.ops.length) { notify('Make a change first: there are no steps to keep yet.'); return; } await verApi.saveLog(snap); return; }
        if (b.dataset.ver === 'loadlog') {
          if (history.canUndo() || history.canRedo() || history.list().length > 1) { notify('Load the saved steps before making changes in this tab.'); return; }
          const saved = await verApi.loadLog();
          if (!saved) { notify('No saved steps were found for this sequence.'); return; }
          if (saved.seqSha256 && saved.seqSha256 !== root.CloneBio.sha256.sha256Hex(doc.seq || '')) { notify('The sequence is not the one these steps were saved for. It was probably changed in another program, so they were not loaded.'); return; }
          try { history = root.CloneBio.oplog.restore(doc, saved, state.selection, undefined, () => Date.now()); }
          catch (_) { notify('The saved steps do not fit this sequence. It was probably changed in another program, so they were not loaded.'); return; }
          renderHistory(); notify('Loaded ' + saved.ops.length + (saved.ops.length === 1 ? ' step' : ' steps') + '. Undo and Redo work on them.', true);
          return;
        }
        if (b.dataset.ver === 'save') {
          const box = verQ('name'), name = box.value.trim();
          if (!name) { notify('Give this version a name first.'); return; }
          if (await verApi.save(name, doc)) { box.value = ''; renderVersions(); }
        }
      });
      verEl.addEventListener('change', e => { const c = e.target.closest('[data-vk]'); if (c) { if (c.checked) verChecked.add(c.dataset.vk); else verChecked.delete(c.dataset.vk); } });
      verEl.addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.matches('[data-ver="name"]')) { e.preventDefault(); verQ('save').click(); } });
    }
    function renderHistory() {
      if (histPane.hidden) return;
      renderSide();
      renderVersions();
      const rows = history.list().slice().reverse(), pad = k => String(k).padStart(2, '0');
      histList.innerHTML = '<table class="wb-table"><thead><tr><th>#</th><th>Change</th><th>Time</th><th>Length</th><th>Annotations</th></tr></thead><tbody>' + rows.map(r => {
        const d = new Date(r.at);
        return '<tr class="wb-hist' + (r.current ? ' current' : '') + '" data-hist="' + r.index + '" tabindex="0"><td>' + (r.index + 1) + '</td><td>' + esc(r.label) + (r.current ? ' <b>(now)</b>' : '') + '</td><td>' + pad(d.getHours()) + ':' + pad(d.getMinutes()) + ':' + pad(d.getSeconds()) + '</td><td>' + fmtNum(r.length) + (doc.molecule === 'protein' ? ' aa' : ' bp') + '</td><td>' + r.features + '</td></tr>';
      }).join('') + persisted.slice().reverse().map(r => '<tr class="wb-hist old"><td></td><td>' + esc(r.label) + '</td><td>' + esc(String(r.at).replace('T', ' ').replace(/\.\d+Z$/, 'Z')) + '</td><td></td><td></td></tr>').join('') + '</tbody></table>' + (persisted.length ? '<p class="wb-bar-note">Greyed rows were recorded in the file in earlier sessions.</p>' : '');
    }
    histList.addEventListener('click', e => { const tr = e.target.closest('[data-hist]'); if (tr) { const st = history.goto(Number(tr.dataset.hist)); if (st) restore(st); } });
    histList.addEventListener('keydown', e => { if (e.key === 'Enter') { const tr = e.target.closest('[data-hist]'); if (tr) tr.click(); } });

    const featPane = paneEls.features;
    const featBar = el('div', 'wb-bar');
    const featSearch = document.createElement('input');
    featSearch.type = 'search'; featSearch.placeholder = 'Find an annotation…'; featSearch.setAttribute('aria-label', 'Find an annotation'); featSearch.className = 'wb-search';
    featSearch.oninput = () => { state.featSearch = featSearch.value.trim().toLowerCase(); renderFeatures(); };
    const featCount = el('span', 'wb-bar-note', '');
    const countText = () => doc.features.length + ' annotation' + (doc.features.length === 1 ? '' : 's');
    featBar.append(featSearch, featCount);
    const featBody = el('div', 'wb-table-wrap');
    let featureDetect = null, fdFold = null;
    if (isDna) {
      // The list of annotations is what this tab is for, so it sits directly under the search box and takes the room. The three
      // tools that put annotations into the sequence fold away underneath it, shut until one is wanted, one job to a fold.
      const tools = el('div', 'wb-tools');
      const fold = label => {
        const d = el('details', 'wb-tool'), body = el('div', 'wb-fd');
        d.append(el('summary', '', esc(label)), body);
        tools.appendChild(d);
        return d;
      };
      featPane.append(featBar, featBody, tools);
      const addFeatures = feats => commitFeatures(doc.features.concat(feats.map(f => Object.assign({}, f, { id: 0 }))));
      fdFold = fold('Find known features');
      featureDetect = V.createFeatureDetect(fdFold.lastElementChild, { getDoc: () => doc, addFeatures });
      if (V.createTransferPane && options && options.getSequences) transferPane = V.createTransferPane(fold('Carry annotations from another sequence').lastElementChild, { getDoc: () => doc, getSequences: options.getSequences, addFeatures, fileHost: fold('Add annotations from a file').lastElementChild });
    } else featPane.append(featBar, featBody);

    function renderFeatures() {
      featCount.textContent = countText();
      const q = state.featSearch;
      const list = doc.features.filter(f => !q || f.name.toLowerCase().includes(q) || f.type.toLowerCase().includes(q))
        .sort((a, b) => Math.min(...a.locations.map(l => l.from)) - Math.min(...b.locations.map(l => l.from)));
      let h = '<table class="wb-table" role="grid" aria-label="Annotations. Use the up and down arrow keys to move between them."><thead><tr><th>Name</th><th>Type</th><th>Location</th><th>Length</th><th>Direction</th></tr></thead><tbody>';
      for (const f of list) {
        const len = f.locations.reduce((t, l) => t + dna.rangeLength(l, n), 0);
        h += '<tr data-fid="' + f.id + '" tabindex="-1" aria-selected="false"><td><span class="wb-swatch" aria-hidden="true" style="background:' + safeColour(f.color) + '"></span>' + esc(f.name) + '</td><td>' + esc(f.type) + '</td><td>' + esc(layout.locationsText(f.locations, n)) + '</td><td>' + fmtNum(len) + (doc.molecule === 'protein' ? ' aa' : ' bp') + '</td><td>' + (f.strand > 0 ? 'forward' : f.strand < 0 ? 'reverse' : '—') + '</td></tr>';
      }
      if (!list.length) h += '<tr><td colspan="5" class="wb-empty">' + (doc.features.length ? 'No annotations match.' : 'This sequence has no annotations.') + '</td></tr>';
      featBody.innerHTML = h + '</tbody></table>';
      highlightRows();
    }
    featBody.addEventListener('click', e => {
      const row = e.target.closest('tr[data-fid]');
      const f = row && doc.features.find(x => x.id === Number(row.dataset.fid));
      if (!f) return;
      const parts = f.locations;
      const range = parts.length === 1 ? { from: parts[0].from, to: parts[0].to } : { from: Math.min(...parts.map(p => p.from)), to: Math.max(...parts.map(p => p.to)) };
      select(range, { feature: f });
      sv.scrollTo(range.from);
    });
    function highlightRows() {
      const id = state.info.feature && state.info.feature.id;
      const trs = [...featBody.querySelectorAll('tr[data-fid]')];
      trs.forEach((tr, i) => { const on = Number(tr.dataset.fid) === id; tr.classList.toggle('wb-row-on', on); tr.setAttribute('aria-selected', String(on)); tr.tabIndex = on || (i === 0 && !trs.some(x => Number(x.dataset.fid) === id)) ? 0 : -1; });
    }
    // the table is a list the keyboard can walk: Up, Down, Home, End, Page Up and Page Down move and select; Enter or Space selects the focused row
    featBody.addEventListener('keydown', e => {
      const trs = [...featBody.querySelectorAll('tr[data-fid]')], at = trs.indexOf(e.target.closest('tr[data-fid]'));
      if (at < 0) return;
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); trs[at].click(); return; }
      if (!['ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'].includes(e.key)) return;
      e.preventDefault();
      const to = root.CloneBio.a11y.moveIndex(at, e.key, trs.length, 8);
      if (to >= 0) { trs[to].click(); const again = [...featBody.querySelectorAll('tr[data-fid]')][to]; if (again) again.focus(); }
    });

    // ── properties ──
    // The selection read in the frame of the nearest coding sequence (overlapping it, or within 60 bases of it), so DNA added next to a
    // gene, such as a tag or a linker, can be checked for staying in frame. Codons follow the gene's own frame and direction.
    function inFrame(r) {
      let best = null;
      for (const f of doc.features) {
        if (f.type !== 'CDS' || !f.locations.length || f.locations.some(l => l.from > l.to)) continue;
        const lo = Math.min(...f.locations.map(l => l.from)), hi = Math.max(...f.locations.map(l => l.to));
        const gap = r.to <= lo ? lo - r.to : r.from >= hi ? r.from - hi : 0;
        if (gap <= 60 && (!best || gap < best.gap)) best = { f, gap, lo, hi };
      }
      if (!best) return null;
      const anchor = best.f.strand < 0 ? best.hi : best.lo;                 // codon boundaries are 3 apart from the gene's start (or end, if it reads backwards)
      const b0 = r.from + (((anchor - r.from) % 3) + 3) % 3, codons = Math.floor((r.to - b0) / 3);
      if (codons < 1) return null;
      let seg = doc.seq.slice(b0, b0 + 3 * codons);
      if (best.f.strand < 0) seg = dna.reverseComplement(seg);
      return { name: best.f.name, aa: dna.translate(seg) };
    }
    function renderProps() {
      let h = '';
      const r = state.selection, info = state.info;
      if (r && r.from < r.to && isDna) {
        const fr = inFrame(r);
        if (fr) h += '<h4>In frame with ' + esc(fr.name) + '</h4><div class="seq-box">' + esc(fr.aa.slice(0, 200)) + (fr.aa.length > 200 ? '…' : '') + '</div>';
      }
      if (info.feature) {
        const f = info.feature;
        h += '<h4>' + esc(f.name) + '</h4><dl><dt>Type</dt><dd>' + esc(f.type) + '</dd><dt>Location</dt><dd>' + esc(layout.locationsText(f.locations, n)) + '</dd><dt>Direction</dt><dd>' + (f.strand > 0 ? 'forward' : f.strand < 0 ? 'reverse' : 'none') + '</dd>';
        for (const k of Object.keys(f.qualifiers)) {
          if (k === 'translation' || k.startsWith('ApEinfo')) continue;
          h += '<dt>' + esc(k) + '</dt><dd>' + esc(f.qualifiers[k].join('; ').slice(0, 300)) + '</dd>';
        }
        h += '</dl>';
        if (f.type === 'CDS' && isDna) {
          const p = proteinOf(f);
          h += '<h4>Protein</h4><dl><dt>Length</dt><dd>' + p.replace(/\*$/, '').length + ' aa</dd></dl><div class="seq-box">' + esc(p.slice(0, 400)) + (p.length > 400 ? '…' : '') + '</div><div class="wb-actions"><button type="button" data-act="copyprot">Copy protein</button></div>';
        }
      }
      if (info.site) {
        const e = info.enzyme || enz.byName[info.site.name];
        if (e) {
          const sites = (scan().find(x => x.enzyme === e) || { sites: [] }).sites;
          h += '<h4>' + esc(e.name) + '</h4><dl><dt>Recognises</dt><dd class="mono">' + esc(e.site) + '</dd><dt>Ends</dt><dd>' + enz.overhangKind(e) + (enz.overhangOf(e) ? ' overhang, ' + Math.abs(enz.overhangOf(e)) + ' nt' : '') + '</dd><dt>Cuts here</dt><dd>' + sites.length + ' time' + (sites.length === 1 ? '' : 's') + '</dd><dt>Cut after base</dt><dd>' + esc(sites.map(s => s.cutTop).join(', ')) + '</dd></dl>';
        }
      }
      // closing the card keeps it closed until the selection or what is shown changes
      const cardKey = (r ? r.from + ':' + r.to : '') + '|' + (info && info.feature ? info.feature.id : '') + '|' + (info && info.site ? info.site.name : '') + '|' + (info && info.enzyme ? info.enzyme : '');
      if (state.cardClosed === cardKey) h = ''; else state.cardClosed = null;
      state.cardKey = cardKey;
      if (h) h = '<button type="button" class="wb-card-x" data-act="close-card" aria-label="Close the details">×</button>' + h;
      infoEl.innerHTML = h;
      card.hidden = !h;
    }
    function proteinOf(f) {
      let bases = '';
      for (const l of f.locations) bases += dna.sliceRange(doc.seq, l);
      return dna.translate(f.strand < 0 ? dna.reverseComplement(bases) : bases);
    }
    const onPanelClick = e => {
      const act = e.target.dataset && e.target.dataset.act;
      if (!act) return;
      if (act === 'close-card') { state.info = {}; state.cardClosed = null; renderProps(); state.cardClosed = state.cardKey; renderProps(); highlightRows(); return; }
      if (act === 'topology') { toggleTopology(); return; }
      if (act === 'set-shape') { if ((e.target.dataset.shape === 'circular') !== !!doc.circular) toggleTopology(); return; }
      if (act === 'copy' || act === 'copyrc') { const payload = copyPayload(act === 'copyrc'); if (payload) writeClipboard(payload, e.target); return; }
      const text = act === 'copyprot' && state.info.feature ? proteinOf(state.info.feature).replace(/\*$/, '') : '';
      if (text && navigator.clipboard) navigator.clipboard.writeText(text).then(() => { e.target.textContent = 'Copied'; setTimeout(renderProps, 900); }, () => {});
    };
    card.addEventListener('click', onPanelClick); pop.addEventListener('click', onPanelClick);

    let dgRender = () => {};
    let noticeTimer = null;
    function notify(msg, calm) {
      status.textContent = msg; status.classList.toggle('wb-warn', !calm);
      clearTimeout(noticeTimer);
      noticeTimer = setTimeout(() => { status.classList.remove('wb-warn'); renderStatus(); }, 4500);
    }

    // The selection's details (where it is, how long, GC and melting temperature) are in the bar at the bottom.
    function renderStatus() {
      status.classList.remove('wb-warn');
      const r = state.selection, unitWord = doc.molecule === 'protein' ? 'aa' : 'bp';
      if (!r) { status.textContent = doc.molecule === 'protein' ? fmtNum(n) + ' aa' : n ? 'GC ' + (dna.gcFraction(doc.seq) * 100).toFixed(1) + '%' + (map && map.capNote && map.capNote() ? ' · * ' + map.capNote() : '') : ''; return; }
      if (r.from === r.to) { status.textContent = 'Cursor ' + layout.rangeText(r, n); return; }
      let text = 'Selected ' + layout.rangeText(r, n) + ' · ' + fmtNum(dna.rangeLength(r, n)) + ' ' + unitWord;
      if (isDna) {
        const f = root.CloneBio.primers.dnaFacts(dna.sliceRange(doc.seq, r), store() ? store().getConditions() : null);
        text += ' · GC ' + f.gc.toFixed(1) + '%' + (Number.isFinite(f.tm) ? ' · Tm ' + f.tm.toFixed(1) + ' °C' : '');
        status.title = f.method || '';
      }
      status.textContent = text;
    }

    // ── editing ──
    // Re-draws everything from a new document. Typing in a large sequence re-scans enzymes after a short
    // pause so keystrokes stay quick.
    let refreshTimer = null;
    function installDoc(next, selection, opts) {
      if (next.seq !== doc.seq && state.tracks && state.tracks.length) { state.tracks = []; sv.setTracks([]); if (map) map.setTracks([]); setTimeout(() => { if (typeof renderAlign === 'function') renderAlign(); notify('The sequence changed, so the aligned reads were removed.'); }, 0); }
      doc = next;
      try { hits = []; hitAt = -1; findCount.textContent = ''; } catch (_) { /* the find bar is not built yet */ }   // old find positions no longer fit the new sequence
      n = doc.seq.length;
      scanned = null;
      sv.setDoc(viewDoc(doc), { keepView: true });
      if (map) map.setDoc(viewDoc(doc));
      select(selection, {});
      if (selection) sv.scrollTo(selection.to);
      const heavy = () => { renderHistory(); if (isDna) applyEnzymes(); renderFeatures(); renderProps(); renderShape(); dgRender(); if (ppane) ppane.refresh({ keep: !!(opts && opts.annotationOnly) }); };
      clearTimeout(refreshTimer);
      if (n <= 30000) heavy(); else refreshTimer = setTimeout(heavy, 200);
      notifyChange();
    }

    // ── copying, and visiting restriction sites ──
    const siteCursor = {};
    let lastSite = null;
    // What a copy of the selection carries: plain DNA letters, plus the annotations inside it for pasting elsewhere.
    function copyPayload(reverse) {
      const r = state.selection;
      if (!r || r.from === r.to) return null;
      const payload = clip.extract(doc, r, { reverse });
      root.CloneBio.clipMemory = payload;
      return payload;
    }
    function writeClipboard(payload, button) {
      root.CloneBio.clipMemory = payload;
      if (!navigator.clipboard) return;
      navigator.clipboard.writeText(payload.text).then(() => {
        if (button) { button.textContent = 'Copied'; setTimeout(renderProps, 900); }
        notify('Copied ' + fmtNum(payload.text.length) + (doc.molecule === 'protein' ? ' aa' : ' bp') + (payload.reverse ? ' (reverse complement)' : '') + (payload.features.length ? ' with ' + payload.features.length + ' annotation' + (payload.features.length === 1 ? '' : 's') : '') + '.', true);
      }, () => notify('Could not copy to the clipboard.'));
    }
    // Sites that were clicked stay bold on the map and in the sequence while they are the ends of a selection.
    function markSites(list) { if (map) map.setMarked(list); if (sv.setMarked) sv.setMarked(list); }
    // Click a site to go to it. Clicking another with Shift held selects everything between the two and copies it.
    function visitSite(pos, label, shift, info) {
      const here = { pos, label };
      if (shift && lastSite && lastSite.pos !== pos) {
        const a = lastSite.pos, b = pos, len = doc.seq.length;
        let range = { from: Math.min(a, b), to: Math.max(a, b) };
        if (doc.circular) { const fwd = (b - a + len) % len, back = (a - b + len) % len; range = fwd <= back ? { from: a, to: b } : { from: b, to: a }; }
        select(range, { re: true });
        sv.scrollTo(range.from);
        // the enzyme named for a site: the first of the names sharing it that cuts this sequence just once (the best one to cut with)
        const nameOf = l => { const names = String(l).split(/[\s·]+/).map(x => x.replace('*', '')).filter(Boolean); return names.find(nm => ((scan().find(x => x.enzyme.name === nm) || { sites: [] }).sites.length === 1)) || names[0]; };
        state.reSel = { enzymes: [...new Set([nameOf(lastSite.label), nameOf(label)])], range };
        const pending = root.CloneBio.clipMemory;
        if (pending && pending.reSource && pending.reSource.doc !== doc) {
          // a stretch copied from two sites on another map is waiting: selecting here marks where it goes, and pasting starts the cloning
          notify('Selected between ' + lastSite.label + ' and ' + label + '. Paste (Ctrl or Cmd V) to clone the copied fragment in here.', true);
        } else {
          const payload = copyPayload(false);
          // a stretch copied from one restriction site to another remembers where it came from, so pasting it between two sites on
          // another map can start a restriction cloning instead of a plain paste
          if (payload) { payload.reSource = { doc, enzymes: state.reSel.enzymes.slice() }; writeClipboard(payload); }
          notify('Selected and copied ' + fmtNum(dna.rangeLength(range, doc.seq.length)) + ' bp between ' + lastSite.label + ' and ' + label + (doc.circular ? ' (the shorter way round)' : '') + '. Select two sites on another map and paste to clone it in.', true);
        }
        markSites([a, b]);
        lastSite = here;
        return;
      }
      select({ from: pos, to: pos }, Object.assign({ site: { name: label, pos } }, info || {}));
      sv.scrollTo(pos);
      lastSite = here;
      markSites([pos]);
      if (!shift) notify(label + ' cuts after base ' + fmtNum(pos) + '. Shift-click another site to select and copy between them.', true);
    }

    // ── editing: plan, check, apply ──
    // An edit starts as a plan { kind, from, to, text, typed, dir }, so it can be shown, adjusted and confirmed
    // before anything changes. `text` replaces bases [from, to); from > to is a stretch over the origin.
    const settings = () => root.CloneBio.libraryStore;
    const unit = () => (doc.molecule === 'protein' ? 'amino acid' : 'base');
    const count = k => fmtNum(k) + ' ' + unit() + (k === 1 ? '' : 's');

    const removedOf = plan => (plan.from <= plan.to ? doc.seq.slice(plan.from, plan.to) : dna.sliceRange(doc.seq, { from: plan.from, to: plan.to }));
    // The document an edit would give; used to apply it and to preview it.
    function resultOf(plan) {
      const next = plan.from <= plan.to ? edit.replaceRange(doc, plan.from, plan.to, plan.text) : edit.replaceRange(edit.replaceRange(doc, 0, plan.to, ''), plan.from - plan.to, n - plan.to, plan.text);
      if (!plan.features || !plan.features.length || plan.features.length === 0) return next;
      // Pasting annotated DNA over a stretch replaces the annotations that were wholly inside it, instead of leaving them
      // stretched over the new bases (replacing a promoter with another one must not keep the old promoter's name and parts).
      if (plan.from < plan.to) {
        const inside = f => f.locations.every(l => l.from <= l.to && l.from >= plan.from && l.to <= plan.to);
        const gone = new Set(doc.features.filter(inside).map(f => f.id));
        if (gone.size) next.features = next.features.filter(f => !gone.has(f.id));
      }
      let maxId = next.features.reduce((m, f) => Math.max(m, f.id || 0), 0);
      const placed = clip.place(plan.features, plan.from <= plan.to ? plan.from : plan.from - plan.to).map(f => Object.assign(f, { id: ++maxId, color: f.color || root.CloneBio.formats.colorForType(f.type) }));
      return Object.assign({}, next, { features: next.features.concat(placed) });
    }
    const caretAfter = plan => (plan.from <= plan.to ? plan.from : plan.from - plan.to) + plan.text.length;

    function applyPlan(plan) {
      let next;
      try { next = resultOf(plan); } catch (e) { notify(e.message); return; }
      const c = caretAfter(plan), sel = { from: c, to: c };
      const removed = removedOf(plan).length, added = plan.text.length, u = doc.molecule === 'protein' ? ' aa' : ' bp';
      commitOp(next, sel, state.selection, removed && added ? 'Replaced ' + removed + ' with ' + added + u : added ? 'Inserted ' + added + u : 'Deleted ' + removed + u);
      installDoc(next, sel);
    }

    // Annotations that came with the text being pasted, if it is what was last copied in CloneBio.
    function pastedFeatures(text, raw) {
      if (doc.molecule !== 'DNA') return null;
      let p = null;
      try { p = raw ? JSON.parse(raw) : null; } catch (_) { p = null; }
      const mem = root.CloneBio.clipMemory;
      const clean = t => String(t || '').toUpperCase().replace(/[^A-Z*]/g, '');
      const use = p && clean(p.text) === text ? p : mem && clean(mem.text) === text ? mem : null;
      return use && use.features && use.features.length ? use.features : null;
    }

    function planFor(a) {
      const r = state.selection;
      if (a.type === 'insert' || a.type === 'paste') {
        const c = edit.checkInsert(doc, a.text);
        if (c.rejected.length) { notify('Not inserted: ' + c.rejected.join(', ') + (doc.molecule === 'protein' ? ' is not an amino acid letter.' : ' is not a DNA code. Use A, C, G, T or an ambiguity code such as N.')); return null; }
        if (!c.text) return null;
        if (!r) { notify('Click in the sequence to choose where to type.'); return null; }
        return { kind: r.from === r.to ? 'insert' : 'replace', from: r.from, to: r.to, text: c.text, typed: a.type === 'insert', dir: 0, features: a.type === 'paste' ? pastedFeatures(c.text, a.payload) : null };
      }
      if (a.type === 'delete') {
        if (!r) { notify('Click in the sequence first.'); return null; }
        if (a.dir === 0 || r.from !== r.to) return { kind: 'delete', from: r.from, to: r.to, text: '', dir: 0 };
        const p = r.from;
        if (a.dir < 0 && p > 0) return { kind: 'delete', from: p - 1, to: p, text: '', dir: -1 };
        if (a.dir > 0 && p < n) return { kind: 'delete', from: p, to: p + 1, text: '', dir: 1 };
      }
      return null;
    }

    // Keys pressed while the check window is open can change the edit: more typed bases, or one more deleted.
    function adjustPlan(key, plan) {
      if (key.length === 1 && /[A-Za-z*]/.test(key) && plan.typed) {
        const c = edit.checkInsert(doc, key);
        if (c.rejected.length) { notify(key.toUpperCase() + ' is not valid here.'); return undefined; }
        return Object.assign({}, plan, { text: plan.text + c.text });
      }
      if (key === 'Backspace') {
        if (plan.typed && plan.text) return Object.assign({}, plan, { text: plan.text.slice(0, -1) });
        if (plan.kind === 'delete' && plan.dir < 0 && plan.from > 0) return Object.assign({}, plan, { from: plan.from - 1 });
      }
      if (key === 'Delete' && plan.kind === 'delete' && plan.dir > 0 && plan.to < n) return Object.assign({}, plan, { to: plan.to + 1 });
      return undefined;
    }

    const shorten = (s, k) => { const max = k || 80; return s.length > max ? s.slice(0, Math.ceil(max / 2)) + '…' + s.slice(-Math.floor(max / 4)) : s; };
    function describeEdit(plan) {
      const removed = removedOf(plan), text = plan.text;
      const eff = removed && text ? 'replace' : removed ? 'delete' : text ? 'insert' : 'none';
      if (eff === 'none') return { title: 'Nothing to change', html: '<p class="ec-note">Type ' + unit() + 's to insert, or press Esc to cancel.</p>', blocked: true };
      const title = eff === 'insert' ? 'Insert ' + count(text.length) : eff === 'delete' ? 'Delete ' + count(removed.length) : 'Replace ' + count(removed.length) + ' with ' + count(text.length);
      const wrap = plan.from > plan.to;
      const where = eff === 'insert' ? (plan.from === 0 ? 'at the very start' : plan.from === n ? 'at the very end' : 'between ' + unit() + ' ' + fmtNum(plan.from) + ' and ' + fmtNum(plan.from + 1))
        : layout.rangeText({ from: plan.from, to: plan.to }, n);
      let h = '<div class="ec-preview mono">' + (wrap ? '' : '<span class="ec-ctx">' + (plan.from > 12 ? '…' : '') + esc(doc.seq.slice(Math.max(0, plan.from - 12), plan.from)) + '</span>') +
        (removed ? '<del>' + esc(shorten(removed)) + '</del>' : '') + (text ? '<ins>' + esc(shorten(text)) + '</ins>' : '') +
        (wrap ? '' : '<span class="ec-ctx">' + esc(doc.seq.slice(plan.to, plan.to + 12)) + (plan.to + 12 < n ? '…' : '') + '</span>') + '</div>';
      const bpWord = doc.molecule === 'protein' ? ' aa' : ' bp', delta = text.length - removed.length;
      const tile = (label, value, extra, cls) => '<div class="ec-tile' + (cls ? ' ' + cls : '') + '"><span>' + label + '</span><b>' + value + '</b>' + (extra ? '<small>' + extra + '</small>' : '') + '</div>';
      let facts = '';
      if (text && doc.molecule !== 'protein') { const f = root.CloneBio.primers.dnaFacts(text, store() ? store().getConditions() : null); facts = tile('GC', Number.isFinite(f.gc) ? f.gc.toFixed(1) + '%' : '–') + (Number.isFinite(f.tm) ? tile('Tm', f.tm.toFixed(1) + ' °C') : ''); }
      h += '<div class="ec-tiles">' + tile('Where', esc(where), '', 'wide') +
        (removed ? tile('Removing', '<span class="mono ec-del">' + esc(shorten(removed, 28)) + '</span>', count(removed.length), 'wide') : '') +
        (text ? tile('Adding', '<span class="mono ec-ins">' + esc(shorten(text, 28)) + '</span>', count(text.length), 'wide') : '') +
        tile('Length', fmtNum(n) + ' → ' + fmtNum(n + delta) + bpWord, (delta >= 0 ? '+' : '') + delta) + facts + '</div>';
      let next = null;
      try { next = resultOf(plan); } catch (e) { return { title, html: h + '<p class="ec-bad">' + esc(e.message) + '</p>', blocked: true }; }
      // annotations
      const lenOf = (f, len) => f.locations.reduce((t, l) => t + dna.rangeLength(l, len), 0);
      const items = [];
      let moved = 0;
      for (const f of doc.features) {
        const g = next.features.find(x => x.id === f.id);
        const nm = '<b>' + esc(f.name) + '</b> (' + esc(f.type) + ')';
        if (!g) { items.push('<li class="ec-bad">' + nm + ' is removed: all of it is deleted.</li>'); continue; }
        const a = lenOf(f, n), b = lenOf(g, next.seq.length);
        if (a !== b) {
          items.push('<li>' + nm + ' changes from ' + fmtNum(a) + ' to ' + fmtNum(b) + (doc.molecule === 'protein' ? ' aa' : ' bp') + '.</li>');
          if (f.type === 'CDS' && doc.molecule === 'DNA') items.push(((b - a) % 3 === 0 ? '<li class="ec-ok">' : '<li class="ec-bad">') + 'Reading frame of ' + esc(f.name) + ': ' + ((b - a) % 3 === 0 ? 'stays in frame (a change of ' + Math.abs(b - a) + ' ' + unit() + (Math.abs(b - a) === 1 ? '' : 's') + ' is a multiple of 3).' : 'a change of ' + Math.abs(b - a) + ' ' + unit() + (Math.abs(b - a) === 1 ? '' : 's') + ' puts it OUT of frame (frameshift).') + '</li>');
        } else if (f.locations[0].from !== g.locations[0].from) moved++;
      }
      if (items.length) h += '<h4>Annotations</h4><ul class="ec-list">' + items.join('') + '</ul>';
      if (plan.features && plan.features.length) h += '<h4>Annotations that come with it</h4><ul class="ec-list">' + plan.features.slice(0, 8).map(f => '<li class="ec-ok"><b>' + esc(f.name) + '</b> (' + esc(f.type) + ')</li>').join('') + (plan.features.length > 8 ? '<li class="ec-muted">and ' + (plan.features.length - 8) + ' more</li>' : '') + '</ul>';
      // restriction sites among the enzymes being shown
      if (isDna && n <= 30000) {
        const shown = visibleEnzymes().map(x => x.enzyme);
        const after = enz.scan(next.seq, next.circular, shown), before = scan();
        const changes = [];
        for (const e of shown) {
          const a = (before.find(x => x.enzyme === e) || { sites: [] }).sites.length, b = after.find(x => x.enzyme === e).sites.length;
          if (a !== b) changes.push('<li>' + esc(e.name) + ': ' + a + (a === 1 ? ' site' : ' sites') + ' → ' + b + (b === 1 ? ' site' : ' sites') + (a === 1 && b === 0 ? ' <span class="ec-bad">(unique site lost)</span>' : b === 1 && a !== 1 ? ' <span class="ec-ok">(now unique)</span>' : '') + '</li>');
        }
        if (changes.length) h += '<h4>Restriction sites you are showing</h4><ul class="ec-list">' + changes.slice(0, 8).join('') + (changes.length > 8 ? '<li class="ec-muted">and ' + (changes.length - 8) + ' more</li>' : '') + '</ul>';
      }
      return { title, html: h, blocked: false };
    }

    async function runPlan(plan) {
      const result = await V.askEdit({
        plan, describe: describeEdit, onKey: adjustPlan
      });
      sv.focus();
      if (result) applyPlan(result);
    }

    // Delete or Backspace removes the annotation or primer that is selected; with none selected it removes the bases.
    function handleEdit(a) {
      // site to site copied on one map, pasted between two sites of another: that is restriction cloning
      const mem = root.CloneBio.clipMemory, clean = t => String(t || '').toUpperCase().replace(/[^A-Z*]/g, '');
      if (a.type === 'paste' && mem && mem.reSource && mem.reSource.doc !== doc && state.reSel && clean(a.text) === clean(mem.text) && options && options.onCloneFromSites) {
        options.onCloneFromSites({ method: 'restriction', run: true, vector: { name: doc.name, doc, enzymes: state.reSel.enzymes.slice() }, insert: { name: mem.reSource.doc.name, doc: mem.reSource.doc, enzymes: mem.reSource.enzymes.slice() } });
        return;
      }
      const f = a.type === 'delete' && state.info.feature && doc.features.find(x => x.id === state.info.feature.id);
      if (f) {
        commitFeatures(doc.features.filter(x => x.id !== f.id));
        select(null, {});
        notify('Removed ' + (f.type === 'primer_bind' ? 'primer ' : 'annotation ') + f.name + '. Undo brings it back.');
        return;
      }
      const plan = planFor(a);
      if (plan) runPlan(plan);
    }

    function toggleTopology() {
      if (doc.circular && doc.features.some(f => f.locations.some(l => l.from > l.to))) { notify('Some features run over the origin, so this cannot be made linear yet.'); return; }
      const next = Object.assign({}, doc, { circular: !doc.circular });
      commitOp(next, state.selection, state.selection, next.circular ? 'Made circular' : 'Made linear');
      installDoc(next, state.selection);
    }

    function restore(st) {
      if (!st) return false;
      installDoc(st.doc, st.selection);
      return true;
    }

    // ── digest tab ──
    // Pick enzymes and see the fragments they make. The picture of the gel is drawn in one place only, the Simulate Gel tool:
    // "Show on gel" puts this digest in a lane there.
    const dgPane = paneEls.digest;
    if (isDna) {
      dgPane.innerHTML =
        '<div class="wb-bar dg-bar">' + V.enzymeChipsHtml('data-dg="enzymes"', state.digest.enzymes.join(' ')) + '</div>' +
        '<div class="wb-bar dg-opts"><label class="wb-check"><input type="checkbox" data-dg="partial"> Partial digest</label>' +
        '<label class="wb-check"><input type="checkbox" data-dg="singles"> Also put each enzyme alone on the gel</label>' +
        '<button type="button" class="primary" data-dg="send" title="Open Simulate Gel with this digest in a lane">Show on gel</button></div>' +
        '<div class="dg-notes" aria-live="polite"></div>' +
        '<div class="dg-body"><div class="dg-table wb-table-wrap"></div></div>';
      const chipBox = dgPane.querySelector('[data-chips]'), dgNotes = dgPane.querySelector('.dg-notes');
      const dgTable = dgPane.querySelector('.dg-table');

      // one shared list of enzyme names for every enzyme box in the app
      if (!document.getElementById('cb-enzymes')) {
        const dl = document.createElement('datalist');
        dl.id = 'cb-enzymes';
        for (const e of enz.catalog) dl.appendChild(new Option(e.name));
        document.body.appendChild(dl);
      }
      const lookup = new Map(enz.catalog.map(e => [e.name.toLowerCase(), e.name]));

      // "How this was worked out": fixed-rule sentences (core/explain.js); not shown for a partial digest, which the rules do not cover
      function explainBlock(r, d) {
        if (d.partial || !r.fragments.length || !root.CloneBio.explain) return '';
        try {
          const ex = root.CloneBio.explain.explainDigest({ doc, result: r });
          return ex && ex.sentences.length ? '<details class="dg-explain"><summary>How this was worked out</summary><p>' + esc(ex.text) + '</p></details>' : '';
        } catch (_) { return ''; }
      }
      function renderDigest() {
        const d = state.digest;
        const r = digestLib.digest(doc, d.enzymes, Object.assign({ partial: d.partial }, methOpts()));
        const siteCount = Object.fromEntries(r.perEnzyme.map(p => [p.name, p.sites]));
        V.setEnzymeChipLabels(chipBox, Object.fromEntries(d.enzymes.map(nm => [nm, { text: siteCount[nm] === 0 ? 'no sites' : siteCount[nm] + (siteCount[nm] === 1 ? ' site' : ' sites'), warn: siteCount[nm] === 0 }])));
        dgNotes.textContent = '';
        for (const t of r.notes.concat(r.perEnzyme.filter(p => p.sites === 0).length === d.enzymes.length && d.enzymes.length ? ['None of these enzymes cut this sequence.'] : [])) dgNotes.appendChild(Object.assign(document.createElement('p'), { textContent: t }));
        const total = r.fragments.reduce((t, f) => t + f.length, 0);
        let h = '<table class="wb-table"><thead><tr><th>#</th><th>Size (bp)</th><th>Position</th><th>Left end</th><th>Right end</th><th>Methylation</th></tr></thead><tbody>';
        const endText = (enzName, e) => !enzName ? '<span class="wb-muted">molecule end</span>' : esc(enzName) + ' · ' + (e.kind === 'blunt' ? 'blunt' : e.kind + ' ' + e.nt + ' nt' + (e.bases ? ' (' + esc(e.bases) + ')' : ''));
        const cutFlags = new Map(r.cuts.map(c => [c.pos, c.flags]));
        for (const f of r.fragments) {
          const flags = [...new Set([].concat(cutFlags.get(f.from) || [], cutFlags.get(f.to) || []))];
          h += '<tr data-frag="' + f.id + '"><td>' + f.id + '</td><td>' + fmtNum(f.length) + (f.linearised ? ' (opened circle)' : '') + '</td><td>' + (f.uncut ? 'not cut' : esc(layout.rangeText({ from: f.from, to: f.to === 0 ? n : f.to }, n))) + '</td><td>' + (f.uncut ? '' : endText(f.leftEnzyme, f.leftEnd)) + '</td><td>' + (f.uncut ? '' : endText(f.rightEnzyme, f.rightEnd)) + '</td><td>' + (flags.length ? '<span class="wb-flag" title="A cut site overlaps this methylation site">' + flags.join(', ') + '</span>' : '') + '</td></tr>';
        }
        dgTable.innerHTML = h + '</tbody></table><div class="wb-total">' + r.fragments.length + ' fragment' + (r.fragments.length === 1 ? '' : 's') + (d.partial ? '' : ' · total ' + fmtNum(total) + ' bp') + '</div>' + explainBlock(r, d);
        dgPane._result = r;
      }
      dgRender = renderDigest;

      dgPane.addEventListener('click', e => {
        const a = e.target.dataset && e.target.dataset.dg;
        if (a === 'send') {
          if (!state.digest.enzymes.length) { notify('Add at least one enzyme first.'); return; }
          if (options && options.onSendToGel) options.onSendToGel({ docName: doc.name, enzymes: state.digest.enzymes.slice(), partial: state.digest.partial, singles: state.digest.singles, src: 'dock' });
        } else {
          const row = e.target.closest('tr[data-frag]');
          const f = row && dgPane._result.fragments.find(x => x.id === Number(row.dataset.frag));
          if (f && !f.uncut) { select(f.from === f.to ? { from: 0, to: n } : { from: f.from, to: f.to === 0 ? n : f.to }, {}); for (const t of dgTable.querySelectorAll('tr')) t.classList.toggle('wb-row-on', t === row); }
        }
      });
      dgPane.addEventListener('change', e => {
        const a = e.target.dataset && e.target.dataset.dg;
        if (a === 'enzymes') state.digest.enzymes = e.target.value.split(/\s+/).filter(Boolean);
        else if (a === 'partial') state.digest.partial = e.target.checked;
        else if (a === 'singles') state.digest.singles = e.target.checked;
        else return;
        renderDigest();
      });
    }

    // ── aligned reads ──
    // Reads or other sequences are aligned to this one and drawn as lines under it in the sequence view: dots where they agree, their
    // own base where they differ, a dash where they lack a base. They are listed here, and can be hidden, moved or removed.
    const alignPane = paneEls.align || document.createElement('div');       // a protein has no Align tab, so its list goes nowhere
    let trackId = 0;
    state.tracks = [];
    function pushTracks() { const vis = state.tracks.filter(t => t.visible); sv.setTracks(vis); if (map) map.setTracks(vis); }
    function addAligned(list) {
      const AL = root.CloneBio.align, T = root.CloneBio.tracks;
      let added = 0;
      for (const r of list) {
        const seq = String(r.seq || '').toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, '');
        if (!seq) continue;
        try {
          const p = AL.readAgainstReference(doc.seq, seq, { molecule: 'DNA', mode: 'overlap' });
          state.tracks.push(Object.assign({ id: ++trackId, name: r.name || 'read ' + trackId, visible: true, reversed: !!p.reversed }, T.fromRows(p.a, p.b)));
          added++;
        } catch (e) { notify((r.name || 'A sequence') + ': ' + e.message); }
      }
      pushTracks(); renderAlign();
      if (added) { showTab('align'); if (state.layout === 'map') setLayout('both'); }
      return added;
    }
    function renderAlign() {
      if (!isDna) return;
      const rows = state.tracks.map((t, i) => {
        const cov = t.matches + t.mismatches + t.deletions, pct = t.matches + t.mismatches ? Math.round(t.matches / (t.matches + t.mismatches) * 1000) / 10 : 0;
        return '<div class="al2-row' + (t.visible ? '' : ' off') + '" data-i="' + i + '"><label class="al2-eye" title="Show or hide"><input type="checkbox" data-al="vis"' + (t.visible ? ' checked' : '') + '><span>' + esc(t.name) + '</span></label>' +
          '<span class="al2-meta">' + (t.reversed ? 'reverse strand · ' : '') + 'bases ' + fmtNum(t.covered[0] + 1) + '–' + fmtNum(t.covered[1]) + '</span>' +
          '<span class="al2-pill ' + (pct >= 98 ? 'good' : pct >= 90 ? 'ok' : 'low') + '">' + pct + '% identical</span>' +
          '<span class="al2-meta">' + t.mismatches + ' differ · ' + t.deletions + ' missing · ' + t.insertions + ' extra</span>' +
          '<span class="al2-btns"><button type="button" data-al="up" aria-label="Move up">↑</button><button type="button" data-al="down" aria-label="Move down">↓</button><button type="button" data-al="del" aria-label="Remove">×</button></span></div>';
      });
      alignPane.innerHTML = '<div class="wb-bar"><button type="button" class="primary" data-al="import">Import reads or sequences…</button><button type="button" data-al="open">Align open sequences…</button>' + (state.tracks.length ? '<button type="button" data-al="clear">Remove all</button>' : '') + '<span class="wb-bar-note">Reads are lined up under this sequence. A FASTA or multi-FASTA file brings in several at once.</span></div>' +
        '<div class="al2-list">' + (rows.join('') || '<div class="wb-empty">No aligned sequences yet. Import a FASTA or multi-FASTA file, or choose sequences that are open.</div>') + '</div>';
    }
    alignPane.addEventListener('click', async e => {
      const b = e.target.closest('[data-al]'); if (!b) return;
      const a = b.dataset.al, row = b.closest('.al2-row'), i = row ? Number(row.dataset.i) : -1;
      if (a === 'import') {
        if (!(options && options.importFiles)) return;
        const files = await options.importFiles(), list = [];
        for (const f of files || []) { try { for (const d of root.CloneBio.formats.parse(f.name, f.bytes).docs) if (d.seq && d.molecule !== 'protein') list.push({ name: d.name || f.name, seq: d.seq }); } catch (err) { notify(f.name + ': ' + err.message); } }
        if (!list.length) { notify('No DNA sequences were found in that file.'); return; }
        const added = addAligned(list);
        notify('Aligned ' + added + ' sequence' + (added === 1 ? '' : 's') + ' to ' + doc.name + '.', true);
      } else if (a === 'open') { if (options && options.onOpenAlignment) options.onOpenAlignment(); }
      else if (a === 'clear') { state.tracks = []; pushTracks(); renderAlign(); }
      else if (a === 'del' && i >= 0) { state.tracks.splice(i, 1); pushTracks(); renderAlign(); }
      else if (a === 'up' && i > 0) { [state.tracks[i - 1], state.tracks[i]] = [state.tracks[i], state.tracks[i - 1]]; pushTracks(); renderAlign(); }
      else if (a === 'down' && i >= 0 && i < state.tracks.length - 1) { [state.tracks[i + 1], state.tracks[i]] = [state.tracks[i], state.tracks[i + 1]]; pushTracks(); renderAlign(); }
    });
    alignPane.addEventListener('change', e => { if (e.target.dataset.al === 'vis') { const row = e.target.closest('.al2-row'); state.tracks[Number(row.dataset.i)].visible = e.target.checked; pushTracks(); renderAlign(); } });
    renderAlign();

    // ── primers tab ──
    // Adding or removing a primer changes the annotations, so it goes through the same history as typing.
    // Double-click on an annotation or a primer: change its name, type, direction, place, colour or notes, or delete it.
    function editFeatureById(id) {
      const f = doc.features.find(x => x.id === id);
      if (!f) return;
      if (f.type === 'primer_bind' && ppane && ppane.editPrimer && ppane.editPrimer(id)) return;       // a primer opens the primer window: name, letters, where it binds
      V.editFeature({
        feature: f, length: doc.seq.length, circular: !!doc.circular,
        onSave: c => {
          const q = Object.assign({}, f.qualifiers, { label: [c.name] });
          if (c.note) q.note = c.note.split('\n'); else delete q.note;
          const locations = c.locations.map((l, i) => Object.assign({}, f.locations[i] || {}, { from: l.from, to: l.to, strand: c.strand }));
          commitFeatures(doc.features.map(x => (x.id === id ? Object.assign({}, x, { name: c.name, type: c.type, strand: c.strand, color: c.color, locations, qualifiers: q }) : x)));
          notify('Changed ' + c.name + '.', true);
        },
        onDelete: () => { commitFeatures(doc.features.filter(x => x.id !== id)); notify('Deleted ' + f.name + '.', true); }
      });
    }
    function commitFeatures(features, label) {
      let maxId = features.reduce((m, f) => Math.max(m, f.id || 0), 0);
      const withIds = features.map(f => (f.id ? f : Object.assign({}, f, { id: ++maxId, color: f.color || root.CloneBio.formats.colorForType(f.type) })));
      const next = Object.assign({}, doc, { features: withIds });
      commitOp(next, state.selection, state.selection, label || 'Changed annotations');
      installDoc(next, state.selection, { annotationOnly: true });
    }
    const proteinPane = V.createProteinPane(paneEls.protein, { getDoc: () => doc, openDoc: d => { if (options && options.onOpenDoc) options.onOpenDoc(d); } });
    // BLAST: the selected part if there is one, otherwise the whole sequence
    const blast = V.createBlastPane(paneEls.blast, { getQuery: () => {
      const r = state.selection, protein = doc.molecule === 'protein';
      const whole = !r || r.from === r.to;
      const seq = whole ? doc.seq : dna.sliceRange(doc.seq, r);
      return { seq, protein, label: whole ? doc.name : doc.name + ' ' + (r.from + 1) + '..' + r.to };
    }, getEmail: () => (store() ? store().getSetting('blastEmail', '') : '') });
    let ppane = null;
    if (isDna) {
      ppane = V.createPrimersPane(paneEls.primers, {
        getDoc: () => withHistory(doc), getSelection: () => state.selection, select: r => select(r, {}),
        addFeatures: feats => commitFeatures(doc.features.concat(feats)),
        removeFeature: id => commitFeatures(doc.features.filter(f => f.id !== id)),
        replaceFeature: (id, feats) => commitFeatures(doc.features.filter(f => f.id !== id).concat(feats)),
        openDoc: d => { if (options && options.onOpenDoc) options.onOpenDoc(d); },
        recordRun: (run, quiet) => (options && options.recordRun ? options.recordRun(run, quiet) : false), version: () => (options && options.version ? options.version() : 'unknown'),
        sendSizes: x => { if (options && options.onSendSizesToGel) options.onSendSizesToGel(x); },
        notify: msg => notify(msg), store: root.CloneBio.libraryStore
      });
    }

    // ── find ──
    const findInput = findBar.querySelector('.wb-find-input'), findCount = findBar.querySelector('.wb-find-count');
    let hits = [], hitAt = -1;
    function runFind(fromSelection) {
      const q = findInput.value.trim();
      hits = []; hitAt = -1; findCount.textContent = '';
      if (!q) return;
      if (/^\d+$/.test(q)) {                       // a number goes to that base
        const k = CloneBio.numfmt.num(q);
        if (k >= 1 && k <= n) { select({ from: k - 1, to: k }, {}); sv.scrollTo(k - 1); findCount.textContent = 'base ' + k; } else findCount.textContent = 'outside 1–' + n;
        return;
      }
      const both = findBar.querySelector('.wb-find-both');
      const mis = findBar.querySelector('.wb-find-mis');
      hits = finder.findAll(doc, q, { bothStrands: both ? both.checked : false, mismatches: mis ? CloneBio.numfmt.fromInput(mis) || 0 : 0 });
      if (!hits.length) { findCount.textContent = 'no matches'; return; }
      const from = fromSelection && state.selection ? state.selection.to : 0;
      hitAt = hits.findIndex(h => h.from >= from);
      if (hitAt < 0) hitAt = 0;
      goHit(0);
    }
    function goHit(step) {
      if (!hits.length) return;
      hitAt = (hitAt + step + hits.length) % hits.length;
      const h = hits[hitAt];
      select({ from: h.from, to: h.to }, {});
      sv.scrollTo(h.from);
      findCount.textContent = (hitAt + 1) + ' of ' + hits.length + (doc.molecule === 'DNA' ? (h.strand < 0 ? ' · bottom strand (reverse complement)' : ' · top strand') : '') + (h.mismatches ? ' · ' + h.mismatches + ' differ' : '');
    }
    function showFind() {
      showTab('sequence');
      findBar.hidden = false;
      const r = state.selection;
      if (r && r.from < r.to && r.to - r.from <= 60) findInput.value = dna.sliceRange(doc.seq, r);
      findInput.focus(); findInput.select();
      if (findInput.value) { const keep = state.selection; runFind(false); if (keep) { /* selection now on the first match */ } }
    }
    findInput.addEventListener('input', () => runFind(true));
    findInput.addEventListener('keydown', e => {
      if (e.key === 'Enter') { e.preventDefault(); if (!hits.length) runFind(true); else goHit(e.shiftKey ? -1 : 1); }
      else if (e.key === 'Escape') { findBar.hidden = true; sv.focus(); }
    });
    findBar.addEventListener('click', e => {
      const a = e.target.dataset && e.target.dataset.find;
      if (a === 'next') { if (!hits.length) runFind(true); else goHit(1); } else if (a === 'prev') goHit(-1);
      else if (a === 'close') { findBar.hidden = true; sv.focus(); }
    });
    const bothBox = findBar.querySelector('.wb-find-both');
    if (bothBox) bothBox.onchange = () => runFind(true);
    findBar.querySelector('.wb-find-mis').onchange = () => runFind(true);

    // ── the stage and the dock ──
    function setLayout(l, dontSave) {
      state.layout = isDna ? l : 'sequence';
      if (!dontSave) LS.set('clonebio.layout', state.layout);
      applyLayout();
    }
    function applyLayout() {
      const l = state.layout;
      stage.dataset.layout = l;
      if (isDna) { paneEls.map.hidden = l === 'sequence'; divider.hidden = l !== 'both'; for (const b of layoutSeg.children) { const on = b.dataset.layout === l; b.classList.toggle('on', on); b.setAttribute('aria-pressed', String(on)); } }
      paneEls.sequence.hidden = l === 'map';
      requestAnimationFrame(() => { if (map && !paneEls.map.hidden) map.refit(); if (!paneEls.sequence.hidden) sv.refresh(); });
    }
    function applyDock() {
      dock.dataset.open = state.dockOpen ? '1' : '';
      for (const b of tabs.querySelectorAll('.wb-tab')) { const on = state.dockOpen && b.dataset.tab === state.tab; b.classList.toggle('active', on); b.setAttribute('aria-selected', String(on)); }
      for (const [id] of DOCK_TABS) paneEls[id].hidden = !(state.dockOpen && state.tab === id);
      requestAnimationFrame(() => { if (map && !paneEls.map.hidden) map.refit(); if (!paneEls.sequence.hidden) sv.refresh(); });
    }
    function closeDock() { state.dockOpen = false; applyDock(); }
    function showTab(id) {
      if (id === 'map') { if (isDna && state.layout === 'sequence') setLayout('both'); else if (map) map.refit(); return; }
      if (id === 'sequence') { if (isDna && state.layout === 'map') setLayout('both'); else sv.refresh(); return; }
      if (!paneEls[id]) return;
      state.tab = id; state.dockOpen = true;
      if ((id === 'digest' || id === 'enzymes') && options && options.onStep) options.onStep('digest');
      applyDock();
      if (id === 'blast') blast.show();
      if (id === 'protein') { proteinPane.setSelection(state.selection); proteinPane.show(); }
      if (id === 'digest') dgRender();
      if (id === 'history') renderHistory();
      if (id === 'features' && transferPane) transferPane.refresh();
      if (id === 'primers' && ppane) ppane.show();
    }
    // the split between map and sequence, and the height of the dock, are dragged and remembered
    if (isDna) {
      stage.style.setProperty('--split', LS.get('clonebio.split', '0.42'));
      divider.addEventListener('pointerdown', ev => {
        ev.preventDefault(); divider.setPointerCapture(ev.pointerId);
        const move = e => {
          const r = stage.getBoundingClientRect(), stack = stage.dataset.orient === 'stack';
          const f = Math.max(0.2, Math.min(0.8, stack ? (e.clientY - r.top) / r.height : (e.clientX - r.left) / r.width));
          stage.style.setProperty('--split', f.toFixed(3));
        };
        const up = () => { divider.removeEventListener('pointermove', move); divider.removeEventListener('pointerup', up); LS.set('clonebio.split', stage.style.getPropertyValue('--split')); if (map) map.refit(); sv.refresh(); };
        divider.addEventListener('pointermove', move); divider.addEventListener('pointerup', up);
      });
      const stageRo = typeof ResizeObserver === 'function' ? new ResizeObserver(() => { stage.dataset.orient = state.mapAbove || stage.clientWidth < 880 ? 'stack' : 'side'; }) : null;
      if (stageRo) stageRo.observe(stage);
    }
    { const saved = LS.get('clonebio.dockH', null); if (saved) dock.style.setProperty('--dock-h', saved + 'px'); }
    grip.addEventListener('pointerdown', ev => {
      ev.preventDefault(); grip.setPointerCapture(ev.pointerId);
      const move = e => { const r = container.getBoundingClientRect(); const h = Math.max(160, Math.min(r.height - 220, r.bottom - e.clientY - 28)); dock.style.setProperty('--dock-h', Math.round(h) + 'px'); };
      const up = () => { grip.removeEventListener('pointermove', move); grip.removeEventListener('pointerup', up); LS.set('clonebio.dockH', parseInt(dock.style.getPropertyValue('--dock-h'), 10) /* num-ok: a CSS length, not typed text */); if (map) map.refit(); sv.refresh(); };
      grip.addEventListener('pointermove', move); grip.addEventListener('pointerup', up);
    });

    // Switching a list on or off, or editing one, in Settings changes the menus and what is shown.
    const stopSettings = store() ? store().onChange(() => {
      if (!isDna) return;
      if (!offered().some(([v]) => v === state.filter)) { state.filter = 'unique6'; state.extra.clear(); state.hide.clear(); }
      syncSelects(); applyEnzymes();
      if (state.dockOpen && state.tab === 'digest') dgRender();
    }) : () => {};

    map && map.setDoc(viewDoc(doc));
    sv.setDoc(viewDoc(doc));
    if (state.perRow) sv.setPerRow(state.perRow);
    sv.setTranslations(state.translations);
    if (!state.spaced) sv.setGrouping(false);
    renderFeatures();
    renderProps();
    renderStatus();
    state.layout = isDna && n > 0 ? (['map', 'both', 'sequence'].includes(LS.get('clonebio.layout', 'both')) ? LS.get('clonebio.layout', 'both') : 'both') : 'sequence';
    applyLayout(); applyDock(); renderShape();
    if (isDna) applyEnzymes();
    if (n === 0) select({ from: 0, to: 0 }, {});

    const api = {
      getDoc: () => doc,
      // the notes of this sequence are shown again (another machine added one, or one was just added)
      refreshSide: () => renderSide(),
      focusNote() { showTab('history'); setTimeout(() => { const box = sideEl('text'); if (box) box.focus(); }, 0); },
      // from the menus
      showTab(id) { if (paneEls[id]) showTab(id); },
      detectFeatures() {                                                   // the fold is opened as well, so the matches are not run into a shut drawer
        if (!featureDetect) return;
        showTab('features');
        if (fdFold) { fdFold.open = true; fdFold.scrollIntoView({ block: 'nearest' }); }
        featureDetect.run();
      },
      toggleTopology() { if (isDna) toggleTopology(); },
      exportFigure(kind, format) {
        if (kind === 'map' && !map) return;
        if (!doc.seq.length) { notify('There is nothing to draw yet.'); return; }
        let bytes; try { bytes = figureFor(kind, format); } catch (e) { notify(e.message); return; }
        Promise.resolve(options && options.saveBinary ? options.saveBinary(doc.name + (kind === 'map' ? '-map' : '-rows'), bytes, format) : null).then(r => { if (r) notify('Saved ' + (r.name || 'the figure') + '.', true); }, err => notify(err.message));
      },
      printRows() { if (!doc.seq.length) { notify('There is nothing to print yet.'); return; } printRowsNow(); },
      stepFeature,
      saveMapPng() { if (!map) return; showTab('map'); map.toPng(2).then(bytes => (options && options.saveImage ? options.saveImage(doc.name + '-map', bytes) : null)).then(r => { if (r) notify('Saved ' + (r.name || 'the map') + '.', true); }, err => notify(err.message)); },
      toggleOption(label) { const i = optionControls[label]; if (i) { i.checked = !i.checked; i.onchange({ target: i }); } },
      undo() { return restore(history.undo()); },
      redo() { return restore(history.redo()); },
      markSaved() { savedDoc = doc; notifyChange(); },
      isDirty: () => doc !== savedDoc,
      // Renames the sequence; it goes through the history, so it can be undone and the tab shows it as changed.
      setName(name) {
        name = String(name || '').trim();
        if (!name || name === doc.name) return;
        const next = Object.assign({}, doc, { name });
        commitOp(next, state.selection, state.selection, 'Renamed to ' + name);
        installDoc(next, state.selection, { annotationOnly: true });
      },
      // "New annotation…": the selected stretch (or the whole sequence when nothing is selected) is given a name, a type and a direction
      newAnnotation() {
        if (!n) { notify('There is no sequence to annotate yet.'); return; }
        const r = state.selection && state.selection.from !== state.selection.to ? state.selection : { from: 0, to: n };
        const seedFeature = { name: '', type: 'misc_feature', strand: 1, color: root.CloneBio.formats.colorForType('misc_feature'), locations: [{ from: r.from, to: r.to, strand: 1 }], qualifiers: {} };
        V.editFeature({
          feature: seedFeature, length: n, circular: !!doc.circular, isNew: true,
          onSave: c => {
            const q = { label: [c.name] };
            if (c.note) q.note = c.note.split('\n');
            const locations = c.locations.map(l => ({ from: l.from, to: l.to, strand: c.strand }));
            commitFeatures(doc.features.concat([{ id: 0, name: c.name, type: c.type, strand: c.strand, color: c.color, locations, qualifiers: q }]), 'Added ' + c.name);
            notify('Added ' + c.name + '.', true);
          }
        });
      },
      focusSequence() { showTab('sequence'); sv.focus(); },
      selectAll() { select({ from: 0, to: n }, {}); },
      mutate() { if (!ppane) return; showTab('primers'); ppane.showSub('mut'); },
      newPrimer() {
        if (!ppane) return;      // the dialog opens over whatever tab is showing, so the person stays where they were
        // a highlighted stretch of DNA becomes the primer, to be used as a forward or a reverse primer
        const r = state.selection, has = r && r.from !== r.to;
        ppane.newPrimer(has ? { selection: { seq: dna.sliceRange(doc.seq, r), from: r.from, to: r.to } } : {});
      },
      // "Insert bases…": the window asks what to put at the cursor (or in place of the selection), and the edit goes in when it is accepted
      async insertBases() {
        const r = state.selection || { from: n, to: n };
        const where = r.from === r.to ? (r.from === 0 ? 'At the very start' : r.from === n ? 'At the very end' : 'Between ' + (doc.molecule === 'protein' ? 'residue ' : 'base ') + fmtNum(r.from) + ' and ' + fmtNum(r.from + 1)) : 'In place of the selected ' + fmtNum(dna.rangeLength(r, n)) + (doc.molecule === 'protein' ? ' aa' : ' bp') + ' (' + layout.rangeText(r, n) + ')';
        const text = await V.askInsert({ where, molecule: doc.molecule, facts: t => { const f = root.CloneBio.primers.dnaFacts(t, store() ? store().getConditions() : null); return 'GC ' + (Number.isFinite(f.gc) ? f.gc.toFixed(1) + '%' : '–') + (Number.isFinite(f.tm) ? ' · Tm ' + f.tm.toFixed(1) + ' °C' : ''); } });
        sv.focus();
        if (!text) return;
        if (!state.selection) state.selection = r;
        const plan = planFor({ type: 'insert', text });
        if (plan) applyPlan(Object.assign(plan, { typed: false }));
      },
      // Copy the selection as amino acids: 'aa1' / 'aa3' for a protein, 'tr1' / 'tr3' for the translation of selected DNA (frame 1 of the
      // selection, read from the selected CDS annotation's own strand when the selection is exactly that annotation).
      copyAs(kind) {
        const r = state.selection, A = root.CloneBio.aacodes;
        if (!r || r.from === r.to) { notify('Select some ' + (isDna ? 'bases' : 'amino acids') + ' first.'); return; }
        let text = clip.extract(doc, r, { reverse: false }).text.toUpperCase(), label = 'Copied';
        if (isDna) {
          const cds = doc.features.find(f => f.type === 'CDS' && f.locations.length === 1 && f.locations[0].from === r.from && f.locations[0].to === r.to);
          if (cds && cds.strand < 0) text = root.CloneBio.dna.reverseComplement(text);
          text = A.translate(text, 0);
          if (!text) { notify('Select at least three bases to translate.'); return; }
          label = 'Copied the translation';
        }
        const out = /3$/.test(kind) ? A.toThree(text) : text;
        if (!navigator.clipboard) { notify('Could not copy to the clipboard.'); return; }
        navigator.clipboard.writeText(out).then(() => notify(label + ' (' + fmtNum(text.length) + ' aa, ' + (/3$/.test(kind) ? '3-letter' : '1-letter') + ').'), () => notify('Could not copy to the clipboard.'));
      },
      copyReverseComplement() { const p = copyPayload(true); if (p) writeClipboard(p); else notify('Select some bases first.'); },
      find: showFind,
      say: notify,
      refresh() { sv.refresh(); },
      // Adds a library primer to this sequence where it binds; returns a sentence about what happened.
      addPrimer(name, seq) {
        const PLb = root.CloneBio.primerlist, sites = root.CloneBio.pcr.bindingSites(doc, seq, { minExact: 12 });
        if (!sites.length) return name + ' does not bind ' + doc.name + '.';
        commitFeatures(doc.features.concat(sites.map(x => PLb.primerFeature(name, seq, x))));
        return 'Added ' + name + ' to ' + doc.name + ' at ' + sites.length + ' site' + (sites.length === 1 ? '' : 's') + '.';
      },
      addAligned,
      getDigestSetup: () => ({ enzymes: state.digest.enzymes.slice(), partial: state.digest.partial }),
      showTab,
      destroy() { map && map.destroy(); sv.destroy(); if (ppane) ppane.destroy(); blast.destroy(); proteinPane.destroy(); stopSettings(); container.remove(); }
    };
    return api;
  }

  V.createWorkbench = createWorkbench;
})(self);
