// Map view: the sequence drawn as a circle (circular molecules) or a line (linear ones), with its
// features, restriction sites and a ruler, as SVG.
//
//   const map = CloneBio.views.createMapView(container, { onSelect(range, info) {} });
//   map.setDoc(doc)            document as described in core/formats.js
//   map.setSites(sites)        [{ name, pos, count }]: where to label cuts; pos is the number of bases before the top strand cut
//   map.setSelection(range)    { from, to } or null
//   map.destroy()
// onSelect gets the new range (null when cleared) and { feature } or { site } when one was clicked.
(function (root) {
  const dna = root.CloneBio.dna, layout = root.CloneBio.layout;
  const NS = 'http://www.w3.org/2000/svg';
  const TAU = Math.PI * 2;
  const safeColour = c => (/^#[0-9a-f]{3,8}$|^[a-z]+$/i.test(String(c || '')) ? c : '#b8bec6');      // a colour from a file goes into a style, so only plain colours pass
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const clip = (s, k) => (s.length > k ? s.slice(0, k - 1) + '…' : s);
  const fmtNum = n => CloneBio.numfmt.format(n);
  const f1 = v => Math.round(v * 10) / 10;

  // Where a feature's arrow points: the end of its last part in reading order.
  function tipOf(f) {
    const last = f.locations[f.locations.length - 1];
    return { part: last, strand: f.strand };
  }

  function createMapView(container, opts) {
    const onSelect = (opts && opts.onSelect) || (() => {});
    const MAX_SITES = (opts && opts.maxSites) || 50;
    const SITE_HINT = (opts && opts.siteHint) || 'Click to go to this site. Shift-click another to select and copy between them.';
    const CAP_NOTE = (opts && opts.capNote) || 'go to the Sequence view for all';
    const state = { show: { features: true, primers: true }, doc: null, sites: [], marked: new Set(), selection: null, geo: null, capped: false, tracks: [] };
    container.classList.add('mapview');
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'map-svg');
    svg.setAttribute('role', 'img');
    container.appendChild(svg);

    // ── drawing ──
    function featureParts(f, n) {
      const out = [];
      for (const l of f.locations) for (const iv of layout.intervals(l, n)) out.push({ from: iv[0], to: iv[1], whole: l });
      return out;
    }

    // A site's label: the names that are shown in bold, then (when asked for) other enzymes that cut the same place.
    const siteName = s => s.name + (s.others && s.others.length ? ' ' + s.others.join(' ') : '');
    const siteHtml = s => '<tspan class="map-site-main' + (s.count === 1 ? ' uniq' : '') + '">' + esc(s.name) + '</tspan>' + (s.others && s.others.length ? ' <tspan class="map-alt">' + esc(s.others.join(' ')) + '</tspan>' : '') + ' (' + s.pos + ')';

    // dark text on a light feature, white text on a dark one
    const inkOn = c => { const h = /^#([0-9a-f]{6})$/i.exec(c || ''); if (!h) return '#26303c'; const v = parseInt(h[1], 16), l = (0.299 * (v >> 16) + 0.587 * ((v >> 8) & 255) + 0.114 * (v & 255)) / 255; return l < 0.55 ? '#fff' : '#26303c'; };
    const pillW = (text, k) => Math.round(text.length * (k || 6.3) + 14);
    const primerText = (f, n) => f.name + ' (' + f.locations.map(l => (l.from + 1) + ' .. ' + (l.to === 0 ? n : l.to)).join(', ') + ')';

    function draw() {
      const full = state.doc;
      if (!full || !full.seq.length) { svg.innerHTML = ''; return; }
      // what the person has switched off is left out of the drawing
      const shown = full.features.filter(f => (f.type === 'primer_bind' ? state.show.primers : state.show.features));
      // primers are drawn on their own, as thin arrows with their positions written beside them, not as bands among the annotations
      const doc = Object.assign({}, full, { features: shown.filter(f => f.type !== 'primer_bind'), primerBinds: shown.filter(f => f.type === 'primer_bind') });
      const n = doc.seq.length;
      const lanes = layout.assignLanes(doc.features.map(f => ({ parts: f.locations })), n);
      const laneCount = lanes.length ? Math.max(...lanes) + 1 : 1;
      state.geo = doc.circular ? drawCircular(doc, n, lanes, laneCount) : drawLinear(doc, n);
      drawSelection();
      fit();
    }

    // Crop the drawing to what is on it, so the map fills the window rather than floating in blank space.
    function fit() {
      try {
        // the selection is left out of the measurement, so selecting something never changes the zoom
        const sel = svg.querySelector('#map-sel'), keep = sel ? sel.style.display : '';
        if (sel) sel.style.display = 'none';
        const b = svg.getBBox();
        if (sel) sel.style.display = keep;
        if (!(b.width > 0 && b.height > 0)) return;
        const pad = 16;
        svg.setAttribute('viewBox', f1(b.x - pad) + ' ' + f1(b.y - pad) + ' ' + f1(b.width + 2 * pad) + ' ' + f1(b.height + 2 * pad));
      } catch (_) { /* not shown yet: keeps the default frame */ }
    }

    function drawCircular(doc, n, lanes, laneCount) {
      const W = 700, H = 700, cx = W / 2, cy = H / 2 + 8, R = 172, laneW = 27, band = 20;
      svg.setAttribute('viewBox', '0 0 ' + W + ' ' + H);
      const P = (r, a) => [cx + r * Math.sin(a), cy - r * Math.cos(a)];
      const ang = p => (p / n) * TAU;
      const pt = (r, a) => { const q = P(r, a); return f1(q[0]) + ' ' + f1(q[1]); };
      let out = '';
      // the backbone: one thin line (the features are drawn over it as thicker bands)
      out += '<circle cx="' + cx + '" cy="' + cy + '" r="' + R + '" fill="none" stroke="var(--map-text)" stroke-width="4"/>';
      // ruler
      const step = layout.tickStep(n, 12);
      let ruler = '';
      for (let p = 0; p < n; p += step) {
        const a = ang(p);
        ruler += '<line x1="' + P(R - 15, a)[0] + '" y1="' + P(R - 15, a)[1] + '" x2="' + P(R - 11, a)[0] + '" y2="' + P(R - 11, a)[1] + '" stroke="var(--map-line)"/>';
        if (p > 0) ruler += '<text x="' + f1(P(R - 24, a)[0]) + '" y="' + f1(P(R - 24, a)[1] + 3) + '" class="map-tick" text-anchor="middle">' + fmtNum(p) + '</text>';
      }
      // features (drawn over the enzyme lines, and under the ruler numbers)
      const featStart = out.length;
      const labels = [];
      doc.features.forEach((f, i) => {
        const r = R + lanes[i] * laneW, r1 = r - band / 2, r2 = r + band / 2, rm = r;
        const parts = featureParts(f, n), tip = tipOf(f);
        let longest = parts[0];
        for (const p of parts) if (p.to - p.from > longest.to - longest.from) longest = p;
        if (/intron/i.test(f.type)) {
          // an intron has no colour: it is a black bar, like a line through the gene
          let d = '';
          for (const p of parts) { const a1 = ang(p.from), a2 = Math.min(Math.max(ang(p.to), ang(p.from) + 0.004), ang(p.from) + TAU - 0.004); d += 'M' + pt(rm, a1) + 'A' + rm + ' ' + rm + ' 0 ' + ((a2 - a1) > Math.PI ? 1 : 0) + ' 1 ' + pt(rm, a2); }
          out += '<g class="map-feature map-intron" data-fid="' + f.id + '"><title>' + esc(f.name + ' (' + f.type + ') ' + layout.locationsText(f.locations, n)) + '</title><path d="' + d + '" fill="none" stroke="transparent" stroke-width="14"/><path d="' + d + '" fill="none" stroke="var(--ink)" stroke-width="4.5"/></g>';
          labels.push({ f, mid: ang((longest.from + longest.to) / 2), r2, inside: false });
          return;
        }
        out += '<g class="map-feature" data-fid="' + f.id + '" fill="' + safeColour(f.color) + '" stroke="var(--map-stroke)" stroke-width="0.8"><title>' + esc(f.name + ' (' + f.type + ') ' + layout.locationsText(f.locations, n)) + '</title>';
        for (const p of parts) {
          let a1 = ang(p.from), a2 = ang(p.to);
          if (a2 - a1 < 0.004) a2 = a1 + 0.004;
          if (a2 - a1 > TAU - 0.004) a2 = a1 + TAU - 0.004;      // a part round the whole ring would start and end on one point and draw nothing
          const isTip = f.strand !== 0 && p.whole === tip.part;
          const head = Math.min(20 / r, (a2 - a1) * 0.7);
          const large = (a2 - a1) > Math.PI ? 1 : 0;
          let d;
          if (isTip && f.strand > 0) {
            d = 'M' + pt(r2, a1) + 'A' + r2 + ' ' + r2 + ' 0 ' + (((a2 - head) - a1) > Math.PI ? 1 : 0) + ' 1 ' + pt(r2, a2 - head) + 'Q' + pt(r2 + 2, a2) + ' ' + pt(rm, a2) + 'Q' + pt(r1 - 2, a2) + ' ' + pt(r1, a2 - head) + 'A' + r1 + ' ' + r1 + ' 0 ' + (((a2 - head) - a1) > Math.PI ? 1 : 0) + ' 0 ' + pt(r1, a1) + 'Z';
          } else if (isTip && f.strand < 0) {
            d = 'M' + pt(rm, a1) + 'Q' + pt(r2 + 2, a1) + ' ' + pt(r2, a1 + head) + 'A' + r2 + ' ' + r2 + ' 0 ' + ((a2 - (a1 + head)) > Math.PI ? 1 : 0) + ' 1 ' + pt(r2, a2) + 'L' + pt(r1, a2) + 'A' + r1 + ' ' + r1 + ' 0 ' + ((a2 - (a1 + head)) > Math.PI ? 1 : 0) + ' 0 ' + pt(r1, a1 + head) + 'Q' + pt(r1 - 2, a1) + ' ' + pt(rm, a1) + 'Z';
          } else {
            d = 'M' + pt(r2, a1) + 'A' + r2 + ' ' + r2 + ' 0 ' + large + ' 1 ' + pt(r2, a2) + 'L' + pt(r1, a2) + 'A' + r1 + ' ' + r1 + ' 0 ' + large + ' 0 ' + pt(r1, a1) + 'Z';
          }
          out += '<path d="' + d + '"/>';
        }
        out += '</g>';
        const mid = ang((longest.from + longest.to) / 2);
        labels.push({ f, mid, r2, inside: false });
      });
      const featEnd = out.length;
      // restriction sites: a thin line through the ring and a label running outward from it
      const primersHere = doc.primerBinds || [];
      const rp = R - band / 2 - 8;                                                // the thin primer arrows sit just inside the backbone, next to where they bind
      const outer = R + (laneCount - 1) * laneW + band / 2 + 12;
      const sites = state.sites;
      // Restriction site labels stand level in a column down each side of the map, packed so none touch, and are joined to their
      // site by a thin line that keeps the order of the sites, so the lines never cross.
      const LABEL_H = 17, colX = outer + 46;
      const sideOf = i => (Math.sin(ang(sites[i].pos)) >= 0 ? 1 : -1);
      // enzyme sites and primers share the columns, so no two labels touch
      const items = sites.map((st, i) => ({ kind: 'site', st, i, a: ang(st.pos) })).concat(labels.map((l, i) => ({ kind: 'feature', l, i, a: l.mid }))).concat(primersHere.map((f, i) => {
        const parts = featureParts(f, n); let widest = parts[0]; for (const q of parts) if (q.to - q.from > widest.to - widest.from) widest = q;
        return { kind: 'primer', f, i, widest, a: ang((widest.from + widest.to) / 2) };
      }));
      const sideOfItem = o => (Math.sin(o.a) >= 0 ? 1 : -1);
      for (const side of [1, -1]) {
        const idx = items.filter(o => sideOfItem(o) === side);
        // top to bottom, in the order they leave the ring
        idx.sort((x, y) => P(outer, x.a)[1] - P(outer, y.a)[1] || x.i - y.i);
        const ys = layout.packColumn(idx.map(o => P(outer, o.a)[1]), LABEL_H);
        idx.forEach((o, k) => { o.lx = cx + side * colX; o.ly = ys[k]; o.side = side; });
      }
      for (const o of items.filter(o => o.kind === 'site')) {
        const s = o.st, i = o.i, a = o.a, right = o.side > 0;
        const p1 = P(R - 6, a), p2 = P(outer + 6, a);
        out += '<polyline class="map-site-tick" points="' + f1(p1[0]) + ',' + f1(p1[1]) + ' ' + f1(p2[0]) + ',' + f1(p2[1]) + ' ' + f1(o.lx - o.side * 14) + ',' + f1(o.ly) + ' ' + f1(o.lx - o.side * 4) + ',' + f1(o.ly) + '" fill="none"/>' +
          '<text class="map-site' + (state.marked.has(s.pos) ? ' marked' : '') + '" data-site="' + i + '" x="' + f1(o.lx) + '" y="' + f1(o.ly) + '" text-anchor="' + (right ? 'start' : 'end') + '" dy="0.35em"><title>' + esc(SITE_HINT) + '</title>' + siteHtml(s) + '</text>';
      }
      // primers: a thin arrow along the ring, and its name and positions in the primer colour at the side
      // annotation names: a coloured pill in the column, joined to its annotation by a thin line
      for (const o of items.filter(o => o.kind === 'feature')) {
        const f = o.l.f, right = o.side > 0, text = clip(f.name, 22), w = pillW(text, 7), from = P(o.l.r2 + band / 2 - 1, o.a);
        const el1 = P(outer + 6, o.a);
        out += '<polyline class="map-leader" points="' + f1(from[0]) + ',' + f1(from[1]) + ' ' + f1(el1[0]) + ',' + f1(el1[1]) + ' ' + f1(o.lx - o.side * 14) + ',' + f1(o.ly) + ' ' + f1(o.lx - o.side * 4) + ',' + f1(o.ly) + '" fill="none"/>' +
          '<g class="map-callout" data-fid="' + f.id + '"><title>' + esc(f.name + ' (' + f.type + ') ' + layout.locationsText(f.locations, n)) + '</title><rect x="' + f1(right ? o.lx - 6 : o.lx - w + 6) + '" y="' + f1(o.ly - 9) + '" width="' + w + '" height="18" rx="9" fill="' + (/intron/i.test(f.type) ? 'var(--panel)' : safeColour(f.color)) + '" stroke="var(--map-stroke)" stroke-width="0.8"/><text class="map-label map-label-pill" x="' + f1(o.lx) + '" y="' + f1(o.ly) + '" dy="0.35em" text-anchor="' + (right ? 'start' : 'end') + '">' + esc(text) + '</text></g>';
      }
      for (const o of items.filter(o => o.kind === 'primer')) {
        const f = o.f, right = o.side > 0, tip = tipOf(f);
        let d = '', head = '';
        for (const q of featureParts(f, n)) {
          const a1 = ang(q.from), a2 = Math.max(ang(q.to), ang(q.from) + 0.006), large = (a2 - a1) > Math.PI ? 1 : 0;
          d += 'M' + pt(rp, a1) + 'A' + rp + ' ' + rp + ' 0 ' + large + ' 1 ' + pt(rp, a2);
          if (q.whole === tip.part && f.strand !== 0) {
            const dir = f.strand > 0 ? 1 : -1, at = dir > 0 ? a2 : a1, back = at - dir * Math.min(0.05, (a2 - a1) * 0.8 + 0.01);
            head = '<path d="M' + pt(rp + 4.5, back) + 'L' + pt(rp, at + dir * 0.012) + 'L' + pt(rp - 4.5, back) + 'Z" fill="var(--primer)" stroke="none"/>';
          }
        }
        const ap = P(rp - 3, o.a), el2 = P(outer + 6, o.a), text = clip(primerText(f, n), 34), w = pillW(text, 7);
        out += '<g class="map-feature map-primer" data-fid="' + f.id + '"><title>' + esc('Primer ' + f.name + ' ' + layout.locationsText(f.locations, n)) + '</title>' + '<path d="' + d + '" fill="none" stroke="transparent" stroke-width="12"/><path d="' + d + '" fill="none" stroke="var(--primer)" stroke-width="3" stroke-linecap="butt"/>' + head + '</g>' +
          '<polyline class="map-primer-leader" points="' + f1(ap[0]) + ',' + f1(ap[1]) + ' ' + f1(el2[0]) + ',' + f1(el2[1]) + ' ' + f1(o.lx - o.side * 14) + ',' + f1(o.ly) + ' ' + f1(o.lx - o.side * 4) + ',' + f1(o.ly) + '" fill="none"/>' +
          '<g class="map-callout map-callout-primer" data-fid="' + f.id + '"><rect x="' + f1(right ? o.lx - 6 : o.lx - w + 6) + '" y="' + f1(o.ly - 9) + '" width="' + w + '" height="18" rx="9"/><text x="' + f1(o.lx) + '" y="' + f1(o.ly) + '" dy="0.35em" text-anchor="' + (right ? 'start' : 'end') + '">' + esc(text) + '</text></g>';
      }
      // the enzyme lines go underneath the features, and the ruler numbers on top of them
      out = out.slice(0, featStart) + out.slice(featEnd) + out.slice(featStart, featEnd) + ruler;
      // aligned reads: a thin ring each just inside the primers, red where the read differs from the sequence
      (state.tracks || []).forEach((tk, k) => {
        const rt = rp - 13 - k * 10, from = tk.covered ? tk.covered[0] : 0, to = tk.covered ? tk.covered[1] : 0;
        if (rt < 40 || to <= from) return;
        const a1 = ang(from), a2 = Math.max(ang(to), a1 + 0.006), large = (a2 - a1) > Math.PI ? 1 : 0;
        out += '<g class="map-track"><title>' + esc(tk.name + ' · ' + (from + 1) + '..' + to) + '</title><path d="M' + pt(rt, a1) + 'A' + rt + ' ' + rt + ' 0 ' + large + ' 1 ' + pt(rt, a2) + '" fill="none" class="map-track-arc"/>';
        let ticks = 0;
        const cells = tk.cells || '', ref = doc.seq.toUpperCase();
        for (let i = from; i < to && ticks < 400; i++) { const c = cells[i]; if (c && c !== ' ' && c !== ref[i]) { const a = ang(i + 0.5); out += '<path class="map-track-x" d="M' + pt(rt - 4, a) + 'L' + pt(rt + 4, a) + '"/>'; ticks++; } }
        const lp = P(rt - 9, a1);
        out += '<text class="map-track-name" x="' + f1(lp[0]) + '" y="' + f1(lp[1]) + '" text-anchor="' + (Math.sin(a1) >= 0 ? 'start' : 'end') + '" dy="0.35em">' + esc(clip(tk.name, 16)) + '</text></g>';
      });
      // the sequence's name and size sit in the middle of the ring
      out += '<text x="' + cx + '" y="' + (cy - 4) + '" class="map-title map-center" text-anchor="middle">' + esc(clip(doc.name, 22)) + '</text>' +
        '<text x="' + cx + '" y="' + (cy + 18) + '" class="map-sub map-center" text-anchor="middle">' + fmtNum(n) + ' bp</text>';
      // (the note that only the top sites are shown is in the status bar: capNote())
      out += '<g id="map-sel"></g>';
      svg.innerHTML = out;
      return { kind: 'circular', cx, cy, R, n };
    }

    // The linear map is drawn like the circular one: a thin backbone with a ruler, thick rounded bars for the features with their
    // names inside where they fit (beside them where not), and the enzyme names above, each joined to its site by a thin line.
    function drawLinear(doc, n) {
      // drawn at the window's own width, so the text is at its real size rather than shrunk to fit a fixed page
      const W = Math.max(640, Math.round(container.clientWidth || 1000)), M = 56, span = W - 2 * M, BAR = 20, LANE = 30, ROW = 17;
      const x = p => M + (p / n) * span;
      const bpOf = px => (px * n) / span;
      const textW = (t, k) => t.length * (k || 6.4);
      // enzyme labels: horizontal, each on the lowest row where it does not touch the one before
      const sites = state.sites.map((st, i) => ({ s: st, i, x: x(st.pos), w: (siteName(st).length + String(st.pos).length + 3) * 7.3 }));
      const order = sites.slice().sort((p, q) => p.x - q.x);
      const rowEnd = [];
      order.forEach(o => { let r = 0; while (rowEnd[r] !== undefined && rowEnd[r] > o.x - 5) r++; o.row = r; rowEnd[r] = o.x + o.w; });
      const rows = rowEnd.length, rotated = rows > 12;
      const labelTop = 44;
      const areaH = !sites.length ? 6 : rotated ? sites.reduce((m, o) => Math.max(m, o.w), 0) + 14 : rows * ROW + 8;
      const base = labelTop + areaH + 14;
      // features in lanes, counting the room their names take when they sit beside the bar
      const feats = doc.features.map(f => {
        const parts = featureParts(f, n);
        let widest = parts[0];
        for (const q of parts) if (q.to - q.from > widest.to - widest.from) widest = q;
        const width = x(widest.to) - x(widest.from), fits = width > textW(f.name, 6.2) + 14;
        const lw = textW(clip(f.name, 30)) + 12, flip = x(widest.to) + lw > W - 6;       // near the right edge the name goes on the left of its bar
        const extent = fits ? [] : flip ? [{ from: Math.max(0, widest.from - bpOf(lw)), to: widest.from }] : [{ from: Math.max(0, widest.to), to: Math.min(n, widest.to + bpOf(lw)) }];
        return { f, parts, widest, width, fits, extent };
      });
      const laneOf = layout.assignLanes(feats.map(o => ({ parts: o.parts.map(q => ({ from: q.from, to: q.to })).concat(o.extent) })), n);
      const laneCount = laneOf.length ? Math.max(...laneOf) + 1 : 1;
      // primers: thin arrows in rows of their own under the ruler, each with its name and positions beside it
      const PL = 16;
      const pb = (doc.primerBinds || []).map(f => {
        const parts = featureParts(f, n); let widest = parts[0]; for (const q of parts) if (q.to - q.from > widest.to - widest.from) widest = q;
        const text = clip(primerText(f, n), 40);
        return { f, parts, widest, text, extent: [{ from: widest.to, to: Math.min(n, widest.to + bpOf(textW(text, 6.2) + 14)) }] };
      });
      const pLane = layout.assignLanes(pb.map(o => ({ parts: o.parts.map(q => ({ from: q.from, to: q.to })).concat(o.extent) })), n);
      const pRows = pb.length ? Math.max(...pLane) + 1 : 0;
      const primerTop = base + 36, featTop = primerTop + pRows * PL + (pRows ? 12 : 4);
      const H = featTop + laneCount * LANE + 28;
      svg.setAttribute('viewBox', '0 0 ' + W + ' ' + H);
      let out = '<text x="' + M + '" y="22" class="map-title" text-anchor="start">' + esc(clip(doc.name, 40)) + '</text><text x="' + M + '" y="40" class="map-sub" text-anchor="start">' + fmtNum(n) + ' bp · linear</text>';
      out += '<line x1="' + M + '" y1="' + base + '" x2="' + (W - M) + '" y2="' + base + '" stroke="var(--map-text)" stroke-width="4"/>';
      const step = layout.tickStep(n, 12);
      for (let p = 0; p <= n; p += step) {
        out += '<line x1="' + f1(x(p)) + '" y1="' + (base + 2) + '" x2="' + f1(x(p)) + '" y2="' + (base + 8) + '" stroke="var(--map-line)"/><text x="' + f1(x(p)) + '" y="' + (base + 21) + '" class="map-tick" text-anchor="middle">' + fmtNum(p) + '</text>';
      }
      // enzyme sites
      if (rotated) {
        const spread = layout.packColumn(order.map(o => o.x), 15);
        order.forEach((o, k) => {
          const lx = spread[k], by = base - 14;
          out += '<polyline class="map-site-tick" points="' + f1(o.x) + ',' + (base - 2) + ' ' + f1(o.x) + ',' + (base - 10) + ' ' + f1(lx) + ',' + (by + 2) + '" fill="none"/>' +
            '<text class="map-site' + (state.marked.has(o.s.pos) ? ' marked' : '') + '" data-site="' + o.i + '" transform="translate(' + f1(lx + 4) + ' ' + by + ') rotate(-90)" text-anchor="start"><title>' + esc(SITE_HINT) + '</title>' + siteHtml(o.s) + '</text>';
        });
      } else {
        order.forEach(o => {
          const y = base - 16 - o.row * ROW;
          out += '<polyline class="map-site-tick" points="' + f1(o.x) + ',' + (base - 2) + ' ' + f1(o.x) + ',' + (y + 2) + ' ' + f1(o.x + 4) + ',' + (y + 2) + '" fill="none"/>' +
            '<text class="map-site' + (state.marked.has(o.s.pos) ? ' marked' : '') + '" data-site="' + o.i + '" x="' + f1(o.x + 6) + '" y="' + y + '" dy="0.35em" text-anchor="start"><title>' + esc(SITE_HINT) + '</title>' + siteHtml(o.s) + '</text>';
        });
      }
      pb.forEach((o, i) => {
        const f = o.f, y = primerTop + pLane[i] * PL + 6, tip = tipOf(f);
        let d = '', head = '';
        for (const q of o.parts) {
          const x1 = x(q.from), x2 = Math.max(x(q.to), x(q.from) + 3);
          d += 'M' + f1(x1) + ' ' + y + 'H' + f1(x2);
          if (q.whole === tip.part && f.strand !== 0) head = f.strand > 0 ? '<path d="M' + f1(x2 - 7) + ' ' + (y - 4.5) + 'L' + f1(x2 + 2) + ' ' + y + 'L' + f1(x2 - 7) + ' ' + (y + 4.5) + 'Z" fill="var(--primer)"/>' : '<path d="M' + f1(x1 + 7) + ' ' + (y - 4.5) + 'L' + f1(x1 - 2) + ' ' + y + 'L' + f1(x1 + 7) + ' ' + (y + 4.5) + 'Z" fill="var(--primer)"/>';
        }
        const wx2 = x(o.widest.to), left = wx2 + textW(o.text, 6.2) + 16 > W - 6;
        out += '<g class="map-feature map-primer" data-fid="' + f.id + '"><title>' + esc('Primer ' + f.name + ' ' + layout.locationsText(f.locations, n)) + '</title><path d="' + d + '" stroke="transparent" stroke-width="12" fill="none"/><path d="' + d + '" stroke="var(--primer)" stroke-width="3" fill="none"/>' + head + '</g>' +
          '<text class="map-primer-text" data-fid="' + f.id + '" x="' + f1(left ? x(o.widest.from) - 8 : wx2 + 10) + '" y="' + y + '" dy="0.35em" text-anchor="' + (left ? 'end' : 'start') + '">' + esc(o.text) + '</text>';
      });
      // features
      feats.forEach((o, i) => {
        const f = o.f, y = featTop + laneOf[i] * LANE, tip = tipOf(f);
        const isIntron = /intron/i.test(f.type);
        if (isIntron) {
          let d = '';
          for (const q of o.parts) d += 'M' + f1(x(q.from)) + ' ' + (y + BAR / 2) + 'H' + f1(Math.max(x(q.to), x(q.from) + 2));
          out += '<g class="map-feature map-intron" data-fid="' + f.id + '"><title>' + esc(f.name + ' (' + f.type + ') ' + layout.locationsText(f.locations, n)) + '</title><path d="' + d + '" fill="none" stroke="transparent" stroke-width="14"/><path d="' + d + '" fill="none" stroke="var(--ink)" stroke-width="4.5"/></g>';
          const wx1 = x(o.widest.from), wx2 = x(o.widest.to), label = clip(f.name, 30), left = wx2 + textW(label) + 12 > W - 6;
          out += '<text class="map-label" data-fid="' + f.id + '" x="' + f1(left ? wx1 - 6 : wx2 + 6) + '" y="' + (y + BAR / 2) + '" dy="0.35em" text-anchor="' + (left ? 'end' : 'start') + '">' + esc(label) + '</text>';
          return;
        }
        out += '<g class="map-feature" data-fid="' + f.id + '" fill="' + safeColour(f.color) + '" stroke="var(--map-stroke)" stroke-width="0.8"><title>' + esc(f.name + ' (' + f.type + ') ' + layout.locationsText(f.locations, n)) + '</title>';
        for (const q of o.parts) {
          const x1 = x(q.from), x2 = Math.max(x(q.to), x(q.from) + 2), isTip = f.strand !== 0 && q.whole === tip.part, head = Math.min(14, (x2 - x1) * 0.6), mid = y + BAR / 2;
          let d;
          if (isTip && f.strand > 0) d = 'M' + f1(x1) + ' ' + y + 'H' + f1(x2 - head) + 'Q' + f1(x2 + 2) + ' ' + y + ' ' + f1(x2) + ' ' + mid + 'Q' + f1(x2 + 2) + ' ' + (y + BAR) + ' ' + f1(x2 - head) + ' ' + (y + BAR) + 'H' + f1(x1) + 'Z';
          else if (isTip && f.strand < 0) d = 'M' + f1(x2) + ' ' + y + 'H' + f1(x1 + head) + 'Q' + f1(x1 - 2) + ' ' + y + ' ' + f1(x1) + ' ' + mid + 'Q' + f1(x1 - 2) + ' ' + (y + BAR) + ' ' + f1(x1 + head) + ' ' + (y + BAR) + 'H' + f1(x2) + 'Z';
          else d = 'M' + f1(x1 + 3) + ' ' + y + 'H' + f1(x2 - 3) + 'Q' + f1(x2) + ' ' + y + ' ' + f1(x2) + ' ' + (y + 3) + 'V' + (y + BAR - 3) + 'Q' + f1(x2) + ' ' + (y + BAR) + ' ' + f1(x2 - 3) + ' ' + (y + BAR) + 'H' + f1(x1 + 3) + 'Q' + f1(x1) + ' ' + (y + BAR) + ' ' + f1(x1) + ' ' + (y + BAR - 3) + 'V' + (y + 3) + 'Q' + f1(x1) + ' ' + y + ' ' + f1(x1 + 3) + ' ' + y + 'Z';
          out += '<path d="' + d + '"/>';
        }
        out += '</g>';
        const wx1 = x(o.widest.from), wx2 = x(o.widest.to);
        if (o.fits) out += '<text class="map-label map-label-in" data-fid="' + f.id + '" style="fill:' + inkOn(f.color) + '" x="' + f1((wx1 + wx2) / 2) + '" y="' + (y + BAR / 2) + '" dy="0.35em" text-anchor="middle">' + esc(clip(f.name, Math.floor(o.width / 6.2))) + '</text>';
        else {
          const label = clip(f.name, 30), left = wx2 + textW(label) + 12 > W - 6;
          out += '<text class="map-label" data-fid="' + f.id + '" x="' + f1(left ? wx1 - 6 : wx2 + 6) + '" y="' + (y + BAR / 2) + '" dy="0.35em" text-anchor="' + (left ? 'end' : 'start') + '"><title>' + esc(f.name) + '</title>' + esc(label) + '</text>';
        }
      });
      out += '<g id="map-sel"></g>';
      svg.innerHTML = out;
      return { kind: 'linear', M, span, n, base, H };
    }

    function drawSelection() {
      const g = svg.querySelector('#map-sel');
      if (!g || !state.geo) return;
      const r = state.selection, geo = state.geo;
      if (!r || r.from === r.to) { g.innerHTML = ''; return; }
      let out = '';
      if (geo.kind === 'circular') {
        const parts = layout.intervals(r, geo.n);
        for (const [a, b] of parts) {
          // the wedge is drawn a little smaller and outlined with a thick round-cornered stroke, which rounds its corners
          const IN = 7, mid = geo.R + 25;
          let a1 = (a / geo.n) * TAU + IN / mid, a2 = (b / geo.n) * TAU - IN / mid;
          const r1 = geo.R - 40 + IN, r2 = geo.R + 90 - IN;
          if (a2 - a1 < 0.02) { const c = ((a + b) / 2 / geo.n) * TAU; a1 = c - 0.01; a2 = c + 0.01; }      // a short selection still shows, as a thin wedge
          const q = (rr, aa) => (geo.cx + rr * Math.sin(aa)) + ' ' + (geo.cy - rr * Math.cos(aa));
          const large = a2 - a1 > Math.PI ? 1 : 0;
          out += '<path class="map-selection" d="M' + q(r2, a1) + 'A' + r2 + ' ' + r2 + ' 0 ' + large + ' 1 ' + q(r2, a2) + 'L' + q(r1, a2) + 'A' + r1 + ' ' + r1 + ' 0 ' + large + ' 0 ' + q(r1, a1) + 'Z"/>';
        }
      } else {
        const x = p => geo.M + (p / geo.n) * geo.span;
        const w = x(r.to) - x(r.from);
        out += w > 16 ? '<rect class="map-selection" x="' + f1(x(r.from) + 7) + '" y="47" width="' + f1(w - 14) + '" height="' + (geo.H - 64) + '"/>'
          : '<rect class="map-selection" style="stroke-width:0" rx="3" x="' + f1(x(r.from)) + '" y="40" width="' + f1(Math.max(2, w)) + '" height="' + (geo.H - 50) + '"/>';
      }
      g.innerHTML = out;
    }

    // ── pointer interaction ──
    function posAt(ev) {
      const geo = state.geo;
      const m = svg.getScreenCTM();
      if (!geo || !m) return 0;
      const pt = svg.createSVGPoint();
      pt.x = ev.clientX; pt.y = ev.clientY;
      const q = pt.matrixTransform(m.inverse());
      if (geo.kind === 'circular') {
        let a = Math.atan2(q.x - geo.cx, -(q.y - geo.cy));
        if (a < 0) a += TAU;
        return Math.round((a / TAU) * geo.n) % geo.n;
      }
      return Math.max(0, Math.min(geo.n, Math.round(((q.x - geo.M) / geo.span) * geo.n)));
    }

    let drag = null;
    svg.addEventListener('pointerdown', ev => {
      const doc = state.doc;
      if (!doc || ev.button !== 0) return;
      const fe = ev.target.closest('[data-fid]'), se = ev.target.closest('[data-site]');
      if (fe) {
        const f = doc.features.find(x => x.id === Number(fe.getAttribute('data-fid')));
        if (f) {
          const parts = f.locations;
          const range = parts.length === 1 ? { from: parts[0].from, to: parts[0].to } : { from: Math.min(...parts.map(p => p.from)), to: Math.max(...parts.map(p => p.to)) };
          onSelect(range, { feature: f, shift: ev.shiftKey });
        }
        return;
      }
      if (se) {
        const s = state.sites[Number(se.getAttribute('data-site'))];
        if (s) onSelect({ from: Math.max(0, s.pos), to: Math.max(0, s.pos) }, { site: s, shift: ev.shiftKey });
        return;
      }
      svg.setPointerCapture(ev.pointerId);
      drag = { start: posAt(ev), moved: false };
    });
    // A double press opens the editor. It is timed here from the presses themselves (same spot, twice, within half a second) because
    // the first press redraws the view, and after a redraw a browser may never send 'dblclick'.
    let lastPress = null;
    svg.addEventListener('pointerdown', ev => {
      if (ev.button !== 0) return;
      const fe = ev.target.closest && ev.target.closest('[data-fid]'), now = Date.now();
      if (lastPress && lastPress.fid != null && now - lastPress.t < 500 && Math.hypot(ev.clientX - lastPress.x, ev.clientY - lastPress.y) < 8) {
        const id = lastPress.fid; lastPress = null;
        if (opts && opts.onEditFeature) { ev.preventDefault(); ev.stopPropagation(); opts.onEditFeature(id); }
        return;
      }
      lastPress = { t: now, x: ev.clientX, y: ev.clientY, fid: fe ? Number(fe.getAttribute('data-fid')) : null };
    }, true);
    svg.addEventListener('pointermove', ev => {
      if (!drag) return;
      const p = posAt(ev);
      if (p === drag.start && !drag.moved) return;
      drag.moved = true;
      onSelect({ from: Math.min(drag.start, p), to: Math.max(drag.start, p) }, {});
    });
    svg.addEventListener('pointercancel', () => { drag = null; });
    svg.addEventListener('pointerup', ev => {
      if (!drag) return;
      if (!drag.moved) onSelect(null, {});
      drag = null;
    });

    return {
      setDoc(doc) { state.doc = doc; state.selection = null; draw(); },
      // bigger than the window, scrolling: 1 fits the window, 2 is twice the size
      setZoom(z) {
        const k = Math.max(1, Math.min(4, CloneBio.numfmt.num(z) || 1));
        svg.style.width = svg.style.height = (k * 100) + '%';
        // keep the middle of the map in view rather than the top-left corner
        container.scrollLeft = (container.scrollWidth - container.clientWidth) / 2;
        container.scrollTop = (container.scrollHeight - container.clientHeight) / 2;
      },
      capNote() { return state.capped ? 'Top ' + MAX_SITES + ' sites shown; ' + CAP_NOTE : ''; },
      setTracks(list) { state.tracks = list || []; draw(); },
      setShow(show) { state.show = Object.assign({}, state.show, show); draw(); },
      // The drawing as a PNG: colours and fonts are written into a copy of it so it looks the same outside the page.
      toPng(scale) {
        return new Promise((resolve, reject) => {
          try {
            const vb = svg.viewBox.baseVal, k = scale || 2, w = Math.round(vb.width * k), h = Math.round(vb.height * k);
            const copy = svg.cloneNode(true);
            const src = svg.querySelectorAll('*'), dst = copy.querySelectorAll('*');
            const props = ['fill', 'stroke', 'stroke-width', 'font-family', 'font-size', 'font-weight', 'text-decoration', 'opacity', 'stroke-linejoin', 'fill-opacity'];
            src.forEach((el, i) => { const cs = getComputedStyle(el); let st = ''; for (const p of props) st += p + ':' + cs.getPropertyValue(p) + ';'; dst[i].setAttribute('style', st); dst[i].removeAttribute('class'); });
            const sel = copy.querySelector('#map-sel'); if (sel) sel.remove();
            copy.setAttribute('xmlns', 'http://www.w3.org/2000/svg'); copy.setAttribute('width', w); copy.setAttribute('height', h);
            const bg = getComputedStyle(container).backgroundColor, paper = (!bg || bg === 'rgba(0, 0, 0, 0)') ? getComputedStyle(document.body).backgroundColor : bg;
            const img = new Image();
            img.onload = () => {
              const c = document.createElement('canvas'); c.width = w; c.height = h;
              const x = c.getContext('2d'); x.fillStyle = paper; x.fillRect(0, 0, w, h); x.drawImage(img, 0, 0, w, h);
              c.toBlob(async b => { if (!b) reject(new Error('Could not make the picture.')); else resolve(new Uint8Array(await b.arrayBuffer())); }, 'image/png');
            };
            img.onerror = () => reject(new Error('Could not make the picture.'));
            img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(copy));
          } catch (e) { reject(e); }
        });
      },
      setMarked(positions) { state.marked = new Set(positions || []); for (const t of svg.querySelectorAll('.map-site')) { const st = state.sites[Number(t.getAttribute('data-site'))]; t.classList.toggle('marked', !!st && state.marked.has(st.pos)); } },
      refit() { draw(); },
      // a long list is cut to the 50 most useful sites (the rarest cutters first) so the map stays readable
      setSites(sites) {
        const all = sites || [];
        state.capped = all.length > MAX_SITES;
        if (state.capped) {
          const keep = new Set(all.map((s, i) => i).sort((a, b) => (all[a].count || 1) - (all[b].count || 1) || a - b).slice(0, MAX_SITES));
          state.sites = all.filter((s, i) => keep.has(i));
        } else state.sites = all;
        draw();
      },
      setSelection(r) { state.selection = r; drawSelection(); },
      destroy() { svg.remove(); container.classList.remove('mapview'); }
    };
  }

  (root.CloneBio.views = root.CloneBio.views || {}).createMapView = createMapView;
})(self);
