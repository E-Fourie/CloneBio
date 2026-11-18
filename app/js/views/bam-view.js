// The BAM view: reads from a BAM file shown against the sequence in the tab it was opened from. Coverage on top, then variant calls,
// the reference bases (when zoomed in), and the reads stacked below with their differences coloured.
//
//   const v = CloneBio.views.createBamView(host, { getDoc() -> doc, bam: { path, name, references }, analyze(query) -> { result | error }, saveFile(name, bytes, ext) });
//   v.destroy();
//
// The reading is done in the desktop app's main process (see electron/bam.js). Differences are only coloured for bases of at least the
// chosen quality. Duplicate, secondary and supplementary reads are left out. Positions are shown from 1.
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => CloneBio.numfmt.format(n);
  const BASE_COLOR = { A: '#5fb878', C: '#6c9bd8', G: '#e0b050', T: '#e07a73', N: '#999' };
  const RULER = 24, COVER = 72, VARS = 16, REFROW = 18, ROW = 7;

  function createBamView(host, options) {
    // what counts as the consensus differing from the reference: most of the reads at a place agree on the change
    // every read is drawn, up to this many (a plasmid's worth of reads is far fewer); beyond it a fair sample is shown and the heading says so
    const MAX_DRAWN = 150000;
    const CONSENSUS = { freq: 0.5, reads: 3, depth: 5 };
    const state = { px: 0, fit: 1, refIndex: 0, minBq: 20, pinned: null, showAll: false, data: null, rows: [], rowCount: 0, busy: false, error: '', hover: null, w: 800, h: 400 };
    host.textContent = '';
    const el = document.createElement('div');
    el.className = 'bv';
    host.appendChild(el);
    el.innerHTML = '<div class="bv-head"></div><div class="bv-bar"></div><div class="bv-scroll" tabindex="0" aria-label="Reads against the sequence"><div class="bv-spacer"><canvas class="bv-canvas"></canvas></div></div><div class="bv-info"></div><div class="bv-vars"></div>';
    const head = el.querySelector('.bv-head'), bar = el.querySelector('.bv-bar'), scroller = el.querySelector('.bv-scroll'), spacer = el.querySelector('.bv-spacer');
    const canvas = el.querySelector('.bv-canvas'), info = el.querySelector('.bv-info'), varsEl = el.querySelector('.bv-vars');
    const ctx = canvas.getContext('2d');
    const css = (name, fallback) => getComputedStyle(el).getPropertyValue(name).trim() || fallback;
    const refs = options.bam.references;

    // the reference of the BAM that suits the sequence best: same length, else same name, else the first
    function pickRef() {
      const d = options.getDoc();
      let i = refs.findIndex(r => r.length === d.seq.length);
      if (i < 0) i = refs.findIndex(r => r.name === d.name);
      return i < 0 ? 0 : i;
    }

    let loadId = 0;
    async function load() {
      const mine = ++loadId, doc = options.getDoc();
      state.busy = true; state.error = ''; drawHead(); drawBar();
      const r = await options.analyze({ path: options.bam.path, options: { refSeq: doc.seq, refIndex: state.refIndex, minBq: state.minBq, minVarFreq: CONSENSUS.freq, minVarReads: CONSENSUS.reads, minVarDepth: CONSENSUS.depth, maxReads: MAX_DRAWN } });
      if (mine !== loadId) return;            // a newer reading has started; this one is out of date
      state.busy = false; state.regionsMemo = null;
      if (r.error) { state.error = r.error; state.data = null; drawHead(); drawBar(); drawVars(); draw(); return; }
      state.data = r.result;
      layoutRows();
      state.fit = Math.max(0.05, (state.w - 2) / state.data.length);
      state.px = state.fit;
      resizeSpacer();
      drawHead(); drawBar(); drawVars(); draw();
    }

    // Each read goes in the first row where it does not touch the one before it. Reads are taken left to right; a row comes free again once
    // the read in it has ended, and a heap of busy rows and one of free rows keep this quick even with many thousands of reads.
    function layoutRows() {
      const reads = state.data.sample.slice().sort((a, b) => a.pos - b.pos || a.end - b.end);
      const heap = (less) => { const h = []; return {
        size: () => h.length, top: () => h[0],
        push(x) { h.push(x); let i = h.length - 1; while (i > 0) { const p = (i - 1) >> 1; if (!less(h[i], h[p])) break; [h[i], h[p]] = [h[p], h[i]]; i = p; } },
        pop() { const t = h[0], l = h.pop(); if (h.length) { h[0] = l; let i = 0; for (;;) { let m = i; const a = 2 * i + 1, b = a + 1; if (a < h.length && less(h[a], h[m])) m = a; if (b < h.length && less(h[b], h[m])) m = b; if (m === i) break; [h[i], h[m]] = [h[m], h[i]]; i = m; } } return t; } }; };
      const busy = heap((x, y) => x.end < y.end), free = heap((x, y) => x < y);
      let rows = 0;
      for (const r of reads) {
        while (busy.size() && busy.top().end + 2 <= r.pos) free.push(busy.pop().row);
        const k = free.size() ? free.pop() : rows++;
        busy.push({ end: r.end, row: k }); r.row = k;
      }
      const byRow = Array.from({ length: rows }, () => []);
      for (const r of reads) byRow[r.row].push(r);
      state.rows = reads; state.byRow = byRow; state.rowCount = rows;
    }

    function drawHead() {
      const d = state.data, doc = options.getDoc();
      let h = '<b>' + esc(options.bam.name) + '</b> on <b>' + esc(doc.name) + '</b>';
      if (state.busy) h += ' · reading…';
      else if (d) {
        h += ' · ' + fmt(d.used) + ' reads used of ' + fmt(d.reads) + ' on ' + esc(d.name);
        if (d.sample.length < d.used) h += ' (' + fmt(d.sample.length) + ' drawn)';
        const m = Array.from(d.coverage).reduce((a, b) => a + b, 0) / d.length;
        h += ' · mean depth ' + m.toFixed(1) + '×';
        if (d.length !== doc.seq.length) h += '<div class="bl-error">The BAM reference "' + esc(d.name) + '" is ' + fmt(d.length) + ' bp but this sequence is ' + fmt(doc.seq.length) + ' bp, so positions will not line up.</div>';
      }
      if (state.error) h += '<div class="bl-error">' + esc(state.error) + '</div>';
      head.innerHTML = h;
    }

    function drawBar() {
      let h = '';
      if (refs.length > 1) h += '<label>Reference <select class="wb-select" data-f="ref">' + refs.map((r, i) => '<option value="' + i + '"' + (i === state.refIndex ? ' selected' : '') + '>' + esc(r.name) + ' (' + fmt(r.length) + ' bp)</option>').join('') + '</select></label>';
      h += '<span class="bv-hint">Drag across the picture to zoom in · double-click to zoom out</span><span class="bv-zoom"><button type="button" data-z="out" aria-label="Zoom out">−</button><button type="button" data-z="fit">Fit</button><button type="button" data-z="in" aria-label="Zoom in">+</button></span>' +
        '<button type="button" data-act="png">Save picture</button>';
      bar.innerHTML = h;
    }

    // The consensus differences, as regions: neighbouring deleted bases are one deletion, and so on.
    function regions() {
      if (state.regionsMemo) return state.regionsMemo;
      const out = [];
      for (const v of state.data.variants) {
        const last = out[out.length - 1];
        if (v.type === 'deletion' && last && last.type === 'deletion' && v.pos === last.to) { last.to = v.pos + 1; last.count = Math.min(last.count, v.count); last.depth = Math.max(last.depth, v.depth); last.frequency = Math.min(last.frequency, v.frequency); }
        else out.push({ type: v.type, from: v.pos, to: v.pos + 1, ref: v.ref, alt: v.alt, count: v.count, depth: v.depth, frequency: v.frequency });
      }
      state.regionsMemo = out;
      return out;
    }
    const regionText = r => r.type === 'SNV' ? 'Substitution ' + r.ref + ' → ' + r.alt
      : r.type === 'deletion' ? 'Deletion of ' + fmt(r.to - r.from) + ' bp'
      : 'Insertion between ' + fmt(r.from) + ' and ' + fmt(r.from + 1);
    const regionPlace = r => r.type === 'insertion' ? fmt(r.from) + '–' + fmt(r.from + 1) : r.to - r.from > 1 ? fmt(r.from + 1) + '–' + fmt(r.to) : fmt(r.from + 1);

    function drawVars() {
      const d = state.data;
      if (!d) { varsEl.textContent = ''; return; }
      const list = regions();
      if (!list.length) { varsEl.innerHTML = '<p class="fd-note">The reads agree with the reference: no substitution, deletion or insertion is in most of the reads.</p>'; return; }
      const rows = state.showAll ? list : list.slice(0, 300);
      varsEl.innerHTML = '<table class="wb-table"><thead><tr><th>Position</th><th>Where the consensus differs</th><th>Reads</th><th>Share</th></tr></thead><tbody>' + rows.map(r =>
        '<tr class="bv-var" data-pos="' + r.from + '" tabindex="0"><td>' + regionPlace(r) + '</td><td>' + esc(regionText(r)) + '</td><td>' + fmt(r.count) + ' of ' + fmt(r.depth) + '</td><td>' + (r.frequency * 100).toFixed(0) + '%</td></tr>').join('') + '</tbody></table>' +
        '<p class="fd-note">' + fmt(list.length) + ' difference' + (list.length === 1 ? '' : 's') + ' between the consensus of the reads and the reference. Click one, or click in the picture, to see what it is.' + (list.length > rows.length ? ' Showing ' + rows.length + '. <button type="button" data-act="allvars">Show all</button>' : '') + '</p>';
    }

    function resizeSpacer() {
      const d = state.data;
      spacer.style.width = Math.max(state.w, Math.ceil((d ? d.length : 1) * state.px) + 2) + 'px';
      spacer.style.height = Math.max(state.h, REFROW + RULER + COVER + VARS + 8 + (state.rowCount || 0) * ROW + 12) + 'px';
    }

    function fitCanvas() {
      state.w = Math.max(300, scroller.clientWidth); state.h = Math.max(200, scroller.clientHeight);
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(state.w * dpr); canvas.height = Math.round(state.h * dpr);
      canvas.style.width = state.w + 'px'; canvas.style.height = state.h + 'px';
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }

    function draw() {
      fitCanvas();
      const ink = css('--ink', '#222'), muted = css('--muted', '#777'), line = css('--line', '#ccc'), panel = css('--panel', '#fff'), accent = css('--accent', '#98c6c3');
      ctx.clearRect(0, 0, state.w, state.h);
      ctx.fillStyle = panel; ctx.fillRect(0, 0, state.w, state.h);
      const d = state.data;
      if (!d) { ctx.fillStyle = muted; ctx.font = '13px sans-serif'; ctx.fillText(state.busy ? 'Reading the BAM file…' : 'No data', 16, 28); return; }
      const px = state.px, x0 = scroller.scrollLeft, y0 = scroller.scrollTop;
      const first = Math.max(0, Math.floor(x0 / px) - 1), last = Math.min(d.length, Math.ceil((x0 + state.w) / px) + 1);
      const X = p => p * px - x0;
      const doc = options.getDoc(), ref = doc.seq.toUpperCase();
      // ruler
      ctx.font = '11px sans-serif'; ctx.fillStyle = muted; ctx.strokeStyle = line; ctx.lineWidth = 1;
      const nice = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000, 100000, 200000, 500000];
      const step = nice.find(s => s * px >= 70) || 1000000;
      for (let p = Math.ceil(first / step) * step; p < last; p += step) { const x = Math.round(X(p)) + 0.5; ctx.beginPath(); ctx.moveTo(x, RULER - 6); ctx.lineTo(x, RULER); ctx.stroke(); ctx.fillText(fmt(p + 1), x + 3, RULER - 9); }
      // coverage
      let max = 1;
      for (let p = 0; p < d.length; p++) if (d.coverage[p] > max) max = d.coverage[p];
      const cy = RULER, base = cy + COVER - 2;
      ctx.fillStyle = accent; ctx.globalAlpha = 0.85;
      ctx.beginPath(); ctx.moveTo(X(first), base);
      const binW = px < 1 ? Math.ceil(1 / px) : 1;
      for (let p = first; p < last; p += binW) {
        let m = 0; for (let k = p; k < Math.min(last, p + binW); k++) if (d.coverage[k] > m) m = d.coverage[k];
        const y = base - (m / max) * (COVER - 8);
        ctx.lineTo(X(p), y); ctx.lineTo(X(p + binW), y);
      }
      ctx.lineTo(X(last), base); ctx.closePath(); ctx.fill(); ctx.globalAlpha = 1;
      ctx.fillStyle = muted; ctx.fillText('depth ' + fmt(max), 4, cy + 12);
      // variants
      const vy = cy + COVER;
      for (const v of d.variants) {
        if (v.pos < first || v.pos >= last) continue;
        ctx.fillStyle = v.type === 'SNV' ? (BASE_COLOR[v.alt] || '#999') : '#8a8a8a';
        ctx.fillRect(X(v.pos), vy, Math.max(2, px), VARS - 4);
      }
      // reference bases when zoomed in
      const ry = vy + VARS;
      if (px >= 6) {
        ctx.font = (px >= 9 ? '12px' : '9px') + ' ui-monospace, Menlo, monospace'; ctx.textAlign = 'center';
        for (let p = first; p < last; p++) { const b = ref[p]; ctx.fillStyle = BASE_COLOR[b] || muted; if (px >= 9) ctx.fillText(b, X(p) + px / 2, ry + 13); else ctx.fillRect(X(p), ry + 4, px - 1, 8); }
        ctx.textAlign = 'start';
      }
      // reads (scrolled vertically, under the fixed tracks)
      const top = ry + REFROW + 4;
      ctx.save(); ctx.beginPath(); ctx.rect(0, top, state.w, state.h - top); ctx.clip();
      const fwd = css('--read-fwd', '#bcd3e6'), rev = css('--read-rev', '#d7c6e3');
      // only the rows on screen, and in each of them only the reads that overlap the view, found by halving
      const rowFrom = Math.max(0, Math.floor(y0 / ROW) - 1), rowTo = Math.min(state.rowCount - 1, Math.ceil((y0 + state.h - top) / ROW) + 1);
      for (let k = rowFrom; k <= rowTo; k++) {
        const list = state.byRow[k]; if (!list) continue;
        let lo = 0, hi = list.length;
        while (lo < hi) { const mid = (lo + hi) >> 1; if (list[mid].end < first) lo = mid + 1; else hi = mid; }
        for (let i = lo; i < list.length; i++) {
        const r = list[i];
        if (r.pos > last) break;
        const y = top + r.row * ROW - y0;
        if (y < top - ROW || y > state.h) continue;
        ctx.globalAlpha = r.mapq < 20 ? 0.4 : 1;
        ctx.fillStyle = r.reverse ? rev : fwd;
        ctx.fillRect(X(r.pos), y, Math.max(1, (r.end - r.pos) * px), ROW - 2);
        ctx.globalAlpha = 1;
        if (r.cigar.indexOf('D') >= 0) {
          let ref0 = r.pos;
          for (const m of r.cigar.matchAll(/(\d+)([MIDNSHP=X])/g)) {
            const n = Number(m[1]), o = m[2];
            if (o === 'D') { ctx.fillStyle = ink; ctx.fillRect(X(ref0), y + (ROW - 2) / 2 - 0.5, Math.max(1, n * px), 1.5); }
            if ('MDN=X'.includes(o)) ref0 += n;
          }
        }
        for (const [p, b] of r.mismatches) { ctx.fillStyle = BASE_COLOR[b] || '#999'; ctx.fillRect(X(p), y, Math.max(1.5, px), ROW - 2); }
        if (px >= 3) for (const p of r.insertions) { ctx.fillStyle = '#9a5fc0'; ctx.fillRect(X(p) - 1, y - 1, 2, ROW); }
        }
      }
      ctx.restore();
      if (state.drag && Math.abs(state.drag.x1 - state.drag.x0) > 2) {
        const xa = Math.min(state.drag.x0, state.drag.x1), xb = Math.max(state.drag.x0, state.drag.x1);
        ctx.fillStyle = accent; ctx.globalAlpha = 0.28; ctx.fillRect(xa, 0, xb - xa, state.h); ctx.globalAlpha = 1;
        ctx.strokeStyle = ink; ctx.globalAlpha = 0.6; ctx.strokeRect(xa + 0.5, 0.5, xb - xa, state.h - 1); ctx.globalAlpha = 1;
        const n = Math.round((xb - xa) / state.px);
        ctx.fillStyle = ink; ctx.font = '11px sans-serif'; ctx.fillText(fmt(n) + ' bp · release to zoom', xa + 6, RULER + 12);
      }
      if (state.hover != null && !state.drag) { ctx.strokeStyle = ink; ctx.globalAlpha = 0.35; const x = Math.round(X(state.hover)) + 0.5; ctx.beginPath(); ctx.moveTo(x, RULER); ctx.lineTo(x, state.h); ctx.stroke(); ctx.globalAlpha = 1; }
    }

    function setPx(next, anchorX) {
      const d = state.data; if (!d) return;
      const px = Math.max(state.fit, Math.min(40, next));
      const at = (scroller.scrollLeft + anchorX) / state.px;
      state.px = px; resizeSpacer();
      scroller.scrollLeft = at * px - anchorX;
      draw();
    }
    function goTo(pos) {
      if (!state.data) return;
      state.px = Math.max(state.px, 12); resizeSpacer();
      scroller.scrollLeft = Math.max(0, pos * state.px - state.w / 2);
      state.hover = pos; draw(); showInfo(pos);
    }
    // Said about the consensus of all the reads at a place, not about one read.
    function showInfo(p) {
      const d = state.data; if (!d || p == null || p < 0 || p >= d.length) { info.textContent = ''; return; }
      const doc = options.getDoc(), base = (doc.seq[p] || '').toUpperCase();
      const r = regions().find(x => (x.type === 'insertion' ? (p === x.from || p === x.from - 1) : p >= x.from && p < x.to));
      if (!r) { info.textContent = 'Position ' + fmt(p + 1) + ' · ' + base + ' · depth ' + fmt(d.coverage[p]) + ' · the consensus of the reads matches the reference here'; return; }
      const share = r.count + ' of ' + r.depth + ' reads (' + (r.frequency * 100).toFixed(0) + '%)';
      info.textContent = r.type === 'SNV' ? 'Substitution at ' + fmt(r.from + 1) + ': the reference has ' + r.ref + ', the consensus has ' + r.alt + ' · ' + share
        : r.type === 'deletion' ? 'Deletion of ' + fmt(r.to - r.from) + ' bp (' + regionPlace(r) + '): the reference has these bases, the consensus does not · ' + share
        : 'Insertion between ' + fmt(r.from) + ' and ' + fmt(r.from + 1) + ': the consensus has extra bases that the reference lacks · ' + share;
    }

    scroller.addEventListener('scroll', () => draw());
    canvas.addEventListener('mousemove', e => {
      if (!state.data) return;
      const r = canvas.getBoundingClientRect();
      const p = Math.floor((scroller.scrollLeft + e.clientX - r.left) / state.px);
      if (p !== state.hover) { state.hover = p; draw(); if (state.pinned == null) showInfo(p); }
    });
    canvas.addEventListener('mouseleave', () => { if (!state.drag) { state.hover = null; draw(); } });
    // a click keeps what it says on screen until the next click
    canvas.addEventListener('click', e => {
      if (!state.data || state.dragged) return;
      const r = canvas.getBoundingClientRect(), p = Math.floor((scroller.scrollLeft + e.clientX - r.left) / state.px);
      state.pinned = state.pinned === p ? null : p; showInfo(p);
    });
    // drag across the picture to zoom in to that stretch; double-click to go back out
    canvas.addEventListener('mousedown', e => {
      if (e.button !== 0 || !state.data) return;
      const r = canvas.getBoundingClientRect(), x = e.clientX - r.left;
      state.drag = { x0: x, x1: x };
      e.preventDefault();
      const move = ev => { state.drag.x1 = Math.max(0, Math.min(state.w, ev.clientX - r.left)); draw(); };
      const up = ev => {
        window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up);
        const d = state.drag; state.drag = null;
        state.dragged = !!(d && Math.abs(d.x1 - d.x0) >= 6); setTimeout(() => { state.dragged = false; }, 0);
        if (d && Math.abs(d.x1 - d.x0) >= 6) {
          const a = (scroller.scrollLeft + Math.min(d.x0, d.x1)) / state.px, b = (scroller.scrollLeft + Math.max(d.x0, d.x1)) / state.px;
          const px = Math.max(state.fit, Math.min(40, state.w / Math.max(1, b - a)));
          state.px = px; resizeSpacer(); scroller.scrollLeft = a * px;
        }
        draw();
      };
      window.addEventListener('mousemove', move); window.addEventListener('mouseup', up);
    });
    canvas.addEventListener('dblclick', () => { if (!state.data) return; state.px = state.fit; resizeSpacer(); scroller.scrollLeft = 0; draw(); });
    scroller.addEventListener('wheel', e => {
      if (!(e.ctrlKey || e.metaKey) || !state.data) return;
      e.preventDefault();
      const r = canvas.getBoundingClientRect();
      setPx(state.px * (e.deltaY < 0 ? 1.25 : 0.8), e.clientX - r.left);
    }, { passive: false });
    bar.addEventListener('click', async e => {
      const b = e.target.closest('button'); if (!b) return;
      if (b.dataset.z === 'in') setPx(state.px * 1.6, state.w / 2);
      else if (b.dataset.z === 'out') setPx(state.px / 1.6, state.w / 2);
      else if (b.dataset.z === 'fit') { state.px = state.fit; resizeSpacer(); scroller.scrollLeft = 0; draw(); }
      else if (b.dataset.act === 'png') {
        const blob = await new Promise(res => canvas.toBlob(res, 'image/png'));
        if (blob && options.saveFile) options.saveFile(options.bam.name.replace(/\.bam$/i, '') + '-reads', new Uint8Array(await blob.arrayBuffer()), 'png');
      }
    });
    bar.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.f === 'ref') state.refIndex = CloneBio.numfmt.fromInput(t);
      else if (t.dataset.f === 'bq') state.minBq = Math.max(0, Math.min(60, CloneBio.numfmt.fromInput(t) || 0));
      load();
    });
    varsEl.addEventListener('click', e => { if (e.target.closest('[data-act=allvars]')) { state.showAll = true; drawVars(); return; } const tr = e.target.closest('.bv-var'); if (tr) goTo(Number(tr.dataset.pos)); });
    varsEl.addEventListener('keydown', e => { const tr = e.target.closest('.bv-var'); if (tr && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); goTo(Number(tr.dataset.pos)); } });
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(() => { if (el.isConnected && el.offsetParent) { fitCanvas(); if (state.data) { state.fit = Math.max(0.05, (state.w - 2) / state.data.length); if (state.px < state.fit) state.px = state.fit; resizeSpacer(); } draw(); } }) : null;
    if (observer) observer.observe(scroller);

    state.refIndex = pickRef();
    drawHead(); drawBar();
    fitCanvas(); draw();
    load();
    return { refresh() { draw(); }, destroy() { if (observer) observer.disconnect(); el.remove(); } };
  }

  V.createBamView = createBamView;
})(self);
