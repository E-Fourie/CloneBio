// The Sanger reads tab: put several sequencing reads together, check them against the sequence you expect, and plan primers for what is left.
//   1  tick the open traces (or add .ab1 files); each read is trimmed and its dye blobs are hidden (the trim window is set in the trace's own tab)
//   2  Assemble: a contig with a quality-weighted consensus and a list of places where reads disagree
//   3  Check against a sequence: a verdict (match, mismatch, review, incomplete) with the evidence, depth, thresholds and uncovered regions
//   4  Plan primers: for each uncovered stretch, primers to walk across it
//
//   const t = CloneBio.views.createSangerTab(host, { getTraces() -> [{ tabId, name, trace, window: {from,to}|null }], getSequences() -> [{ tabId, name, doc }],
//                                                     importFiles() -> [{ name, bytes }], openDoc(doc), copyText(text) });
//   t.refresh();  t.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const QC = CB.traceqc, C = CB.contig;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);

  function createSangerTab(host, options) {
    const state = { fq: { name: '', text: '', summary: null, barcodes: '', where: 'start', mm: 1, report: null, error: '', busy: false }, picked: new Set(), added: [], ref: '', minQ: 20, minDepth: 1, both: false, assembly: null, report: null, plan: null, regionText: '', note: '' };
    host.textContent = '';
    const el = document.createElement('div');
    el.className = 'pp';
    host.appendChild(el);

    const reads = () => options.getTraces().map(t => ({ key: 't' + t.tabId, name: t.name, trace: t.trace, window: t.window })).concat(state.added);
    const trimOf = r => QC.trim(r.trace, { minQ: state.minQ, from: r.window && r.window.from, to: r.window && r.window.to });
    // each ticked read as trimmed text: the trimmed window with blobs hidden
    function prepared() {
      return reads().filter(r => state.picked.has(r.key)).map(r => {
        const tr = trimOf(r), cut = QC.applyTrim(r.trace, tr);
        return { name: r.name, bases: cut.bases, quality: cut.quality, masked: cut.masked, from: tr.from, to: tr.to };
      }).filter(r => r.bases.length);
    }
    const refList = () => options.getSequences().filter(s => s.doc.molecule !== 'protein');
    const regions = (n) => {
      const m = /^\s*(\d+)\s*[-–]\s*(\d+)\s*$/.exec(state.regionText || '');
      return m ? [{ from: Math.max(0, Number(m[1]) - 1), to: Math.min(n, Number(m[2])), label: 'region ' + m[1] + '-' + m[2] }] : null;
    };

    function draw() {
      const list = reads(), refs = refList();
      for (const k of [...state.picked]) if (!list.some(r => r.key === k)) state.picked.delete(k);
      let h = '<h2>Sanger reads</h2><p class="cl-help">Tick the traces to use. Each read is cut to its reliable part (the window set in its trace tab, automatic until you change it there) and dye blobs are hidden before anything is counted.</p>';
      h += '<div class="al-list">' + (list.length ? list.map(r => {
        const tr = trimOf(r);
        return '<div class="al-item' + (state.picked.has(r.key) ? ' on' : '') + '"><label class="al-pick"><input type="checkbox" data-pick="' + esc(r.key) + '"' + (state.picked.has(r.key) ? ' checked' : '') + '><span class="al-iname">' + esc(r.name) + '</span></label><span class="al-meta">' + fmt(r.trace.bases.length) + ' bases, reliable ' + (tr.to > tr.from ? (tr.from + 1) + '–' + tr.to : 'none') + (tr.blobs.length ? ', ' + tr.blobs.length + ' dye blob' + (tr.blobs.length === 1 ? '' : 's') + ' hidden' : '') + '</span></div>';
      }).join('') : '<p class="cl-note">No traces are open. Open .ab1 files, or add them here.</p>') + '</div>';
      h += '<div class="cl-actions"><button type="button" data-act="add">Add trace files…</button><button type="button" data-act="all">Tick all</button></div>';
      h += '<div class="cl-grid"><label>Quality at least<input class="wb-search" type="number" min="1" max="60" data-f="minQ" value="' + state.minQ + '"></label>' +
        '<label>Depth at least<input class="wb-search" type="number" min="1" max="20" data-f="minDepth" value="' + state.minDepth + '"></label>' +
        '<label class="wb-check"><input type="checkbox" data-f="both"' + (state.both ? ' checked' : '') + '> Need both strands</label>' +
        '<label>Expected sequence<select class="wb-select" data-f="ref"><option value="">none (assemble only)</option>' + refs.map(s => '<option value="' + s.tabId + '"' + (String(s.tabId) === String(state.ref) ? ' selected' : '') + '>' + esc(s.name) + '</option>').join('') + '</select></label>' +
        '<label>Only check bases<input class="wb-search" data-f="regionText" placeholder="all, or e.g. 120-980" value="' + esc(state.regionText) + '"></label></div>';
      h += '<div class="cl-actions"><button type="button" class="primary" data-act="assemble"' + (state.picked.size ? '' : ' disabled') + '>Assemble</button><button type="button" data-act="verify"' + (state.picked.size && state.ref ? '' : ' disabled') + '>Check against the expected sequence</button></div>';
      if (state.note) h += '<p class="bl-error">' + esc(state.note) + '</p>';
      if (state.assembly) h += drawAssembly(state.assembly);
      if (state.report) h += drawReport(state.report);
      if (state.plan) h += drawPlan(state.plan);
      h += drawFastq();
      el.innerHTML = h;
    }

    function drawAssembly(a) {
      let h = '<h3>Assembly</h3><p class="cl-help">' + a.contigs.length + ' contig' + (a.contigs.length === 1 ? '' : 's') + (a.unplaced.length ? '; not joined to anything: ' + esc(a.unplaced.join(', ')) : '') + '. The consensus weighs every read by its quality; a place where confident reads disagree is listed, never settled silently.</p>';
      a.contigs.forEach((c, i) => {
        const high = c.flags.filter(f => f.severity === 'high').length;
        h += '<div class="cl-product"><div class="cl-ptitle"><b>Contig ' + (i + 1) + '</b> · ' + fmt(c.consensus.length) + ' bp · ' + c.reads.length + ' read' + (c.reads.length === 1 ? '' : 's') + ' · ' + c.flags.length + ' place' + (c.flags.length === 1 ? '' : 's') + ' to check' + (high ? ' (' + high + ' with confident disagreement)' : '') + '</div>' +
          '<p class="cl-note">' + c.reads.map(r => esc(r.name) + ' (' + r.strand + ' strand, ' + (r.from + 1) + '–' + r.to + ')').join('; ') + '</p>';
        if (c.flags.length) h += '<table class="wb-table"><thead><tr><th>Position</th><th>Consensus</th><th>Quality</th><th>Calls</th><th>Kind</th></tr></thead><tbody>' + c.flags.slice(0, 200).map(f => '<tr><td>' + (f.pos + 1) + '</td><td>' + esc(f.consensus) + '</td><td>' + f.quality.toFixed(0) + '</td><td>' + f.calls.map(x => esc(x.read) + ': ' + esc(x.base) + ' Q' + x.q).join('; ') + '</td><td>' + (f.type === 'weak' ? 'weak consensus' : f.severity + ' disagreement') + '</td></tr>').join('') + '</tbody></table>';
        h += '<pre class="pp-dna">' + esc(c.consensus.replace(/(.{60})/g, '$1\n')) + '</pre><button type="button" data-act="open-contig" data-i="' + i + '">Open consensus as a new sequence</button></div>';
      });
      return h;
    }
    function drawReport(r) {
      const colour = r.verdict === 'MATCH' ? 'var(--accent)' : '';
      let h = '<h3>Check against the expected sequence</h3><div class="cl-product"><div class="cl-ptitle"><b style="' + (colour ? 'color:' + colour : '') + '">' + r.verdict + '</b> · ' + esc(r.why) + '</div>' +
        '<p class="cl-note">Quality at least ' + r.thresholds.minQ + ', depth at least ' + r.thresholds.minDepth + (r.thresholds.bothStrands ? ' on both strands' : '') + '. ' + (r.fractionCovered * 100).toFixed(1) + '% of the bases to check are covered.' + (r.uncovered.length ? ' Not covered: ' + r.uncovered.map(g => (g.from + 1) + '–' + (g.to || r.reference.length)).join(', ') + '.' : '') + '</p>';
      if (r.differences.length) h += '<table class="wb-table"><thead><tr><th>Position</th><th>Change</th><th>Status</th><th>Reads (good / low)</th><th>Agreeing reads</th></tr></thead><tbody>' + r.differences.map(d => '<tr><td>' + (d.pos + 1) + '</td><td>' + (d.type === 'substitution' ? esc(d.ref) + ' → ' + esc(d.alt) : d.type === 'deletion' ? 'missing ' + esc(d.ref) : 'extra ' + esc(d.alt)) + '</td><td>' + d.status + (d.inRequired ? '' : ' (outside)') + '</td><td>' + d.goodSupport + ' / ' + d.lowSupport + '</td><td>' + d.agreeing + '</td></tr>').join('') + '</tbody></table>';
      if (r.unplaced.length) h += '<p class="cl-note">Not used: ' + r.unplaced.map(u => esc(u.name) + ' (' + esc(u.reason) + ')').join('; ') + '.</p>';
      return h + '<div class="cl-actions"><button type="button" data-act="copy-report">Copy the report</button>' + (r.uncovered.length ? '<button type="button" data-act="plan">Plan primers for the gaps</button>' : '') + '</div></div>';
    }
    function drawPlan(plan) {
      let h = '<h3>Primers for the gaps</h3><p class="cl-help">Each primer is cut from the expected sequence. A read is poor for its first ' + C.planDefaults.skip + ' bases and reliable for about ' + C.planDefaults.readLen + ', so primers sit back from the gap. Check every primer yourself before ordering; the notes list what is not ideal.</p>';
      for (const g of plan) {
        h += '<div class="cl-product"><div class="cl-ptitle"><b>' + (g.gap.from + 1) + '–' + (g.gap.to || '') + '</b> · ' + fmt(g.gap.length) + ' bp</div>' + g.options.map(o => '<p class="cl-note"><b>' + o.direction + ' primers</b>' + (o.complete ? '' : ' (does not reach all the way: ' + esc(o.note) + ')') + '</p>' +
          (o.steps.length ? '<table class="wb-table"><thead><tr><th>Step</th><th>Primer (5′→3′)</th><th>Tm (whole primer)</th><th>GC</th><th>Notes</th></tr></thead><tbody>' + o.steps.map((s, i) => '<tr><td>' + (i + 1) + '</td><td class="mono">' + esc(s.primer.seq) + '</td><td>' + s.primer.tm.toFixed(1) + '</td><td>' + s.primer.gc.toFixed(0) + '%</td><td>' + (esc(s.primer.notes.join('; ')) || 'none') + '</td></tr>').join('') + '</tbody></table>' : '')).join('') + '</div>';
      }
      return h;
    }

    // ── a read file: quality summary and per-barcode counts (Wave 2 slice C, Q7 and Q10); the work is done in a worker so the window stays smooth ──
    let worker = null, nextId = 1; const waiting = new Map();
    function ask(msg) {
      if (!worker) {
        worker = new Worker('js/workers/fastq-worker.js');
        worker.onmessage = e => { const w = waiting.get(e.data.id); if (!w) return; waiting.delete(e.data.id); if (e.data.error) w.reject(Object.assign(new Error(e.data.error), { code: e.data.code, line: e.data.line })); else w.resolve(e.data.result); };
        worker.onerror = () => { for (const w of waiting.values()) w.reject(new Error('The read file could not be processed.')); waiting.clear(); };
      }
      return new Promise((resolve, reject) => { const id = nextId++; waiting.set(id, { resolve, reject }); worker.postMessage(Object.assign({ id }, msg)); });
    }
    const pct = v => (v === null ? '–' : (100 * v).toFixed(1) + '%');
    function drawFastq() {
      const q = state.fq, s = q.summary;
      let h = '<h3>Read file quality (FASTQ)</h3><p class="cl-help">Summarise a read file: counts, lengths and quality by position, and how many reads each barcode of a multiplexed run has. Nothing is mapped and no bases are called. The work runs in the background.</p>' +
        '<div class="cl-actions"><button type="button" data-fq="open">Open a FASTQ file…</button><input type="file" data-fq="file" accept=".fastq,.fq,.txt" hidden aria-label="FASTQ file">' + (q.name ? '<span class="cl-note">' + esc(q.name) + '</span>' : '') + '</div>';
      if (q.busy) h += '<p class="cl-note" aria-live="polite">Reading…</p>';
      if (q.error) h += '<p class="bl-error" role="alert">' + esc(q.error) + '</p>';
      if (s) {
        h += '<table class="wb-table"><tbody><tr><th scope="row">Reads</th><td>' + fmt(s.reads) + '</td><th scope="row">Bases</th><td>' + fmt(s.bases) + '</td></tr><tr><th scope="row">Length (min, mean, max)</th><td>' + (s.reads ? s.minLength + ', ' + s.meanLength.toFixed(1) + ', ' + s.maxLength : '–') + '</td><th scope="row">Mean quality</th><td>' + (s.meanQuality === null ? '–' : s.meanQuality.toFixed(1)) + '</td></tr><tr><th scope="row">Bases at Q20 or more</th><td>' + pct(s.shareQ20) + '</td><th scope="row">Bases at Q30 or more</th><td>' + pct(s.shareQ30) + '</td></tr><tr><th scope="row">GC</th><td>' + pct(s.gc) + '</td><th scope="row">Reads that are all N</th><td>' + fmt(s.allNReads) + '</td></tr></tbody></table>';
        h += '<table class="wb-table"><thead><tr><th>Read length</th><th>Reads</th></tr></thead><tbody>' + s.lengthBins.filter(b => b.count).map(b => '<tr><td>' + esc(b.label) + '</td><td>' + fmt(b.count) + '</td></tr>').join('') + '</tbody></table>';
        if (s.perPosition.length) h += '<p class="cl-note">Mean quality by position: ' + s.perPosition.filter((_, i) => i % Math.max(1, Math.ceil(s.perPosition.length / 12)) === 0).map((v, i) => 'base ' + (i * Math.max(1, Math.ceil(s.perPosition.length / 12)) + 1) + ': ' + v.toFixed(1)).join('; ') + '.</p>';
        h += '<p class="cl-note">' + s.notes.map(esc).join(' ') + (s.truncated ? ' Only the first reads were read: the file is larger than the limit.' : '') + '</p>';
        h += '<div class="cl-grid"><label>Barcodes, one per line (name,sequence)<textarea class="wb-search" rows="4" data-fq="barcodes" aria-label="Barcodes, one per line, name and sequence">' + esc(q.barcodes) + '</textarea></label><label>Found at the<select class="wb-select" data-fq="where"><option value="start"' + (q.where === 'start' ? ' selected' : '') + '>start of the read</option><option value="end"' + (q.where === 'end' ? ' selected' : '') + '>end of the read</option></select></label><label>Mismatches allowed<input class="wb-search" type="number" min="0" max="3" data-fq="mm" value="' + q.mm + '"></label></div><div class="cl-actions"><button type="button" data-fq="count"' + (q.barcodes.trim() ? '' : ' disabled') + '>Count reads for each barcode</button></div>';
        const r = q.report;
        if (r) h += '<table class="wb-table"><thead><tr><th>Barcode</th><th>Sequence</th><th>Reads</th><th>Share</th><th>Mean length</th><th>Mean quality</th></tr></thead><tbody>' + r.rows.map(x => '<tr><td>' + esc(x.name) + '</td><td>' + esc(x.seq) + '</td><td>' + fmt(x.reads) + '</td><td>' + pct(x.share) + '</td><td>' + (x.meanLength === null ? '–' : x.meanLength.toFixed(1)) + '</td><td>' + (x.meanQuality === null ? '–' : x.meanQuality.toFixed(1)) + '</td></tr>').join('') + '<tr><td>ambiguous</td><td></td><td>' + fmt(r.ambiguous) + '</td><td>' + pct(r.total ? r.ambiguous / r.total : 0) + '</td><td></td><td></td></tr><tr><td>unassigned</td><td></td><td>' + fmt(r.unassigned) + '</td><td>' + pct(r.total ? r.unassigned / r.total : 0) + '</td><td></td><td></td></tr></tbody></table><p class="cl-note">' + r.warnings.concat(r.notes).map(esc).join(' ') + '</p><div class="cl-actions"><button type="button" data-fq="csv">Copy the barcode table as CSV</button></div>';
      }
      return h;
    }
    el.addEventListener('input', e => { const k = e.target.dataset && e.target.dataset.fq; if (k === 'barcodes') { state.fq.barcodes = e.target.value; const b = el.querySelector('[data-fq=count]'); if (b) b.disabled = !e.target.value.trim(); } });
    el.addEventListener('change', e => {
      const t = e.target, k = t.dataset && t.dataset.fq; if (!k) return;
      if (k === 'where') state.fq.where = t.value;
      else if (k === 'mm') state.fq.mm = Math.max(0, Math.min(3, Math.floor(CloneBio.numfmt.fromInput(t) || 0)));
      else if (k === 'file') {
        const file = t.files && t.files[0]; if (!file) return;
        const q = state.fq; q.error = ''; q.summary = null; q.report = null; q.name = file.name; q.busy = true; draw();
        file.text().then(text => { q.text = text; return ask({ type: 'summary', text }); }).then(res => { q.summary = res; q.busy = false; draw(); })
          .catch(err => { q.busy = false; q.error = file.name + ': ' + err.message + (err.line ? ' (line ' + err.line + ')' : ''); draw(); });
      }
    });
    el.addEventListener('click', e => {
      const b = e.target.closest('[data-fq]'); if (!b || b.tagName !== 'BUTTON') return;
      const q = state.fq, k = b.dataset.fq;
      if (k === 'open') el.querySelector('[data-fq=file]').click();
      else if (k === 'count') {
        let list; try { list = CB.fastqreport.parseBarcodes(q.barcodes); } catch (err) { q.error = err.message; q.report = null; draw(); return; }
        q.error = ''; q.busy = true; draw();
        ask({ type: 'barcodes', text: q.text, barcodes: list, options: { maxMismatch: q.mm, where: q.where } }).then(r => { q.report = r; q.busy = false; draw(); }).catch(err => { q.busy = false; q.report = null; q.error = err.message; draw(); });
      } else if (k === 'csv' && q.report && options.copyText) options.copyText(CB.fastqreport.barcodeCsv(q.report));
    });
    function inputs() {
      const out = prepared();
      return out;
    }
    el.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.pick) { t.checked ? state.picked.add(t.dataset.pick) : state.picked.delete(t.dataset.pick); state.assembly = state.report = state.plan = null; draw(); return; }
      const f = t.dataset.f; if (!f) return;
      if (f === 'minQ' || f === 'minDepth') state[f] = Math.max(1, CloneBio.numfmt.fromInput(t) || 1);
      else if (f === 'both') state.both = t.checked; else state[f] = t.value;
      state.report = state.plan = null; if (f === 'minQ') state.assembly = null; draw();
    });
    el.addEventListener('click', async e => {
      const b = e.target.closest('[data-act]'); if (!b) return;
      state.note = '';
      const a = b.dataset.act;
      if (a === 'all') { for (const r of reads()) state.picked.add(r.key); draw(); }
      else if (a === 'add') {
        const files = (await options.importFiles()) || [];
        for (const f of files) { try { const tr = CB.abif.parse(f.bytes); state.added.push({ key: 'f' + state.added.length + f.name, name: tr.name || f.name, trace: tr }); state.picked.add(state.added[state.added.length - 1].key); } catch (err) { state.note = f.name + ': ' + err.message; } }
        draw();
      } else if (a === 'assemble') { state.assembly = C.assemble(inputs()); draw(); }
      else if (a === 'verify') {
        const ref = refList().find(s => String(s.tabId) === String(state.ref));
        if (!ref) { state.note = 'Choose the expected sequence first.'; draw(); return; }
        try { state.report = C.verify(ref.doc.seq, inputs(), { circular: !!ref.doc.circular, minQ: state.minQ, minDepth: state.minDepth, bothStrands: state.both, required: regions(ref.doc.seq.length) }); state.plan = null; state.refSeq = ref.doc.seq; }
        catch (err) { state.note = err.message; }
        draw();
      } else if (a === 'plan' && state.report) { state.plan = C.planGaps(state.refSeq, state.report); draw(); }
      else if (a === 'copy-report' && state.report && options.copyText) options.copyText(C.reportText(state.report));
      else if (a === 'open-contig' && state.assembly) { const c = state.assembly.contigs[Number(b.dataset.i)]; options.openDoc({ name: 'Sanger consensus ' + (Number(b.dataset.i) + 1), molecule: 'DNA', seq: c.consensus, circular: false, features: [] }); }
    });
    draw();
    return { refresh() { draw(); }, destroy() { if (worker) worker.terminate(); host.textContent = ''; } };
  }

  V.createSangerTab = createSangerTab;
})(self);
