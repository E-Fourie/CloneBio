// A picture of a sequence being cut: a bar for the whole sequence, the pieces the enzymes leave, the piece that is kept in colour,
// dashed lines at the cuts, and the enzyme names above them.
//
//   CloneBio.views.fragmentStrip({ name, length, circular, pieces: [{ from, to, used, left, right }], color }) -> SVG markup
// A piece runs from `from` to `to` on the top strand; `to` < `from` means it runs over the end of a circular sequence. `left` and
// `right` are the enzymes that made its two ends.
(function (root) {
  const V = (root.CloneBio.views = root.CloneBio.views || {});
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const fmt = n => Number(n).toLocaleString('en-US');

  function fragmentStrip(spec) {
    const W = 640, X0 = 20, SPAN = W - 40, BAR_Y = 52, BAR_H = 22, n = spec.length;
    const X = p => X0 + (p / n) * SPAN;
    let body = '';
    // the pieces
    const rects = [];
    for (const p of spec.pieces) {
      if (p.from < p.to) rects.push({ a: p.from, b: p.to, p });
      else { rects.push({ a: p.from, b: n, p }); rects.push({ a: 0, b: p.to, p }); }
    }
    body += '<rect x="' + X0 + '" y="' + (BAR_Y + BAR_H / 2 - 1) + '" width="' + SPAN + '" height="2" fill="var(--map-text)"/>';
    for (const r of rects) {
      const x = X(r.a), w = Math.max(1.5, X(r.b) - X(r.a));
      body += '<rect x="' + x.toFixed(1) + '" y="' + BAR_Y + '" width="' + w.toFixed(1) + '" height="' + BAR_H + '" rx="4" fill="' + (r.p.used ? spec.color : 'var(--map-track)') + '" stroke="' + (r.p.used ? 'var(--map-stroke)' : 'var(--map-line)') + '" stroke-width="1"' + (r.p.used ? '' : ' stroke-dasharray="3 2"') + '><title>' + esc(fmt(r.p.length) + ' bp' + (r.p.used ? ' (kept)' : ' (not used)')) + '</title></rect>';
      if (r.p.used && w > 64) body += '<text x="' + (x + w / 2).toFixed(1) + '" y="' + (BAR_Y + BAR_H / 2 + 4) + '" text-anchor="middle" class="fs-text">' + fmt(r.p.length) + ' bp</text>';
    }
    // the cuts, named for the enzymes that make them
    const cuts = new Map();
    for (const p of spec.pieces) {
      if (p.left && p.left.length) cuts.set(p.from, p.left.join(' / '));
      if (p.right && p.right.length) cuts.set(p.to % n, p.right.join(' / '));
    }
    const list = [...cuts.entries()].sort((a, b) => a[0] - b[0]);
    const tiers = [];
    for (const [pos, name] of list) {
      const x = X(pos), w = name.length * 7 + 10;
      let t = 0;
      while (tiers[t] != null && x - w / 2 < tiers[t] + 4) t++;
      tiers[t] = x + w / 2;
      const y = BAR_Y - 10 - t * 16;
      body += '<line x1="' + x.toFixed(1) + '" x2="' + x.toFixed(1) + '" y1="' + (y + 3) + '" y2="' + (BAR_Y + BAR_H + 6) + '" stroke="var(--map-text)" stroke-dasharray="3 2" stroke-width="1"/>' +
        '<text x="' + x.toFixed(1) + '" y="' + y + '" text-anchor="middle" class="fs-enz">' + esc(name) + '</text>';
    }
    const top = Math.max(0, tiers.length - 1) * 16;
    const H = BAR_Y + BAR_H + 30;
    body += '<text x="' + X0 + '" y="' + (H - 6) + '" class="fs-axis">1</text><text x="' + (X0 + SPAN) + '" y="' + (H - 6) + '" text-anchor="end" class="fs-axis">' + fmt(n) + ' bp' + (spec.circular ? ', circular (cut open)' : '') + '</text>';
    return '<svg class="fs" viewBox="0 ' + (-top) + ' ' + W + ' ' + (H + top) + '" role="img" aria-label="' + esc(spec.name + ' cut into ' + spec.pieces.length + ' pieces') + '">' + body + '</svg>';
  }

  V.fragmentStrip = fragmentStrip;
})(self);
