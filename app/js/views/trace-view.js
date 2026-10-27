// The trace viewer: the four fluorescence traces of a Sanger read with the base calls above their peaks and a quality
// bar for each base. Scroll sideways, zoom, turn channels off, view the reverse complement, and trim the weak ends.
//
//   const v = CloneBio.views.createTraceView(host, { trace, name, openDoc(doc), compare(), getReferences() -> [{ label, seq }] });
// With a reference chosen, the called bases are aligned to it and every difference is marked on the read and listed with its quality.
//   v.refresh();  v.destroy();
(function (root) {
  const CB = root.CloneBio, V = (CB.views = CB.views || {});
  const dna = CB.dna, abif = CB.abif;
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const COLORS = { A: '#2d9d57', C: '#2f6fd6', G: 'var(--ink)', T: '#d9463f' };   // G is drawn in the text colour so it shows in both themes
  const HEIGHT = 300, QBAR = 28, TOP = 46;

  function createTraceView(host, options) {
    const base = options.trace;
    const state = { scale: 1.6, channels: { A: true, C: true, G: true, T: true }, reverse: false, minQ: 20, selected: -1, showQ: true, w: 800, ref: -1, refs: [], diffs: [], status: [], refNote: '' };
    host.textContent = '';
    const el = document.createElement('div');
    el.className = 'tv';
    host.appendChild(el);
    el.innerHTML = '<div class="tv-head"></div><div class="tv-bar"></div><div class="tv-scroll" tabindex="0" aria-label="Sequencing trace"><div class="tv-spacer"><canvas class="tv-canvas"></canvas></div></div><div class="tv-info" aria-live="polite"></div><div class="tv-diffs"></div>';
    const head = el.querySelector('.tv-head'), bar = el.querySelector('.tv-bar'), scroller = el.querySelector('.tv-scroll'), spacer = el.querySelector('.tv-spacer'), canvas = el.querySelector('canvas'), info = el.querySelector('.tv-info'), diffsEl = el.querySelector('.tv-diffs');
    const ctx = canvas.getContext('2d');

    // the read as shown: turned round when "reverse complement" is on
    function shown() {
      if (!state.reverse) return base;
      const n = base.length, comp = { A: 'T', C: 'G', G: 'C', T: 'A' };
      const flip = a => Array.from(a).reverse();
      return {
        length: n, bases: dna.reverseComplement(base.bases), quality: base.quality.slice().reverse(), peaks: base.peaks.map(p => n - 1 - p).reverse(),
        traces: { A: flip(base.traces.T), C: flip(base.traces.G), G: flip(base.traces.C), T: flip(base.traces.A) }
      };
    }
    let cur = shown();
    const region = () => abif.goodRegion(cur.quality, state.minQ, 10);

    function drawHeader() {
      const r = region(), n = cur.bases.length;
      head.innerHTML = '<b>' + esc(options.name || base.name || 'Trace') + '</b> · ' + n.toLocaleString('en-US') + ' bases · ' + base.length.toLocaleString('en-US') + ' scan points' +
        (base.instrument ? ' · ' + esc(base.instrument) : '') + ' · reliable part: bases ' + (r.to > r.from ? (r.from + 1) + '–' + r.to + ' (' + (r.to - r.from) + ')' : 'none at Q' + state.minQ);
    }
    function drawBar() {
      bar.innerHTML = ['A', 'C', 'G', 'T'].map(c => '<label class="wb-check tv-ch" style="color:' + COLORS[c] + '"><input type="checkbox" data-ch="' + c + '"' + (state.channels[c] ? ' checked' : '') + '> ' + c + '</label>').join('') +
        '<label class="tv-zoom">Zoom <input type="range" min="0.4" max="6" step="0.1" value="' + state.scale + '" data-zoom aria-label="Zoom"></label>' +
        (options.getReferences && options.getReferences().length ? '<label class="tv-zoom">Compare with <select class="wb-select" data-ref><option value="-1">nothing</option>' + options.getReferences().map((r, i) => '<option value="' + i + '"' + (i === state.ref ? ' selected' : '') + '>' + esc(r.label) + '</option>').join('') + '</select></label>' : '') +
        '<label class="wb-check"><input type="checkbox" data-rev' + (state.reverse ? ' checked' : '') + '> Reverse complement</label>' +
        '<label class="wb-check"><input type="checkbox" data-q' + (state.showQ ? ' checked' : '') + '> Quality</label>' +
        '<label class="tv-zoom">Reliable at Q <input class="wb-search tv-q" type="number" min="1" max="60" data-minq value="' + state.minQ + '"></label>' +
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
        h += '<p class="fd-note">' + state.diffs.length + ' difference' + (state.diffs.length === 1 ? '' : 's') + ' from ' + esc(state.refs[state.ref].label) + (state.cover ? ' over its bases ' + state.cover[0].toLocaleString('en-US') + '–' + state.cover[1].toLocaleString('en-US') : '') + '. A difference at low quality is more likely a miscall than a real change.</p>' +
          '<table class="wb-table"><thead><tr><th>Read base</th><th>Reference</th><th>Difference</th><th>Quality</th></tr></thead><tbody>' + state.diffs.map(d => {
            const q = cur.quality[d.k] || 0;
            return '<tr class="tv-diff' + (q < state.minQ ? ' fd-have' : '') + '" data-k="' + d.k + '" tabindex="0"><td>' + (d.k + 1) + '</td><td>' + (d.refPos + 1).toLocaleString('en-US') + '</td><td>' +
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
      for (let k = 0; k < cur.bases.length; k++) {
        const p = cur.peaks[k]; if (p < x0 - 8 || p > x1 + 8) continue;
        const x = p * s - left, b = cur.bases[k];
        if (state.showQ) {
          const q = cur.quality[k] || 0, h = Math.max(1, (Math.min(q, 60) / 60) * QBAR);
          ctx.fillStyle = q >= 30 ? 'rgba(80,170,120,.75)' : q >= state.minQ ? 'rgba(220,180,70,.75)' : 'rgba(220,100,100,.7)';
          ctx.fillRect(x - Math.max(1, s * 2.5), TOP - 6 - h, Math.max(2, s * 5), h);
        }
        const st = state.status[k];
        if (st === 'mm' || st === 'ins') { ctx.fillStyle = st === 'mm' ? 'rgba(224,90,90,.30)' : 'rgba(154,95,192,.30)'; ctx.fillRect(x - 8, TOP - 6, 16, 18); }
        if (st === 'del') { ctx.fillStyle = 'rgba(138,138,138,.45)'; ctx.fillRect(x - 9, TOP - 6, 2, 18); }
        ctx.fillStyle = colorOf(b) || ink;
        ctx.fillText(b, x, TOP + 8);
        if (k === state.selected) { ctx.strokeStyle = css('--accent'); ctx.lineWidth = 2; ctx.strokeRect(x - 7, TOP - 6, 14, 18); }
        if ((k + 1) % 10 === 0) { ctx.fillStyle = muted; ctx.font = '10px system-ui, sans-serif'; ctx.fillText(String(k + 1), x, TOP + 24); ctx.font = '600 13px ui-monospace, Menlo, Consolas, monospace'; }
      }
    }

    function redraw() { cur = shown(); compare(); drawDiffs(); drawHeader(); size(); paint(); }
    function select(k) {
      state.selected = k;
      if (k >= 0) {
        const q = cur.quality[k];
        info.textContent = 'Base ' + (k + 1) + ': ' + cur.bases[k] + ' · quality ' + q + ' (' + (q >= 30 ? 'high' : q >= state.minQ ? 'fair' : 'low') + ') · scan point ' + cur.peaks[k];
      } else info.textContent = 'Click a base to see its quality. Left and right arrow keys move along the read.';
      paint();
    }

    // ── events ──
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
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      e.preventDefault();
      const k = Math.max(0, Math.min(cur.bases.length - 1, (state.selected < 0 ? 0 : state.selected) + (e.key === 'ArrowRight' ? 1 : -1)));
      select(k);
      const x = cur.peaks[k] * state.scale;
      if (x < scroller.scrollLeft + 30 || x > scroller.scrollLeft + state.w - 30) scroller.scrollLeft = x - state.w / 2;
    });
    bar.addEventListener('input', e => {
      const t = e.target;
      if (t.hasAttribute('data-zoom')) { const mid = (scroller.scrollLeft + state.w / 2) / state.scale; state.scale = Number(t.value); size(); scroller.scrollLeft = mid * state.scale - state.w / 2; paint(); }
      else if (t.hasAttribute('data-minq')) { state.minQ = Math.max(1, Math.min(60, Number(t.value) || 20)); drawHeader(); paint(); }
    });
    bar.addEventListener('change', e => {
      const t = e.target;
      if (t.dataset.ch) { state.channels[t.dataset.ch] = t.checked; paint(); }
      else if (t.hasAttribute('data-rev')) { state.reverse = t.checked; state.selected = -1; redraw(); scroller.scrollLeft = 0; select(-1); }
      else if (t.hasAttribute('data-q')) { state.showQ = t.checked; paint(); }
      else if (t.hasAttribute('data-ref')) { state.ref = Number(t.value); redraw(); }
    });
    bar.addEventListener('click', e => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      const name = options.name || base.name || 'Trace';
      if (b.dataset.act === 'compare') options.compare();
      else {
        const r = b.dataset.act === 'open-good' ? region() : { from: 0, to: cur.bases.length };
        if (!(r.to > r.from)) { info.textContent = 'No reliable part at Q' + state.minQ + '. Lower the quality level or open all the bases.'; return; }
        options.openDoc({ name: name + (b.dataset.act === 'open-good' ? ' (reliable part)' : ' (called bases)') + (state.reverse ? ' rc' : ''), molecule: 'DNA', seq: cur.bases.slice(r.from, r.to).replace(/[^ACGTRYSWKMBDHVN]/g, 'N'), circular: false, features: [] });
      }
    });
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(() => { size(); paint(); }) : null;
    if (ro) ro.observe(scroller);
    drawBar(); redraw(); select(-1);

    return { refresh() { size(); paint(); }, destroy() { if (ro) ro.disconnect(); host.textContent = ''; } };
  }

  V.createTraceView = createTraceView;
})(self);
