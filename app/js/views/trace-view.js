// The trace viewer: the four fluorescence traces of a Sanger read with the base calls above their peaks and a quality
// bar for each base. Scroll sideways, zoom, turn channels off, view the reverse complement, and trim the weak ends.
//
//   const v = CloneBio.views.createTraceView(host, { trace, name, openDoc(doc), compare(), getReferences() -> [{ label, seq }], trimState: { window } });
// The window of bases to trust is automatic until a start and end are typed; it is kept in `trimState.window` so other tabs (the Sanger reads tab) use it.
// Dye blobs can be hidden and mixed peaks marked with their ambiguity codes.
// With a reference chosen, the called bases are aligned to it and every difference is marked on the read and listed with its quality.
//   v.refresh();  v.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const dna = CB.dna, abif = CB.abif, QC = CB.traceqc;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const COLORS = { A: '#2d9d57', C: '#2f6fd6', G: 'var(--ink)', T: '#d9463f' };   // G is drawn in the text colour so it shows in both themes
  const HEIGHT = 300, QBAR = 28, TOP = 46;

  function createTraceView(host, options) {
    const baseTrace = options.trace;
    let editor = null;
    try { editor = QC.createEditor(baseTrace); } catch (_) { editor = null; }              // a trace without usable calls cannot be edited
    let base = baseTrace;
    const syncBase = () => { if (!editor) return; const c = editor.current(); base = Object.assign({}, baseTrace, { bases: c.bases, quality: c.quality, peaks: c.peaks, edited: c.edited }); };
    const state = { scale: 1.6, channels: { A: true, C: true, G: true, T: true }, reverse: false, minQ: 20, selected: -1, showQ: true, w: 800, ref: -1, refs: [], diffs: [], status: [], refNote: '', win: (options.trimState && options.trimState.window) || null, mask: true, mixedOn: false, blobs: [], mixed: null, edit: false };
    host.textContent = '';
    const el = document.createElement('div');
    el.className = 'tv';
    host.appendChild(el);
    el.innerHTML = '<div class="tv-head"></div><div class="tv-bar"></div><div class="tv-scroll" tabindex="0" aria-label="Sequencing trace"><div class="tv-spacer"><canvas class="tv-canvas"></canvas></div></div><div class="tv-info" aria-live="polite"></div><div class="tv-diffs"></div><div class="tv-mixed"></div><div class="tv-edits"></div>';
    const head = el.querySelector('.tv-head'), bar = el.querySelector('.tv-bar'), scroller = el.querySelector('.tv-scroll'), spacer = el.querySelector('.tv-spacer'), canvas = el.querySelector('canvas'), info = el.querySelector('.tv-info'), diffsEl = el.querySelector('.tv-diffs'), mixedEl = el.querySelector('.tv-mixed'), editsEl = el.querySelector('.tv-edits');
    const ctx = canvas.getContext('2d');

    // the read as shown: turned round when "reverse complement" is on
    function shown() {
      if (!state.reverse) return base;
      const n = base.length, comp = { A: 'T', C: 'G', G: 'C', T: 'A' };
      const flip = a => Array.from(a).reverse();
      return {
        length: n, bases: dna.reverseComplement(base.bases), quality: base.quality.slice().reverse(), edited: (base.edited || []).slice().reverse(), peaks: base.peaks.map(p => n - 1 - p).reverse(),
        traces: { A: flip(base.traces.T), C: flip(base.traces.G), G: flip(base.traces.C), T: flip(base.traces.A) }
      };
    }
    let cur = shown();
    // The window of bases to trust. Automatic (from quality) until the person types their own; kept in the original read's direction so turning the read round keeps it.
    function region() {
      const n = cur.bases.length;
      const o = { minQ: state.minQ, maskBlobs: false };
      if (state.win) { o.from = state.reverse ? n - state.win.to : state.win.from; o.to = state.reverse ? n - state.win.from : state.win.to; }
      const t = QC.trim(cur, o);
      return { from: t.from, to: t.to, manual: t.manual, auto: t.auto };
    }
    function setWindow(fromShown, toShown) {
      const n = cur.bases.length, a = Math.max(0, Math.min(n, fromShown)), b = Math.max(a, Math.min(n, toShown));
      state.win = state.reverse ? { from: n - b, to: n - a } : { from: a, to: b };
      if (options.trimState) options.trimState.window = state.win;
    }
    const inBlob = k => state.mask && state.blobs.some(b => k >= b.from && k < b.to);

    function drawHeader() {
      const r = region(), n = cur.bases.length;
      head.innerHTML = '<b>' + esc(options.name || base.name || 'Trace') + '</b> · ' + CloneBio.numfmt.format(n) + ' bases · ' + CloneBio.numfmt.format(base.length) + ' scan points' +
        (base.instrument ? ' · ' + esc(base.instrument) : '') + ' · ' + (r.manual ? 'your window' : 'reliable part') + ': bases ' + (r.to > r.from ? (r.from + 1) + '–' + r.to + ' (' + (r.to - r.from) + ')' : 'none at Q' + state.minQ) + (state.mask && state.blobs.length ? ' · ' + state.blobs.length + ' dye blob' + (state.blobs.length === 1 ? '' : 's') + ' hidden' : '') + (state.mixed ? ' · ' + state.mixed.calls.length + ' mixed position' + (state.mixed.calls.length === 1 ? '' : 's') : '');
    }
    function drawBar() {
      bar.innerHTML = ['A', 'C', 'G', 'T'].map(c => '<label class="wb-check tv-ch" style="color:' + COLORS[c] + '"><input type="checkbox" data-ch="' + c + '"' + (state.channels[c] ? ' checked' : '') + '> ' + c + '</label>').join('') +
        '<label class="tv-zoom">Zoom <input type="range" min="0.4" max="6" step="0.1" value="' + state.scale + '" data-zoom aria-label="Zoom"></label>' +
        (options.getReferences && options.getReferences().length ? '<label class="tv-zoom">Compare with <select class="wb-select" data-ref><option value="-1">nothing</option>' + options.getReferences().map((r, i) => '<option value="' + i + '"' + (i === state.ref ? ' selected' : '') + '>' + esc(r.label) + '</option>').join('') + '</select></label>' : '') +
        '<label class="wb-check"><input type="checkbox" data-rev' + (state.reverse ? ' checked' : '') + '> Reverse complement</label>' +
        '<label class="wb-check"><input type="checkbox" data-q' + (state.showQ ? ' checked' : '') + '> Quality</label>' +
        '<label class="tv-zoom">Reliable at Q <input class="wb-search tv-q" type="number" min="1" max="60" data-minq value="' + state.minQ + '"></label>' +
        '<label class="tv-zoom">Window from <input class="wb-search tv-q" type="number" min="1" data-winfrom value="' + (region().from + 1) + '" aria-label="First base of the window"></label>' +
        '<label class="tv-zoom">to <input class="wb-search tv-q" type="number" min="1" data-winto value="' + region().to + '" aria-label="Last base of the window"></label>' +
        '<button type="button" data-act="win-auto"' + (state.win ? '' : ' disabled') + '>Automatic window</button>' +
        (editor ? '<label class="wb-check" title="Change a base call. Every change is recorded in a log below and can be undone. Turn off Reverse complement to edit."><input type="checkbox" data-edit' + (state.edit ? ' checked' : '') + (state.reverse ? ' disabled' : '') + '> Edit bases</label>' + (state.edit && !state.reverse ? '<label class="tv-zoom">Why <input class="wb-search" data-edit-reason placeholder="optional" aria-label="Reason for the change"></label><label class="tv-zoom">Insert <select class="wb-select" data-ins-base aria-label="Base to insert"><option>A</option><option>C</option><option>G</option><option>T</option><option>N</option></select></label><button type="button" data-act="ins">Insert before selected</button><button type="button" data-act="del">Remove selected</button>' : '') : '') +
        '<label class="wb-check"><input type="checkbox" data-mask' + (state.mask ? ' checked' : '') + '> Hide dye blobs</label>' +
        '<label class="wb-check"><input type="checkbox" data-mixed' + (state.mixedOn ? ' checked' : '') + '> Mark mixed peaks</label>' +
        '<button type="button" data-act="open-all">Open all bases as a sequence</button><button type="button" data-act="open-good">Open reliable part</button>' + (options.compare ? '<button type="button" data-act="compare">Compare with a sequence…</button>' : '');
    }

    // ── comparing the called bases with a reference ──
    // The read is aligned to the reference (overlap alignment: the read may overhang it); each difference inside the aligned part is marked.
    function compare() {
      state.diffs = []; state.status = []; state.refNote = '';
      state.refs = options.getReferences ? options.getReferences() : [];
      const chosen = state.refs[state.ref];
      if (!chosen) return;
      const A = CB.align, ref = chosen.seq.toUpperCase(), read = cur.bases.toUpperCase();
      try {
        const fwd = A.pairwise(ref, read, { mode: 'overlap' }), rev = A.pairwise(ref, dna.reverseComplement(read), { mode: 'overlap' });
        if (rev.score > fwd.score) { state.refNote = 'This read matches the reference on the other strand. Tick "Reverse complement" to compare it.'; return; }
        if (fwd.score <= 0 || fwd.matches < 20) { state.refNote = 'This read does not match the reference.'; return; }
        // the part of the alignment where read and reference both have letters; the read may overhang the reference at either end
        let first = -1, last = -1;
        for (let i = 0; i < fwd.a.length; i++) if (fwd.a[i] !== '-' && fwd.b[i] !== '-') { if (first < 0) first = i; last = i; }
        let ri = 0, ki = 0, c0 = -1, c1 = -1;
        for (let i = 0; i < fwd.a.length; i++) {
          const x = fwd.a[i], y = fwd.b[i], inside = i > first && i < last;
          if (x !== '-' && y !== '-') {
            if (c0 < 0) c0 = ri; c1 = ri + 1;
            if (x !== y && y !== 'N') { state.status[ki] = 'mm'; state.diffs.push({ k: ki, type: 'mismatch', refPos: ri, ref: x, base: y }); }
            ri++; ki++;
          } else if (x === '-') {
            if (inside) { state.status[ki] = 'ins'; state.diffs.push({ k: ki, type: 'insertion', refPos: ri, ref: '', base: y }); }
            ki++;
          } else {
            if (inside) { state.status[ki] = state.status[ki] || 'del'; state.diffs.push({ k: ki, type: 'deletion', refPos: ri, ref: x, base: '' }); }
            ri++;
          }
        }
        state.refNote = state.diffs.length ? '' : 'No differences from the reference over the part of it this read covers.';
        state.cover = [c0 + 1, c1];
      } catch (e) { state.refNote = e.message; }
    }
    function drawDiffs() {
      if (state.ref < 0 || !state.refs[state.ref]) { diffsEl.textContent = ''; return; }
      let h = state.refNote ? '<p class="fd-note">' + esc(state.refNote) + '</p>' : '';
      if (state.diffs.length) {
        h += '<p class="fd-note">' + state.diffs.length + ' difference' + (state.diffs.length === 1 ? '' : 's') + ' from ' + esc(state.refs[state.ref].label) + (state.cover ? ' over its bases ' + CloneBio.numfmt.format(state.cover[0]) + '–' + CloneBio.numfmt.format(state.cover[1]) : '') + '. A difference at low quality is more likely a miscall than a real change.</p>' +
          '<table class="wb-table"><thead><tr><th>Read base</th><th>Reference</th><th>Difference</th><th>Quality</th></tr></thead><tbody>' + state.diffs.map(d => {
            const q = cur.quality[d.k] || 0;
            return '<tr class="tv-diff' + (q < state.minQ ? ' fd-have' : '') + '" data-k="' + d.k + '" tabindex="0"><td>' + (d.k + 1) + '</td><td>' + CloneBio.numfmt.format((d.refPos + 1)) + '</td><td>' +
              (d.type === 'mismatch' ? esc(d.ref) + ' → ' + esc(d.base) : d.type === 'insertion' ? 'extra ' + esc(d.base) : 'missing ' + esc(d.ref)) + '</td><td>' + q + (q < state.minQ ? ' (low)' : '') + '</td></tr>';
          }).join('') + '</tbody></table>';
      }
      diffsEl.innerHTML = h;
    }

    // ── drawing ──
    function size() {
      const w = Math.max(300, scroller.clientWidth), dpr = window.devicePixelRatio || 1;
      state.w = w;
      canvas.style.width = w + 'px'; canvas.style.height = HEIGHT + 'px';
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(HEIGHT * dpr);
      spacer.style.width = Math.ceil(cur.length * state.scale + 40) + 'px';
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
    const colorOf = c => (c === 'G' ? css('--ink') : COLORS[c]);
    const css = name => getComputedStyle(el).getPropertyValue(name).trim() || '#888';

    function paint() {
      const left = scroller.scrollLeft, w = state.w, s = state.scale, x0 = left / s, x1 = (left + w) / s;
      ctx.clearRect(0, 0, w, HEIGHT);
      const r = region(), muted = css('--muted'), ink = css('--ink');
      // shade the unreliable ends
      ctx.fillStyle = 'rgba(127,136,150,.14)';
      const xr0 = (cur.peaks[r.from] || 0) * s - left, xr1 = (cur.peaks[Math.max(r.from, r.to - 1)] || 0) * s - left;
      if (r.to > r.from) { if (xr0 > 0) ctx.fillRect(0, 0, Math.min(w, xr0), HEIGHT); if (xr1 < w) ctx.fillRect(Math.max(0, xr1), 0, w - Math.max(0, xr1), HEIGHT); }
      else ctx.fillRect(0, 0, w, HEIGHT);
      // dye blobs (hidden from every count) are hatched
      if (state.mask) for (const b of state.blobs) {
        const xa = (cur.peaks[b.from] || 0) * s - left - 6, xb = (cur.peaks[Math.max(b.from, b.to - 1)] || 0) * s - left + 6;
        if (xb < 0 || xa > w) continue;
        ctx.fillStyle = 'rgba(154,95,192,.16)'; ctx.fillRect(xa, 0, xb - xa, HEIGHT);
        ctx.fillStyle = muted; ctx.font = '10px system-ui, sans-serif'; ctx.textAlign = 'left'; ctx.fillText('dye blob', Math.max(2, xa + 2), 12); ctx.textAlign = 'center';
      }
      // traces: scaled so the tallest peak in view fills the height
      const base0 = HEIGHT - 8, plotH = HEIGHT - TOP - QBAR - 20;
      let top = 1;
      const i0 = Math.max(0, Math.floor(x0) - 1), i1 = Math.min(cur.length - 1, Math.ceil(x1) + 1);
      for (const c of 'ACGT') if (state.channels[c]) { const d = cur.traces[c]; for (let i = i0; i <= i1; i++) if (d[i] > top) top = d[i]; }
      for (const c of 'ACGT') {
        if (!state.channels[c]) continue;
        const d = cur.traces[c];
        ctx.beginPath(); ctx.strokeStyle = colorOf(c); ctx.lineWidth = 1.4;
        for (let i = i0; i <= i1; i++) { const x = i * s - left, y = base0 - (Math.max(0, d[i]) / top) * plotH; if (i === i0) ctx.moveTo(x, y); else ctx.lineTo(x, y); }
        ctx.stroke();
      }
      // base letters, quality bars and numbers
      ctx.textAlign = 'center'; ctx.font = '600 13px ui-monospace, Menlo, Consolas, monospace';
      const mixedAt = new Map(state.mixed ? state.mixed.calls.map(c => [c.index, c.code]) : []);
      for (let k = 0; k < cur.bases.length; k++) {
        const p = cur.peaks[k]; if (p < x0 - 8 || p > x1 + 8) continue;
        const x = p * s - left, b = cur.bases[k];
        if (state.showQ) {
          const q = cur.quality[k] || 0, h = Math.max(1, (Math.min(q, 60) / 60) * QBAR);
          ctx.fillStyle = q >= 30 ? 'rgba(80,170,120,.75)' : q >= state.minQ ? 'rgba(220,180,70,.75)' : 'rgba(220,100,100,.7)';
          ctx.fillRect(x - Math.max(1, s * 2.5), TOP - 6 - h, Math.max(2, s * 5), h);
        }
        if (cur.edited && cur.edited[k]) { ctx.fillStyle = 'rgba(47,111,214,.28)'; ctx.fillRect(x - 8, TOP - 6, 16, 18); ctx.fillStyle = css('--accent'); ctx.fillRect(x - 8, TOP + 12, 16, 2); }
        const st = state.status[k];
        if (st === 'mm' || st === 'ins') { ctx.fillStyle = st === 'mm' ? 'rgba(224,90,90,.30)' : 'rgba(154,95,192,.30)'; ctx.fillRect(x - 8, TOP - 6, 16, 18); }
        if (st === 'del') { ctx.fillStyle = 'rgba(138,138,138,.45)'; ctx.fillRect(x - 9, TOP - 6, 2, 18); }
        ctx.fillStyle = colorOf(b) || ink;
        ctx.fillText(inBlob(k) ? 'N' : b, x, TOP + 8);
        if (state.mixed && mixedAt.has(k)) { ctx.fillStyle = css('--accent'); ctx.fillText(mixedAt.get(k), x, TOP + 38); ctx.fillRect(x - 5, TOP + 12, 10, 2); ctx.fillStyle = colorOf(b) || ink; }
        if (k === state.selected) { ctx.strokeStyle = css('--accent'); ctx.lineWidth = 2; ctx.strokeRect(x - 7, TOP - 6, 14, 18); }
        if ((k + 1) % 10 === 0) { ctx.fillStyle = muted; ctx.font = '10px system-ui, sans-serif'; ctx.fillText(String(k + 1), x, TOP + 24); ctx.font = '600 13px ui-monospace, Menlo, Consolas, monospace'; }
      }
    }

    function analyse() { state.blobs = state.mask ? QC.findBlobs(cur) : []; state.mixed = state.mixedOn ? QC.mixedPeaks(cur) : null; }
    function drawMixed() {
      if (!state.mixed) { mixedEl.textContent = ''; return; }
      const m = state.mixed, r = region(), inWin = m.calls.filter(c => c.index >= r.from && c.index < r.to);
      let h = '<p class="fd-note">' + inWin.length + ' mixed position' + (inWin.length === 1 ? '' : 's') + ' inside the window (a second peak at least ' + Math.round(m.thresholds.ratio * 100) + '% as tall as the main one). Each is written as its ambiguity code when you open the bases as a sequence. A run of them usually means two templates or an insertion or deletion in one copy, not separate changes.' +
        (m.regions.length ? ' Stretches: ' + m.regions.map(x => (x.from + 1) + '–' + x.to).join(', ') + '.' : '') + '</p>';
      if (inWin.length) h += '<table class="wb-table"><thead><tr><th>Base</th><th>Called</th><th>Code</th><th>Peaks</th><th>Second peak</th><th>Quality</th></tr></thead><tbody>' + inWin.slice(0, 300).map(c => '<tr class="tv-diff" data-k="' + c.index + '" tabindex="0"><td>' + (c.index + 1) + '</td><td>' + c.called + '</td><td>' + c.code + '</td><td>' + c.set.join('/') + '</td><td>' + Math.round(c.ratio * 100) + '% of the main</td><td>' + c.quality + '</td></tr>').join('') + '</tbody></table>';
      mixedEl.innerHTML = h;
    }
    // ── editing the base calls: every change goes to a log that can be read, copied and undone ──
    const reasonText = () => { const r = bar.querySelector('[data-edit-reason]'); return r ? r.value.trim() : ''; };
    function shiftWindow(index, delta) {
      if (!state.win) return;
      const w = { from: state.win.from, to: state.win.to };
      if (index < w.from) { w.from += delta; w.to += delta; } else if (index < w.to) w.to += delta;
      state.win = w; if (options.trimState) options.trimState.window = w;
    }
    function applyEdit(kind, arg) {
      if (!editor || state.reverse || !state.edit) return;
      const k = state.selected, now = new Date().toISOString();
      try {
        if (kind === 'set') { if (k < 0) { info.textContent = 'Click a base first, then type A, C, G, T or N.'; return; } editor.set(k, arg, reasonText(), now); }
        else if (kind === 'remove') { if (k < 0) { info.textContent = 'Click the base to remove first.'; return; } editor.remove(k, reasonText(), now); shiftWindow(k, -1); }
        else if (kind === 'insert') { if (k < 0) { info.textContent = 'Click the base to insert before first.'; return; } editor.insert(k, arg, reasonText(), now); shiftWindow(k, 1); }
        else if (kind === 'undo') { const before = editor.current().bases.length; editor.undo(now); const d = editor.current().bases.length - before; if (d) shiftWindow(Math.max(0, k), d); }
      } catch (e) { info.textContent = e.message; return; }
      syncBase(); redraw(); select(Math.min(Math.max(state.selected, -1), cur.bases.length - 1));
    }
    function drawEdits() {
      if (!editor) { editsEl.textContent = ''; return; }
      const log = editor.log(), changes = log.filter(e => e.op !== 'undo').length, undone = log.length - changes;
      if (!state.edit && !log.length) { editsEl.textContent = ''; return; }
      let h = '<p class="fd-note">' + (log.length ? changes + ' change' + (changes === 1 ? '' : 's') + ' to the base calls (' + undone + ' undone). An edited base has quality 0 and is marked blue; the traces themselves are the instrument\'s and are not changed. The Sanger reads tab still uses the read as called by the instrument.' : 'No changes yet. Click a base, then type A, C, G, T or N to change it; Delete removes it.') + '</p>';
      if (log.length) h += '<table class="wb-table"><thead><tr><th>#</th><th>Change</th><th>Why</th><th>When</th></tr></thead><tbody>' + log.map(e => '<tr><td>' + e.n + '</td><td>' + (e.op === 'set' ? 'base ' + e.index + ': ' + esc(e.was) + ' → ' + esc(e.now) : e.op === 'remove' ? 'removed base ' + e.index + ' (' + esc(e.was) + ')' : e.op === 'insert' ? 'inserted ' + esc(e.now) + ' before base ' + e.index : 'undid change ' + e.undoes) + '</td><td>' + esc(e.op === 'undo' ? '' : e.reason || '') + '</td><td>' + esc(String(e.at || '').replace('T', ' ').replace(/\.\d+Z$/, 'Z')) + '</td></tr>').join('') + '</tbody></table><div class="cl-actions"><button type="button" data-edit-undo' + (editor.canUndo ? '' : ' disabled') + '>Undo the last change</button><button type="button" data-edit-copy>Copy the change log</button></div>';
      editsEl.innerHTML = h;
    }
    editsEl.addEventListener('click', e => {
      const b = e.target.closest('button'); if (!b) return;
      if (b.hasAttribute('data-edit-undo')) applyEdit('undo');
      else if (b.hasAttribute('data-edit-copy')) { try { navigator.clipboard.writeText(editor.logText()); info.textContent = 'The change log is copied.'; } catch (_) { info.textContent = 'Could not copy the change log.'; } }
    });
    function redraw() { cur = shown(); analyse(); compare(); drawDiffs(); drawMixed(); drawHeader(); drawEdits(); size(); paint(); }
    function select(k) {
      state.selected = k;
      if (k >= 0) {
        const q = cur.quality[k];
        info.textContent = 'Base ' + (k + 1) + ': ' + cur.bases[k] + ' · quality ' + q + ' (' + (q >= 30 ? 'high' : q >= state.minQ ? 'fair' : 'low') + ') · scan point ' + cur.peaks[k];
      } else info.textContent = 'Click a base to see its quality. Left and right arrow keys move along the read.';
      paint();
    }

    // ── events ──
    mixedEl.addEventListener('click', e => { const tr = e.target.closest('.tv-diff'); if (!tr) return; const k = Number(tr.dataset.k); select(k); scroller.scrollLeft = Math.max(0, cur.peaks[k] * state.scale - state.w / 2); });
    diffsEl.addEventListener('click', e => {
      const tr = e.target.closest('.tv-diff'); if (!tr) return;
      const k = Number(tr.dataset.k); select(k);
      const x = cur.peaks[k] * state.scale; scroller.scrollLeft = Math.max(0, x - state.w / 2);
    });
    scroller.addEventListener('scroll', () => paint());
    scroller.addEventListener('click', e => {
      const rect = canvas.getBoundingClientRect(), x = e.clientX - rect.left + scroller.scrollLeft;
      let best = -1, bd = 1e9;
      for (let k = 0; k < cur.peaks.length; k++) { const d = Math.abs(cur.peaks[k] * state.scale - x); if (d < bd) { bd = d; best = k; } }
      if (best >= 0 && bd < 20) select(best);
    });
    scroller.addEventListener('keydown', e => {
      if (state.edit && editor && !state.reverse && !e.metaKey && !e.ctrlKey && !e.altKey) {
        if (/^[acgtnACGTN]$/.test(e.key)) { e.preventDefault(); applyEdit('set', e.key.toUpperCase()); return; }
        if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); applyEdit('remove'); return; }
      }
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      e.preventDefault();
      const k = Math.max(0, Math.min(cur.bases.length - 1, (state.selected < 0 ? 0 : state.selected) + (e.key === 'ArrowRight' ? 1 : -1)));
      select(k);
      const x = cur.peaks[k] * state.scale;
      if (x < scroller.scrollLeft + 30 || x > scroller.scrollLeft + state.w - 30) scroller.scrollLeft = x - state.w / 2;
    });
    bar.addEventListener('input', e => {
      const t = e.target;
      if (t.hasAttribute('data-zoom')) { const mid = (scroller.scrollLeft + state.w / 2) / state.scale; state.scale = CloneBio.numfmt.fromInput(t); size(); scroller.scrollLeft = mid * state.scale - state.w / 2; paint(); }
      else if (t.hasAttribute('data-minq')) { state.minQ = Math.max(1, Math.min(60, CloneBio.numfmt.fromInput(t) || 20)); drawHeader(); drawMixed(); paint(); }
    });
    bar.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.ch) { state.channels[t.dataset.ch] = t.checked; paint(); }
      else if (t.hasAttribute('data-rev')) { state.reverse = t.checked; state.selected = -1; drawBar(); redraw(); scroller.scrollLeft = 0; select(-1); }
      else if (t.hasAttribute('data-q')) { state.showQ = t.checked; paint(); }
      else if (t.hasAttribute('data-ref')) { state.ref = CloneBio.numfmt.fromInput(t); redraw(); }
      else if (t.hasAttribute('data-winfrom') || t.hasAttribute('data-winto')) {
        const r = region(), f = bar.querySelector('[data-winfrom]'), e2 = bar.querySelector('[data-winto]');
        const a = CloneBio.numfmt.fromInput(f), b = CloneBio.numfmt.fromInput(e2);
        setWindow(Number.isFinite(a) ? a - 1 : r.from, Number.isFinite(b) ? b : r.to);
        drawBar(); drawHeader(); drawMixed(); paint();
      }
      else if (t.hasAttribute('data-edit')) { state.edit = t.checked; drawBar(); drawEdits(); if (state.edit) scroller.focus(); }
      else if (t.hasAttribute('data-mask')) { state.mask = t.checked; redraw(); }
      else if (t.hasAttribute('data-mixed')) { state.mixedOn = t.checked; redraw(); }
    });
    bar.addEventListener('click', e => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      const name = options.name || base.name || 'Trace';
      if (b.dataset.act === 'compare') options.compare();
      else if (b.dataset.act === 'ins') applyEdit('insert', (bar.querySelector('[data-ins-base]') || { value: 'N' }).value);
      else if (b.dataset.act === 'del') applyEdit('remove');
      else if (b.dataset.act === 'win-auto') { state.win = null; if (options.trimState) options.trimState.window = null; drawBar(); drawHeader(); drawMixed(); paint(); }
      else {
        const r = b.dataset.act === 'open-good' ? region() : { from: 0, to: cur.bases.length };
        if (!(r.to > r.from)) { info.textContent = 'No reliable part at Q' + state.minQ + '. Lower the quality level or open all the bases.'; return; }
        options.openDoc({ name: name + (b.dataset.act === 'open-good' ? ' (reliable part)' : ' (called bases)') + (state.reverse ? ' rc' : ''), molecule: 'DNA', seq: (() => {
          // blob bases become N; with mixed peaks marked, each mixed position is written as its ambiguity code
          const codes = new Map(state.mixed ? state.mixed.calls.map(c => [c.index, c.code]) : []);
          let sq = '';
          for (let k = r.from; k < r.to; k++) sq += inBlob(k) ? 'N' : codes.get(k) || cur.bases[k];
          return sq.replace(/[^ACGTRYSWKMBDHVN]/g, 'N');
        })(), circular: false, features: [] });
      }
    });
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(() => { size(); paint(); }) : null;
    if (ro) ro.observe(scroller);
    drawBar(); redraw(); select(-1);

    return { refresh() { size(); paint(); }, destroy() { if (ro) ro.disconnect(); host.textContent = ''; } };
  }

  V.createTraceView = createTraceView;
})(self);
