// Sequence view: both strands in rows of bases (groups of ten) with a position number, feature bars,
// restriction cuts and amino acids under coding features. Only the rows on screen are built, so very
// long sequences stay fast.
//
//   const sv = CloneBio.views.createSequenceView(container, { onSelect(range, info) {}, onEdit(action) {}, onCopy(reverse) -> payload });
//   sv.setDoc(doc, { keepView })  document as described in core/formats.js; keepView leaves the scroll position alone
//   onEdit gets { type: 'insert', text } | { type: 'paste', text } | { type: 'delete', dir: -1 | 0 | 1 } (0 = the selection)
//   sv.setSites(sites)       [{ name, cutTop, cutBottom }] cut positions (boundaries) to mark
//   sv.setSelection(range)   { from, to } or null
//   sv.setTranslations(bool) show amino acids under CDS features
//   sv.setGrouping(bool)     a space after every ten bases, or none
//   sv.scrollTo(pos)
//   sv.destroy()
(function (root) {
  const dna = root.CloneBio.dna, layout = root.CloneBio.layout;
  const f1 = v => Math.round(v * 10) / 10;
  // A closed outline through `pts` with every corner rounded by up to `r` pixels (quadratic curves through the corners).
  function roundedPath(pts, r) {
    const n = pts.length; let d = '';
    for (let i = 0; i < n; i++) {
      const p = pts[(i + n - 1) % n], c = pts[i], q = pts[(i + 1) % n];
      const lenIn = Math.hypot(c[0] - p[0], c[1] - p[1]), lenOut = Math.hypot(q[0] - c[0], q[1] - c[1]), k = Math.min(r, lenIn / 2, lenOut / 2);
      const a = [c[0] + (p[0] - c[0]) * k / lenIn, c[1] + (p[1] - c[1]) * k / lenIn], b = [c[0] + (q[0] - c[0]) * k / lenOut, c[1] + (q[1] - c[1]) * k / lenOut];
      d += (i === 0 ? 'M' : 'L') + f1(a[0]) + ' ' + f1(a[1]) + 'Q' + f1(c[0]) + ' ' + f1(c[1]) + ' ' + f1(b[0]) + ' ' + f1(b[1]);
    }
    return d + 'Z';
  }
  const safeColour = c => (/^#[0-9a-f]{3,8}$|^[a-z]+$/i.test(String(c || '')) ? c : '#b8bec6');      // a colour from a file goes into a style, so only plain colours pass
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const LINE_H = 23, LANE_H = 22, ENZ_H = 15, TRANS_H = 26, GUTTER_CH = 9, PAD = 12, MAX_FEAT_LANES = 6, MAX_TRANS_LANES = 3, PR_H = 26, MAX_PRIMER_LANES = 8, TRACK_H = 17;

  function createSequenceView(container, opts) {
    const onSelect = (opts && opts.onSelect) || (() => {});
    const onEdit = (opts && opts.onEdit) || (() => {});
    const onCopy = (opts && opts.onCopy) || (() => null);
    const state = { tracks: [], doc: null, sites: [], selection: null, translations: true, group: 10, perRow: 60, cw: 8, layers: null, first: -1, last: -1, rows: [], total: 0 };

    container.classList.add('seqview');
    const scroller = document.createElement('div');
    scroller.className = 'sv-scroll';
    scroller.tabIndex = 0;
    const spacer = document.createElement('div');
    spacer.className = 'sv-spacer';
    const rows = document.createElement('div');
    rows.className = 'sv-rows';
    spacer.appendChild(rows);
    scroller.appendChild(spacer);
    container.appendChild(scroller);
    const probe = document.createElement('span');
    probe.className = 'sv-probe';
    probe.textContent = '0123456789';
    scroller.appendChild(probe);

    // bases are set in groups of `state.group` with a space between (10 by default); 0 runs them together
    const colX = i => (i + (state.group ? Math.floor(i / state.group) : 0)) * state.cw;
    const gutterPx = () => GUTTER_CH * state.cw;
    const boundaryX = i => (state.group && i % state.group === 0 && i > 0 ? colX(i) - state.cw / 2 : colX(i));
    const rowCount = () => state.rows.length;

    // Annotations and primers can be hidden from the sequence; amino acids stay with their coding feature's switch.
    function filtered(doc) {
      const sh = state.show || (state.show = { features: true, primers: true });
      if (sh.features && sh.primers) return doc;
      return Object.assign({}, doc, { features: doc.features.filter(f => (f.type === 'primer_bind' ? sh.primers : sh.features)) });
    }
    // ── layers computed once per document / width ──
    function computeLayers() {
      const doc = state.doc;
      if (!doc) return;
      const n = doc.seq.length;
      state.cw = probe.getBoundingClientRect().width / 10 || 8;
      const avail = Math.max(200, scroller.clientWidth - 24) - gutterPx();
      state.perRow = state.fixedPerRow ? state.fixedPerRow : state.group ? Math.max(10, Math.floor((avail / state.cw + 1) / (state.group + 1)) * state.group) : Math.max(10, Math.floor(avail / state.cw / 10) * 10);
      // Primers are not features: they are drawn as arrows on the strand they match (forward ones above the DNA, reverse ones
      // below), with any part that does not pair shown as a dashed tail.
      const featList = doc.features.filter(f => f.type !== 'primer_bind');
      const lanes = layout.assignLanes(featList.map(f => ({ parts: f.locations })), n);
      const laneOf = new Map(featList.map((f, i) => [f, lanes[i]]));
      const primers = doc.features.filter(f => f.type === 'primer_bind').map(f => { const pa = primerAlignment(f, n); return { f, pa, tail: pa ? pa.aln.tail : primerTail(f, n), fwd: f.strand >= 0 }; });
      // the room a primer takes: its letters, any tail, the arrowhead and its name, so primers that bind the same place stack in lanes instead of overlapping
      const span = p => layout.primerSpans(p.f.locations, n, !!doc.circular, { fwd: p.fwd, trim: p.pa ? p.pa.aln.trim || 0 : 0, tail: p.tail, label: Math.ceil(p.f.name.length * 0.75) + 3 });
      const fwdList = primers.filter(p => p.fwd), revList = primers.filter(p => !p.fwd);
      const fLanes = layout.assignLanes(fwdList.map(p => ({ parts: span(p) })), n), rLanes = layout.assignLanes(revList.map(p => ({ parts: span(p) })), n);
      fwdList.forEach((p, i) => { p.lane = Math.min(fLanes[i], MAX_PRIMER_LANES - 1); });
      revList.forEach((p, i) => { p.lane = Math.min(rLanes[i], MAX_PRIMER_LANES - 1); });
      const realCds = doc.features.filter(f => f.type === 'CDS' && doc.molecule === 'DNA');
      const cds = realCds.concat(linkerFeatures(realCds, n));
      const tLanes = state.translations && cds.length ? layout.assignLanes(cds.map(f => ({ parts: f.locations })), n) : [];
      const isDna = doc.molecule === 'DNA';
      state.layers = { laneOf, featList, cds, tLanes, isDna, fwdList, revList, span };
      // Each row is only as tall as what it holds: feature lanes, enzyme names and amino acids in that row.
      const count = Math.max(1, Math.ceil(n / state.perRow));
      const pfUse = new Array(count).fill(0), prUse = new Array(count).fill(0), xfUse = new Array(count).fill(0), xrUse = new Array(count).fill(0);
      const featUse = new Array(count).fill(0), transUse = new Array(count).fill(0), enzUse = new Array(count).fill(0);
      const mark = (arr, iv, lane) => {
        const r0 = Math.floor(iv[0] / state.perRow), r1 = Math.floor((Math.max(iv[1], iv[0] + 1) - 1) / state.perRow);
        for (let r = r0; r <= Math.min(r1, count - 1); r++) arr[r] = Math.max(arr[r], lane + 1);
      };
      featList.forEach(f => { for (const l of f.locations) for (const iv of layout.intervals(l, n)) mark(featUse, iv, Math.min(laneOf.get(f), MAX_FEAT_LANES - 1)); });
      for (const [list, use] of [[fwdList, pfUse], [revList, prUse]]) for (const p of list) for (const l of span(p)) for (const iv of layout.intervals(l, n)) mark(use, iv, p.lane);
      // a row with a bulge or a tail in a primer gets a little room above (forward) or below (reverse) for the raised letters
      for (const p of primers) if (p.pa) {
        for (const bg of p.pa.bulges) {
          const r = bg.b % state.perRow === 0 && bg.b > 0 ? bg.b / state.perRow - 1 : Math.floor(bg.b / state.perRow);
          if (r >= 0 && r < count) (p.fwd ? xfUse : xrUse)[r] = BULGE_H;
        }
        for (let k = 0; k < p.pa.aln.tail; k++) { const r = Math.floor(p.pa.tailPos(k) / state.perRow); if (r >= 0 && r < count) (p.fwd ? xfUse : xrUse)[r] = BULGE_H; }
      }
      if (state.translations) cds.forEach((f, k) => { for (const l of f.locations) for (const iv of layout.intervals(l, n)) mark(transUse, iv, Math.min(tLanes[k], MAX_TRANS_LANES - 1)); });
      if (isDna) for (const site of state.sites) { const r = Math.min(count - 1, Math.floor(site.cutTop / state.perRow)); enzUse[r] = 2; }
      state.rows = [];
      let top = 0;
      for (let r = 0; r < count; r++) {
        const h = PAD + enzUse[r] * ENZ_H + featUse[r] * LANE_H + xfUse[r] + pfUse[r] * PR_H + (isDna ? 2 : 1) * LINE_H + prUse[r] * PR_H + xrUse[r] + transUse[r] * TRANS_H + (state.tracks.length ? state.tracks.length * TRACK_H + 8 : 0) + PAD;
        state.rows.push({ top, h, feat: featUse[r], xf: xfUse[r], xr: xrUse[r], pf: pfUse[r], pr: prUse[r], trans: transUse[r], enz: enzUse[r] });
        top += h;
      }
      state.total = top;
      state.trans = new Map();
      for (const f of cds) state.trans.set(f.id, translateFeature(doc, f));
      spacer.style.height = state.total + 'px';
      state.first = state.last = -1;
    }

    const isIntron = f => /intron/i.test(f.type || '');

    // Two coding features on the same strand with a short stretch between them that keeps them in one reading frame (a linker, for
    // instance between a tag and a protein) get that stretch translated too, so the amino acids run on unbroken from one to the other.
    const LINKER_MAX = 90;
    function linkerFeatures(list, n) {
      const out = [], simple = f => f.locations.every(l => l.from < l.to);
      const sorted = list.filter(simple).map(f => ({ f, from: Math.min(...f.locations.map(l => l.from)), to: Math.max(...f.locations.map(l => l.to)), len: f.locations.reduce((t, l) => t + l.to - l.from, 0) })).sort((a, b) => a.from - b.from);
      for (let i = 0; i + 1 < sorted.length; i++) {
        const a = sorted[i], b = sorted[i + 1], gap = b.from - a.to;
        if (a.f.strand !== b.f.strand || a.f.strand === 0 || gap <= 0 || gap > LINKER_MAX || gap % 3 !== 0) continue;
        // the pair reads on in frame: the first ends on a whole codon and the second starts one
        if (a.len % 3 !== 0 || b.len % 3 !== 0) continue;
        out.push({ id: 'link:' + a.f.id + ':' + b.f.id, type: 'CDS', name: 'linker', linker: true, strand: a.f.strand, locations: [{ from: a.to, to: b.from, strand: a.f.strand }], qualifiers: {} });
      }
      return out;
    }

    // Amino acids of a coding feature, each with the position of its middle base.
    function translateFeature(doc, f) {
      const n = doc.seq.length;
      // every base of the feature in genomic order, segment after segment; a minus-strand feature is then read from its far end back, so
      // the reading frame and the amino-acid count carry straight on across the gaps between segments
      let tp = [];
      for (const l of f.locations) {
        if (l.from > l.to) { for (let i = l.from; i < n; i++) tp.push(i); for (let i = 0; i < l.to; i++) tp.push(i); } else for (let i = l.from; i < l.to; i++) tp.push(i);
      }
      if (f.strand < 0) tp.reverse();
      // a coding feature that starts part-way into a codon says so in codon_start (1, 2 or 3)
      const cs = CloneBio.numfmt.int(((f.qualifiers && f.qualifiers.codon_start) || ['1'])[0]);
      if (cs === 2 || cs === 3) tp = tp.slice(cs - 1);
      const out = [];
      for (let j = 0; j + 3 <= tp.length; j += 3) {
        let codon = '';
        for (let k = 0; k < 3; k++) codon += f.strand < 0 ? dna.COMPLEMENT[doc.seq[tp[j + k]]] || 'N' : doc.seq[tp[j + k]];
        let lo = Math.min(tp[j], tp[j + 1], tp[j + 2]), hi = Math.max(tp[j], tp[j + 1], tp[j + 2]);
        if (hi - lo !== 2) lo = hi = tp[j + 1];       // a codon split by a gap between segments: the letter sits on its middle base
        out.push({ pos: tp[j + 1], lo, hi, aa: dna.codonToAa(codon), index: j / 3 });
      }
      return out;
    }

    // How much of a primer hangs off the DNA: the whole primer's length (kept in its note) less the part that pairs.
    function primerTail(f, n) {
      const m = /primer\s+([ACGTRYSWKMBDHVN]+)(?![A-Za-z])/i.exec((f.qualifiers.note || [''])[0] || '');
      if (!m) return 0;
      const paired = f.locations.reduce((t, l) => t + (l.from <= l.to ? l.to - l.from : n - l.from + l.to), 0);
      return Math.max(0, m[1].length - paired);
    }
    // Arrows for primers: the pairing part solid, any 5′ tail dashed. A forward primer points right and its tail is on the left;
    // a reverse primer points left and its tail is on the right.
    const primerSeq = f => { const m = ((f.qualifiers && f.qualifiers.note) || []).map(x => /^primer\s+([ACGTRYSWKMBDHVN]+)(?![A-Za-z])/i.exec(x)).find(Boolean); return m ? m[1].toUpperCase() : ''; };
    // A primer is drawn as its own letters, lined up with the DNA it binds: forward primers above the top strand, reverse primers below
    // the bottom strand. Letters that bind are tinted (a letter that does not match the DNA is red); a 5′ tail that does not bind is
    // paler with a dashed line. The arrowhead after the last letter is the 3′ end, followed by the name.
    const COMP = { A: 'T', C: 'G', G: 'C', T: 'A' };
    // dark text on a light feature, white text on a dark one
    const inkOn = c => { const h = /^#([0-9a-f]{6})$/i.exec(c || ''); if (!h) return '#26303c'; const v = parseInt(h[1], 16), l = (0.299 * (v >> 16) + 0.587 * ((v >> 8) & 255) + 0.114 * (v & 255)) / 255; return l < 0.55 ? '#fff' : '#26303c'; };
    // The primer's own letters lined up with the DNA (core/primeralign.js): where each letter sits, which are tail, mismatches,
    // gaps in the primer (a dash) and bulges (extra letters, in a small raised box over the place they interrupt).
    const BULGE_H = 12, TAIL_RISE = 6;
    function primerAlignment(f, n) {
      if (f.locations.length !== 1) return null;
      const l = f.locations[0], len = l.from < l.to ? l.to - l.from : n - l.from + l.to;
      if (len < 1 || len > 600 || !root.CloneBio.primeralign) return null;
      const fwd = f.strand >= 0, seq = state.doc.seq.toUpperCase();
      const top = l.from < l.to ? seq.slice(l.from, l.to) : seq.slice(l.from) + seq.slice(0, l.to);
      const T = fwd ? top : top.split('').reverse().map(c => COMP[c] || c).join('');
      const own = primerSeq(f), P = own || T;
      const aln = root.CloneBio.primeralign.align(P, T);
      const mod = v => ((v % n) + n) % n;
      const posT = j => mod(l.from + (fwd ? j : len - 1 - j));
      // bases at the primer's 5′ side that do not pair are not part of the site: the tail starts there, and the site is that much shorter
      const tail = aln.tail, trim = aln.trim || 0, tailPos = k => mod(fwd ? l.from + trim - tail + k : l.from + len - 1 - trim + tail - k);
      // bulges: runs of extra letters, with the boundary (between two bases of the top strand) they sit on
      const bulges = [];
      for (const o of aln.ops) {
        if (o.t !== 'i') continue;
        const last = bulges[bulges.length - 1];
        if (last && last.after === o.after) { last.seq += P[o.p]; continue; }
        const pj = posT(o.after);
        bulges.push({ after: o.after, seq: P[o.p], b: fwd ? pj + 1 : pj });
      }
      return { f, l, len: len - trim, fullLen: len, fwd, P, own: !!own, aln, T, posT, tailPos, bulges };
    }
    // `lanes` is how many lanes this row uses. Forward primers stack upward from the DNA, so the first lane is the one touching it and no primer
    // floats above empty lanes; reverse primers stack downward from the DNA the same way.
    function primersHtml(list, fwd, a, b, gx, y, lanes) {
      const n = state.doc.seq.length, cw = state.cw;
      let html = '';
      for (const p of list) {
        const f = p.f, top = y + (fwd ? Math.max(0, (lanes || 1) - 1 - p.lane) : p.lane) * PR_H, P0 = primerSeq(f), pa = p.pa;
        const tip = (len, P) => esc('Primer ' + f.name + (P0 ? '\n5′-' + P + '-3′ (' + P.length + ' bases)' : '') + '\nbinds ' + len + ' bases' + (pa && pa.aln.tail ? '\n' + pa.aln.tail + ' unpaired bases at its 5′ end (pale, dashed)' : '') +
          (pa && pa.aln.mismatches ? '\n' + pa.aln.mismatches + ' mismatch' + (pa.aln.mismatches > 1 ? 'es' : '') : '') + (pa && pa.aln.insertions ? '\n' + pa.aln.insertions + ' extra base' + (pa.aln.insertions > 1 ? 's' : '') + ' in the primer (bulge)' : '') + (pa && pa.aln.deletions ? '\n' + pa.aln.deletions + ' base' + (pa.aln.deletions > 1 ? 's' : '') + ' missing from the primer' : '') + (pa && P0 && !pa.aln.threePrimeOk ? '\n⚠ the 3′ end does not pair here, so a polymerase could not extend this primer' : ''));
        if (pa) {
          const l = pa.l, P = pa.P, cell = (pos, cls, ch, dy) => {
            if (pos < a || pos >= b) return;
            html += '<span class="sv-pl ' + (fwd ? 'f' : 'r') + ' ' + cls + '" data-fid="' + f.id + '" title="' + tip(pa.len, P) + '" style="left:' + (gx + colX(pos - a)) + 'px;top:' + (top + (dy || 0)) + 'px;width:' + cw + 'px">' + ch + '</span>';
          };
          // a 5′ tail is drawn a little higher (forward primers) or lower (reverse), like a bulge, so it stands apart from the paired part
          const RISE = fwd ? -TAIL_RISE : TAIL_RISE;
          const span = { b: [1e9, -1], t: [1e9, -1] };
          const note = (g, pos) => { if (pos < a || pos >= b) return; g[0] = Math.min(g[0], pos - a); g[1] = Math.max(g[1], pos - a); };
          for (const o of pa.aln.ops) {
            if (o.t === 't') { const pos = pa.tailPos(o.p); note(span.t, pos); cell(pos, 't', P[o.p], RISE); }
            else if (o.t === 'm' || o.t === 'x') { const pos = pa.posT(o.j); note(span.b, pos); cell(pos, 'b' + (o.t === 'x' ? ' x' : ''), P[o.p]); }
            else if (o.t === 'd') { const pos = pa.posT(o.j); note(span.b, pos); cell(pos, 'b x d', '–'); }
          }
          // One outline round the whole primer. A 5′ tail has the same colour and weight as the rest, set in italics and raised a little
          // (lowered for a reverse primer); the outline steps up (or down) to follow it, so there is no empty space above the paired letters
          // or below the tail.
          {
            const gb = span.b, gt = span.t, PAD = 6, H = 21, hasTail = gt[1] >= 0, hasPair = gb[1] >= 0;
            if (hasPair && hasTail) {
              const lo = Math.min(gb[0], gt[0]), hi = Math.max(gb[1], gt[1]), L = colX(lo) - PAD, W = colX(hi) - colX(lo) + cw + 2 * PAD, R = TAIL_RISE;
              // where tail and paired part meet (the middle of the gap, when a space between groups of ten falls there)
              const seam = (fwd ? (colX(gt[1]) + cw + colX(gb[0])) / 2 : (colX(gb[1]) + cw + colX(gt[0])) / 2) - L;
              const tailY = fwd ? 0 : R, pairY = fwd ? R : 0, totalH = H + R;
              // two rectangles that touch at the seam: the tail's and the paired part's; the outline is their union
              const pts = fwd
                ? [[0, tailY], [seam, tailY], [seam, pairY], [W, pairY], [W, pairY + H], [seam, pairY + H], [seam, tailY + H], [0, tailY + H]]
                : [[0, pairY], [seam, pairY], [seam, tailY], [W, tailY], [W, tailY + H], [seam, tailY + H], [seam, pairY + H], [0, pairY + H]];
              html += '<svg class="sv-pbox b ' + (fwd ? 'f' : 'r') + '" data-fid="' + f.id + '" width="' + f1(W) + '" height="' + totalH + '" viewBox="0 0 ' + f1(W) + ' ' + totalH + '" style="left:' + f1(gx + L) + 'px;top:' + (top - (fwd ? R : 0) - 1) + 'px"><path d="' + roundedPath(pts, 7) + '"/></svg>';
            } else if (hasPair || hasTail) {
              // only one of them is in this row: a plain box, raised or lowered when it is the tail
              const g = hasPair ? gb : gt, dy = hasPair ? 0 : (fwd ? -TAIL_RISE : TAIL_RISE);
              html += '<div class="sv-pbox b ' + (fwd ? 'f' : 'r') + '" data-fid="' + f.id + '" style="left:' + (gx + colX(g[0]) - PAD) + 'px;width:' + (colX(g[1]) - colX(g[0]) + cw + 2 * PAD) + 'px;top:' + (top + dy) + 'px"></div>';
            }
          }
          // bulges: the extra letters in a small red box above (forward primers) or below (reverse) the place they interrupt
          for (const bg of pa.bulges) {
            const r = bg.b % state.perRow === 0 && bg.b > 0 ? bg.b / state.perRow - 1 : Math.floor(bg.b / state.perRow);
            if (r * state.perRow !== a) continue;
            const x = gx + boundaryX(bg.b - a), w = bg.seq.length * cw * 0.78 + 8, by = fwd ? top - BULGE_H + 1 : top + PR_H - 3;
            html += '<span class="sv-pbulge ' + (fwd ? 'f' : 'r') + '" data-fid="' + f.id + '" title="' + esc('Bulge: ' + bg.seq.length + ' extra base' + (bg.seq.length > 1 ? 's' : '') + ' in the primer (' + bg.seq + ')') + '" style="left:' + f1(x - w / 2) + 'px;top:' + by + 'px;width:' + f1(w) + 'px">' + esc(bg.seq) + '</span>';
          }
          // the 3′ end: an arrowhead and the name
          // the 3′ end is the last base of the stretch the primer was drawn against, wherever the paired part starts
          const endX = pa.posT(pa.fullLen - 1), ec = endX - a;
          if (ec >= 0 && endX < b) {
            html += '<span class="sv-pa ' + (fwd ? 'f' : 'r') + '" style="left:' + (gx + colX(ec) + (fwd ? cw + 10 : -cw - 10)) + 'px;top:' + top + 'px;width:' + cw + 'px">' + (fwd ? '›' : '‹') + '</span>' +
              '<span class="sv-pn ' + (fwd ? 'f' : 'r') + '" data-fid="' + f.id + '" style="left:' + (gx + colX(ec) + (fwd ? 2 * cw + 14 : -cw - 14)) + 'px;top:' + top + 'px">' + esc(f.name) + '</span>';
          }
          continue;
        }
        // no single stretch to line up (a split or very long site): a plain bar with an arrowhead
        for (const l of f.locations) {
          for (const iv of layout.intervals(l, n)) {
            const lo = Math.max(iv[0], a), hi = Math.min(iv[1], b);
            if (lo < hi) {
              const x1 = gx + colX(lo - a), x2 = gx + colX(hi - 1 - a) + cw;
              html += '<div class="sv-primer ' + (fwd ? 'sv-primer-f' : 'sv-primer-r') + '" data-fid="' + f.id + '" title="' + tip(iv[1] - iv[0], P0 || '') + '" style="left:' + x1 + 'px;width:' + (x2 - x1) + 'px;top:' + top + 'px"><span>' + esc(f.name) + '</span></div>';
            }
          }
        }
      }
      return html;
    }

    // ── rendering ──
    function renderRow(r) {
      const doc = state.doc, L = state.layers, n = doc.seq.length, per = state.perRow, R = state.rows[r];
      const a = r * per, b = Math.min(n, a + per);
      const top = R.top;
      const chunk = doc.seq.slice(a, b);
      const group = s => (state.group ? s.replace(new RegExp('(.{' + state.group + '})(?=.)', 'g'), '$1 ') : s);
      let y = PAD, html = '<div class="sv-row" style="top:' + top + 'px;height:' + R.h + 'px">';
      const dnaTop = PAD + R.enz * ENZ_H + R.feat * LANE_H + R.xf + R.pf * PR_H;
      const gx = gutterPx();
      // selection behind the text
      const sel = state.selection;
      if (sel && sel.from !== sel.to) {
        for (const [s0, s1] of layout.intervals(sel, n)) {
          const lo = Math.max(s0, a), hi = Math.min(s1, b);
          if (lo < hi) html += '<div class="sv-sel" style="left:' + (gx + colX(lo - a)) + 'px;width:' + (colX(hi - 1 - a) + state.cw - colX(lo - a)) + 'px;top:' + (y + R.enz * ENZ_H) + 'px;bottom:0"></div>';
        }
      } else if (sel && sel.from === sel.to && sel.from >= a && sel.from <= b && (sel.from < b || b === n)) {
        html += '<div class="sv-caret" style="left:' + (gx + boundaryX(sel.from - a)) + 'px;top:' + (y + R.enz * ENZ_H) + 'px;bottom:0"></div>';
      }
      // enzyme names and cut marks
      if (R.enz) {
        const ends = [-1e9, -1e9];
        for (const s of state.sites) {
          const p = s.cutTop;
          if (p < a || p > b || (p === b && b !== n)) continue;
          const x = gx + boundaryX(p - a), label = s.name + (s.others && s.others.length ? ' ' + s.others.join(' ') : '');
          let row = ends[0] < x ? 0 : ends[1] < x ? 1 : -1;
          if (row >= 0) { ends[row] = x + (label.length + 1) * state.cw * 1.05; const labelTop = y + row * ENZ_H; html += '<div class="sv-leader" data-hot="' + p + '" style="left:' + x + 'px;top:' + (labelTop + ENZ_H - 1) + 'px;height:' + Math.max(0, dnaTop - labelTop - ENZ_H + 1) + 'px"></div><span class="sv-enz' + (s.unique ? ' uniq' : '') + (state.marked && state.marked.has(p) ? ' marked' : '') + '" data-cut="' + p + '" data-hot="' + p + '" data-name="' + esc(label) + '" title="Click to go to this site; Shift-click another to select and copy between them" style="left:' + x + 'px;top:' + (y + row * ENZ_H) + 'px">' + esc(label) + '</span>'; }
        }
      }
      y += R.enz * ENZ_H;
      // feature bars
      const fy0 = y;
      L.featList.forEach(f => {
        const lane = Math.min(L.laneOf.get(f), MAX_FEAT_LANES - 1);
        for (const l of f.locations) {
          const ivs = layout.intervals(l, n), isLastPart = f.locations[f.locations.length - 1] === l;
          ivs.forEach((iv, k) => {
            const lo = Math.max(iv[0], a), hi = Math.min(iv[1], b);
            if (lo >= hi) return;
            const x1 = gx + colX(lo - a), x2 = gx + colX(hi - 1 - a) + state.cw;
            // The arrow sits at the reading end of the last part: its upper end going forward, its lower end going back.
            const arrowFwd = f.strand > 0 && isLastPart && k === ivs.length - 1 && hi === iv[1];
            const arrowRev = f.strand < 0 && isLastPart && k === 0 && lo === iv[0];
            const cls = 'sv-feat' + (isIntron(f) ? ' sv-intron' : '') + (arrowFwd ? ' sv-fwd' : '') + (arrowRev ? ' sv-rev' : '');
            html += '<div class="' + cls + '" data-fid="' + f.id + '" title="' + esc(f.name + ' (' + f.type + ')') + '" style="left:' + x1 + 'px;width:' + (x2 - x1) + 'px;top:' + (fy0 + lane * LANE_H) + 'px;background:' + safeColour(f.color) + ';color:' + inkOn(f.color) + '"><span>' + esc(f.name) + '</span></div>';
          });
        }
        // the parts of one annotation are joined by a dashed line across the gaps between them
        if (f.locations.length > 1) {
          const parts = f.locations.flatMap(l => layout.intervals(l, n)).sort((p, q) => p[0] - q[0]);
          for (let k = 0; k + 1 < parts.length; k++) {
            const g0 = parts[k][1], g1 = parts[k + 1][0];
            if (g1 <= g0) continue;
            const lo = Math.max(g0, a), hi = Math.min(g1, b);
            if (lo >= hi) continue;
            const x1 = gx + (g0 >= a ? colX(lo - a) : 0), x2 = gx + (g1 <= b ? colX(hi - 1 - a) + state.cw : colX(b - 1 - a) + state.cw);
            html += '<div class="sv-seg-link" style="left:' + x1 + 'px;width:' + Math.max(0, x2 - x1) + 'px;top:' + (fy0 + lane * LANE_H + 9) + 'px"></div>';
          }
        }
      });
      y += R.feat * LANE_H + R.xf;
      html += primersHtml(L.fwdList, true, a, b, gx, y, R.pf);
      y += R.pf * PR_H;
      // top strand, with the position number in the gutter
      html += '<div class="sv-num" style="top:' + y + 'px;width:' + (gx - 2 * state.cw) + 'px">' + (a + 1) + '</div>';
      // the recognition sequence of each shown enzyme is shaded across both strands, under the letters
      if (L.isDna) for (const s of state.sites) {
        if (s.from == null) continue;
        const spans = s.to > s.from ? [[s.from, s.to]] : [[s.from, state.doc.seq.length], [0, s.to]];
        for (const [x0, x1] of spans) {
          const lo = Math.max(x0, a), hi = Math.min(x1, b);
          if (lo < hi) html += '<div class="sv-site" data-hot="' + s.cutTop + '" style="left:' + (gx + colX(lo - a)) + 'px;width:' + (colX(hi - 1 - a) + state.cw - colX(lo - a)) + 'px;top:' + y + 'px;height:' + (2 * LINE_H) + 'px"></div>';
        }
      }
      html += '<div class="sv-line" style="left:' + gx + 'px;top:' + y + 'px">' + group(chunk) + '</div>';
      const topY = y;
      y += LINE_H;
      if (L.isDna) {
        html += '<div class="sv-line sv-bottom" style="left:' + gx + 'px;top:' + y + 'px">' + group(dna.complement(chunk)) + '</div>';
        // cut marks: one on each strand
        for (const s of state.sites) {
          if (s.cutTop >= a && s.cutTop <= b) html += '<div class="sv-cut" data-hot="' + s.cutTop + '" style="left:' + (gx + boundaryX(s.cutTop - a)) + 'px;top:' + topY + 'px;height:' + (LINE_H - 2) + 'px"></div>';
          if (s.cutBottom >= a && s.cutBottom <= b) html += '<div class="sv-cut sv-cut-bottom" data-hot="' + s.cutTop + '" style="left:' + (gx + boundaryX(s.cutBottom - a)) + 'px;top:' + (topY + LINE_H) + 'px;height:' + (LINE_H - 2) + 'px"></div>';
          // a staggered cut: the two marks are joined by a line between the strands (shown while the site is hovered)
          if (s.cutTop !== s.cutBottom && s.cutTop >= a && s.cutTop <= b && s.cutBottom >= a && s.cutBottom <= b) {
            const x1 = gx + boundaryX(s.cutTop - a), x2 = gx + boundaryX(s.cutBottom - a);
            html += '<div class="sv-cutlink" data-hot="' + s.cutTop + '" style="left:' + Math.min(x1, x2) + 'px;width:' + (Math.abs(x2 - x1) + 3) + 'px;top:' + (topY + LINE_H - 2) + 'px"></div>';
          }
        }
        y += LINE_H;
        html += primersHtml(L.revList, false, a, b, gx, y, R.pr);
        y += R.pr * PR_H + R.xr;
      }
      // amino acids under coding features
      if (R.trans) {
        L.cds.forEach((f, k) => {
          const lane = Math.min(L.tLanes[k], MAX_TRANS_LANES - 1);
          const lk = f.linker ? ' sv-aa-linker' : '';
          for (const t of state.trans.get(f.id) || []) {
            if (t.hi < a || t.lo >= b) continue;
            // one band across the codon's three bases (cut at the end of a row), the letter in the middle base
            const x1 = colX(Math.max(t.lo, a) - a), x2 = colX(Math.min(t.hi, b - 1) - a) + state.cw, top = y + lane * TRANS_H;
            if (t.pos < a || t.pos >= b) { html += '<span data-lo="' + t.lo + '" data-hi="' + t.hi + '" class="sv-aa sv-aa-part' + lk + (t.index % 2 ? ' sv-aa-odd' : '') + (t.aa === '*' ? ' sv-aa-stop' : '') + '" style="left:' + (gx + x1) + 'px;top:' + (top + 10) + 'px;width:' + (x2 - x1 - 1) + 'px"></span>'; continue; }
            if (!f.linker && ((t.index + 1) % 5 === 0 || t.index === 0)) html += '<span data-lo="' + t.lo + '" data-hi="' + t.hi + '" class="sv-aa-num" style="left:' + (gx + x1) + 'px;top:' + top + 'px;width:' + (x2 - x1) + 'px">' + (t.index + 1) + '</span>';
            html += '<span data-lo="' + t.lo + '" data-hi="' + t.hi + '" class="sv-aa' + lk + (t.index % 2 ? ' sv-aa-odd' : '') + (t.aa === '*' ? ' sv-aa-stop' : '') + '" title="' + (f.linker ? 'linker' : t.index + 1) + '" style="left:' + (gx + x1) + 'px;top:' + (top + 10) + 'px;width:' + (x2 - x1 - 1) + 'px">' + (t.aa === '*' ? '*' : t.aa) + '</span>';
          }
        });
      }
      // aligned reads under the reference, one line each: dots where the read agrees, its base where it differs, a dash where it lacks the base
      if (state.tracks.length) {
        const ty = y + R.trans * TRANS_H + 6, group = t => (state.group ? t.replace(new RegExp('(.{' + state.group + '})(?=.)', 'g'), '$1 ') : t);
        state.tracks.forEach((t, k) => {
          const top = ty + k * TRACK_H;
          let line = '', run = '', cur = '';
          const flush = () => { if (run) line += cur ? '<span class="' + cur + '">' + esc(run) + '</span>' : esc(run); run = ''; };
          const insAt = new Set(t.ins || []);
          for (let i = a; i < b; i++) {
            const c = t.cells[i] || ' ', refBase = state.doc.seq[i];
            let cls = '', ch;
            if (c === ' ') ch = ' ';
            else if (c === '-') { cls = 'g'; ch = '–'; }
            else if (c !== refBase) { cls = 'x'; ch = c; }
            else { cls = 'm'; ch = '·'; }
            if (insAt.has(i) && c !== ' ') cls += ' i';
            if (cls !== cur) { flush(); cur = cls; }
            run += ch;
            if (state.group && (i - a + 1) % state.group === 0 && i + 1 < b) { flush(); cur = ''; run = ' '; flush(); }
          }
          flush();
          html += '<div class="sv-trk-name" style="left:6px;width:' + (gx - 14) + 'px;top:' + top + 'px" title="' + esc(t.name) + '">' + esc(t.name) + '</div><div class="sv-line sv-trk" style="left:' + gx + 'px;top:' + top + 'px;height:' + TRACK_H + 'px;line-height:' + TRACK_H + 'px">' + line + '</div>';
        });
      }
      return html + '</div>';
    }

    // Index of the row that contains vertical offset y.
    function rowAt(y) {
      let lo = 0, hi = state.rows.length - 1;
      while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (state.rows[mid].top <= y) lo = mid; else hi = mid - 1; }
      return lo;
    }

    function paint(force) {
      if (!state.doc) { rows.innerHTML = ''; return; }
      const st = scroller.scrollTop, h = scroller.clientHeight;
      const first = Math.max(0, rowAt(st) - 2), last = Math.min(rowCount() - 1, rowAt(st + h) + 2);
      if (!force && first === state.first && last === state.last) return;
      state.first = first; state.last = last;
      let html = '';
      for (let r = first; r <= last; r++) html += renderRow(r);
      rows.innerHTML = html;
    }

    function rebuild() {
      computeLayers();
      if (state.pendingScroll !== null && state.pendingScroll !== undefined) { const p = state.pendingScroll; state.pendingScroll = null; scrollToNow(p); }
      paint(true);
    }

    // ── pointer interaction ──
    function boundaryAt(ev) {
      const box = rows.getBoundingClientRect();
      const x = ev.clientX - box.left - gutterPx(), y = ev.clientY - box.top;
      const r = Math.max(0, Math.min(rowCount() - 1, rowAt(y)));
      const G = state.group, g = G ? Math.max(0, Math.floor(x / ((G + 1) * state.cw))) : 0;
      const within = x - g * (G + 1) * state.cw;
      const f = G ? g * G + Math.max(0, Math.min(G, within / state.cw)) : Math.max(0, x / state.cw);
      const n = state.doc.seq.length;
      return Math.max(0, Math.min(n, r * state.perRow + Math.min(state.perRow, Math.round(f))));
    }

    // a faint caret follows the mouse, showing where a click would put the cursor
    const ghost = document.createElement('div');
    ghost.className = 'sv-ghost'; ghost.hidden = true;
    spacer.appendChild(ghost);
    function moveGhost(ev) {
      if (!state.doc || drag || aaDrag || ev.target.closest('[data-fid], [data-cut], .sv-aa, .sv-enz')) { ghost.hidden = true; return; }
      const b = boundaryAt(ev), per = state.perRow, n = state.doc.seq.length;
      let r = Math.floor(b / per);
      if (r >= state.rows.length) r = state.rows.length - 1;
      const R = state.rows[r];
      if (!R) { ghost.hidden = true; return; }
      const off = PAD + R.enz * ENZ_H;
      ghost.style.left = (gutterPx() + boundaryX(b - r * per)) + 'px';
      ghost.style.top = (R.top + off) + 'px';
      ghost.style.height = (R.h - off) + 'px';
      ghost.hidden = false;
    }
    scroller.addEventListener('pointermove', moveGhost);
    scroller.addEventListener('pointerleave', () => { ghost.hidden = true; });
    let drag = null, aaDrag = false, aaLast = '';
    const aaRange = ae => { const lo = Number(ae.dataset.lo), hi = Number(ae.dataset.hi) + 1, a = state.aaAnchor; return a ? { from: Math.min(a.from, lo), to: Math.max(a.to, hi) } : { from: lo, to: hi }; };
    scroller.addEventListener('pointerdown', ev => {
      if (!state.doc || ev.button !== 0) return;
      const ce = ev.target.closest('[data-cut]');
      if (ce) { const pos = Number(ce.getAttribute('data-cut')); onSelect({ from: pos, to: pos }, { site: { name: ce.getAttribute('data-name'), pos }, shift: ev.shiftKey }); return; }
      // Clicking an amino acid selects its three bases; Shift-click another to take everything between the two.
      const ae = ev.target.closest('.sv-aa');
      if (ae) {
        const lo = Number(ae.dataset.lo), hi = Number(ae.dataset.hi) + 1, a = state.aaAnchor;
        const range = ev.shiftKey && a ? { from: Math.min(a.from, lo), to: Math.max(a.to, hi) } : { from: lo, to: hi };
        if (!(ev.shiftKey && a)) state.aaAnchor = { from: lo, to: hi };
        state.focusAtStart = false;
        scroller.focus();
        onSelect(range, {});
        if (!ev.shiftKey) { aaDrag = true; aaLast = ''; scroller.setPointerCapture(ev.pointerId); }
        return;
      }
      const fe = ev.target.closest('[data-fid]');
      if (fe) {
        const f = state.doc.features.find(x => x.id === Number(fe.getAttribute('data-fid')));
        if (f) {
          const parts = f.locations;
          onSelect(parts.length === 1 ? { from: parts[0].from, to: parts[0].to } : { from: Math.min(...parts.map(p => p.from)), to: Math.max(...parts.map(p => p.to)) }, { feature: f, shift: ev.shiftKey });
        }
        return;
      }
      scroller.focus();
      scroller.setPointerCapture(ev.pointerId);
      const b = boundaryAt(ev);
      drag = { start: b };
      onSelect({ from: b, to: b }, {});
    });
    scroller.addEventListener('pointermove', ev => {
      // over amino acids: dragging, or holding Shift after a click, lights up the bases as the mouse moves
      if (aaDrag || (ev.shiftKey && state.aaAnchor && !drag)) {
        const under = document.elementFromPoint(ev.clientX, ev.clientY), ae = under && under.closest ? under.closest('.sv-aa') : null;
        if (ae) { const r = aaRange(ae), key = r.from + '-' + r.to; if (key !== aaLast) { aaLast = key; state.focusAtStart = false; onSelect(r, {}); } }
        if (aaDrag) return;
      }
      if (!drag) return;
      const b = boundaryAt(ev);
      state.focusAtStart = b < drag.start;
      onSelect({ from: Math.min(drag.start, b), to: Math.max(drag.start, b) }, {});
    });
    scroller.addEventListener('pointerup', () => { drag = null; aaDrag = false; });
    scroller.addEventListener('pointercancel', () => { drag = null; aaDrag = false; });
    // double-click an annotation or a primer to change it
    // A double press opens the editor. It is timed here from the presses themselves (same spot, twice, within half a second) because
    // the first press redraws the view, and after a redraw a browser may never send 'dblclick'.
    let lastPress = null;
    scroller.addEventListener('pointerdown', ev => {
      if (ev.button !== 0) return;
      const fe = ev.target.closest && ev.target.closest('[data-fid]'), now = Date.now();
      if (lastPress && lastPress.fid != null && now - lastPress.t < 500 && Math.hypot(ev.clientX - lastPress.x, ev.clientY - lastPress.y) < 8) {
        const id = lastPress.fid; lastPress = null;
        if (opts && opts.onEditFeature) { ev.preventDefault(); ev.stopPropagation(); opts.onEditFeature(id); }
        return;
      }
      lastPress = { t: now, x: ev.clientX, y: ev.clientY, fid: fe ? Number(fe.getAttribute('data-fid')) : null };
    }, true);
    // hovering a recognition site (or its name) lights up that site, its cut marks and its name
    function setHot(v) {
      if (v === state.hot) return;
      state.hot = v;
      for (const e of rows.querySelectorAll('.hot')) e.classList.remove('hot');
      if (v != null) for (const e of rows.querySelectorAll('[data-hot="' + v + '"]')) e.classList.add('hot');
    }
    // the cut and the recognition site light up only while the pointer is on the enzyme's name, not on the sequence
    rows.addEventListener('pointerover', ev => { const h = ev.target.closest('.sv-enz[data-hot]'); setHot(h ? h.dataset.hot : null); });
    rows.addEventListener('pointerleave', () => setHot(null));
    // The selection has a fixed end (anchor) and a moving end (focus), so Shift+arrows can grow it either way.
    const selEnds = () => {
      const r = state.selection;
      if (!r) return { anchor: 0, focus: 0 };
      return state.focusAtStart ? { anchor: r.to, focus: r.from } : { anchor: r.from, focus: r.to };
    };
    function moveFocus(target, extend) {
      const n = state.doc.seq.length, f = Math.max(0, Math.min(n, target));
      const { anchor } = selEnds();
      const a = extend ? anchor : f;
      state.focusAtStart = extend && f < a;
      onSelect({ from: Math.min(a, f), to: Math.max(a, f) }, {});
      scrollIntoView(f);
    }
    function scrollIntoView(pos) {
      const row = state.rows[Math.floor(Math.max(0, Math.min(state.doc.seq.length - 1, pos)) / state.perRow)];
      if (!row) return;
      if (row.top < scroller.scrollTop) scroller.scrollTop = row.top;
      else if (row.top + row.h > scroller.scrollTop + scroller.clientHeight) scroller.scrollTop = row.top + row.h - scroller.clientHeight;
    }

    scroller.addEventListener('keydown', ev => {
      const doc = state.doc;
      if (!doc) return;
      const mod = ev.ctrlKey || ev.metaKey;
      if (mod && ev.key.toLowerCase() === 'a') { ev.preventDefault(); onSelect({ from: 0, to: doc.seq.length }, {}); return; }
      if (mod || ev.altKey) return;                // shortcuts (copy, paste, undo ...) are handled elsewhere
      const { focus } = selEnds();
      const per = state.perRow;
      let target = null;
      switch (ev.key) {
        case 'ArrowLeft': target = focus - 1; break;
        case 'ArrowRight': target = focus + 1; break;
        case 'ArrowUp': target = focus - per; break;
        case 'ArrowDown': target = focus + per; break;
        case 'Home': target = Math.floor(focus / per) * per; break;
        case 'End': target = Math.min(doc.seq.length, (Math.floor(focus / per) + 1) * per); break;
        case 'Backspace': ev.preventDefault(); onEdit({ type: 'delete', dir: -1 }); return;
        case 'Delete': ev.preventDefault(); onEdit({ type: 'delete', dir: 1 }); return;
        default:
          // typing adds the DNA letters (A C G T and the codes B D H K M N R S V W Y) to DNA, and amino acids to a protein
          if (ev.key.length === 1 && (doc.molecule === 'protein' ? /[ACDEFGHIKLMNPQRSTVWYXacdefghiklmnpqrstvwyx*]/ : /[ACGTUBDHKMNRSVWYacgtubdhkmnrsvwy]/).test(ev.key)) { ev.preventDefault(); onEdit({ type: 'insert', text: ev.key }); }
          return;
      }
      ev.preventDefault();
      // an arrow with a selection and no Shift collapses it to the end it points toward
      const r = state.selection;
      if (!ev.shiftKey && r && r.from !== r.to && (ev.key === 'ArrowLeft' || ev.key === 'ArrowRight')) target = ev.key === 'ArrowLeft' ? r.from : r.to;
      moveFocus(target, ev.shiftKey);
    });
    scroller.addEventListener('paste', ev => {
      const text = ev.clipboardData && ev.clipboardData.getData('text/plain');
      let extra = '';
      try { extra = ev.clipboardData.getData('application/x-clonebio-dna') || ''; } catch (_) { /* not available */ }
      ev.preventDefault();
      if (text) onEdit({ type: 'paste', text, payload: extra });
    });
    // Copy and cut put plain DNA letters on the clipboard, and remember the annotations that came with them.
    const putOnClipboard = (ev, payload) => {
      ev.clipboardData.setData('text/plain', payload.text);
      try { ev.clipboardData.setData('application/x-clonebio-dna', JSON.stringify(payload)); } catch (_) { /* kept in memory instead */ }
      ev.preventDefault();
    };
    scroller.addEventListener('cut', ev => {
      const payload = onCopy(false);
      if (!payload) return;
      putOnClipboard(ev, payload);
      onEdit({ type: 'delete', dir: 0 });
    });
    scroller.addEventListener('copy', ev => {
      const payload = onCopy(false);
      if (payload) putOnClipboard(ev, payload);
    });
    scroller.addEventListener('scroll', () => paint(false));
    function scrollToNow(pos) {
      const row = state.rows[Math.floor(Math.max(0, Math.min(state.doc.seq.length - 1, pos)) / state.perRow)];
      const vis = scroller.clientHeight;
      if (row.top < scroller.scrollTop || row.top + row.h > scroller.scrollTop + vis) scroller.scrollTop = Math.max(0, row.top - vis / 3);
    }
    const resizer = typeof ResizeObserver === 'function' ? new ResizeObserver(() => { if (state.doc && scroller.clientWidth) rebuild(); }) : null;
    if (resizer) resizer.observe(scroller);

    return {
      setFeatureShow(show) { state.show = Object.assign({ features: true, primers: true }, show); if (state.raw) { state.doc = filtered(state.raw); rebuild(); } },
      setDoc(doc, o) {
        state.raw = doc;
        state.doc = filtered(doc);
        if (!(o && o.keepView)) { state.selection = null; scroller.scrollTop = 0; }
        rebuild();
      },
      setSites(sites) { state.sites = sites || []; if (state.doc) rebuild(); },
      setTracks(list) { state.tracks = list || []; if (state.doc) rebuild(); },
      setTranslations(on) { state.translations = !!on; if (state.doc) rebuild(); },
      // true: a space after every ten bases (the default); false: bases run together
      // a fixed number of bases on each line (0 goes back to fitting the window); a line wider than the window scrolls sideways
      setPerRow(k) { state.fixedPerRow = Math.max(0, Math.min(500, Math.round(Number(k)) || 0)); if (state.fixedPerRow && state.fixedPerRow < 10) state.fixedPerRow = 10; if (state.doc) rebuild(); },
      setGrouping(on) { state.group = on ? 10 : 0; if (state.doc) rebuild(); },
      setMarked(list) { state.marked = new Set(list || []); paint(true); },
      setSelection(r) { state.selection = r; if (!r || r.from === r.to) state.focusAtStart = false; paint(true); },
      focus() { scroller.focus(); },
      // While this view is hidden it has no size to scroll in, so the request waits until it is shown.
      scrollTo(pos) {
        if (!state.doc) return;
        if (!scroller.clientWidth) { state.pendingScroll = pos; return; }
        scrollToNow(pos);
      },
      refresh() { if (state.doc && scroller.clientWidth) rebuild(); },
      destroy() { if (resizer) resizer.disconnect(); scroller.remove(); container.classList.remove('seqview'); }
    };
  }

  (root.CloneBio.views = root.CloneBio.views || {}).createSequenceView = createSequenceView;
})(self);
