// The Plate tool: read a plate-reader file (or the text export of a qPCR run), lay out a plate map, fit a standard curve and read concentrations off it,
// and summarise replicates after saying whether they are biological or technical. Everything runs on this computer; nothing is stored.
//
//   const t = CloneBio.views.createPlateTab(host, { saveText(name, text, ext) -> Promise });
//   t.refresh();  t.destroy();
// A file that is not understood is refused with the headers the reader found and the ones it accepts (core/plate.js); a number is never guessed.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const P = CB.plate, K = CB.curves, RS = CB.repstats, AS = CB.assays;
  const num = (v, d) => (v === null || v === undefined || !Number.isFinite(v) ? '–' : Number(v.toPrecision(d || 4)).toString());
  const SHORT = { blank: 'blank', standard: 'std', sample: 'smp', control: 'ctl', empty: 'empty' };

  function createPlateTab(host, options) {
    const S = { format: 96, values: {}, map: P.createMap(96), source: '', preamble: [], flags: [], qpcr: null, template: null, model: 'linear', dilution: '', kind: '', note: '', error: '', result: null };
    host.textContent = '';
    const el = document.createElement('div'); el.className = 'pp pl'; host.appendChild(el);
    const csvq = v => '"' + String(v === null || v === undefined ? '' : v).replace(/"/g, '""').replace(/^([=+\-@])/, "'$1") + '"';

    const analysis = V.createPlateAnalysis({
      state: () => S, redraw: () => draw(), saveText: options.saveText,
      saveBytes: options.saveBytes || ((name, bytes, ext) => options.saveText(name, new TextDecoder().decode(bytes), ext)),
      replicateGroups: () => (S.kind ? groups('sample').concat(groups('control')).map(g => ({ name: g.sample || g.wells[0], values: g.values })) : []),
      interval: () => (S.kind === 'biological' ? 'ci' : 'none'),
      standards: () => { const out = []; for (const g of groups('standard')) if (g.conc !== null) for (const v of g.values) out.push({ x: g.conc, y: v }); return out; }
    });
    const wellsOf = () => P.wells(S.format);
    function gridHtml() {
      const f = P.FORMATS[S.format], head = '<tr><th></th>' + Array.from({ length: f.cols }, (_, c) => '<th scope="col">' + (c + 1) + '</th>').join('') + '</tr>';
      let rows = '';
      for (let r = 0; r < f.rows; r++) {
        rows += '<tr><th scope="row">' + String.fromCharCode(65 + r) + '</th>';
        for (let c = 0; c < f.cols; c++) {
          const w = P.wellName(r, c, S.format), v = S.values[w], m = S.map.wells[w], over = S.flags.find(x => x.well === w);
          rows += '<td title="' + esc(w + (m ? ': ' + m.role + (m.sample ? ', ' + m.sample : '') + (m.conc !== null ? ', ' + m.conc : '') : '') + (over ? ' (' + over.kind + ')' : '')) + '">' + (v === undefined ? '' : v === null ? (over ? over.kind : '–') : esc(num(v, 3))) + (m ? '<small class="pl-role">' + SHORT[m.role] + '</small>' : '') + '</td>';
        }
        rows += '</tr>';
      }
      return '<div class="wb-table-wrap pl-grid"><table class="wb-table" aria-label="Plate readings and roles"><thead>' + head + '</thead><tbody>' + rows + '</tbody></table></div>';
    }

    function draw() {
      let h = '<h2>Plate</h2><p class="cl-help">Open a plate-reader file (a grid or a list of wells, as text or CSV) or the text export of a qPCR run. A file the program does not recognise is refused, with the headers it found and the ones it accepts. Nothing is guessed and nothing is kept.</p>';
      h += '<div class="cl-actions"><button type="button" class="primary" data-act="open">Open a plate or qPCR file…</button><input type="file" data-f="file" accept=".csv,.txt,.tsv,.text" hidden aria-label="Plate or qPCR file"><label>Plate<select class="wb-select" data-f="format" aria-label="Plate size"><option value="96"' + (S.format === 96 ? ' selected' : '') + '>96 wells</option><option value="384"' + (S.format === 384 ? ' selected' : '') + '>384 wells</option></select></label></div>';
      if (S.error) h += '<p class="bl-error" role="alert">' + esc(S.error) + '</p>';
      if (S.source) h += '<p class="cl-note">' + esc(S.source) + (S.flags.length ? ' ' + S.flags.length + ' well' + (S.flags.length === 1 ? '' : 's') + ' had no number (over range or empty): ' + esc(S.flags.slice(0, 12).map(x => x.well + ' ' + x.kind).join(', ')) + (S.flags.length > 12 ? ', …' : '') + '.' : '') + '</p>';
      if (S.preamble.length) h += '<details><summary>Lines before the data (' + S.preamble.length + ')</summary><pre class="pp-dna">' + esc(S.preamble.slice(0, 40).join('\n')) + '</pre></details>';
      h += gridHtml();
      // the map
      h += '<h3>Plate map</h3><div class="cl-grid"><label>Wells<input class="wb-search" data-f="wells" placeholder="A1:A3, B1:B3" aria-label="Wells to set"></label>' +
        '<label>Role<select class="wb-select" data-f="role" aria-label="Role of these wells">' + P.ROLES.map(r => '<option>' + r + '</option>').join('') + '</select></label>' +
        '<label>Sample name<input class="wb-search" data-f="sample" aria-label="Sample name"></label><label>Concentration<input class="wb-search" type="number" min="0" step="any" data-f="conc" aria-label="Concentration of a standard"></label></div>' +
        '<div class="cl-actions"><button type="button" data-act="assign">Set these wells</button><button type="button" data-act="clear-map">Clear the map</button>' +
        '<label>Template<select class="wb-select" data-f="template" aria-label="Assay template"><option value="">none</option>' + AS.list().map(t => '<option value="' + t.id + '"' + (S.template && S.template.id === t.id ? ' selected' : '') + '>' + esc(t.name) + '</option>').join('') + '</select></label>' +
        '<button type="button" data-act="map-save"' + (Object.keys(S.map.wells).length ? '' : ' disabled') + '>Save the map as CSV</button><button type="button" data-act="map-load">Load a map…</button><input type="file" data-f="mapfile" accept=".csv,.txt" hidden aria-label="Plate map file"></div>';
      if (S.template) h += '<p class="cl-note"><b>' + esc(S.template.status) + '.</b> ' + esc(S.template.note) + ' Standards: ' + esc(S.template.standards.join(', ')) + ' ' + esc(S.template.unit) + ', read at ' + S.template.wavelengthNm + ' nm, ' + S.template.replicates + ' replicates. The map has been laid out from it; change any well above.</p>';
      // the curve
      h += '<h3>Standard curve</h3><div class="cl-grid"><label>Model<select class="wb-select" data-f="model" aria-label="Curve model">' + [['linear', 'Straight line'], ['quadratic', 'Quadratic'], ['4pl', 'Four-parameter logistic'], ['5pl', 'Five-parameter logistic']].map(m => '<option value="' + m[0] + '"' + (S.model === m[0] ? ' selected' : '') + '>' + m[1] + '</option>').join('') + '</select></label>' +
        '<label>Sample dilution factor<input class="wb-search" type="number" min="1" step="any" data-f="dilution" value="' + esc(S.dilution) + '" placeholder="leave empty for none" aria-label="Dilution factor of the samples"></label></div>' +
        '<div class="cl-actions"><button type="button" class="primary" data-act="fit">Fit the curve and read the samples</button><button type="button" data-act="result-csv"' + (S.result && S.result.rows ? '' : ' disabled') + '>Save the results as CSV</button></div>';
      if (S.result) h += resultHtml(S.result);
      // replicates
      h += '<h3>Replicates</h3><p class="cl-help">' + esc(RS.PROMPT) + '</p><div class="cl-actions"><label>These are<select class="wb-select" data-f="kind" aria-label="Biological or technical replicates"><option value="">choose…</option><option value="biological"' + (S.kind === 'biological' ? ' selected' : '') + '>biological replicates</option><option value="technical"' + (S.kind === 'technical' ? ' selected' : '') + '>technical replicates</option></select></label></div>';
      h += repHtml();
      h += analysis.chartButtonsHtml();
      if (S.qpcr) h += qpcrHtml();
      h += analysis.qpcrHtml() + analysis.fitsHtml();
      el.innerHTML = h;
    }

    function resultHtml(r) {
      if (r.error) return '<p class="bl-error" role="alert">' + esc(r.error) + '</p>';
      const f = r.fit, p = Object.keys(f.params).map(k => k + ' = ' + num(f.params[k], 5)).join(', ');
      let h = '<div class="cl-product"><div class="cl-ptitle"><b>' + esc(f.form) + '</b></div><p class="cl-note">' + esc(p) + '. R² = ' + num(f.r2, 5) + ' from ' + f.n + ' standard points' + (f.leftOut.length ? ' (' + f.leftOut.length + ' left out: ' + esc(f.leftOut.map(l => l.why).join('; ')) + ')' : '') + '. ' + esc(f.status === 'ok' ? '' : f.status) + '</p><p class="cl-note">' + r.notes.map(esc).join(' ') + '</p>';
      h += r.rows.length ? '<table class="wb-table"><thead><tr><th>Sample</th><th>Wells</th><th>Signal (mean)</th><th>Concentration</th><th>SD of wells</th><th>Corrected for dilution</th><th>Note</th></tr></thead><tbody>' + r.rows.map(x => '<tr><td>' + esc(x.name) + '</td><td>' + x.n + '</td><td>' + num(x.signalMean) + '</td><td>' + num(x.concentration) + '</td><td>' + num(x.concSd) + '</td><td>' + num(x.corrected) + '</td><td>' + (x.reason ? esc(x.reason) : x.outside ? 'outside the standards' : '') + '</td></tr>').join('') + '</tbody></table>' : '<p class="cl-note">No sample wells are set in the map.</p>';
      return h + '</div>';
    }
    function groups(role) { return P.replicateGroups(S.map, S.values).filter(g => g.role === role); }
    function repHtml() {
      const gs = groups('sample').concat(groups('control'));
      if (!gs.length) return '<p class="cl-note">Set sample wells in the map first.</p>';
      if (!S.kind) return '<p class="cl-note">Choose biological or technical above to see means, spread and an interval; until then no statistic is shown.</p>';
      const r = RS.replicates(gs.map(g => ({ name: g.sample || '(no name)', values: g.values })), { kind: S.kind });
      return (r.warnings.length ? '<p class="cl-note">' + r.warnings.map(esc).join(' ') + '</p>' : '') + '<table class="wb-table"><thead><tr><th>Sample</th><th>n</th><th>Mean</th><th>SD</th><th>SEM</th><th>95% interval</th><th>n is</th></tr></thead><tbody>' + r.groups.map(s => '<tr><td>' + esc(s.name) + '</td><td>' + s.n + '</td><td>' + num(s.mean) + '</td><td>' + num(s.sd) + '</td><td>' + num(s.sem) + '</td><td>' + (s.ci ? num(s.ci.lo) + ' to ' + num(s.ci.hi) : esc(s.reason || '–')) + '</td><td>' + esc(s.nIs) + '</td></tr>').join('') + '</tbody></table>';
    }
    function qpcrHtml() {
      const g = P.qpcrGroups(S.qpcr.rows);
      return '<h3>qPCR wells</h3><p class="cl-note">' + S.qpcr.rows.length + ' wells; columns used: ' + esc(Object.entries(S.qpcr.columns).filter(e => e[1]).map(e => e[0] + ' = "' + e[1] + '"').join(', ')) + '. Undetermined wells are left out of the means and counted.</p><table class="wb-table"><thead><tr><th>Sample</th><th>Target</th><th>Wells</th><th>Mean Cq</th><th>SD</th><th>Note</th></tr></thead><tbody>' + g.map(x => '<tr><td>' + esc(x.sample) + '</td><td>' + esc(x.target) + '</td><td>' + x.wells.length + '</td><td>' + num(x.summary.mean) + '</td><td>' + num(x.summary.sd) + '</td><td>' + esc(x.note || '') + '</td></tr>').join('') + '</tbody></table><div class="cl-actions"><button type="button" data-act="qpcr-csv">Save as CSV</button></div>';
    }

    function loadText(name, text) {
      S.error = ''; S.qpcr = null; S.result = null;
      let err = null;
      try {
        const r = P.parsePlateText(text);
        S.format = r.format; S.values = r.values; S.flags = r.flags; S.preamble = r.preamble; S.source = name + ': ' + r.layout + ' of ' + r.format + ' wells' + (r.plates && r.plates.length > 1 ? ' (the file holds ' + r.plates.length + ' plates; the first is shown)' : '') + '.';
        S.map = Object.assign(P.createMap(S.format), { wells: S.map.format === S.format ? S.map.wells : {} });
        for (const w of r.wells) if (w.sample !== undefined || w.conc !== undefined) S.map = P.assign(S.map, w.well, { role: w.conc !== undefined ? 'standard' : 'sample', sample: w.sample || '', conc: w.conc === undefined ? null : w.conc });
        draw(); return;
      } catch (e) { err = e; }
      if (err && (err.code === 'UNKNOWN_LAYOUT' || err.code === 'UNKNOWN_HEADER')) {
        try { const q = P.parseQpcrText(text); S.qpcr = q; S.source = name + ': qPCR wells.'; S.values = {}; S.flags = []; S.preamble = q.preamble; draw(); return; } catch (e2) { err = err.code === 'UNKNOWN_LAYOUT' ? e2 : err; }
      }
      S.error = name + ': ' + (err && err.message || String(err)); draw();
    }
    function fit() {
      const std = [], blank = [], samples = [];
      for (const g of P.replicateGroups(S.map, S.values)) {
        if (g.role === 'standard') { if (g.conc === null) { S.result = { error: 'A standard needs a concentration; set it in the map.' }; return; } g.values.forEach(v => std.push({ conc: g.conc, signal: v })); }
        else if (g.role === 'blank') blank.push(...g.values);
        else if (g.role === 'sample') samples.push({ name: g.sample || g.wells[0], values: g.values, dilution: S.dilution === '' ? undefined : CloneBio.numfmt.num(S.dilution) });
      }
      S.result = K.quantify({ model: S.model, standards: std, samples, blank });
    }

    el.addEventListener('click', e => { const b = e.target.closest('[data-qa],[data-fa],[data-da]'); if (b) analysis.click(null, b); });
    el.addEventListener('input', e => { analysis.input(e); });
    el.addEventListener('click', async e => {
      const b = e.target.closest('[data-act]'); if (!b) return;
      const f = n => el.querySelector('[data-f=' + n + ']'), act = b.dataset.act;
      if (act === 'open') f('file').click();
      else if (act === 'map-load') f('mapfile').click();
      else if (act === 'assign') {
        try { S.map = P.assign(S.map, f('wells').value, { role: f('role').value, sample: f('sample').value, conc: f('conc').value }); S.error = ''; } catch (er) { S.error = er.message; }
        draw();
      } else if (act === 'clear-map') { S.map = P.createMap(S.format); S.template = null; S.result = null; draw(); }
      else if (act === 'fit') { fit(); draw(); }
      else if (act === 'map-save') options.saveText('plate-map', P.mapToCsv(S.map), 'csv');
      else if (act === 'result-csv' && S.result && S.result.rows) options.saveText('plate-results', [['sample', 'wells', 'signal_mean', 'concentration', 'sd_of_wells', 'corrected_for_dilution', 'outside_standards', 'model', 'r2'].map(csvq).join(',')].concat(S.result.rows.map(x => [x.name, x.n, x.signalMean, x.concentration, x.concSd, x.corrected, x.outside ? 'yes' : 'no', S.result.fit.model, S.result.fit.r2].map(csvq).join(','))).join('\n') + '\n', 'csv');
      else if (act === 'qpcr-csv' && S.qpcr) options.saveText('qpcr-groups', [['sample', 'target', 'wells', 'mean_cq', 'sd', 'undetermined'].map(csvq).join(',')].concat(P.qpcrGroups(S.qpcr.rows).map(x => [x.sample, x.target, x.wells.length, x.summary.mean, x.summary.sd, x.undetermined].map(csvq).join(','))).join('\n') + '\n', 'csv');
    });
    el.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.q || t.dataset.fit) { analysis.input(e); return; }
      if (t.dataset.f === 'file' || t.dataset.f === 'mapfile') {
        const file = t.files && t.files[0]; if (!file) return;
        const rd = new FileReader();
        rd.onload = () => { if (t.dataset.f === 'file') loadText(file.name, String(rd.result)); else { try { S.map = P.mapFromCsv(String(rd.result), S.format); S.format = S.map.format; S.error = ''; } catch (er) { S.error = file.name + ': ' + er.message; } draw(); } };
        rd.onerror = () => { S.error = file.name + ' could not be read.'; draw(); };
        rd.readAsText(file); t.value = '';
      } else if (t.dataset.f === 'format') { S.format = CloneBio.numfmt.fromInput(t); S.values = {}; S.flags = []; S.map = P.createMap(S.format); S.result = null; draw(); }
      else if (t.dataset.f === 'template') {
        S.template = t.value ? AS.get(t.value) : null;
        if (S.template) { S.model = S.template.model; try { let m = P.createMap(S.format); for (const a of AS.layout(S.template, S.format)) m = P.assign(m, a.well, { role: a.role, sample: a.sample, conc: a.conc }); S.map = m; S.error = ''; } catch (er) { S.error = er.message; } }
        draw();
      } else if (t.dataset.f === 'model') { S.model = t.value; S.result = null; draw(); }
      else if (t.dataset.f === 'kind') { S.kind = t.value; draw(); }
      else if (t.dataset.f === 'dilution') S.dilution = t.value;
    });
    draw();
    return { refresh() { /* nothing to refresh: the screen is drawn from its own state */ }, destroy() { host.textContent = ''; } };
  }
  V.createPlateTab = createPlateTab;
})(self);
