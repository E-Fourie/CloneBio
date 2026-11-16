// @ts-check
// The rows view as numbers (Wave 1 spec 07, S8): a sequence cut into lines of a number of bases the person chooses, with a lane for every
// annotation and for the amino acids under every coding annotation. Nothing here draws or touches the page, so the same model feeds the
// scrolling view, the print pages and the SVG and PDF files, and is tested without a window.
//
//   const m = rows.buildModel(doc, { perRow: 60, group: 10, translations: true, complement: true })
//     m.n, m.perRow, m.rowCount, m.featureLanes, m.translationLanes
//     m.row(i) -> { index, from, to, seq, comp, features: [{ id, name, type, color, strand, lane, c0, c1, startsHere, endsHere }],
//                   translations: [{ id, name, lane, codons: [{ col, aa, index }] }], featureLanes, translationLanes }
//     features are clipped to the row: c0 and c1 are columns inside the row (c1 exclusive); startsHere / endsHere say whether the real start / end of the part is in this row
//   rows.clampPerRow(value) -> a whole number of bases per line the view allows (MIN_PER_ROW .. MAX_PER_ROW), 60 when it is not a number
//   rows.heights(m, sizes) -> { tops: Float64Array(rowCount + 1), total }   the top of every row for the given line heights (virtual scrolling)
//   rows.windowRows(tops, scrollTop, viewHeight, overscan) -> { first, last }   the rows that have to exist for a scroll position (last is inclusive)
//   rows.pages(m, sizes, pageHeight) -> [{ first, last }]        rows grouped into pages for printing; a row never splits across pages
//   rows.codonsOf(doc, feature) -> [{ pos, lo, hi, aa, index }]    amino acids of a coding annotation, each with its middle base
(/** @param {{ CloneBio?: any }} root @param {Function} factory */ function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('layout'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).rows = api;
})(typeof self !== 'undefined' ? self : this, function (dna, layout) {
  const MIN_PER_ROW = 10, MAX_PER_ROW = 500, DEFAULT_PER_ROW = 60;
  function clampPerRow(v) {
    const x = Math.round(Number(v));
    if (!Number.isFinite(x)) return DEFAULT_PER_ROW;
    return Math.max(MIN_PER_ROW, Math.min(MAX_PER_ROW, x));
  }

  // Amino acids of a coding feature, each with the position of its middle base. Every base of the feature in sequence order, part after part;
  // a feature on the other strand is read from its far end back, so the frame carries on across the gaps between parts.
  function codonsOf(doc, f) {
    const n = doc.seq.length;
    let tp = [];
    for (const l of f.locations) {
      if (l.from > l.to) { for (let i = l.from; i < n; i++) tp.push(i); for (let i = 0; i < l.to; i++) tp.push(i); } else for (let i = l.from; i < l.to; i++) tp.push(i);
    }
    if (f.strand < 0) tp.reverse();
    const cs = parseInt(((f.qualifiers && f.qualifiers.codon_start) || ['1'])[0], 10);
    if (cs === 2 || cs === 3) tp = tp.slice(cs - 1);
    const out = [];
    for (let j = 0; j + 3 <= tp.length; j += 3) {
      let codon = '';
      for (let k = 0; k < 3; k++) codon += f.strand < 0 ? dna.COMPLEMENT[doc.seq[tp[j + k]]] || 'N' : doc.seq[tp[j + k]];
      let lo = Math.min(tp[j], tp[j + 1], tp[j + 2]), hi = Math.max(tp[j], tp[j + 1], tp[j + 2]);
      if (hi - lo !== 2) lo = hi = tp[j + 1];
      out.push({ pos: tp[j + 1], lo, hi, aa: dna.codonToAa(codon), index: j / 3 });
    }
    return out;
  }

  /** @param {any} doc @param {{ perRow?: number, group?: number, translations?: boolean, complement?: boolean, maxLanes?: number, types?: string[] }} [opts] */
  function buildModel(doc, opts) {
    const o = Object.assign({ perRow: DEFAULT_PER_ROW, group: 10, translations: true, complement: false, maxLanes: 40 }, opts || {});
    const perRow = clampPerRow(o.perRow), seq = String(doc.seq || ''), n = seq.length;
    const rowCount = n ? Math.ceil(n / perRow) : 0;
    const isDna = doc.molecule !== 'protein';
    const list = (doc.features || []).filter(f => f.type !== 'source' && f.locations && f.locations.length);
    // lanes: one assignment for the whole sequence, so a long annotation keeps its lane from row to row
    const laneOf = list.length ? layout.assignLanes(list.map(f => ({ parts: f.locations })), n) : [];
    // which annotations touch which rows
    const byRow = new Map();
    const touch = (r, entry) => { let a = byRow.get(r); if (!a) byRow.set(r, a = []); a.push(entry); };
    list.forEach((f, fi) => {
      for (const l of f.locations) {
        const whole = l;
        for (const iv of layout.intervals(l, n)) {
          const a = iv[0], b = Math.max(iv[1], iv[0] + 1);
          for (let r = Math.floor(a / perRow); r <= Math.floor((b - 1) / perRow) && r < rowCount; r++) touch(r, { fi, a: iv[0], b: iv[1], whole });
        }
      }
    });
    // amino acids, worked out once for each coding annotation and filed under the row of each letter
    const trans = [];
    const tByRow = new Map();
    if (o.translations && isDna) {
      list.forEach((f, fi) => {
        if (f.type !== 'CDS') return;
        const codons = codonsOf(doc, f);
        if (!codons.length) return;
        trans.push({ fi, f });
        for (const c of codons) { const r = Math.min(rowCount - 1, Math.floor(c.pos / perRow)); let a = tByRow.get(r); if (!a) tByRow.set(r, a = []); a.push({ fi, c }); }
      });
    }
    // lanes for the amino-acid lines: coding annotations that overlap each other need their own line
    const tLane = trans.length ? layout.assignLanes(trans.map(t => ({ parts: t.f.locations })), n) : [];
    const tLaneOf = new Map(trans.map((t, i) => [t.fi, tLane[i]]));
    const featureLanes = laneOf.length ? Math.min(o.maxLanes, Math.max(...laneOf) + 1) : 0;
    const translationLanes = tLane.length ? Math.min(o.maxLanes, Math.max(...tLane) + 1) : 0;

    function row(i) {
      if (!(i >= 0 && i < rowCount)) throw new RangeError('There is no row ' + i + '.');
      const from = i * perRow, to = Math.min(n, from + perRow);
      const feats = [];
      for (const e of byRow.get(i) || []) {
        const f = list[e.fi], lane = laneOf[e.fi];
        if (lane >= o.maxLanes) continue;
        const a = Math.max(e.a, from), b = Math.min(Math.max(e.b, e.a + 1), to);
        if (b <= a) continue;
        feats.push({ id: f.id, name: f.name, type: f.type, color: f.color, strand: f.strand, lane, c0: a - from, c1: b - from, startsHere: e.a >= from, endsHere: e.b <= to });
      }
      feats.sort((p, q) => p.lane - q.lane || p.c0 - q.c0);
      const ts = [];
      const groups = new Map();
      for (const e of tByRow.get(i) || []) {
        const lane = tLaneOf.get(e.fi);
        if (lane >= o.maxLanes) continue;
        let g = groups.get(e.fi);
        if (!g) groups.set(e.fi, g = { id: list[e.fi].id, name: list[e.fi].name, lane, codons: [] });
        g.codons.push({ col: e.c.pos - from, aa: e.c.aa, index: e.c.index });
      }
      for (const g of groups.values()) { g.codons.sort((p, q) => p.col - q.col); ts.push(g); }
      ts.sort((p, q) => p.lane - q.lane);
      const top = seq.slice(from, to);
      return {
        index: i, from, to, seq: top, comp: o.complement && isDna ? dna.complement(top) : '', features: feats, translations: ts,
        featureLanes: feats.length ? Math.max(...feats.map(x => x.lane)) + 1 : 0, translationLanes: ts.length ? Math.max(...ts.map(x => x.lane)) + 1 : 0
      };
    }
    return { n, perRow, group: o.group, rowCount, featureLanes, translationLanes, translations: o.translations && isDna, complement: !!(o.complement && isDna), row };
  }

  // The top of every row for given heights: base line, strand line, each feature lane, each amino-acid lane, and the gap after the row.
  // sizes: { base, comp, featureLane, transLane, gap }. Rows with fewer lanes are shorter, which keeps long sequences compact.
  function heights(m, sizes) {
    const s = Object.assign({ base: 18, comp: 16, featureLane: 16, transLane: 16, gap: 10 }, sizes || {});
    const tops = new Float64Array(m.rowCount + 1);
    for (let i = 0; i < m.rowCount; i++) {
      const r = m.row(i);
      tops[i + 1] = tops[i] + s.base + (m.complement ? s.comp : 0) + r.featureLanes * s.featureLane + r.translationLanes * s.transLane + s.gap;
    }
    return { tops, total: tops[m.rowCount] };
  }

  // The rows that have to exist for a scroll position (binary search; last is inclusive), plus a few extra above and below.
  function windowRows(tops, scrollTop, viewHeight, overscan) {
    const count = tops.length - 1, extra = overscan == null ? 2 : overscan;
    if (count <= 0) return { first: 0, last: -1 };
    const at = y => { let lo = 0, hi = count - 1; while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (tops[mid] <= y) lo = mid; else hi = mid - 1; } return lo; };
    const first = Math.max(0, at(Math.max(0, scrollTop)) - extra), last = Math.min(count - 1, at(Math.max(0, scrollTop + viewHeight)) + extra);
    return { first, last };
  }

  // Rows grouped into pages of at most pageHeight; a row taller than a page gets a page of its own.
  function pages(m, sizes, pageHeight) {
    const { tops } = heights(m, sizes);
    const out = [];
    let first = 0;
    for (let i = 0; i < m.rowCount; i++) {
      if (i > first && tops[i + 1] - tops[first] > pageHeight) { out.push({ first, last: i - 1 }); first = i; }
    }
    if (m.rowCount) out.push({ first, last: m.rowCount - 1 });
    return out;
  }

  return { MIN_PER_ROW, MAX_PER_ROW, DEFAULT_PER_ROW, clampPerRow, codonsOf, buildModel, heights, windowRows, pages };
});
