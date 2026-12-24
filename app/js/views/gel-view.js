// Gel picture: lanes of bands on a simulated agarose gel, drawn on a canvas.
//
//   const g = CloneBio.views.createGelCanvas(container);
//   g.setGel({ lanes, percent, stain, ladderLabels, spread (1 = normal), exposure (1 = normal) });
//     lanes: [{ label, kind: 'ladder' | 'sample', bands: [{ size, count, intensity }] }]
//     stain: 'white' | 'orange' | 'ink'
//   g.toPng()  -> Promise<Uint8Array>
//   g.destroy()
//
// Above each lane the picture shows only "MW" (a ladder) or a lane number (a sample). What each lane is
// goes in a key under the gel, so nothing is rotated, overlapped or cut off. Hovering a band shows its size.
(function (root) {
  const gel = root.CloneBio.gel;
  const fmtNum = n => CloneBio.numfmt.format(n);

  const STAINS = {
    white: { bg: ['#14171c', '#0b0d10'], well: '#050607', band: [236, 240, 245], glow: true },
    orange: { bg: ['#17110d', '#0c0806'], well: '#050303', band: [255, 156, 84], glow: true },
    ink: { bg: ['#f2f2ee', '#e4e4de'], well: '#c9c9c2', band: [28, 32, 40], glow: false }
  };

  const LANE_W = 60, PAD_L = 76, PAD_R = 76, PAD_T = 54, GEL_H = 400, MIN_W = 380;
  const KEY_LINE = 17, KEY_GAP = 26;

  // Lane headings: ladders say "MW", samples are numbered 1, 2, 3 in the order they appear.
  const MIN_LANES = 6;
  function headings(lanes) {
    let n = 0;
    return lanes.map(l => (l.kind === 'ladder' ? 'MW' : l.empty ? '' : String(++n)));
  }

  function createGelCanvas(container) {
    container.classList.add('gelcanvas');
    const canvas = document.createElement('canvas');
    canvas.className = 'gel-canvas';
    const tip = document.createElement('div');
    tip.className = 'gel-tip';
    tip.hidden = true;
    container.append(canvas, tip);
    let current = null, rects = [];

    function roundRect(ctx, x, y, w, h, r) {
      const rr = Math.min(r, w / 2, h / 2);
      ctx.beginPath();
      ctx.moveTo(x + rr, y); ctx.arcTo(x + w, y, x + w, y + h, rr); ctx.arcTo(x + w, y + h, x, y + h, rr); ctx.arcTo(x, y + h, x, y, rr); ctx.arcTo(x, y, x + w, y, rr); ctx.closePath();
    }

    // Splits text into lines no wider than maxW, breaking at spaces (and inside a word only if it is too long).
    function wrap(ctx, text, maxW) {
      const words = String(text).split(/\s+/).filter(Boolean), lines = [];
      let line = '';
      for (const w of words) {
        const tryLine = line ? line + ' ' + w : w;
        if (ctx.measureText(tryLine).width <= maxW) { line = tryLine; continue; }
        if (line) lines.push(line);
        let rest = w;
        while (ctx.measureText(rest).width > maxW && rest.length > 1) {
          let k = rest.length - 1;
          while (k > 1 && ctx.measureText(rest.slice(0, k)).width > maxW) k--;
          lines.push(rest.slice(0, k)); rest = rest.slice(k);
        }
        line = rest;
      }
      if (line) lines.push(line);
      return lines.length ? lines : [''];
    }

    // Text outside the gel slab follows the page theme on screen; a saved picture always gets a white
    // background with dark text so it reads anywhere.
    function textColors(forExport) {
      if (forExport) return { ink: '#1c2430', muted: '#5d6877', bg: '#ffffff' };
      const cs = getComputedStyle(canvas);
      return { ink: cs.getPropertyValue('--ink').trim() || '#1c2430', muted: cs.getPropertyValue('--muted').trim() || '#5d6877', bg: null };
    }

    function render(scale, forExport) {
      const g = current;
      const T = textColors(forExport), S = STAINS[g.stain] || STAINS.white;
      // a gel always shows at least MIN_LANES wells; lanes with nothing in them are left empty
      const padded = g.lanes.slice();
      while (padded.length < MIN_LANES) padded.push({ label: '', kind: 'sample', bands: [], empty: true });
      const lanes = gel.layout(padded, g.percent, g.spread).map((l, i) => Object.assign(l, { empty: !!padded[i].empty })), heads = headings(lanes);
      const ctx = canvas.getContext('2d');
      const w = Math.max(MIN_W, PAD_L + lanes.length * LANE_W + PAD_R);
      const slabX = Math.round((w - lanes.length * LANE_W) / 2);       // lanes are centred in the picture
      // the key under the gel: one entry per lane, wrapped to the picture's width
      ctx.font = '12px system-ui, sans-serif';
      const keyX = 18, keyW = w - 36, indent = 30;
      const key = lanes.map((l, i) => ({ head: heads[i], lines: wrap(ctx, l.label || (l.kind === 'ladder' ? 'Ladder' : 'Sample'), keyW - indent) })).filter((k, i) => !lanes[i].empty);
      const keyLines = key.reduce((t, k) => t + k.lines.length, 0);
      const gelTop = PAD_T, gelBottom = PAD_T + GEL_H;
      const keyTop = gelBottom + KEY_GAP + 12;
      const h = keyTop + keyLines * KEY_LINE + 36;

      canvas.width = Math.round(w * scale); canvas.height = Math.round(h * scale);
      canvas.style.width = w + 'px'; canvas.style.height = h + 'px';
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      ctx.clearRect(0, 0, w, h);
      if (T.bg) { ctx.fillStyle = T.bg; ctx.fillRect(0, 0, w, h); }

      // the gel slab
      const x0 = slabX - 14, x1 = slabX + lanes.length * LANE_W + 14, y0 = gelTop - 26, y1 = gelBottom + 10;
      const grad = ctx.createLinearGradient(0, y0, 0, y1);
      grad.addColorStop(0, S.bg[0]); grad.addColorStop(1, S.bg[1]);
      ctx.fillStyle = grad;
      roundRect(ctx, x0, y0, x1 - x0, y1 - y0, 8); ctx.fill();
      rects = [];
      const first = lanes.findIndex(l => l.kind === 'ladder'), last = lanes.map(l => l.kind).lastIndexOf('ladder');

      lanes.forEach((lane, i) => {
        const lx = slabX + i * LANE_W;
        // lane heading, above the well, outside the slab
        ctx.fillStyle = T.ink; ctx.font = '600 13px system-ui, sans-serif'; ctx.textAlign = 'center';
        ctx.fillText(heads[i], lx + LANE_W / 2, y0 - 8);
        // well
        ctx.fillStyle = S.well;
        roundRect(ctx, lx + 6, gelTop - 20, LANE_W - 12, 14, 3); ctx.fill();
        // bands
        for (const b of lane.bands) {
          const y = gelTop + b.y * GEL_H;
          const inten = Math.max(0, Math.min(1, b.intensity * (g.exposure || 1)));
          const t = 2 + 3.2 * Math.max(0, Math.min(1, b.intensity)), alpha = Math.min(1, 0.25 + 0.75 * Math.pow(inten, 0.8));
          const bx = lx + 8, bw = LANE_W - 16;
          ctx.save();
          if (S.glow) { ctx.shadowColor = 'rgba(' + S.band.join(',') + ',' + (0.55 * alpha) + ')'; ctx.shadowBlur = 5 + 9 * inten; }
          ctx.fillStyle = 'rgba(' + S.band.join(',') + ',' + alpha + ')';
          roundRect(ctx, bx, y - t / 2, bw, t, t / 2); ctx.fill();
          ctx.restore();
          rects.push({ x: bx, y: y - Math.max(t, 8) / 2, w: bw, h: Math.max(t, 8), lane: heads[i] === 'MW' ? 'ladder' : 'lane ' + heads[i], size: b.size, count: b.count || 1 });
        }
        // size labels beside the first and last ladder, outside the slab and level with each band
        if (g.ladderLabels && lane.kind === 'ladder' && (i === first || i === last)) {
          ctx.fillStyle = T.muted; ctx.font = '10.5px system-ui, sans-serif';
          const left = i === first;
          let lastY = -99;
          for (const b of lane.bands) {
            const y = gelTop + b.y * GEL_H;
            if (y - lastY < 11) continue;
            lastY = y;
            ctx.textAlign = left ? 'right' : 'left';
            ctx.fillText(fmtNum(b.size), left ? x0 - 6 : x1 + 6, y + 3.5);
          }
        }
      });

      // the key
      let ky = keyTop;
      ctx.textAlign = 'left';
      for (const k of key) {
        ctx.font = '600 12px system-ui, sans-serif'; ctx.fillStyle = T.ink;
        ctx.fillText(k.head, keyX, ky);
        ctx.font = '12px system-ui, sans-serif';
        for (const line of k.lines) { ctx.fillText(line, keyX + indent, ky); ky += KEY_LINE; }
      }
      // caption
      ctx.fillStyle = T.muted; ctx.font = '11px system-ui, sans-serif'; ctx.textAlign = 'left';
      ctx.fillText(g.percent + '% agarose · simulated; sizes in bp', keyX, h - 12);
    }

    canvas.addEventListener('pointermove', ev => {
      const box = canvas.getBoundingClientRect();
      const x = ev.clientX - box.left, y = ev.clientY - box.top;
      const hit = rects.find(r => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h);
      if (!hit) { tip.hidden = true; return; }
      tip.textContent = fmtNum(hit.size) + ' bp' + (hit.count > 1 ? ' (×' + hit.count + ')' : '') + ' · ' + hit.lane;
      tip.hidden = false;
      tip.style.left = Math.min(box.width - 150, x + 14) + 'px';
      tip.style.top = (y + 14) + 'px';
    });
    canvas.addEventListener('pointerleave', () => { tip.hidden = true; });

    // Redraw when the theme changes, since the text outside the slab takes its colour from it.
    const screenScale = () => Math.max(1, Math.min(3, window.devicePixelRatio || 1));
    const redraw = () => { if (current) render(screenScale()); };
    const observer = new MutationObserver(redraw);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    const media = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;
    if (media && media.addEventListener) media.addEventListener('change', redraw);

    return {
      setGel(g) {
        current = Object.assign({ percent: 1, stain: 'white', ladderLabels: true, lanes: [] }, g);
        render(screenScale());
      },
      getGel() { return current; },
      // A sharper copy for saving, drawn at twice the size on a white background.
      toPng() {
        return new Promise((resolve, reject) => {
          if (!current) { reject(new Error('Nothing to save.')); return; }
          render(2, true);
          canvas.toBlob(async blob => {
            render(screenScale());
            if (!blob) { reject(new Error('Could not make the picture.')); return; }
            resolve(new Uint8Array(await blob.arrayBuffer()));
          }, 'image/png');
        });
      },
      destroy() { observer.disconnect(); if (media && media.removeEventListener) media.removeEventListener('change', redraw); canvas.remove(); tip.remove(); container.classList.remove('gelcanvas'); }
    };
  }

  (root.CloneBio.views = root.CloneBio.views || {}).createGelCanvas = createGelCanvas;
  root.CloneBio.views.gelHeadings = headings;
})(self);
