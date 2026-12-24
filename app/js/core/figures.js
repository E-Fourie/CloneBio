// @ts-check
// Figures for saving and printing (Wave 1 spec 07, S9): the map, the rows and the gel as scenes (see scene.js), ready to be written as SVG or PDF.
// These are drawn from the document's numbers, not from the screen, so a figure comes out the same size whatever the window is, and every name,
// number and label is real text. Nothing here touches the page.
//
//   figures.mapScene(doc, { sites, palette, width, primers }) -> scene
//   figures.rowsPages(doc, { fit: one tall page, for SVG; perRow, group, translations, complement, palette, pageWidth, pageHeight, margin }) -> { pages: [scene], info: { rows, perRow, fontSize, scaled } }
//   figures.gelScene({ lanes, percent, stain, ladderLabels, spread, exposure }) -> scene
//   figures.reportScene(report) -> scene     a gel or blot report as text (benchreport.build), wrapped to the page
//   figures.dotPlotScene(spec) / figures.curveScene(spec) -> scene   charts that show every point (see charts.js)
//   sites: [{ name, pos, count }]; palette: 'standard' | 'safe' (a11y.js)
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('layout'), load('scene'), load('rows'), load('a11y'), load('gel'), load('charts'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).figures = api;
})(typeof self !== 'undefined' ? self : this, function (dna, layout, S, rows, a11y, gel, charts) {
  const TAU = Math.PI * 2;
  const INK = '#1c2430', MUTED = '#5d6877', LINE = '#98a2b0', OUTLINE = '#4a5565', PRIMER = '#3f7d3a';
  const fmt = v => Number(v).toLocaleString('en-US');
  const clip = (s, k) => (String(s).length > k ? String(s).slice(0, Math.max(1, k - 1)) + '…' : String(s));
  const unit = doc => (doc.molecule === 'protein' ? 'aa' : 'bp');
  const featFill = (f, palette) => S.safeColour(a11y.paletteColour(palette, f.type) || f.color, '#b8bec6');
  const tipText = (f, n) => a11y.describeFeature(f, n);
  const listed = doc => (doc.features || []).filter(f => f.type !== 'source' && f.locations && f.locations.length);
  const partsOf = (f, n) => { const out = []; for (const l of f.locations) for (const iv of layout.intervals(l, n)) out.push({ from: iv[0], to: Math.max(iv[1], iv[0] + 1), whole: l }); return out; };
  const widest = parts => parts.reduce((b, q) => (q.to - q.from > b.to - b.from ? q : b), parts[0]);
  const descOf = (doc, extra) => 'Map of ' + doc.name + ', ' + fmt(doc.seq.length) + ' ' + unit(doc) + (doc.molecule === 'protein' ? '' : ', ' + (doc.circular ? 'circular' : 'linear')) + ', ' + listed(doc).length + ' annotations' + (extra || '') + '.';

  // ── the map ──
  // An annular sector from angle a0 to a1 (radians, clockwise from the top) between radii r0 and r1, with an arrow head at one end when `tip` is 'end' or 'start'.
  function sector(cx, cy, r0, r1, a0, a1, tip, head) {
    const P = (r, a) => [cx + r * Math.sin(a), cy - r * Math.cos(a)];
    const rm = (r0 + r1) / 2, d = [];
    const e0 = tip === 'start' ? a0 + head : a0, e1 = tip === 'end' ? a1 - head : a1;
    d.push(['M'].concat(P(r1, e0)));
    d.push(...S.arc(cx, cy, r1, e0, e1));
    if (tip === 'end') { d.push(['L'].concat(P(rm, a1))); d.push(['L'].concat(P(r0, e1))); } else d.push(['L'].concat(P(r0, e1)));
    // back along the inner edge
    const back = S.arc(cx, cy, r0, e1, e0).map(c => c);
    d.push(...back);
    if (tip === 'start') { d.push(['L'].concat(P(rm, a0))); d.push(['L'].concat(P(r1, e0))); }
    d.push(['Z']);
    return d;
  }

  function mapScene(doc, opts) {
    const o = Object.assign({ sites: [], palette: 'standard', primers: true, width: 0 }, opts || {});
    const n = doc.seq.length, items = [];
    const feats = listed(doc).filter(f => o.primers || f.type !== 'primer_bind');
    const title = (y) => { items.push({ t: 'text', x: 24, y, s: clip(doc.name, 60), size: 18, bold: true, fill: INK }); items.push({ t: 'text', x: 24, y: y + 20, s: fmt(n) + ' ' + unit(doc) + (doc.molecule === 'protein' ? '' : ' · ' + (doc.circular ? 'circular' : 'linear')), size: 12, fill: MUTED }); };
    if (!n) return { width: 400, height: 120, title: doc.name, description: descOf(doc), items: [{ t: 'text', x: 24, y: 40, s: doc.name + ' has no sequence yet.', size: 14, fill: INK }] };
    const sites = (o.sites || []).filter(s => Number.isFinite(s.pos));
    const siteText = s => s.name + ' (' + fmt(s.pos) + ')';

    if (doc.circular) {
      const lanes = feats.length ? layout.assignLanes(feats.map(f => ({ parts: f.locations })), n) : [];
      const laneCount = lanes.length ? Math.max(...lanes) + 1 : 1;
      const R = 190, band = 20, laneW = 26, labelPad = 150;
      const outer = R + (laneCount - 1) * laneW + band / 2 + 14;
      const W = Math.round(2 * (outer + labelPad)), H = Math.round(2 * outer + 150), cx = W / 2, cy = 70 + outer + 20;
      const P = (r, a) => [cx + r * Math.sin(a), cy - r * Math.cos(a)];
      const ang = p => (p / n) * TAU;
      title(30);
      items.push({ t: 'circle', cx, cy, r: R, fill: 'none', stroke: INK, sw: 3 });
      // ruler inside the ring
      const step = layout.tickStep(n, 12);
      for (let p = 0; p < n; p += step) {
        const a = ang(p), p0 = P(R - 14, a), p1 = P(R - 8, a);
        items.push({ t: 'line', x1: p0[0], y1: p0[1], x2: p1[0], y2: p1[1], stroke: LINE, sw: 1 });
        if (p > 0) { const q = P(R - 26, a); items.push({ t: 'text', x: q[0], y: q[1] + 3.5, s: fmt(p), size: 9.5, anchor: 'middle', fill: MUTED }); }
      }
      items.push({ t: 'text', x: cx, y: cy - 4, s: clip(doc.name, 28), size: 15, bold: true, anchor: 'middle', fill: INK });
      items.push({ t: 'text', x: cx, y: cy + 16, s: fmt(n) + ' ' + unit(doc), size: 12, anchor: 'middle', fill: MUTED });
      // annotations in lanes outside the ring, then their names in columns on each side
      const labels = [];
      feats.forEach((f, i) => {
        const r = R + lanes[i] * laneW, r0 = r - band / 2, r1 = r + band / 2, parts = partsOf(f, n), tipPart = f.locations[f.locations.length - 1];
        const fill = f.type === 'primer_bind' ? PRIMER : featFill(f, o.palette);
        for (const q of parts) {
          let a0 = ang(q.from), a1 = ang(q.to);
          if (a1 - a0 < 0.004) a1 = a0 + 0.004;
          if (a1 - a0 > TAU - 0.004) a1 = a0 + TAU - 0.004;
          const isTip = f.strand !== 0 && q.whole === tipPart;
          items.push({ t: 'path', d: sector(cx, cy, r0, r1, a0, a1, isTip ? (f.strand > 0 ? 'end' : 'start') : null, Math.min(18 / r, (a1 - a0) * 0.7)), fill, stroke: OUTLINE, sw: 0.8, title: tipText(f, n) });
        }
        const w = widest(parts);
        labels.push({ f, a: ang((w.from + w.to) / 2), r1 });
      });
      const sideX = outer + 24;
      const place = (list, side) => {
        const sorted = list.slice().sort((p, q) => P(1, p.a)[1] - P(1, q.a)[1]);
        const ys = layout.packColumn(sorted.map(l => cy - Math.cos(l.a) * (outer * 0.8)), 15);
        sorted.forEach((l, k) => {
          const from = P(l.r1 || R, l.a), x = cx + side * sideX, y = ys[k];
          items.push({ t: 'line', x1: from[0], y1: from[1], x2: x - side * 4, y2: y - 3, stroke: LINE, sw: 0.7 });
          items.push({ t: 'text', x, y, s: l.text, size: 11, anchor: side > 0 ? 'start' : 'end', fill: l.site ? '#1d5fa8' : INK, bold: !!l.site, title: l.title });
        });
      };
      const all = labels.map(l => ({ a: l.a, r1: l.r1 + band / 2, text: clip(l.f.name, 26), title: tipText(l.f, n) })).concat(sites.map(s => ({ a: ang(s.pos), r1: R + 3, text: siteText(s), site: true, title: s.name + ' cuts after base ' + fmt(s.pos) })));
      place(all.filter(l => Math.sin(l.a) >= 0), 1);
      place(all.filter(l => Math.sin(l.a) < 0), -1);
      return { width: W, height: H, title: doc.name + ' map', description: descOf(doc, sites.length ? ', ' + sites.length + ' enzyme sites' : ''), items };
    }

    // linear
    const W = Math.max(640, o.width || 1000), M = 56, span = W - 2 * M, BAR = 20, LANE = 28, ROW = 16;
    const x = p => M + (p / n) * span, bpOf = px => (px * n) / span;
    const tw = (t, k) => S.textWidth(t, k || 11, 'sans');
    // enzyme labels on the lowest row where they do not touch
    const order = sites.map(s => ({ s, x: x(s.pos), w: tw(siteText(s), 11) + 8 })).sort((p, q) => p.x - q.x);
    const rowEnd = [];
    order.forEach(q => { let r = 0; while (rowEnd[r] !== undefined && rowEnd[r] > q.x - 4) r++; q.row = r; rowEnd[r] = q.x + q.w; });
    const siteRows = rowEnd.length, base = 70 + siteRows * ROW + 24;
    const fl = feats.filter(f => f.type !== 'primer_bind'), pl = feats.filter(f => f.type === 'primer_bind');
    const info = f => { const parts = partsOf(f, n), w = widest(parts), width = x(w.to) - x(w.from), label = clip(f.name, 30), lw = tw(label) + 10, fits = width > lw + 8, flip = x(w.to) + lw > W - 6; return { f, parts, w, fits, label, lw, flip, extent: fits ? [] : flip ? [{ from: Math.max(0, w.from - bpOf(lw)), to: w.from }] : [{ from: w.to, to: Math.min(n, w.to + bpOf(lw)) }] }; };
    const fi = fl.map(info), pi = pl.map(info);
    const fLane = fi.length ? layout.assignLanes(fi.map(q => ({ parts: q.parts.map(p => ({ from: p.from, to: p.to })).concat(q.extent) })), n) : [];
    const pLane = pi.length ? layout.assignLanes(pi.map(q => ({ parts: q.parts.map(p => ({ from: p.from, to: p.to })).concat(q.extent.length ? q.extent : [{ from: q.w.to, to: Math.min(n, q.w.to + bpOf(q.lw)) }]) })), n) : [];
    const pRows = pi.length ? Math.max(...pLane) + 1 : 0, fRows = fi.length ? Math.max(...fLane) + 1 : 0;
    const primerTop = base + 34, featTop = primerTop + pRows * 16 + (pRows ? 12 : 4), H = featTop + fRows * LANE + 40;
    title(30);
    items.push({ t: 'line', x1: M, y1: base, x2: W - M, y2: base, stroke: INK, sw: 3 });
    const step = layout.tickStep(n, 12);
    for (let p = 0; p <= n; p += step) { items.push({ t: 'line', x1: x(p), y1: base + 2, x2: x(p), y2: base + 8, stroke: LINE, sw: 1 }); items.push({ t: 'text', x: x(p), y: base + 21, s: fmt(p), size: 9.5, anchor: 'middle', fill: MUTED }); }
    order.forEach(q => { const y = base - 14 - q.row * ROW; items.push({ t: 'line', x1: q.x, y1: base - 2, x2: q.x, y2: y + 2, stroke: LINE, sw: 0.8 }); items.push({ t: 'text', x: q.x + 3, y: y + 3, s: siteText(q.s), size: 11, bold: q.s.count === 1, fill: '#1d5fa8', title: q.s.name }); });
    const bar = (q, y, fill, h, thin) => {
      const tipPart = q.f.locations[q.f.locations.length - 1];
      for (const p of q.parts) {
        const x1 = x(p.from), x2 = Math.max(x(p.to), x1 + 2), isTip = q.f.strand !== 0 && p.whole === tipPart, head = Math.min(thin ? 7 : 12, (x2 - x1) * 0.6), mid = y + h / 2;
        let d;
        if (isTip && q.f.strand > 0) d = [['M', x1, y], ['L', x2 - head, y], ['L', x2, mid], ['L', x2 - head, y + h], ['L', x1, y + h], ['Z']];
        else if (isTip && q.f.strand < 0) d = [['M', x2, y], ['L', x1 + head, y], ['L', x1, mid], ['L', x1 + head, y + h], ['L', x2, y + h], ['Z']];
        else d = [['M', x1, y], ['L', x2, y], ['L', x2, y + h], ['L', x1, y + h], ['Z']];
        items.push({ t: 'path', d, fill, stroke: OUTLINE, sw: 0.8, title: tipText(q.f, n) });
      }
    };
    pi.forEach((q, i) => { const y = primerTop + pLane[i] * 16; bar(q, y + 3, PRIMER, 6, true); items.push({ t: 'text', x: q.flip ? x(q.w.from) - 6 : x(q.w.to) + 6, y: y + 10, s: q.label, size: 10, anchor: q.flip ? 'end' : 'start', fill: PRIMER }); });
    fi.forEach((q, i) => {
      const y = featTop + fLane[i] * LANE, fill = featFill(q.f, o.palette);
      bar(q, y, fill, BAR, false);
      if (q.fits) items.push({ t: 'text', x: (x(q.w.from) + x(q.w.to)) / 2, y: y + BAR / 2 + 4, s: q.label, size: 11, anchor: 'middle', fill: a11y.inkOn(fill) });
      else items.push({ t: 'text', x: q.flip ? x(q.w.from) - 6 : x(q.w.to) + 6, y: y + BAR / 2 + 4, s: q.label, size: 11, anchor: q.flip ? 'end' : 'start', fill: INK });
    });
    return { width: W, height: H, title: doc.name + ' map', description: descOf(doc, sites.length ? ', ' + sites.length + ' enzyme sites' : ''), items };
  }

  // ── the rows ──
  function rowsPages(doc, opts) {
    const o = Object.assign({ perRow: rows.DEFAULT_PER_ROW, group: 10, translations: true, complement: false, palette: 'standard', pageWidth: 794, pageHeight: 1123, margin: 48 }, opts || {});
    const model = rows.buildModel(doc, { perRow: o.perRow, group: o.group, translations: o.translations, complement: o.complement });
    const perRow = model.perRow, groups = o.group > 0 ? Math.floor((perRow - 1) / o.group) : 0;
    const digits = String(Math.max(1, model.n)).length + (model.n >= 1000 ? Math.floor((String(model.n).length - 1) / 3) : 0);
    // the font is as large as 11 px, and smaller when the line would not fit the page
    const avail = o.pageWidth - 2 * o.margin;
    let fontSize = 11, cw = 0.6 * fontSize;
    const need = (fs) => (digits + 2) * 0.6 * fs + (perRow + groups) * 0.6 * fs;
    if (need(fontSize) > avail) fontSize = Math.max(3, Math.floor((avail / need(1)) * 10) / 10);
    cw = 0.6 * fontSize;
    const gutter = (digits + 2) * cw, x0 = o.margin + gutter;
    const colX = c => x0 + (c + (o.group > 0 ? Math.floor(c / o.group) : 0)) * cw;
    const k = fontSize / 11;
    const sizes = { base: 18 * k, comp: 16 * k, featureLane: 15 * k, transLane: 15 * k, gap: 10 * k };
    const headH = 44, pageH = o.pageHeight - 2 * o.margin - headH;
    const pageList = model.rowCount ? rows.pages(model, sizes, o.fit ? 1e9 : pageH) : [];
    const pages = [];
    const make = (p, index, count) => {
      const items = [];
      items.push({ t: 'text', x: o.margin, y: o.margin + 14, s: clip(doc.name, 70), size: 14, bold: true, fill: INK });
      items.push({ t: 'text', x: o.margin, y: o.margin + 32, s: fmt(model.n) + ' ' + unit(doc) + ' · ' + perRow + ' per line' + (count > 1 ? ' · page ' + (index + 1) + ' of ' + count : ''), size: 10, fill: MUTED });
      let y = o.margin + headH;
      if (p) for (let i = p.first; i <= p.last; i++) {
        const r = model.row(i);
        // annotation lanes first, then the bases, then the amino acids
        const fTop = y;
        for (const f of r.features) {
          const bx = colX(f.c0), bw = colX(f.c1 - 1) + cw - bx, by = fTop + f.lane * sizes.featureLane, h = sizes.featureLane - 3 * k, fill = featFill(f, o.palette);
          const head = Math.min(6 * k, bw * 0.5), tipOn = f.strand > 0 && f.endsHere, tipBack = f.strand < 0 && f.startsHere;
          const d = tipOn ? [['M', bx, by], ['L', bx + bw - head, by], ['L', bx + bw, by + h / 2], ['L', bx + bw - head, by + h], ['L', bx, by + h], ['Z']]
            : tipBack ? [['M', bx + bw, by], ['L', bx + head, by], ['L', bx, by + h / 2], ['L', bx + head, by + h], ['L', bx + bw, by + h], ['Z']]
              : [['M', bx, by], ['L', bx + bw, by], ['L', bx + bw, by + h], ['L', bx, by + h], ['Z']];
          items.push({ t: 'path', d, fill, stroke: OUTLINE, sw: 0.6, title: f.type + ' ' + f.name });
          const label = (f.startsHere ? '' : '< ') + f.name, fit = Math.floor((bw - 4) / (0.6 * Math.max(5, fontSize - 1)));
          if (fit >= 2) items.push({ t: 'text', x: bx + 2, y: by + h - 2.5 * k, s: clip(label, fit), size: Math.max(4, fontSize - 1.5), fill: a11y.inkOn(fill) });
        }
        y = fTop + r.featureLanes * sizes.featureLane;
        const baseY = y + 13 * k;
        items.push({ t: 'text', x: o.margin + gutter - cw * 1.5, y: baseY, s: fmt(r.from + 1), size: fontSize, anchor: 'end', fill: MUTED, font: 'mono' });
        const spaced = s => (o.group > 0 ? s.replace(new RegExp('(.{' + o.group + '})(?=.)', 'g'), '$1 ') : s);
        items.push({ t: 'text', x: x0, y: baseY, s: spaced(r.seq), size: fontSize, font: 'mono', fill: INK });
        y += sizes.base;
        if (model.complement) { items.push({ t: 'text', x: x0, y: y + 11 * k, s: spaced(r.comp), size: fontSize, font: 'mono', fill: MUTED }); y += sizes.comp; }
        for (const t of r.translations) {
          const ty = y + t.lane * sizes.transLane + 11 * k;
          for (const c of t.codons) items.push({ t: 'text', x: colX(c.col) + cw / 2, y: ty, s: c.aa, size: fontSize, font: 'mono', anchor: 'middle', fill: c.aa === '*' ? '#a12c2c' : INK });
        }
        y += r.translationLanes * sizes.transLane + sizes.gap;
      }
      return { width: o.pageWidth, height: o.fit ? Math.max(120, y + o.margin) : o.pageHeight, title: doc.name + ' rows' + (count > 1 ? ', page ' + (index + 1) : ''), description: 'Rows of ' + doc.name + ', ' + perRow + ' ' + unit(doc) + ' per line.', items };
    };
    if (!pageList.length) pages.push(make(null, 0, 1));
    pageList.forEach((p, i) => pages.push(make(p, i, pageList.length)));
    return { pages, info: { rows: model.rowCount, perRow, fontSize, scaled: fontSize < 11, pages: pages.length } };
  }

  // ── the gel ──
  const STAINS = { white: { bg: '#10131a', well: '#050607', band: [236, 240, 245] }, orange: { bg: '#120d0a', well: '#050303', band: [255, 156, 84] }, ink: { bg: '#eeeee9', well: '#c9c9c2', band: [28, 32, 40] } };
  const hexOf = c => '#' + c.map(v => Math.round(v).toString(16).padStart(2, '0')).join('');
  function headings(lanes) { let k = 0; return lanes.map(l => (l.kind === 'ladder' ? 'MW' : l.empty ? '' : String(++k))); }
  function wrapText(text, maxW, size) {
    const words = String(text).split(/\s+/).filter(Boolean), out = [];
    let line = '';
    for (const w of words) {
      const t = line ? line + ' ' + w : w;
      if (S.textWidth(t, size, 'sans') <= maxW) { line = t; continue; }
      if (line) out.push(line);
      line = w;
    }
    if (line) out.push(line);
    return out.length ? out : [''];
  }
  function gelScene(g) {
    const LANE_W = 60, PAD_L = 76, PAD_R = 76, PAD_T = 54, GEL_H = 400, MIN_LANES = 6, MIN_W = 380, KEY_LINE = 17;
    const st = STAINS[g.stain] || STAINS.white, percent = g.percent || 1;
    const padded = (g.lanes || []).slice();
    while (padded.length < MIN_LANES) padded.push({ label: '', kind: 'sample', bands: [], empty: true });
    const lanes = gel.layout(padded, percent, g.spread).map((l, i) => Object.assign(l, { empty: !!padded[i].empty })), heads = headings(lanes);
    const W = Math.max(MIN_W, PAD_L + lanes.length * LANE_W + PAD_R), slabX = Math.round((W - lanes.length * LANE_W) / 2);
    const key = lanes.map((l, i) => ({ head: heads[i], lines: wrapText(l.label || (l.kind === 'ladder' ? 'Ladder' : 'Sample'), W - 36 - 30, 12) })).filter((k, i) => !lanes[i].empty);
    const keyLines = key.reduce((t, k) => t + k.lines.length, 0), gelTop = PAD_T, gelBottom = PAD_T + GEL_H, keyTop = gelBottom + 38, H = keyTop + keyLines * KEY_LINE + 36;
    const items = [];
    const x0 = slabX - 14, x1 = slabX + lanes.length * LANE_W + 14, y0 = gelTop - 26, y1 = gelBottom + 10;
    items.push({ t: 'rect', x: x0, y: y0, w: x1 - x0, h: y1 - y0, rx: 8, fill: st.bg });
    const first = lanes.findIndex(l => l.kind === 'ladder'), last = lanes.map(l => l.kind).lastIndexOf('ladder');
    lanes.forEach((lane, i) => {
      const lx = slabX + i * LANE_W;
      if (heads[i]) items.push({ t: 'text', x: lx + LANE_W / 2, y: y0 - 8, s: heads[i], size: 13, bold: true, anchor: 'middle', fill: INK });
      items.push({ t: 'rect', x: lx + 6, y: gelTop - 20, w: LANE_W - 12, h: 14, rx: 3, fill: st.well });
      for (const b of lane.bands) {
        const y = gelTop + b.y * GEL_H, inten = Math.max(0, Math.min(1, (b.intensity == null ? 0.75 : b.intensity) * (g.exposure || 1))), t = 2 + 3.2 * Math.max(0, Math.min(1, b.intensity == null ? 0.75 : b.intensity)), alpha = Math.min(1, 0.25 + 0.75 * Math.pow(inten, 0.8));
        const where = (heads[i] === 'MW' ? 'ladder' : 'lane ' + heads[i]);
        items.push({ t: 'rect', x: lx + 5, y: y - t, w: LANE_W - 10, h: 2 * t, rx: t, fill: hexOf(st.band), opacity: 0.18 * alpha });
        items.push({ t: 'rect', x: lx + 8, y: y - t / 2, w: LANE_W - 16, h: t, rx: t / 2, fill: hexOf(st.band), opacity: alpha, title: fmt(b.size) + ' bp' + ((b.count || 1) > 1 ? ' (x' + b.count + ')' : '') + ' · ' + where });
      }
      if (g.ladderLabels !== false && lane.kind === 'ladder' && (i === first || i === last)) {
        let lastY = -99;
        for (const b of lane.bands) {
          const y = gelTop + b.y * GEL_H;
          if (y - lastY < 11) continue;
          lastY = y;
          items.push({ t: 'text', x: i === first ? x0 - 6 : x1 + 6, y: y + 3.5, s: fmt(b.size), size: 10.5, anchor: i === first ? 'end' : 'start', fill: MUTED });
        }
      }
    });
    let ky = keyTop;
    for (const k of key) {
      items.push({ t: 'text', x: 18, y: ky, s: k.head, size: 12, bold: true, fill: INK });
      for (const line of k.lines) { items.push({ t: 'text', x: 48, y: ky, s: line, size: 12, fill: INK }); ky += KEY_LINE; }
    }
    items.push({ t: 'text', x: 18, y: H - 12, s: percent + '% agarose · simulated; sizes in bp', size: 11, fill: MUTED });
    const nb = lanes.reduce((t, l) => t + l.bands.length, 0);
    return { width: W, height: H, title: 'Simulated gel, ' + percent + '% agarose', description: 'Simulated agarose gel with ' + key.length + ' lanes and ' + nb + ' bands.', items };
  }

  // ── a report: sections of wrapped text (Wave 2 slice C, B10) ──
  function reportScene(report) {
    const W = 680, PAD = 28, SIZE = 11.5, LINE = 16, items = [], maxW = W - 2 * PAD;
    let y = PAD + 18;
    items.push({ t: 'text', x: PAD, y, s: clip(report.title, 80), size: 18, bold: true, fill: INK }); y += 26;
    for (const sec of report.sections) {
      y += 8; items.push({ t: 'text', x: PAD, y, s: sec.heading, size: 13, bold: true, fill: INK }); y += LINE + 2;
      for (const line of sec.lines) for (const part of wrapText(line, maxW, SIZE)) { items.push({ t: 'text', x: PAD, y, s: part, size: SIZE, fill: INK }); y += LINE; }
    }
    return { width: W, height: y + PAD, title: report.title, description: 'Report of a gel or blot measurement with ' + report.sections.length + ' sections.', items };
  }

  // charts for papers (core/charts.js): every value drawn as a point
  const dotPlotScene = spec => charts.dotPlot(spec), curveScene = spec => charts.curvePlot(spec);
  return { mapScene, rowsPages, gelScene, reportScene, dotPlotScene, curveScene, sector, headings };
});
