// The Gel tab: build a gel lane by lane. A lane can be a ladder, a digest (with one or several enzymes) of any open
// sequence, or fragment sizes typed in. Lanes read the open sequences each time the tab is shown, so edits
// to a sequence show up here.
//
//   const g = CloneBio.views.createGelTab(host, { getSequences() -> [{ tabId, name, doc }], saveImage(name, bytes) });
//   g.addDigest({ tabId, enzymes, partial, singles, src, label });   g.addDigests([{ tabId, enzymes, partial, src, label }, ...]);   g.refresh();   g.destroy();
(function (root) {
  const dna = root.CloneBio.dna, enz = root.CloneBio.enzymes, digestLib = root.CloneBio.digest, gelLib = root.CloneBio.gel, V = root.CloneBio.views;
  function methOpts() { const st = root.CloneBio.libraryStore; return st ? root.CloneBio.methylation.fromSettings((k, d) => st.getSetting(k, d)) : {}; }
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  function createGelTab(host, options) {
    const state = { lanes: [], percent: CloneBio.numfmt.num(root.CloneBio.defaults.get('gelPercent')) || 1.0, stain: root.CloneBio.defaults.get('gelStain'), ladderLabels: true, spread: 1, exposure: 1, nextId: 1 };
    const lookup = new Map(enz.catalog.map(e => [e.name.toLowerCase(), e.name]));
    // one shared list of enzyme names for every enzyme box in the app
    if (!document.getElementById('cb-enzymes')) {
      const dl = document.createElement('datalist');
      dl.id = 'cb-enzymes';
      for (const e of enz.catalog) dl.appendChild(new Option(e.name));
      document.body.appendChild(dl);
    }
    host.textContent = '';
    const root_ = document.createElement('div');
    root_.className = 'gt';
    host.appendChild(root_);
    root_.innerHTML =
      '<aside class="gt-side"><div class="gt-head"><h3>Lanes</h3><div class="gt-adders">' +
      '<button type="button" data-add="ladder">+ Ladder</button><button type="button" data-add="digest">+ DNA</button><button type="button" data-add="sizes">+ Typed sizes</button><button type="button" data-add="file">Open a file…</button></div>' +
      '<div class="gt-all"><div class="gt-all-label">Enzymes for every DNA lane</div>' + V.enzymeChipsHtml('class="gt-all-enz"', '') + '</div></div>' +
      '<div class="gt-lanes"></div></aside>' +
      '<section class="gt-main"><div class="gt-bar"><label class="wb-check">Gel <select class="wb-select" data-g="percent"></select></label>' +
      '<label class="wb-check">Stain <select class="wb-select" data-g="stain"><option value="white">White on dark</option><option value="orange">Orange on dark</option><option value="ink">Dark on light</option></select></label>' +
      '<label class="wb-check"><input type="checkbox" data-g="labels" checked> Ladder sizes</label>' +
      '<label class="wb-check">Brightness <input type="range" min="0.3" max="2" step="0.05" value="1" data-g="exposure"></label>' +
      '<button type="button" data-g="export">Save picture…</button><button type="button" data-g="svg">Save as SVG…</button><button type="button" data-g="pdf">Save as PDF…</button><button type="button" data-g="clear">Clear lanes</button><span class="gt-msg" aria-live="polite"></span></div>' +
      '<div class="gt-stage"><label class="gt-spread" title="Spread: slide up to run the gel longer and pull the bands apart, down to squeeze them together"><span>Spread</span><input type="range" min="0.5" max="1.6" step="0.02" value="1" data-g="spread" aria-label="Spread"></label><div class="gt-canvas"></div></div><p class="gt-note">A simulation: bands are placed by size and brightness follows mass for equal amounts of each fragment. Uncut circular DNA runs differently in a real gel (supercoiled DNA runs faster than its length suggests). Ladder sizes follow published values; check your own lot.</p></section>';
    const lanesEl = root_.querySelector('.gt-lanes'), msg = root_.querySelector('.gt-msg');
    const canvas = V.createGelCanvas(root_.querySelector('.gt-canvas'));
    const pct = root_.querySelector('[data-g=percent]');
    for (const g of gelLib.GELS) pct.appendChild(new Option(g.percent + '%', String(g.percent)));
    pct.value = String(state.percent);
    root_.querySelector('[data-g=stain]').value = state.stain;

    const say = text => { msg.textContent = text; clearTimeout(say.t); say.t = setTimeout(() => { msg.textContent = ''; }, 4500); };
    const seqs = () => (options.getSequences() || []).filter(s => s.doc.molecule === 'DNA');
    const seqById = id => seqs().find(s => s.tabId === id);

    function newLane(type, extra) {
      const first = seqs()[0];
      const base = { id: state.nextId++, type, label: '', ladder: root.CloneBio.defaults.get('gelLadder'), customSizes: (root.CloneBio.libraryStore && root.CloneBio.libraryStore.getSetting('gelCustomLadder', '')) || '', tabId: first ? first.tabId : null, enzymes: '', partial: false, sizes: '' };
      return Object.assign(base, extra || {});
    }

    function parseEnzymes(text) {
      const names = [], bad = [];
      for (const tok of String(text).split(/[\s,;+]+/).filter(Boolean)) { const n = lookup.get(tok.toLowerCase()); if (n) names.push(n); else bad.push(tok); }
      return { names, bad };
    }

    // Turns a lane setting into what the picture needs, and a note about any problem with it.
    function resolve(l) {
      if (l.type === 'ladder') {
        if (l.ladder === 'custom') {
          const p = gelLib.parseSizes(l.customSizes);
          return { label: l.label || 'Custom ladder', kind: 'ladder', bands: p.sizes.map(size => ({ size, count: 1, mass: size, intensity: 0.75 })), problem: p.rejected.length ? 'Not sizes: ' + p.rejected.join(', ') : '' };
        }
        const lad = gelLib.ladderById(l.ladder);
        return { label: l.label || lad.name + ' ladder', kind: 'ladder', bands: gelLib.ladderLane(lad), problem: '' };
      }
      if (l.type === 'sizes') {
        const p = gelLib.parseSizes(l.sizes);
        return { label: l.label || 'Typed fragment sizes', kind: 'sample', bands: gelLib.withIntensity(gelLib.mergeBands(p.sizes.map(size => ({ size })))), problem: p.rejected.length ? 'Not sizes: ' + p.rejected.join(', ') : '' };
      }
      const s = seqById(l.tabId);
      if (!s) return { label: l.label || '(closed)', kind: 'sample', bands: [], problem: 'That sequence is not open any more.' };
      const e = parseEnzymes(l.enzymes);
      const r = digestLib.digest(s.doc, e.names, { partial: l.partial, ...methOpts() });
      const problems = [];
      if (e.bad.length) problems.push('Not an enzyme: ' + e.bad.join(', '));
      if (e.names.length && r.perEnzyme.every(p => p.sites === 0)) problems.push('These enzymes do not cut ' + s.name + '.');
      return { label: l.label || (s.name + ' · ' + (e.names.length ? e.names.join(' + ') : 'no enzyme') + (l.partial ? ' (partial)' : '')), kind: 'sample', bands: gelLib.withIntensity(gelLib.mergeBands(r.fragments.map(f => ({ size: f.length })))), problem: problems.join(' ') };
    }

    function seqOptions(selected) {
      const list = seqs();
      if (!list.length) return '<option value="">(no sequences open)</option>';
      return list.map(s => '<option value="' + s.tabId + '"' + (s.tabId === selected ? ' selected' : '') + '>' + esc(s.name) + ' · ' + CloneBio.numfmt.format(s.doc.seq.length) + ' bp</option>').join('');
    }

    function laneHtml(l, i, resolved, heading) {
      const idx = 'data-lane="' + l.id + '"';
      let body = '';
      if (l.type === 'ladder') {
        body = '<select class="wb-select" ' + idx + ' data-f="ladder">' + gelLib.LADDERS.map(x => '<option value="' + x.id + '"' + (l.ladder === x.id ? ' selected' : '') + '>' + esc(x.name) + '</option>').join('') + '<option value="custom"' + (l.ladder === 'custom' ? ' selected' : '') + '>Custom sizes…</option></select>' +
          (l.ladder === 'custom' ? '<input class="wb-search" ' + idx + ' data-f="customSizes" placeholder="e.g. 3000, 1500, 750" value="' + esc(l.customSizes) + '">' : '');
      } else if (l.type === 'digest') {
        body = '<select class="wb-select" ' + idx + ' data-f="tabId">' + seqOptions(l.tabId) + '</select>' +
          V.enzymeChipsHtml(idx + ' data-f="enzymes"', l.enzymes) +
          '<label class="wb-check"><input type="checkbox" ' + idx + ' data-f="partial"' + (l.partial ? ' checked' : '') + '> Partial digest</label>';
      } else {
        body = '<input class="wb-search" ' + idx + ' data-f="sizes" placeholder="Fragment sizes in bp, e.g. 2500 1000 500" value="' + esc(l.sizes) + '">';
      }
      const title = { ladder: 'Ladder', digest: 'DNA', sizes: 'Typed sizes' }[l.type];
      return '<div class="gt-lane" ' + idx + '><div class="gt-lane-head"><span class="gt-num">' + heading + '</span><span class="gt-type">' + title + '</span>' +
        '<input class="gt-label" ' + idx + ' data-f="label" placeholder="' + esc(resolved.label) + '" value="' + esc(l.label) + '" aria-label="Lane label">' +
        '<button type="button" ' + idx + ' data-act="up" aria-label="Move left">←</button><button type="button" ' + idx + ' data-act="down" aria-label="Move right">→</button><button type="button" ' + idx + ' data-act="del" aria-label="Remove lane">×</button></div>' +
        '<div class="gt-lane-body">' + body + '</div>' + (resolved.problem ? '<p class="gt-problem">' + esc(resolved.problem) + '</p>' : '') + '</div>';
    }

    // Redraw the picture; rebuild the lane controls only when asked (typing in a box must keep its focus).
    function draw(rebuildControls) {
      const resolved = state.lanes.map(resolve);
      if (rebuildControls) {
        const heads = V.gelHeadings(resolved);
        lanesEl.innerHTML = state.lanes.length ? state.lanes.map((l, i) => laneHtml(l, i, resolved[i], heads[i])).join('') : '<p class="gt-empty">No lanes yet. Add a ladder, then a digest of an open sequence.</p>';
      } else {
        state.lanes.forEach((l, i) => {
          const el = lanesEl.querySelector('.gt-lane[data-lane="' + l.id + '"]');
          if (!el) return;
          let p = el.querySelector('.gt-problem');
          if (resolved[i].problem) { if (!p) { p = document.createElement('p'); p.className = 'gt-problem'; el.appendChild(p); } p.textContent = resolved[i].problem; } else if (p) p.remove();
          el.querySelector('.gt-label').placeholder = resolved[i].label;
        });
      }
      canvas.setGel({ lanes: resolved.map(r => ({ label: r.label, kind: r.kind, bands: r.bands })), percent: state.percent, stain: state.stain, ladderLabels: state.ladderLabels, spread: state.spread, exposure: state.exposure });
    }

    function add(type, extra) { state.lanes.push(newLane(type, extra)); draw(true); }
    const find = id => state.lanes.find(l => l.id === Number(id));

    root_.addEventListener('click', e => {
      const t = e.target;
      if (t.dataset.add) {
        if (t.dataset.add === 'file') {
          if (options.openFile) Promise.resolve(options.openFile()).then(() => { importNew(); draw(true); });
          else say('Open the file from the tab bar first.');
        } else if (t.dataset.add === 'ladder') add('ladder'); else add(t.dataset.add);
      } else if (t.dataset.act) {
        const l = find(t.dataset.lane), i = state.lanes.indexOf(l);
        if (t.dataset.act === 'del') state.lanes.splice(i, 1);
        else if (t.dataset.act === 'up' && i > 0) [state.lanes[i - 1], state.lanes[i]] = [state.lanes[i], state.lanes[i - 1]];
        else if (t.dataset.act === 'down' && i < state.lanes.length - 1) [state.lanes[i + 1], state.lanes[i]] = [state.lanes[i], state.lanes[i + 1]];
        draw(true);
      } else if (t.dataset.g === 'clear') { state.lanes = [newLane('ladder')]; draw(true); }
      else if (t.dataset.g === 'export') savePicture();
      else if (t.dataset.g === 'svg' || t.dataset.g === 'pdf') saveFigure(t.dataset.g);
    });

    // a vector copy (text stays text), drawn from the same numbers as the picture
    function saveFigure(format) {
      const g = canvas.getGel && canvas.getGel();
      if (!state.lanes.length || !g) { say('Add a lane first.'); return; }
      if (!options.saveBinary) { say('Saving as ' + format.toUpperCase() + ' is available in the desktop app.'); return; }
      const sc = CloneBio.figures.gelScene(g), bytes = format === 'svg' ? new TextEncoder().encode(CloneBio.scene.toSvg(sc)) : CloneBio.scene.toPdf(sc);
      Promise.resolve(options.saveBinary('gel', bytes, format)).then(r => { if (r) say('Saved ' + r.name); }, err => say(err.message));
    }

    function savePicture() {
      if (!state.lanes.length) { say('Add a lane first.'); return; }
      canvas.toPng().then(bytes => options.saveImage('gel', bytes)).then(r => { if (r) say('Saved ' + r.name); }, err => say(err.message));
    }

    function onField(e) {
      const t = e.target;
      if (t.classList && t.classList.contains('gt-all-enz')) {
        // the bar sets the enzymes of every digest lane already on the gel
        const e2 = parseEnzymes(t.value), digests = state.lanes.filter(l => l.type === 'digest');
        if (!digests.length) { say('Add a DNA lane first.'); return; }
        for (const l of digests) l.enzymes = e2.names.join(' ');
        draw(true);
        return;
      }
      if (t.dataset && t.dataset.pick !== undefined) return;
      if (t.dataset.g) {
        if (t.dataset.g === 'percent') state.percent = CloneBio.numfmt.fromInput(t) || state.percent;
        else if (t.dataset.g === 'stain') state.stain = t.value;
        else if (t.dataset.g === 'labels') state.ladderLabels = t.checked;
        else if (t.dataset.g === 'spread') state.spread = CloneBio.numfmt.fromInput(t) || 1;
        else if (t.dataset.g === 'exposure') state.exposure = CloneBio.numfmt.fromInput(t) || 1;
        draw(false);
        return;
      }
      const l = t.dataset.lane && find(t.dataset.lane);
      if (!l) return;
      const f = t.dataset.f;
      if (f === 'partial') l.partial = t.checked;
      else if (f === 'tabId') l.tabId = CloneBio.numfmt.fromInput(t);
      else l[f] = t.value;
      // the last custom ladder typed is kept, and starts the next one
      if (f === 'customSizes' && root.CloneBio.libraryStore && root.CloneBio.libraryStore.setSetting) root.CloneBio.libraryStore.setSetting('gelCustomLadder', t.value);
      // choosing a different ladder may add or remove the custom-sizes box, which needs a rebuild
      draw(f === 'ladder');
    }
    root_.addEventListener('input', onField);
    root_.addEventListener('change', onField);

    // Every DNA sequence open on this bench gets a lane the first time the gel sees it (later ones as they are opened); removing the lane keeps it off
    const seen = new Set();
    function importNew() {
      for (const x of seqs()) { if (seen.has(x.tabId)) continue; seen.add(x.tabId); state.lanes.push(newLane('digest', { tabId: x.tabId })); }
    }
    // start with a ladder so the first picture has something to read sizes from
    add('ladder');
    importNew(); draw(true);

    return {
      // Called when the tab is shown, in case sequences were opened, closed or edited meanwhile.
      refresh() { importNew(); draw(true); },
      // Cmd/Ctrl-S and Cmd/Ctrl-Shift-S save the gel as a picture.
      savePicture,
      // Fragment sizes sent from another tab, such as the products of a PCR.
      addSizes(setup) {
        if (!state.lanes.length) state.lanes.push(newLane('ladder'));
        state.lanes.push(newLane('sizes', { sizes: setup.sizes.join(' '), label: setup.label || '' }));
        draw(true);
      },
      // A digest sent from another tool (the Digest tab, the Cloning wizards). `src` names the sender: sending again from the same
      // sender updates its lane in place instead of piling up copies. A sequence's own plain lane (no enzymes yet) is used first.
      // `singles` also adds a lane for each enzyme alone.
      addDigest(setup) {
        const list = [{ enzymes: setup.enzymes, label: setup.label || '' }];
        if (setup.singles && setup.enzymes.length > 1) for (const nm of setup.enzymes) list.push({ enzymes: [nm], label: '' });
        this.addDigests(list.map(x => Object.assign({ tabId: setup.tabId, partial: !!setup.partial, src: setup.src || null }, x)));
      },
      addDigests(list) {
        if (!state.lanes.length) state.lanes.push(newLane('ladder'));
        const srcs = new Set(list.map(x => x.src).filter(Boolean)), keep = new Set();
        list.forEach((x, slot) => {
          const f = { tabId: x.tabId, enzymes: x.enzymes.join(' '), partial: !!x.partial, label: x.label || '' };
          let lane = x.src ? state.lanes.find(l => l.src === x.src && l.slot === slot && l.tabId === x.tabId) : null;
          if (!lane) lane = state.lanes.find(l => l.type === 'digest' && l.tabId === x.tabId && !l.enzymes && !l.src && !l.label);
          if (lane) Object.assign(lane, f); else { lane = newLane('digest', f); state.lanes.push(lane); }
          if (x.src) { lane.src = x.src; lane.slot = slot; keep.add(lane); }
        });
        state.lanes = state.lanes.filter(l => !(l.src && srcs.has(l.src) && !keep.has(l)));
        draw(true);
      },
      destroy() { canvas.destroy(); root_.remove(); }
    };
  }

  (root.CloneBio.views = root.CloneBio.views || {}).createGelTab = createGelTab;
})(self);
