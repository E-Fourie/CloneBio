// @ts-check
// A figure as a list of drawing items, written out as SVG or as PDF (Wave 1 spec 07, S9). Text stays text in both: SVG <text>, and PDF text in
// the standard Helvetica and Courier faces (no font is embedded and nothing is turned into outlines). No library is used; the PDF writer is a few
// dozen lines of the published PDF 1.4 syntax (ISO 32000-1) and the Helvetica widths are the published Adobe core-14 metrics.
//
//   scene = { width, height, title, description, items: [item] }          units are CSS pixels (SVG user units; PDF points = pixels * 0.75)
//   item  = { t: 'rect', x, y, w, h, fill, stroke, sw, rx, opacity, title }
//         | { t: 'line', x1, y1, x2, y2, stroke, sw, dash }
//         | { t: 'path', d: [['M', x, y], ['L', x, y], ['C', x1, y1, x2, y2, x, y], ['Z']], fill, stroke, sw, opacity, title }
//         | { t: 'circle', cx, cy, r, fill, stroke, sw, opacity }
//         | { t: 'text', x, y, s, size, anchor: 'start' | 'middle' | 'end', fill, font: 'sans' | 'mono', bold, rotate, sx, title }   (sx stretches the text sideways, 1 by default; used by sequence logos)
//   toSvg(scene) -> text            toPdf(scene | [scene]) -> Uint8Array (one page per scene)
//   textWidth(s, size, font, bold) -> pixels       the width used for placing text, the same in both formats
//   arc(cx, cy, r, a0, a1) -> path commands (cubic curves) for a circular arc, angles in radians clockwise from 12 o'clock
//   safeColour(c, fallback) -> '#rrggbb' or 'none'
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).scene = api;
})(typeof self !== 'undefined' ? self : this, function () {
  // Helvetica advance widths for ASCII 32..126, per 1000 em (Adobe core-14 metrics). Bold is set a little wider (about 6%), which only affects centring.
  const HELV = [278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584];
  function textWidth(s, size, font, bold) {
    s = String(s);
    if (font === 'mono') return s.length * 0.6 * size;
    let w = 0;
    for (let i = 0; i < s.length; i++) { const c = s.charCodeAt(i); w += c >= 32 && c <= 126 ? HELV[c - 32] : 556; }
    return (w / 1000) * size * (bold ? 1.06 : 1);
  }

  const NAMED = { white: '#ffffff', black: '#000000', none: 'none', transparent: 'none', gray: '#808080', grey: '#808080', red: '#ff0000', green: '#008000', blue: '#0000ff' };
  function safeColour(c, fallback) {
    const s = String(c == null ? '' : c).trim().toLowerCase();
    if (NAMED[s]) return NAMED[s];
    let m = /^#([0-9a-f]{3})$/.exec(s);
    if (m) return '#' + m[1].split('').map(x => x + x).join('');
    m = /^#([0-9a-f]{6})(?:[0-9a-f]{2})?$/.exec(s);
    return m ? '#' + m[1] : (fallback || '#b8bec6');
  }
  const rgb = c => { const h = safeColour(c); return h === 'none' ? null : [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255); };

  const r2 = v => String(Math.round(v * 100) / 100);
  const escXml = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c])).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '');

  // a circular arc as cubic curves (at most a quarter turn each); angles in radians, 0 at 12 o'clock, growing clockwise
  function arc(cx, cy, r, a0, a1) {
    const pt = a => [cx + r * Math.sin(a), cy - r * Math.cos(a)];
    const segs = Math.max(1, Math.ceil(Math.abs(a1 - a0) / (Math.PI / 2) - 1e-9)), step = (a1 - a0) / segs, k = (4 / 3) * Math.tan(step / 4) * r;
    const out = [];
    for (let i = 0; i < segs; i++) {
      const s = a0 + i * step, e = s + step, p = pt(s), q = pt(e);
      out.push(['C', p[0] + k * Math.cos(s), p[1] + k * Math.sin(s), q[0] - k * Math.cos(e), q[1] - k * Math.sin(e), q[0], q[1]]);
    }
    return out;
  }

  // ── SVG ──
  const FONTS = { sans: 'Helvetica, Arial, sans-serif', mono: '"Courier New", Courier, monospace' };
  const dOf = d => d.map(c => c[0] + c.slice(1).map(r2).join(' ')).join('');
  function paint(it) {
    let a = ' fill="' + safeColour(it.fill, 'none') + '"';
    if (it.stroke && safeColour(it.stroke) !== 'none') a += ' stroke="' + safeColour(it.stroke) + '" stroke-width="' + r2(it.sw == null ? 1 : it.sw) + '"' + (it.dash ? ' stroke-dasharray="' + escXml(it.dash.join(' ')) + '"' : '') + ' stroke-linejoin="round"';
    if (it.opacity != null && it.opacity < 1) a += ' opacity="' + r2(it.opacity) + '"';
    return a;
  }
  const withTitle = (open, it, close) => (it.title ? open + '><title>' + escXml(it.title) + '</title>' + close : open + '/>');
  function svgItem(it) {
    if (it.t === 'rect') return withTitle('<rect x="' + r2(it.x) + '" y="' + r2(it.y) + '" width="' + r2(it.w) + '" height="' + r2(it.h) + '"' + (it.rx ? ' rx="' + r2(it.rx) + '"' : '') + paint(it), it, '</rect>');
    if (it.t === 'line') return '<line x1="' + r2(it.x1) + '" y1="' + r2(it.y1) + '" x2="' + r2(it.x2) + '" y2="' + r2(it.y2) + '"' + paint(Object.assign({ fill: 'none' }, it)) + '/>';
    if (it.t === 'path') return withTitle('<path d="' + dOf(it.d) + '"' + paint(it), it, '</path>');
    if (it.t === 'circle') return '<circle cx="' + r2(it.cx) + '" cy="' + r2(it.cy) + '" r="' + r2(it.r) + '"' + paint(it) + '/>';
    if (it.t === 'text') {
      const anchor = it.anchor === 'middle' || it.anchor === 'end' ? it.anchor : 'start';
      const open = '<text x="' + r2(it.x) + '" y="' + r2(it.y) + '" font-family="' + escXml(FONTS[it.font] || FONTS.sans) + '" font-size="' + r2(it.size || 12) + '"' + (it.bold ? ' font-weight="bold"' : '') + (anchor !== 'start' ? ' text-anchor="' + anchor + '"' : '') +
        ' fill="' + safeColour(it.fill, '#000000') + '"' + (it.rotate ? ' transform="rotate(' + r2(it.rotate) + ' ' + r2(it.x) + ' ' + r2(it.y) + ')"' : (it.sx && it.sx !== 1 ? ' transform="translate(' + r2(it.x) + ' ' + r2(it.y) + ') scale(' + r2(it.sx) + ' 1) translate(' + r2(-it.x) + ' ' + r2(-it.y) + ')"' : '')) + (it.font === 'mono' ? ' xml:space="preserve"' : '') + '>';
      return open + (it.title ? '<title>' + escXml(it.title) + '</title>' : '') + escXml(it.s) + '</text>';
    }
    return '';
  }
  function toSvg(scene) {
    const w = r2(scene.width), h = r2(scene.height);
    return '<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="' + h + '" viewBox="0 0 ' + w + ' ' + h + '" role="img" aria-label="' + escXml(scene.title || 'Figure') + '">\n' +
      '<title>' + escXml(scene.title || 'Figure') + '</title>\n' + (scene.description ? '<desc>' + escXml(scene.description) + '</desc>\n' : '') +
      '<rect width="' + w + '" height="' + h + '" fill="#ffffff"/>\n' + scene.items.map(svgItem).filter(Boolean).join('\n') + '\n</svg>\n';
  }

  // ── PDF ──
  const WIN = { '′': "'", '″': '"', '‘': "'", '’': "'", '“': '"', '”': '"', '–': '-', '—': '-', '…': '...', '→': '->', '←': '<-', '≥': '>=', '≤': '<=', '−': '-', ' ': ' ' };
  function pdfText(s) {
    let out = '';
    for (const ch of String(s)) {
      const c = ch.codePointAt(0);
      const m = WIN[ch] != null ? WIN[ch] : (c < 32 ? ' ' : c < 256 ? ch : '?');
      for (const x of m) { const k = x.charCodeAt(0); out += x === '(' || x === ')' || x === '\\' ? '\\' + x : k > 126 ? '\\' + k.toString(8).padStart(3, '0') : x; }
    }
    return out;
  }
  const PT = 0.75;
  function pageStream(scene, alphas) {
    const H = scene.height, out = ['q ' + r2(PT) + ' 0 0 ' + r2(-PT) + ' 0 ' + r2(H * PT) + ' cm'];
    const gs = op => { if (op == null || op >= 1) return ''; const k = r2(op); if (!alphas.includes(k)) alphas.push(k); return '/GS' + alphas.indexOf(k) + ' gs '; };
    const col = (c, stroke) => { const v = rgb(c); return v ? v.map(r2).join(' ') + (stroke ? ' RG ' : ' rg ') : ''; };
    const pathOps = d => d.map(c => (c[0] === 'M' ? r2(c[1]) + ' ' + r2(c[2]) + ' m' : c[0] === 'L' ? r2(c[1]) + ' ' + r2(c[2]) + ' l' : c[0] === 'C' ? c.slice(1).map(r2).join(' ') + ' c' : 'h')).join(' ');
    const finish = it => {
      const f = it.fill && safeColour(it.fill) !== 'none', s = it.stroke && safeColour(it.stroke) !== 'none';
      return f && s ? 'B' : f ? 'f' : s ? 'S' : 'n';
    };
    const style = it => {
      let o = gs(it.opacity);
      if (it.fill && safeColour(it.fill) !== 'none') o += col(it.fill, false);
      if (it.stroke && safeColour(it.stroke) !== 'none') o += col(it.stroke, true) + r2(it.sw == null ? 1 : it.sw) + ' w 1 j ' + (it.dash ? '[' + it.dash.map(r2).join(' ') + '] 0 d ' : '[] 0 d ');
      return o;
    };
    for (const it of scene.items) {
      if (it.t === 'rect') {
        const x = it.x, y = it.y, w = it.w, h = it.h, r = Math.min(it.rx || 0, w / 2, h / 2), k = r * 0.5523;
        const d = r > 0 ? [['M', x + r, y], ['L', x + w - r, y], ['C', x + w - r + k, y, x + w, y + r - k, x + w, y + r], ['L', x + w, y + h - r], ['C', x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h], ['L', x + r, y + h], ['C', x + r - k, y + h, x, y + h - r + k, x, y + h - r], ['L', x, y + r], ['C', x, y + r - k, x + r - k, y, x + r, y], ['Z']] : [['M', x, y], ['L', x + w, y], ['L', x + w, y + h], ['L', x, y + h], ['Z']];
        out.push('q ' + style(it) + pathOps(d) + ' ' + finish(it) + ' Q');
      } else if (it.t === 'line') out.push('q ' + style(Object.assign({}, it, { fill: 'none' })) + r2(it.x1) + ' ' + r2(it.y1) + ' m ' + r2(it.x2) + ' ' + r2(it.y2) + ' l S Q');
      else if (it.t === 'path') out.push('q ' + style(it) + pathOps(it.d) + ' ' + finish(it) + ' Q');
      else if (it.t === 'circle') {
        const k = it.r * 0.5523, x = it.cx, y = it.cy, r = it.r;
        const d = [['M', x + r, y], ['C', x + r, y + k, x + k, y + r, x, y + r], ['C', x - k, y + r, x - r, y + k, x - r, y], ['C', x - r, y - k, x - k, y - r, x, y - r], ['C', x + k, y - r, x + r, y - k, x + r, y], ['Z']];
        out.push('q ' + style(it) + pathOps(d) + ' ' + finish(it) + ' Q');
      } else if (it.t === 'text') {
        const size = it.size || 12, font = '/' + (it.font === 'mono' ? (it.bold ? 'F4' : 'F3') : (it.bold ? 'F2' : 'F1'));
        const sx = it.sx > 0 ? it.sx : 1, w = textWidth(it.s, size, it.font, it.bold) * sx, dx = it.anchor === 'middle' ? -w / 2 : it.anchor === 'end' ? -w : 0;
        const th = ((it.rotate || 0) * Math.PI) / 180, a = Math.cos(th), b = Math.sin(th);
        const tx = it.x + dx * a, ty = it.y + dx * b;
        out.push('q ' + gs(it.opacity) + col(it.fill || '#000000', false) + 'BT ' + font + ' ' + r2(size) + ' Tf ' + [a * sx, b * sx, b, -a, tx, ty].map(r2).join(' ') + ' Tm (' + pdfText(it.s) + ') Tj ET Q');
      }
    }
    out.push('Q');
    return out.join('\n');
  }
  function toPdf(scenes) {
    const list = Array.isArray(scenes) ? scenes : [scenes];
    const alphas = [];
    const streams = list.map(s => pageStream(s, alphas));
    // object numbers: 1 catalog, 2 pages, 3..6 fonts, 7 info, then a page and its stream for each scene
    const objs = [];
    const put = (n, body) => { objs[n] = body; };
    put(1, '<< /Type /Catalog /Pages 2 0 R >>');
    put(2, '<< /Type /Pages /Kids [' + list.map((_, i) => (8 + i * 2) + ' 0 R').join(' ') + '] /Count ' + list.length + ' >>');
    put(3, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
    put(4, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>');
    put(5, '<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>');
    put(6, '<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>');
    const title = pdfText(String((list[0] && list[0].title) || 'Figure')).replace(/\\\d{3}/g, '?');
    put(7, '<< /Title (' + title + ') /Producer (CloneBio) >>');
    const gsDict = alphas.length ? ' /ExtGState << ' + alphas.map((a, i) => '/GS' + i + ' << /ca ' + a + ' /CA ' + a + ' >>').join(' ') + ' >>' : '';
    list.forEach((s, i) => {
      put(8 + i * 2, '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ' + r2(s.width * PT) + ' ' + r2(s.height * PT) + '] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >>' + gsDict + ' >> /Contents ' + (9 + i * 2) + ' 0 R >>');
      put(9 + i * 2, '<< /Length ' + streams[i].length + ' >>\nstream\n' + streams[i] + '\nendstream');
    });
    let text = '%PDF-1.4\n%âãÏÓ\n';
    const offsets = [];
    for (let n = 1; n < objs.length; n++) { offsets[n] = text.length; text += n + ' 0 obj\n' + objs[n] + '\nendobj\n'; }
    const xref = text.length;
    text += 'xref\n0 ' + objs.length + '\n0000000000 65535 f \n' + offsets.slice(1).map(o => String(o).padStart(10, '0') + ' 00000 n \n').join('') +
      'trailer\n<< /Size ' + objs.length + ' /Root 1 0 R /Info 7 0 R >>\nstartxref\n' + xref + '\n%%EOF\n';
    const bytes = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i) & 255;
    return bytes;
  }

  return { toSvg, toPdf, textWidth, arc, safeColour, escXml };
});
