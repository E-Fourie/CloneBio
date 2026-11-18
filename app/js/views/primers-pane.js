// The Primers tab of a sequence: the primers on it, a check-and-add form, PCR simulation, primer design for
// a region, and mutagenesis primers.
//
//   const pane = CloneBio.views.createPrimersPane(container, api);
//   pane.refresh();       call after the sequence or its annotations change
//   api: { getDoc(), getSelection(), select(range), addFeatures(features), removeFeature(id), openDoc(doc),
//          sendSizes({ label, sizes }), notify(text), store }
(function (root) {
  const CB = root.CloneBio, dna = CB.dna, pr = CB.primers, thermo = CB.thermo, pcr = CB.pcr, PL = CB.primerlist, layout = CB.layout, edit = CB.edit, fmt = CB.formats;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const num = n => CloneBio.numfmt.format(n);
  const deg = v => (Number.isFinite(v) ? v.toFixed(1) + ' °C' : '—');
  const degSite = s => (s.upperBound && Number.isFinite(s.tm) ? 'up to ' : '') + deg(s.tm);   // an imperfect site's Tm is an upper bound

  function createPrimersPane(container, api) {
    const store = api.store;
    const state = { sub: 'list', chosen: null, extra: [], minExact: 12, maxProduct: 20000, products: null, pairs: null, mut: null,
      design: { targetTm: 60, minLen: 18, maxLen: 30, fwdTail: '', revTail: '', exact: false, pmin: '', pmax: '', masks: '', variants: '' }, mutForm: { replacement: '', method: '', sat: false, scheme: 'NNK' }, add: { name: '', seq: '' } };
    container.innerHTML =
      '<div class="pp"><div class="pp-cond"></div><div class="pp-subtabs" role="tablist"></div><div class="pp-body"></div></div>';
    const condEl = container.querySelector('.pp-cond'), subEl = container.querySelector('.pp-subtabs'), body = container.querySelector('.pp-body');
    const SUBS = [['list', 'Primers'], ['pcr', 'PCR'], ['design', 'Design'], ['mut', 'Mutagenesis']];
    for (const [id, label] of SUBS) { const b = document.createElement('button'); b.type = 'button'; b.dataset.sub = id; b.textContent = label; b.setAttribute('role', 'tab'); subEl.appendChild(b); }

    const doc = () => api.getDoc();
    const cond = () => thermo.loadConditions(store);
    // The note under every table or panel that shows a Tm: the model, the conditions and the part used, with a
    // small details control (a native disclosure, so the keyboard reaches it). `sample` is a thermo.tm result shown in the details.
    const tmTip = info => info ? esc(thermo.tipText(cond(), info)) : '';
    const tmNote = (role, sample) => thermo.noteHtml(cond(), role, sample);
    const seqHtml = (seq, tail) => (tail ? '<span class="pp-tail">' + esc(seq.slice(0, tail)) + '</span>' : '') + esc(seq.slice(tail));
    const rangeOf = (a, b) => layout.rangeText({ from: a, to: b }, doc().seq.length);

    // ── conditions ──
    function renderConditions() {
      condEl.hidden = true; condEl.innerHTML = '';   // the reaction conditions are set in Settings, not on this tab
    }

    // ── shared bits ──
    function primerRowInfo(p) {
      const annealed = p.seq.slice(p.tail || 0);
      const d = pr.describe(annealed, cond());
      return { annealed, d };
    }
    function chosenKeys(entries) {
      if (state.chosen) return state.chosen;
      const own = entries.filter(e => e.src === 'sequence');
      const f = own.find(e => e.strand > 0), r = own.find(e => e.strand < 0);
      return new Set([f, r].filter(Boolean).map(e => e.key));
    }
    function entries() {
      const own = PL.primersOf(doc()).filter(p => p.bound).map(p => ({ key: 's:' + p.key, name: p.name, seq: p.seq, src: 'sequence', strand: p.strand, from: p.from, to: p.to, tail: p.tail }));
      return own.concat(state.extra);
    }
    function addToSequence(name, seq) {
      const sites = pcr.bindingSites(doc(), seq, { minExact: 12, conditions: cond(), gapped: true });
      if (!sites.length) { api.notify('"' + name + '" does not bind this sequence: it needs at least 12 matching bases at its 3′ end.'); return false; }
      api.addFeatures(sites.map(s => PL.primerFeature(name, seq, s)));
      api.notify('Added ' + name + ' at ' + sites.length + ' site' + (sites.length === 1 ? '' : 's') + '.');
      return true;
    }
    const warnTitle = d => esc(d.warnings.join(' '));

    // ── Primers sub-tab ──
    function renderList() {
      const list = PL.primersOf(doc());
      let h = '<div class="pp-section"><div class="pp-head"><h3>Primers on this sequence</h3><button type="button" class="primary" data-act="new-primer">New primer… <span class="pp-keyhint">' + (/Mac/.test(navigator.platform) ? '⌘R' : 'Ctrl+R') + '</span></button></div>';
      if (!list.length) h += '<p class="pp-empty">None yet. Choose New primer to check one and see where it binds, or design a pair on the Design tab.</p>';
      else {
        const N = doc().seq.length;
        h += '<div class="pp-cards">';
        for (const p of list) {
          const { d } = primerRowInfo(p);
          const sites = p.bound ? pcr.bindingSites(doc(), p.seq, { minExact: 12, gapped: true }) : [];
          const extra = Math.max(0, sites.length - 1);
          // a thin picture of the whole sequence with this primer's place and direction marked on it
          const strip = p.bound ? (() => {
            const x1 = (p.from / N) * 300, x2 = Math.max(x1 + 4, (p.to / N) * 300), fwd = p.strand > 0;
            return '<svg class="pp-strip" viewBox="0 0 300 20" preserveAspectRatio="none" role="img" aria-label="Where ' + esc(p.name) + ' binds"><rect x="0" y="9" width="300" height="2" rx="1" class="pp-strip-line"/><rect x="' + x1.toFixed(1) + '" y="5" width="' + (x2 - x1).toFixed(1) + '" height="10" rx="3" class="pp-strip-mark"/><path d="' + (fwd ? 'M' + (x2 - 1).toFixed(1) + ' 3 L' + (x2 + 6).toFixed(1) + ' 10 L' + (x2 - 1).toFixed(1) + ' 17Z' : 'M' + (x1 + 1).toFixed(1) + ' 3 L' + (x1 - 6).toFixed(1) + ' 10 L' + (x1 + 1).toFixed(1) + ' 17Z') + '" class="pp-strip-mark"/></svg>';
          })() : '';
          h += '<article class="pp-card" data-key="' + p.key + '"><header class="pp-card-head"><button type="button" class="pp-link pp-card-name" data-act="view-primer" title="Show where this primer binds">' + esc(p.name) + '</button>' +
            (d.warnings.length ? '<span class="pp-warn-pill" title="' + warnTitle(d) + '">⚠ ' + d.warnings.length + '</span>' : '') +
            '<span class="pp-actions">' + (p.bound ? '<button type="button" data-act="select">Select</button>' : '') + (p.featureId ? '<button type="button" data-act="remove" aria-label="Remove ' + esc(p.name) + '">×</button>' : '') + '</span></header>' +
            '<div class="mono pp-seq pp-card-seq">' + seqHtml(p.seq, p.tail) + '</div>' + strip +
            '<div class="pp-chips"><span>' + p.seq.length + ' nt</span><span title="' + tmTip(d.tmInfo) + '">Tm (pairing part) ' + deg(d.tm) + '</span><span>GC ' + d.gc.toFixed(0) + '%</span>' +
            (p.bound ? '<span class="pp-where">' + (p.strand > 0 ? '→ ' : '← ') + rangeOf(p.from, p.to) + '</span>' + (sites.length > 1 ? '<span class="pp-warn-pill" title="This primer binds in ' + sites.length + ' places. Click its name to see them all.">+' + extra + ' more</span>' : '') : '<span class="pp-where off">not on this sequence</span>') + '</div></article>';
        }
        h += '</div><p class="pp-hint">Tm is for the part of the primer that pairs with this sequence (a 5′ tail, shown dimmed, is not counted). ⚠ marks a quality warning. Click a primer\'s name for all the places it binds.</p>' + tmNote('binding', null);
      }
      body.innerHTML = h + '</div>';
    }

    // ── PCR sub-tab ──
    function renderPcr() {
      const all = entries(), keys = chosenKeys(all);
      let h = '<div class="pp-section"><h3>Primers in the reaction</h3>';
      if (!all.length) h += '<p class="pp-empty">No primers yet. Add primers to this sequence or type one below.</p>';
      else {
        h += '<div class="pp-checks">';
        for (const e of all) {
          const info = thermo.tm(e.seq.slice(e.tail || 0), cond(), { role: 'binding' }), d = info.tm;
          h += '<label class="pp-check"><input type="checkbox" data-key="' + esc(e.key) + '"' + (keys.has(e.key) ? ' checked' : '') + '><span class="pp-check-name">' + esc(e.name) + '</span><span class="pp-check-src">' + (e.src === 'sequence' ? 'on sequence' : 'typed') + '</span><span class="mono pp-check-seq">' + esc(e.seq.length > 34 ? e.seq.slice(0, 32) + '…' : e.seq) + '</span><span class="wb-muted" title="' + tmTip(info) + '">Tm ' + deg(d) + '</span></label>';
        }
        h += '</div>' + tmNote('binding', null);
      }
      h += '<div class="pp-form"><input class="wb-search" data-f="xname" placeholder="Name"><input class="wb-search pp-wide mono" data-f="xseq" placeholder="Type another primer 5′→3′"><button type="button" data-act="add-extra">Use this primer</button></div>' +
        '<div class="pp-form pp-opts"><label>Pairs at least <input type="number" min="6" max="30" data-opt="minExact" value="' + state.minExact + '"> matching bases at the 3′ end</label><label>Largest product <input type="number" min="100" step="100" data-opt="maxProduct" value="' + state.maxProduct + '"> bp</label></div></div>';
      h += '<div class="pp-section"><h3>Products</h3><div class="pp-products"></div></div>';
      h += specHtml();
      body.innerHTML = h;
      renderProducts();
    }

    // ── Wave 3 slice D (C5): where else the chosen primers could bind, in sequences you give (not genome-wide) ──
    const PS = CB.primerspec;
    state.spec = { text: '', includeThis: true, result: null, error: '' };
    const siteText = x => esc(x.target) + ' ' + (x.strand > 0 ? '+' : '−') + ' ' + num(x.from + 1) + '–' + num(x.to);
    function specHtml() {
      const sp = state.spec;
      let h = '<div class="pp-section"><h3>Check specificity</h3><p class="pp-note">' + esc(PS.SCOPE_TEXT) + '</p>' +
        '<div class="pp-form"><label class="pp-check"><input type="checkbox" data-spec="include"' + (sp.includeThis ? ' checked' : '') + '><span class="pp-check-name">Look in this sequence</span></label></div>' +
        '<div class="pp-form"><textarea class="wb-search pp-wide mono" rows="4" data-spec="text" aria-label="More sequences to look in, FASTA or plain" placeholder="More sequences to look in (FASTA, or one plain sequence)">' + esc(sp.text) + '</textarea></div>' +
        '<div class="pp-go"><button type="button" class="primary" data-act="spec-check">Check the chosen primers</button></div>';
      if (sp.error) h += '<p class="pp-warn" role="alert">' + esc(sp.error) + '</p>';
      if (sp.result) {
        const r = sp.result;
        h += '<p class="pp-note" role="status">Looked in ' + r.scope.targets + ' sequence' + (r.scope.targets === 1 ? '' : 's') + ', ' + num(r.scope.bases) + ' bases, for sites that match the last ' + r.scope.k + ' bases of a primer exactly. Not genome-wide.</p>';
        for (const p of r.primers) {
          h += '<div class="pp-card"><header class="pp-card-head"><b>' + esc(p.name) + '</b></header>' + (p.error ? '<p class="pp-warn">' + esc(p.error) + '</p>' : '<p>' + esc(p.verdict) + '</p>' + (p.sites.length ? '<table class="wb-table" aria-label="Binding sites of ' + esc(p.name) + '"><thead><tr><th scope="col">Where</th><th scope="col">Mismatches</th><th scope="col">Exact bases at 3′ end</th><th scope="col">Score (lower is tighter)</th></tr></thead><tbody>' + p.sites.slice(0, 12).map(x => '<tr><td>' + siteText(x) + '</td><td>' + x.mismatches + (x.mismatchFrom3.length ? ' (' + x.mismatchFrom3.join(', ') + ' from the 3′ end)' : '') + '</td><td>' + x.exact3 + '</td><td>' + Number(x.score.toFixed(2)) + '</td></tr>').join('') + '</tbody></table>' + (p.sites.length > 12 ? '<p class="pp-note">' + (p.sites.length - 12) + ' more not shown.</p>' : '') : '')) + '</div>';
        }
        h += r.products.length ? '<h4>Products these primers could make here</h4><table class="wb-table" aria-label="Products these primers could make"><thead><tr><th scope="col">Where</th><th scope="col">Size</th><th scope="col">Forward</th><th scope="col">Reverse</th><th scope="col">Intended</th></tr></thead><tbody>' + r.products.slice(0, 12).map(x => '<tr><td>' + esc(x.target) + ' ' + num(x.from + 1) + '–' + num(x.to) + '</td><td>' + num(x.size) + ' bp</td><td>' + esc(x.fwd) + '</td><td>' + esc(x.rev) + '</td><td>' + (x.intended ? 'both perfect' : 'imperfect') + '</td></tr>').join('') + '</tbody></table>' : '<p class="pp-note">No pair of sites faces each other within ' + num(PS.LIMITS.maxProduct.value) + ' bases.</p>';
      }
      return h + '</div>';
    }
    function specTargets() {
      const out = [];
      if (state.spec.includeThis && doc().molecule !== 'protein') out.push({ name: doc().name || 'this sequence', seq: doc().seq, circular: !!doc().circular });
      const blocks = String(state.spec.text || '').split(/^>/m).filter(b => b.trim());
      blocks.forEach((b, i) => {
        const lines = b.split(/\r?\n/), fasta = /^[^\s]/.test(b) && !/^[ACGTNacgtn\s]+$/.test(lines[0]);
        const seq = (fasta ? lines.slice(1) : lines).join('').replace(/[^A-Za-z]/g, '');
        if (seq) out.push({ name: fasta ? lines[0].trim().split(/\s+/)[0] : 'pasted sequence ' + (i + 1), seq, circular: false });
      });
      return out;
    }
    function specCheck() {
      const all = entries(), keys = chosenKeys(all), ps = all.filter(e => keys.has(e.key)).map(e => ({ name: e.name, seq: e.seq, tail: e.tail || 0 }));
      state.spec.error = ''; state.spec.result = null;
      if (!ps.length) { state.spec.error = 'Choose at least one primer above first.'; return; }
      const r = PS.check(ps, specTargets());
      if (r.error) state.spec.error = r.error; else state.spec.result = r;
    }
    container.addEventListener('click', e => { const b = e.target.closest('[data-act=spec-check]'); if (b) { specCheck(); renderPcr(); } });
    container.addEventListener('input', e => { const t = e.target; if (t.dataset && t.dataset.spec === 'text') state.spec.text = t.value; });
    container.addEventListener('change', e => { const t = e.target; if (t.dataset && t.dataset.spec === 'include') state.spec.includeThis = t.checked; });

    // A PCR is kept as a run record: the primers, the settings, the version of CloneBio and the products (as fingerprints, never the letters).
    // Taking a product forward (Open or Gel) records it quietly when the sequence already keeps records; the button records it on request.
    async function recordPcr(quiet) {
      if (!api.recordRun || !state.pcrSetup || !CB.provenance) return false;
      try {
        const run = CB.provenance.makeRun({ method: 'pcr', inputs: [{ role: 'template', doc: doc() }], settings: state.pcrSetup }, { version: api.version ? api.version() : 'unknown' });
        return await api.recordRun(run, quiet);
      } catch (_) { return false; }
    }

    function renderProducts() {
      const el = body.querySelector('.pp-products');
      if (!el) return;
      const all = entries(), keys = chosenKeys(all);
      const use = all.filter(e => keys.has(e.key));
      if (use.length < 1) { el.innerHTML = '<p class="pp-empty">Tick at least a forward and a reverse primer above.</p>'; state.products = []; return; }
      const prods = pcr.pcr(doc(), use.map(e => ({ name: e.name, seq: e.seq })), { minExact: state.minExact, maxProduct: state.maxProduct, conditions: cond() });
      state.products = prods;
      state.pcrSetup = { primers: use.map(e => ({ name: e.name, seq: e.seq })), minExact: state.minExact, maxProduct: state.maxProduct, conditions: JSON.parse(JSON.stringify(cond() || null)) };
      if (!prods.length) {
        const bound = use.map(e => pcr.bindingSites(doc(), e.seq, { minExact: state.minExact }).length);
        el.innerHTML = '<p class="pp-empty">No product. ' + (bound.every(n => n === 0) ? 'None of these primers bind this sequence.' : 'A forward primer and a reverse primer must bind facing each other, within ' + num(state.maxProduct) + ' bp.') + '</p>';
        return;
      }
      let h = '<p class="pp-summary">' + prods.length + ' product' + (prods.length === 1 ? '' : 's') + (prods.length > 1 ? ' — more than one means some primer binds more than one place, or several pairs are present.' : '.') + '</p>' +
        '<table class="wb-table pp-table"><thead><tr><th>#</th><th>Size</th><th>Primers</th><th>Position on the template</th><th>Tm (pairing part)</th><th>Notes</th><th></th></tr></thead><tbody>';
      for (const p of prods) {
        const notes = [];
        if (p.tailF || p.tailR) notes.push('tails add ' + (p.tailF.length + p.tailR.length) + ' bp');
        if (!p.fwd.site.perfect || !p.rev.site.perfect) notes.push('5′ tail on a primer');
        const dim = pr.dimerEstimate(p.fwd.seq, p.rev.seq);
        if (dim.dg <= -9 || (dim.endsAt3 && dim.dg <= -6)) notes.push('primers can pair with each other (about ' + dim.dg.toFixed(1) + ' kcal/mol)');
        h += '<tr data-pid="' + p.id + '"><td>' + p.id + '</td><td><b>' + num(p.size) + ' bp</b></td><td>' + esc(p.fwd.name) + ' → ← ' + esc(p.rev.name) + '</td><td>' + rangeOf(p.from, p.to) + '</td><td title="' + tmTip(p.fwd.site.tmInfo) + '">' + degSite(p.fwd.site) + ' / ' + degSite(p.rev.site) + '</td><td class="pp-note">' + esc(notes.join('; ')) + '</td><td class="pp-actions"><button type="button" data-act="p-select">Select</button><button type="button" data-act="p-open">Open</button><button type="button" data-act="p-gel">Gel</button><button type="button" data-act="p-record" title="Keep the primers, settings and result of this PCR with the sequence">Record run</button></td></tr>';
      }
      const advice = thermo.annealing(prods.reduce((l, p) => l.concat([p.fwd.site, p.rev.site]), []), cond());
      h += '</tbody></table>' + (advice.text ? '<p class="pp-hint">' + esc(advice.text) + '</p>' : '') + tmNote('binding', null);
      el.innerHTML = h;
    }

    // ── Design sub-tab ──
    function regionOfSelection() {
      const r = api.getSelection(), n = doc().seq.length;
      if (r && r.from < r.to) return { from: r.from, to: r.to, whole: false };
      return { from: 0, to: n, whole: true };
    }
    function renderDesign() {
      const d = state.design, reg = regionOfSelection();
      // a short form: what to amplify, how the primers should behave, and anything to add to their ends
      const field = (label, input, help) => '<label class="pp-field"><span class="pp-field-label">' + label + '</span>' + input + (help ? '<span class="pp-field-help">' + help + '</span>' : '') + '</label>';
      const h = '<div class="pp-design">' +
        '<div class="pp-region"><span class="pp-step">1</span><div><div class="pp-region-title">Region to amplify</div><div class="pp-region-text">' +
        (reg.whole ? 'The whole sequence (' + num(reg.to - reg.from) + ' bp). Select part of it in the Sequence or Map view to amplify just that.' : '<b>' + rangeOf(reg.from, reg.to) + '</b> · ' + num(reg.to - reg.from) + ' bp, all of it in the product.') + '</div></div></div>' +
        '<div class="pp-region"><span class="pp-step">2</span><div class="pp-region-body"><div class="pp-region-title">Primer settings</div><div class="pp-grid">' +
        field('Melting temperature', '<span class="pp-unit"><input type="number" step="0.5" min="40" max="80" data-d="targetTm" value="' + d.targetTm + '"><i>°C</i></span>') +
        field('Length', '<span class="pp-unit"><input type="number" min="14" max="40" data-d="minLen" value="' + d.minLen + '"><i>to</i><input type="number" min="14" max="45" data-d="maxLen" value="' + d.maxLen + '"><i>bases</i></span>') +
        '</div><label class="pp-check-row"><input type="checkbox" data-d="exact"' + (d.exact ? ' checked' : '') + '> Start exactly at the ends of the region</label></div></div>' +
        '<div class="pp-region"><span class="pp-step">3</span><div class="pp-region-body"><div class="pp-region-title">Add to the 5′ end <small>(optional)</small></div><div class="pp-grid">' +
        field('Forward primer', '<input class="mono" data-d="fwdTail" value="' + esc(d.fwdTail) + '" placeholder="e.g. GGTCTC" spellcheck="false">') +
        field('Reverse primer', '<input class="mono" data-d="revTail" value="' + esc(d.revTail) + '" placeholder="e.g. GGTCTC" spellcheck="false">') +
        '</div><p class="pp-field-help">Tails are extra bases that do not pair, such as an enzyme site. The pairing part always ends at the primer\'s 3′ end.</p></div></div>' +
        '<details class="pp-more"' + (d.pmin !== '' || d.pmax !== '' || d.masks || d.variants ? ' open' : '') + '><summary>Product size, masked regions and variants</summary><div class="pp-grid">' +
        field('Product size', '<span class="pp-unit"><input type="number" min="30" data-d="pmin" value="' + d.pmin + '" placeholder="any"><i>to</i><input type="number" min="30" data-d="pmax" value="' + d.pmax + '" placeholder="any"><i>bp</i></span>') +
        field('Masked regions', '<input data-d="masks" value="' + esc(d.masks) + '" placeholder="e.g. 120-140, 300" spellcheck="false">', 'Regions no primer may touch, for example repeats.') +
        field('Variant positions', '<input data-d="variants" value="' + esc(d.variants) + '" placeholder="e.g. 215, 400" spellcheck="false">', 'Kept out of the last bases of each primer.') +
        '</div></details>' +
        '<div class="pp-go"><button type="button" class="primary" data-act="design">Design primers</button></div>' +
        '<div class="pp-pairs"></div></div>';
      body.innerHTML = h;
      renderPairs();
    }
    function renderPairs() {
      const el = body.querySelector('.pp-pairs');
      if (!el) return;
      if (state.pairs === 'working') { el.innerHTML = '<p class="pp-hint">Designing…</p>'; return; }
      if (state.pairs === null) { el.innerHTML = ''; return; }
      if (typeof state.pairs === 'string') { el.innerHTML = '<p class="wb-flag">' + esc(state.pairs) + '</p>'; return; }
      if (!state.pairs.length) { el.innerHTML = '<p class="pp-empty">No suitable pair was found. Try a wider length range, a different Tm, or allow primers to start outside the region.</p>'; return; }
      let h = '<div class="pp-pair-list">';
      state.pairs.forEach((p, i) => {
        const ft = p.fwd.full.length - p.fwd.binding.length, rt = p.rev.full.length - p.rev.binding.length;
        const note = esc(p.notes.join('; ') || (p.tmDiff < 1 ? 'Melting temperatures match within 1 °C' : ''));
        h += '<div class="pp-pair" data-i="' + i + '"><div class="pp-pair-head"><b>Pair ' + (i + 1) + '</b><span>' + num(p.size) + ' bp product</span><button type="button" class="primary" data-act="use-pair">Add to sequence</button></div>' +
          '<div class="pp-pair-row"><span>Forward</span><code class="mono pp-seq">' + seqHtml(p.fwd.full, ft) + '</code><em title="' + tmTip(p.fwd.info.tmInfo) + '">Tm ' + deg(p.fwd.info.tm) + '</em></div>' +
          '<div class="pp-pair-row"><span>Reverse</span><code class="mono pp-seq">' + seqHtml(p.rev.full, rt) + '</code><em title="' + tmTip(p.rev.info.tmInfo) + '">Tm ' + deg(p.rev.info.tm) + '</em></div>' +
          (note ? '<div class="pp-pair-note">' + note + '</div>' : '') + '</div>';
      });
      el.innerHTML = h + '</div><p class="pp-hint">Best first. Each pair was checked for uniqueness, 3′ end strength, runs, hairpins and primer-dimers (estimates). Tm is for the pairing part; dimmed tails are not counted.</p>' + tmNote('binding', null);
    }
    const rangesOf = text => String(text || '').split(/[\s,;]+/).filter(Boolean).map(x => { const m = /^(\d+)(?:-(\d+))?$/.exec(x); return m ? { from: Number(m[1]) - 1, to: Number(m[2] || m[1]) /* num-ok: digits only, matched by the pattern */ } : null; }).filter(Boolean);
    function runDesign() {
      const d = state.design, reg = regionOfSelection();
      if (d.minLen > d.maxLen) { state.pairs = 'The shortest length is larger than the longest.'; renderPairs(); return; }
      state.pairs = 'working'; renderPairs();
      setTimeout(() => {
        try {
          const advanced = d.pmin !== '' || d.pmax !== '' || d.masks.trim() || d.variants.trim();
          if (!advanced) state.pairs = pcr.designPair(doc(), reg, { targetTm: d.targetTm, minLen: d.minLen, maxLen: d.maxLen, slide: d.exact ? 0 : 40, fwdTail: d.fwdTail, revTail: d.revTail, conditions: cond() });
          else {
            const n = doc().seq.length, PD = CB.primerdesign, tm = d.targetTm;
            const r = PD.designPrimers(doc().seq.toUpperCase(), { target: { from: reg.from, to: reg.to }, product: { min: CloneBio.numfmt.num(d.pmin) || Math.max(30, reg.to - reg.from), max: CloneBio.numfmt.num(d.pmax) || n }, tm: { min: tm - 3, opt: tm, max: tm + 3 }, masks: rangesOf(d.masks), variants: rangesOf(d.variants), conditions: cond() });
            state.pairs = r.pairs.map(p => ({ size: p.size, tmDiff: Math.abs(p.fwd.tm - p.rev.tm), notes: p.fwd.notes.map(x => 'forward: ' + x).concat(p.rev.notes.map(x => 'reverse: ' + x), p.notes),
              fwd: { full: d.fwdTail + p.fwd.seq, binding: p.fwd.seq, info: { tm: p.fwd.tm, tmInfo: null } }, rev: { full: d.revTail + p.rev.seq, binding: p.rev.seq, info: { tm: p.rev.tm, tmInfo: null } } }));
            if (!state.pairs.length) state.pairs = r.notes.join(' ') || state.pairs;
          }
        } catch (e) { state.pairs = e.message; }
        if (state.sub === 'design') renderPairs();
      }, 20);
    }

    // ── Mutagenesis sub-tab: the bases selected on the map or in the sequence are the ones changed ──
    const MU = () => CB.mutagenesis;
    const cdsAround = (d, r) => (d.features || []).find(f => f.type === 'CDS' && f.locations && f.locations.length === 1 && f.locations[0].from <= r.from && f.locations[0].to >= r.to && (f.locations[0].to - f.locations[0].from) % 3 === 0);
    function codonsOf(f, r) {
      const L = f.locations[0], minus = f.strand < 0, set = new Set();
      for (let p = r.from; p < Math.max(r.to, r.from + 1); p++) set.add(minus ? Math.floor((L.to - 1 - p) / 3) + 1 : Math.floor((p - L.from) / 3) + 1);
      return { cds: { from: L.from, to: L.to, strand: minus ? -1 : 1 }, codons: [...set].sort((x, y) => x - y) };
    }
    function renderMut() {
      const d = doc(), r = api.getSelection(), f = state.mutForm;
      let h = '<div class="pp-section"><h3>Mutagenesis primers</h3>';
      const sel = r ? (r.from === r.to ? 'Insert at ' + layout.rangeText(r, d.seq.length) : (f.sat ? 'Randomise codons covering ' : 'Replace ') + rangeOf(r.from, r.to) + ' (' + (r.to - r.from) + ' bp)') : null;
      const cds = r && r.from < r.to ? cdsAround(d, r) : null;
      h += '<p class="pp-hint">' + (sel ? '<b>' + esc(sel) + '</b>.' : 'Select the bases to change on the map or in the Sequence view (or click between two bases to insert).') + (f.sat ? '' : ' Type the new bases below; leave it empty to delete the selection.') + '</p>' +
        '<div class="pp-form pp-opts">' +
        (f.sat ? '<label>Degenerate codon <select class="wb-select" data-m="scheme">' + Object.keys(CB.degenerate.SCHEMES).map(k => '<option' + (k === f.scheme ? ' selected' : '') + '>' + esc(k) + '</option>').join('') + '</select></label>'
          : '<label>New bases <input class="wb-search mono" data-m="replacement" value="' + esc(f.replacement) + '" placeholder="e.g. GCC (empty = delete)"></label>') +
        (cds || f.sat ? '<label class="pp-check-row"><input type="checkbox" data-m="sat"' + (f.sat ? ' checked' : '') + '> Randomise the selected codons (saturation)</label>' : '') +
        (f.sat ? '' : '<label>Method <select class="wb-select" data-m="method"><option value="">Best for this change</option>' + MU().METHODS.map(m => '<option value="' + m + '"' + (m === f.method ? ' selected' : '') + '>' + esc(MU().LABEL[m]) + '</option>').join('') + '</select></label>') +
        '<label>Target Tm <input type="number" step="0.5" data-d="targetTm" value="' + state.design.targetTm + '"> °C</label>' +
        '<button type="button" class="primary" data-act="mut-design"' + (r ? '' : ' disabled') + '>Design primers</button></div><div class="pp-mut"></div>';
      body.innerHTML = h + '</div>';
      renderMutResult();
    }
    const mutTable = (primers) => '<table class="wb-table pp-table"><thead><tr><th>Primer</th><th>Sequence 5′→3′</th><th>Length</th><th>Tm (pairing part)</th><th>Role</th></tr></thead><tbody>' +
      primers.map(p => '<tr><td>' + esc(p.name) + '</td><td class="mono pp-seq">' + esc(p.seq) + '</td><td>' + p.length + '</td><td>' + deg(p.tm) + '</td><td>' + esc(p.role) + '</td></tr>').join('') + '</tbody></table>';
    function renderMutResult() {
      const el = body.querySelector('.pp-mut');
      if (!el) return;
      const m = state.mut;
      if (!m) { el.innerHTML = ''; return; }
      if (typeof m === 'string') { el.innerHTML = '<p class="wb-flag">' + esc(m) + '</p>'; return; }
      let h = '';
      if (m.saturation) {
        const r = m.saturation;
        h += (r.notes.length ? '<ul class="pp-warn">' + r.notes.map(w => '<li>' + esc(w) + '</li>').join('') + '</ul>' : '') + '<p class="pp-hint">' + esc(r.info.name) + ': ' + r.info.codons + ' codons, ' + r.info.nAA + ' amino acids. Pick about ' + num(r.library.clonesDna) + ' clones for 95% coverage of each DNA variant.</p>';
        for (const p of r.positions) for (const x of p.designs) h += '<h4>Codon ' + p.codonNumber + ' (' + esc(p.wildType) + ', ' + esc(p.wildTypeAa) + ')' + (p.designs.length > 1 ? ' · ' + esc(x.codon) + ' (ratio ' + x.ratio + ')' : '') + '</h4>' + mutTable(x.primers.map(q => Object.assign({}, q, { name: q.name + '_' + p.codonNumber })));
        el.innerHTML = h + tmNote('binding', null); return;
      }
      const d = m.design;
      h += '<table class="wb-table pp-table"><thead><tr><th>Method</th><th>Fit (rule of thumb)</th><th>Why</th></tr></thead><tbody>' + m.rank.map(x => '<tr><td>' + esc(x.label) + (x.method === d.method ? ' · <b>used</b>' : '') + '</td><td>' + x.score + '</td><td>' + esc(x.reasons.concat(x.cautions).join(' ')) + '</td></tr>').join('') + '</tbody></table>' +
        '<h4>Primers · ' + esc(d.label) + '</h4>' + mutTable(d.primers) + tmNote('binding', null);
      const w = d.warnings.concat(d.notes);
      if (w.length) h += '<ul class="pp-warn">' + w.map(x => '<li>' + esc(x) + '</li>').join('') + '</ul>';
      h += '<p class="pp-hint">Product ' + num(d.productLength) + ' bp (' + (d.delta >= 0 ? '+' : '') + d.delta + ' bp).</p><div class="pp-actions"><button type="button" data-act="mut-open">Open the changed sequence</button></div>';
      el.innerHTML = h;
    }
    function runMut() {
      const r = api.getSelection(), f = state.mutForm, dc = doc();
      if (!r) return;
      if (r.from > r.to) { state.mut = 'Choose bases that do not cross the start of the sequence.'; renderMutResult(); return; }
      const o = { conditions: cond(), targetTm: state.design.targetTm };
      try {
        if (f.sat) {
          const cds = cdsAround(dc, r);
          if (!cds) { state.mut = 'Select bases inside one coding feature (CDS) to randomise its codons.'; renderMutResult(); return; }
          const c = codonsOf(cds, r);
          if (c.codons.length > 20) { state.mut = 'That covers ' + c.codons.length + ' codons; select 20 or fewer.'; renderMutResult(); return; }
          state.mut = { saturation: MU().saturation(dc, { cds: c.cds, codons: c.codons, scheme: f.scheme, method: 'overlapping', options: o }) };
        } else {
          const rep = PL.cleanSeq(f.replacement);
          if (rep.length !== f.replacement.replace(/\s/g, '').length) { state.mut = 'The new bases can only use A, C, G, T and ambiguity codes.'; renderMutResult(); return; }
          if (r.from === r.to && !rep) { state.mut = 'Click between two bases and type the bases to insert.'; renderMutResult(); return; }
          const ch = r.from === r.to ? { type: 'insertion', at: r.from, insert: rep } : rep ? { type: 'substitution', from: r.from, to: r.to, replacement: rep } : { type: 'deletion', from: r.from, to: r.to };
          state.mut = { rank: MU().chooseMethod(ch, { circular: !!dc.circular }), design: MU().design(dc, ch, Object.assign({ method: f.method || null }, o)), change: { from: r.from, to: r.to, replacement: rep } };
        }
      } catch (e) { state.mut = e.message; }
      renderMutResult();
    }

    // ── pop-up windows for a primer ──
    // One window serves two jobs: checking a new primer before adding it, and looking at one already on the sequence.
    // Either way it lists every place the primer binds, so a primer that binds twice cannot go unnoticed.
    const pd = { el: null };
    // Where a primer sits on the DNA: the template's two strands with the primer drawn on the strand it is the same as, the part
    // that pairs with the template lined up with it and any 5′ tail hanging off the end.
    function bindingPicture(site, index, primer, total) {
      const d = doc(), seq = d.seq, n = seq.length, ctx = 14, k = site.matched, tail = site.tail, fwd = site.strand > 0;
      if (site.gapped && root.CloneBio.primeralign) {
        // the primer pairs across gaps and mismatches, so it is shown against the template with the gaps marked
        const len0 = site.to > site.from ? site.to - site.from : site.to + n - site.from;
        let slice = site.to > site.from ? seq.slice(site.from, site.to) : seq.slice(site.from) + seq.slice(0, site.to);
        if (!fwd) slice = dna.reverseComplement(slice);
        const A = root.CloneBio.primeralign.align(primer, slice);
        let pr1 = '', tp = '';
        for (const o of A.ops) {
          const P = o.p != null ? primer[o.p].toUpperCase() : '-', T = o.j != null ? slice[o.j].toUpperCase() : o.t === 't' ? ' ' : '-';
          const cls = o.t === 'x' || o.t === 'i' || o.t === 'd' ? 'pd-x' : o.t === 't' ? 'pd-tail' : '';
          pr1 += cls ? '<span class="' + cls + '">' + esc(P) + '</span>' : esc(P);
          tp += cls === 'pd-x' ? '<span class="pd-x">' + esc(T) + '</span>' : esc(T);
        }
        const rw = (label, html) => '<div class="pd-row"><span class="pd-lab">' + label + '</span><span class="pd-dna">' + html + '</span></div>';
        const notes = [A.mismatches ? A.mismatches + ' mismatch' + (A.mismatches > 1 ? 'es' : '') : '', A.insertions ? A.insertions + ' extra base' + (A.insertions > 1 ? 's' : '') + ' in the primer' : '', A.deletions ? A.deletions + ' base' + (A.deletions > 1 ? 's' : '') + ' missing from the primer' : '', A.tail ? A.tail + '-base tail' : ''].filter(Boolean).join(', ');
        return '<div class="pd-pic"><div class="pd-pic-head">' + (total > 1 ? 'Site ' + (index + 1) + ' · ' : '') + (fwd ? 'forward' : 'reverse') + ' · bases ' + (site.from + 1) + '–' + (site.to === 0 ? n : site.to) + ' · ' + esc(notes) + '</div>' +
          rw('primer 5′→3′', '<span class="pd-primer">' + pr1 + '</span>') + rw(fwd ? 'template 5′→3′' : 'template (bottom strand)', tp) + '</div>';
      }
      const at = i => (d.circular ? seq[((i % n) + n) % n] : (i >= 0 && i < n ? seq[i] : ' '));
      const len = site.to > site.from ? site.to - site.from : site.to + n - site.from;
      const left = fwd ? Math.max(ctx, tail) : ctx, right = fwd ? ctx : Math.max(ctx, tail);
      const cols = left + len + right, pad = ch => ch.padEnd(cols);
      let top = '', bottom = '';
      for (let i = -left; i < len + right; i++) { const b = at(site.from + i); top += b; bottom += dna.COMPLEMENT[b] || ' '; }
      const annealed = primer.slice(primer.length - k), tailSeq = primer.slice(0, primer.length - k);
      // the primer line, placed in the same columns as the template
      let line;
      if (fwd) line = ' '.repeat(left - tail) + tailSeq + annealed;
      else line = ' '.repeat(left) + annealed.split('').reverse().join('') + tailSeq.split('').reverse().join('');
      const mark = (text, from, to, cls) => esc(text.slice(0, from)) + '<mark class="' + cls + '">' + esc(text.slice(from, to)) + '</mark>' + esc(text.slice(to));
      const row = (label, html) => '<div class="pd-row"><span class="pd-lab">' + label + '</span><span class="pd-dna">' + html + '</span></div>';
      const topHtml = mark(pad(top), left, left + len, 'pd-bind'), botHtml = mark(pad(bottom), left, left + len, 'pd-bind');
      const tailCols = fwd ? [left - tail, left] : [left + len, left + len + tail];
      const primerHtml = (fwd ? '' : '') + esc(line.slice(0, tailCols[0])) + (tail ? '<span class="pd-tail">' + esc(line.slice(tailCols[0], tailCols[1])) + '</span>' : '') + esc(line.slice(tailCols[1]));
      const primerRow = row('primer ' + (fwd ? '5′→3′ →' : '3′←5′ ←'), '<span class="pd-primer">' + (fwd ? primerHtml : primerHtml) + '</span>');
      return '<div class="pd-pic"><div class="pd-pic-head">' + (total > 1 ? 'Site ' + (index + 1) + ' · ' : '') + (fwd ? 'forward' : 'reverse') + ' · bases ' + (site.from + 1) + '–' + (site.to === 0 ? n : site.to) + (tail ? ' · ' + tail + '-base tail' : '') + '</div>' +
        (fwd ? primerRow : '') + row('top 5′→3′', topHtml) + row('bottom 3′←5′', botHtml) + (fwd ? '' : primerRow) + '</div>';
    }
    function siteRow(site, idx, opts) {
      const where = (site.strand > 0 ? '→ ' : '← ') + rangeOf(site.from, site.to);
      const kind = site.gapped ? 'pairs across ' + site.edits + (site.edits === 1 ? ' gap or mismatch' : ' gaps or mismatches') + (site.tail ? ', 5′ tail of ' + site.tail : '') : site.tail ? '5′ tail of ' + site.tail + (site.tail === 1 ? ' base' : ' bases') : 'whole primer pairs';
      return '<tr data-site="' + idx + '"><td>' + (opts.check ? '<input type="checkbox" data-pdc="' + idx + '"' + (opts.checked ? ' checked' : '') + ' aria-label="Add this binding site">' : '') + '</td><td>' + (idx + 1) + '</td><td>' + where + '</td><td>' + (site.strand > 0 ? 'top strand (forward)' : 'bottom strand (reverse)') + '</td><td>' + site.matched + ' of ' + site.length + ' bases</td><td>' + esc(kind) + '</td><td title="' + tmTip(site.tmInfo) + '">' + degSite(site) + '</td><td class="pp-actions"><button type="button" data-pda="show">Show</button>' + (opts.annotate && !site.annotated ? '<button type="button" data-pda="annotate">Annotate</button>' : '') + '</td></tr>' +
        (opts.annotate ? '' : '');
    }
    function openPrimerDialog(cfg) {
      const dlg = document.getElementById('dlg-primer');
      if (!dlg) return;
      pd.el = dlg;
      const isNew = cfg.mode === 'new' || cfg.mode === 'edit';
      const editing = cfg.mode === 'edit' ? cfg.primer : null;       // changing a primer that is already on the sequence: its name or its letters
      // A highlighted stretch of DNA can be made into a primer: the same letters (forward) or their reverse complement (reverse).
      const sel = isNew && cfg.selection && cfg.selection.seq ? cfg.selection : null;
      const st = { name: editing ? editing.name : cfg.name || '', seq: editing ? editing.seq : cfg.seq || '', checked: new Set(), sites: [], existing: cfg.primer || null, dir: 'F' };
      const fromSelection = () => { const s = PL.cleanSeq(sel.seq); return st.dir === 'F' ? s : dna.reverseComplement(s); };
      const nameFromSelection = () => (doc().name || 'primer').replace(/\s+/g, '_').slice(0, 20) + '_' + st.dir + '_' + (sel.from + 1) + '_' + sel.to;
      if (sel) { st.seq = fromSelection(); st.name = nameFromSelection(); }
      const title = dlg.querySelector('#pd-title'), bodyEl = dlg.querySelector('#pd-body'), actions = dlg.querySelector('#pd-actions');
      title.textContent = editing ? 'Edit primer' : isNew ? 'New primer' : (st.existing.name || 'Primer');
      // for an edit, tick the binding site closest to where the primer was; for a new primer, every site
      const tickDefault = () => {
        st.checked = new Set();
        if (!editing) { st.sites.forEach((_, i) => st.checked.add(i)); return; }
        let best = -1, bd = Infinity;
        st.sites.forEach((x, i) => { const d = Math.abs(x.from - editing.from) + (x.strand === editing.strand ? 0 : 1e6); if (d < bd) { bd = d; best = i; } });
        if (best >= 0) st.checked.add(best);
      };

      const analyse = () => {
        const seq = PL.cleanSeq(isNew ? st.seq : st.existing.seq);
        const sites = seq.length >= 12 ? pcr.bindingSites(doc(), seq, { minExact: 12, conditions: cond(), gapped: true }) : [];
        // mark the sites that already carry an annotation of this primer
        if (!isNew) {
          const here = PL.primersOf(doc()).filter(p => p.bound && p.seq === seq);
          for (const x of sites) x.annotated = here.some(p => p.from === x.from && p.to === x.to && p.strand === x.strand);
        }
        st.sites = sites;
        return { seq, sites };
      };
      const renderAnalysis = () => {
        const { seq, sites } = analyse();
        const el = dlg.querySelector('#pd-analysis');
        if (seq.length < 8) { el.innerHTML = '<p class="pp-hint">Type or paste the primer to see its melting temperature, quality checks and everywhere it binds.</p>'; actions.querySelector('[data-pda=add]') && (actions.querySelector('[data-pda=add]').disabled = true); return; }
        const annealed = sites.length ? seq.slice(seq.length - sites[0].matched) : seq;
        const d = /^[ACGT]+$/.test(annealed) ? pr.describe(annealed, cond()) : null;
        let h = '<div class="pp-facts"><span><b>' + seq.length + '</b> bases</span>' + (d ? '<span title="' + tmTip(d.tmInfo) + '">Tm (pairing part) <b>' + (sites.length && sites[0].upperBound ? 'up to ' : '') + deg(d.tm) + '</b></span><span>GC <b>' + d.gc.toFixed(0) + '%</b></span>' : '<span class="wb-muted">Tm needs A, C, G, T only</span>') + '</div>';
        if (d && d.warnings.length) h += '<ul class="pp-warn">' + d.warnings.map(w => '<li>' + esc(w) + '</li>').join('') + '</ul>';
        if (!sites.length) h += '<p class="pp-hint">This primer does not bind this sequence: it needs ' + 12 + ' or more matching bases at its 3′ end.</p>';
        else {
          if (sites.length > 1) h += '<p class="pp-multi">⚠ This primer binds in <b>' + sites.length + ' places</b>. In a PCR it will prime from every one of them. Tick the sites you want to annotate.</p>';
          else h += '<p class="pp-ok">Binds in one place.</p>';
          h += '<table class="wb-table pp-table pp-sites"><thead><tr><th></th><th>#</th><th>Position</th><th>Strand</th><th>Pairs</th><th>Tail</th><th>Tm (pairing part)</th><th></th></tr></thead><tbody>' + sites.map((x, i) => siteRow(x, i, { check: isNew, checked: st.checked.has(i), annotate: !isNew })).join('') + '</tbody></table>' + sites.slice(0, 4).map((x, i) => bindingPicture(x, i, seq, sites.length)).join('');
        }
        if (d) h += tmNote('binding', d.tmInfo);
        el.innerHTML = h;
        const add = actions.querySelector('[data-pda=add]');
        if (add) add.disabled = !(sites.length && (st.checked.size || !isNew));
      };

      bodyEl.innerHTML = isNew
        ? '<div class="pp-form"><input id="pd-name" class="wb-search" placeholder="Name, e.g. M13F" value="' + esc(st.name) + '" aria-label="Primer name"><input id="pd-seq" class="wb-search pp-wide mono" placeholder="Sequence 5′→3′ (A C G T; ambiguity codes allowed)" value="' + esc(st.seq) + '" aria-label="Primer sequence" autocomplete="off" spellcheck="false"></div>' + (sel ? '<div class="pd-dir" role="radiogroup" aria-label="Direction"><span>The highlighted ' + PL.cleanSeq(sel.seq).length + ' bases as a</span><label class="wb-check"><input type="radio" name="pd-dir" value="F" checked> Forward primer (same letters as the DNA)</label><label class="wb-check"><input type="radio" name="pd-dir" value="R"> Reverse primer (reverse complement)</label></div>' : '') + '<div id="pd-analysis"></div>'
        : '<div class="pd-seq mono">' + seqHtml(st.existing.seq, st.existing.tail || 0) + '</div><div id="pd-analysis"></div>';
      actions.innerHTML = isNew
        ? (editing ? '<button type="button" data-pda="remove-edit">Remove primer</button>' : '') + '<button type="button" data-pda="cancel">Cancel</button><button type="button" class="primary" data-pda="add" disabled>' + (editing ? 'Save changes' : 'Add to this sequence') + '</button>'
        : '' + (st.existing.featureId ? '<button type="button" data-pda="remove">Remove from sequence</button>' : '') + '<button type="button" class="primary" data-pda="cancel">Close</button>';

      // by default every site found is ticked; the user unticks the ones they do not want
      const firstRun = () => { analyse(); tickDefault(); };
      if (!isNew) analyse();
      renderAnalysis();

      const close = () => { dlg.removeEventListener('click', onClick); dlg.removeEventListener('input', onInput); dlg.removeEventListener('change', onChange); dlg.removeEventListener('keydown', onKey); dlg.removeEventListener('cancel', onCancel); if (dlg.open) dlg.close(); };
      const onCancel = e => { e.preventDefault(); close(); };
      const currentSeq = () => PL.cleanSeq(isNew ? st.seq : st.existing.seq);
      const finishAdd = () => {
        const seq = currentSeq(), name = (isNew ? st.name.trim() : st.existing.name) || 'primer';
        const chosen = st.sites.filter((_, i) => st.checked.has(i));
        if (!chosen.length) { api.notify('Tick at least one binding site to add.'); return; }
        if (editing) { api.replaceFeature(editing.featureId, chosen.map(x => PL.primerFeature(name, seq, x))); api.notify('Saved ' + name + '.', true); close(); return; }
        api.addFeatures(chosen.map(x => PL.primerFeature(name, seq, x)));
        api.notify('Added ' + name + ' at ' + chosen.length + ' site' + (chosen.length === 1 ? '' : 's') + '.', true);
        close();
      };
      const onClick = e => {
        const t = e.target, a = t.dataset && t.dataset.pda;
        if (!a) return;
        const row = t.closest('tr[data-site]'), site = row && st.sites[Number(row.dataset.site)];
        if (a === 'cancel') close();
        else if (a === 'add') finishAdd();
        else if (a === 'remove') { api.removeFeature(st.existing.featureId); close(); }
        else if (a === 'remove-edit') { api.removeFeature(editing.featureId); close(); }
        else if (a === 'show' && site) { api.select({ from: site.from, to: site.to }); api.notify('Showing ' + (site.strand > 0 ? 'forward' : 'reverse') + ' binding site ' + (Number(row.dataset.site) + 1) + '.', true); }
        else if (a === 'annotate' && site) { api.addFeatures([PL.primerFeature(st.existing.name, st.existing.seq, site)]); close(); }
      };
      const onInput = e => {
        if (e.target.id === 'pd-name') st.name = e.target.value;
        else if (e.target.id === 'pd-seq') { st.seq = e.target.value; analyse(); tickDefault(); renderAnalysis(); }
      };
      const onChange = e => {
        if (sel && e.target.name === 'pd-dir') {
          st.dir = e.target.value; st.seq = fromSelection(); st.name = nameFromSelection();
          dlg.querySelector('#pd-seq').value = st.seq; dlg.querySelector('#pd-name').value = st.name;
          st.checked = new Set(); analyse(); st.sites.forEach((_, i) => st.checked.add(i)); renderAnalysis();
          return;
        }
        const i = e.target.dataset && e.target.dataset.pdc;
        if (i == null) return;
        if (e.target.checked) st.checked.add(Number(i)); else st.checked.delete(Number(i));
        const add = actions.querySelector('[data-pda=add]'); if (add) add.disabled = !st.checked.size;
      };
      const onKey = e => {
        // Enter adds the primer (from the name box it first moves on to the sequence), Esc cancels
        if (e.key === 'Enter' && e.target.id === 'pd-name') { e.preventDefault(); dlg.querySelector('#pd-seq').focus(); }
        else if (e.key === 'Enter' && !e.shiftKey && isNew && e.target.tagName !== 'BUTTON') { e.preventDefault(); finishAdd(); }
      };
      dlg.addEventListener('click', onClick); dlg.addEventListener('input', onInput); dlg.addEventListener('change', onChange); dlg.addEventListener('keydown', onKey); dlg.addEventListener('cancel', onCancel);
      dlg.showModal();
      if (isNew) { firstRun(); renderAnalysis(); dlg.querySelector('#pd-name').focus(); }
    }

    // ── events ──
    function renderBody() {
      for (const b of subEl.children) { const on = b.dataset.sub === state.sub; b.classList.toggle('active', on); b.setAttribute('aria-selected', String(on)); }
      ({ list: renderList, pcr: renderPcr, design: renderDesign, mut: renderMut })[state.sub]();
    }
    function render() { renderConditions(); renderBody(); }

    container.addEventListener('click', e => {
      const t = e.target;
      if (t.dataset.sub) { state.sub = t.dataset.sub; render(); return; }
      const act = t.dataset.act;
      if (!act) return;
      const row = t.closest('tr, .pp-pair, .pp-card'), d = doc();
      if (act === 'new-primer') openPrimerDialog({ mode: 'new' });
      else if (act === 'view-primer') { const p = PL.primersOf(d).find(x => x.key === row.dataset.key); if (p) openPrimerDialog({ mode: 'view', primer: p }); }
      else if (act === 'add-extra') {
        const inputs = body.querySelectorAll('[data-f=xname], [data-f=xseq]');
        const seq = PL.cleanSeq(inputs[1].value);
        if (seq.length < 12) { api.notify('A primer needs at least 12 bases.'); return; }
        const e2 = { key: 'x:' + (state.extra.length + 1), name: inputs[0].value.trim() || 'typed ' + (state.extra.length + 1), seq, src: 'typed' };
        state.extra.push(e2);
        state.chosen = new Set(chosenKeys(entries())); state.chosen.add(e2.key);
        renderPcr();
      }
      else if (act === 'select' || act === 'remove') {
        const p = PL.primersOf(d).find(x => x.key === row.dataset.key);
        if (!p) return;
        if (act === 'select') api.select(PL.boundRange(d, d.features.find(x => x.id === p.featureId)) || { from: p.from, to: p.to });
        else if (act === 'remove') api.removeFeature(p.featureId);
      }
      else if (act.startsWith('p-')) {
        const p = (state.products || []).find(x => x.id === Number(row.dataset.pid));
        if (!p) return;
        if (act === 'p-select') api.select(p.from < p.to ? { from: p.from, to: p.to } : { from: p.from, to: p.to });
        else if (act === 'p-record') recordPcr(false).then(ok => { if (ok === false && api.notify) api.notify('The run was not recorded.'); });
        else if (act === 'p-open') { recordPcr(true); api.openDoc(fmt.makeDoc(pcr.productDoc(d, p, d.name + ' PCR ' + p.size + ' bp'))); }
        else if (act === 'p-gel') { recordPcr(true); api.sendSizes({ label: d.name + ' PCR: ' + p.fwd.name + ' + ' + p.rev.name, sizes: [p.size] }); }
      }
      else if (act === 'design') runDesign();
      else if (act === 'use-pair') {
        const p = state.pairs[Number(row.dataset.i)];
        if (!p) return;
        const nm = (d.name || 'seq').slice(0, 14).replace(/\s+/g, '_');
        { const used = new Set(PL.primersOf(d).map(x => x.name)); let k = 1; while (used.has(nm + '_F' + k)) k++; if (addToSequence(nm + '_F' + k, p.fwd.full)) addToSequence(nm + '_R' + k, p.rev.full); }
      }
      else if (act === 'mut-design') runMut();
      else if (act === 'mut-open') {
        const m = state.mut;
        if (m && m.change) { const mutated = edit.replaceRange(d, m.change.from, m.change.to, m.change.replacement); api.openDoc(Object.assign({}, mutated, { name: d.name + ' mutant', primers: [] })); }
      }
    });

    container.addEventListener('input', e => {
      const t = e.target;
      if (t.dataset.opt) { state[t.dataset.opt] = CloneBio.numfmt.fromInput(t) || state[t.dataset.opt]; renderProducts(); }
      else if (t.dataset.d && state.sub === 'design') {
        const k = t.dataset.d;
        state.design[k] = t.type === 'checkbox' ? t.checked : (k === 'fwdTail' || k === 'revTail') ? PL.cleanSeq(t.value) : (k === 'masks' || k === 'variants') ? t.value : (k === 'pmin' || k === 'pmax') ? (t.value.trim() === '' ? '' : CloneBio.numfmt.fromInput(t)) : CloneBio.numfmt.fromInput(t);
      } else if (t.dataset.d === 'targetTm') state.design.targetTm = CloneBio.numfmt.fromInput(t);
      else if (t.dataset.m === 'replacement') state.mutForm.replacement = t.value;
    });
    container.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.key) {
        const all = entries(), keys = new Set(chosenKeys(all));
        if (t.checked) keys.add(t.dataset.key); else keys.delete(t.dataset.key);
        state.chosen = keys;
        renderProducts();
      } else if (t.dataset.m === 'method') state.mutForm.method = t.value;
      else if (t.dataset.m === 'scheme') state.mutForm.scheme = t.value;
      else if (t.dataset.m === 'sat') { state.mutForm.sat = t.checked; state.mut = null; renderMut(); }
      else if (t.dataset.d === 'exact') state.design.exact = t.checked;
    });

    // The reaction conditions are shared with Settings, so a change there redraws here.
    // While someone types in a reaction box, leave that box alone and only redraw what depends on it.
    const stop = store.onChange(() => {
      if (!container.isConnected || container.closest('[hidden]')) return;
      if (!condEl.contains(document.activeElement)) renderConditions();
      renderBody();
    });

    render();
    return {
      // `keep` is for annotation-only changes: designed pairs and mutagenesis primers are still valid then.
      // double-click on a primer: change its name or its letters
      editPrimer(featureId) {
        const p = PL.primersOf(doc()).find(x => x.featureId === featureId);
        if (!p) return false;
        state.sub = 'list'; render(); openPrimerDialog({ mode: 'edit', primer: p });
        return true;
      },
      newPrimer(cfg) { state.sub = 'list'; render(); openPrimerDialog(Object.assign({ mode: 'new' }, cfg || {})); },
      refresh(opts) { if (!(opts && opts.keep)) { state.pairs = null; state.mut = null; } state.products = null; render(); },
      show() { render(); },
      showSub(sub) { state.sub = sub; render(); },
      selectionChanged() { if (state.sub === 'design' || state.sub === 'mut') renderBody(); },
      destroy() { stop(); container.textContent = ''; }
    };
  }

  (CB.views = CB.views || {}).createPrimersPane = createPrimersPane;
})(self);
