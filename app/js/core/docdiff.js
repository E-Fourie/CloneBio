// A feature-aware comparison of two versions of a sequence document (Wave 1 spec 01).
//
//   diff(a, b, opts) -> {
//     same,                                  true when nothing differs
//     document: [{ field, from, to }]        name, topology, molecule
//     sequence: { lengthA, lengthB, changed, edits: [{ at, del, ins }], truncated, identical }   `at` counts bases in `a`; del and ins are
//                                            the bases taken out and put in (cut to opts.maxText), delLength and insLength give the real size
//     features: [{ kind, a, b, changes, by }]  kind: 'added' | 'removed' | 'moved' | 'changed' | 'unchanged'; `a`/`b` are the features;
//                                            `shifted` is set on an unchanged one that only moved because bases changed before it
//     primers: [{ kind, a, b }]
//     counts: { added, removed, moved, changed, unchanged, shifted, primersAdded, primersRemoved, primersChanged }
//     lines: [text]                          a plain-language summary
//   }
//
// Features have no stable identity across versions (an identifier is only a counter inside one document), so they are paired by what
// they are: type and name first, with the sequence edits used to carry the old positions into the new coordinates. A feature whose
// position only follows the bases around it is "unchanged"; one that sits somewhere else relative to the sequence is "moved"; one whose
// parts, strand or notes differ is "changed". Features over the origin are compared by their numbers as written.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).docdiff = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const MAX_EDITS = 500, SCAN = 64, KMER = 8;

  // ── the sequence ──
  // Edits in the order of `a`. Greedy, with a bounded search for where the two sequences meet again; if the sequences are too different
  // to follow, one block (the part between the common start and the common end) is reported instead.
  function seqEdits(a, b) {
    if (a === b) return { edits: [], truncated: false };
    const block = () => {
      let p = 0; const max = Math.min(a.length, b.length);
      while (p < max && a.charCodeAt(p) === b.charCodeAt(p)) p++;
      let s = 0;
      while (s < max - p && a.charCodeAt(a.length - 1 - s) === b.charCodeAt(b.length - 1 - s)) s++;
      return [{ at: p, del: a.slice(p, a.length - s), ins: b.slice(p, b.length - s) }];
    };
    const edits = [];
    let i = 0, j = 0;
    const same = (x, y, k) => { for (let q = 0; q < k; q++) if (a.charCodeAt(x + q) !== b.charCodeAt(y + q)) return false; return true; };
    const meets = (x, y) => { const ra = a.length - x, rb = b.length - y; return ra >= KMER && rb >= KMER ? same(x, y, KMER) : ra === rb && same(x, y, ra); };
    while (i < a.length && j < b.length) {
      if (a.charCodeAt(i) === b.charCodeAt(j)) { i++; j++; continue; }
      // find the smallest change after which the sequences agree again (KMER bases, or to the end): a substitution run, a deletion or an insertion
      let found = null;
      for (let d = 0; d <= SCAN && !found; d++) {
        if (i + d + 1 <= a.length && j + d + 1 <= b.length && meets(i + d + 1, j + d + 1)) found = { del: d + 1, ins: d + 1 };
        else if (d > 0 && i + d <= a.length && meets(i + d, j)) found = { del: d, ins: 0 };
        else if (d > 0 && j + d <= b.length && meets(i, j + d)) found = { del: 0, ins: d };
      }
      if (!found) return { edits: block(), truncated: false, coarse: true };
      edits.push({ at: i, del: a.slice(i, i + found.del), ins: b.slice(j, j + found.ins) });
      i += found.del; j += found.ins;
      if (edits.length > MAX_EDITS) return { edits: block(), truncated: false, coarse: true };
    }
    if (i < a.length || j < b.length) edits.push({ at: i, del: a.slice(i), ins: b.slice(j) });
    // trim substitutions that kept equal bases at their edges so the report is as small as it can be
    for (const e of edits) {
      while (e.del.length && e.ins.length && e.del[0] === e.ins[0]) { e.del = e.del.slice(1); e.ins = e.ins.slice(1); e.at++; }
      while (e.del.length && e.ins.length && e.del[e.del.length - 1] === e.ins[e.ins.length - 1]) { e.del = e.del.slice(0, -1); e.ins = e.ins.slice(0, -1); }
    }
    return { edits: edits.filter(e => e.del.length || e.ins.length), truncated: false };
  }

  // Where a position of `a` lands in `b`, by the same rule an edit uses: bases typed exactly at the start or the end of a feature do not join it.
  function mapPos(p, isEnd, edits) {
    let delta = 0;
    for (const e of edits) {
      const dl = e.del.length, il = e.ins.length;
      if (dl === 0) { if (isEnd ? p > e.at : p >= e.at) delta += il; else break; continue; }
      if (p <= e.at) break;
      if (p >= e.at + dl) { delta += il - dl; continue; }
      return e.at + delta + (isEnd ? il : 0);
    }
    return p + delta;
  }

  // ── features ──
  const parts = f => (f.locations || []).map(l => ({ from: l.from, to: l.to, strand: l.strand || 0 }));
  const sig = ps => ps.map(l => l.from + '..' + l.to + ':' + l.strand).join(',');
  const clean = o => JSON.parse(JSON.stringify(o == null ? {} : o));
  const qualSig = f => JSON.stringify(Object.keys(f.qualifiers || {}).sort().map(k => [k, f.qualifiers[k]]));
  const nameOf = f => String(f.name || (f.qualifiers && f.qualifiers.label && f.qualifiers.label[0]) || '');

  function featureChanges(fa, fb) {
    const out = [];
    if ((fa.type || '') !== (fb.type || '')) out.push('type ' + fa.type + ' to ' + fb.type);
    if (nameOf(fa) !== nameOf(fb)) out.push('name ' + nameOf(fa) + ' to ' + nameOf(fb));
    if ((fa.strand || 0) !== (fb.strand || 0)) out.push('strand ' + (fa.strand || 0) + ' to ' + (fb.strand || 0));
    const qa = clean(fa.qualifiers), qb = clean(fb.qualifiers);
    for (const k of new Set(Object.keys(qa).concat(Object.keys(qb)))) {
      if (k === 'translation') continue;     // a translation follows the bases; it is not a change someone made
      if (JSON.stringify(qa[k]) !== JSON.stringify(qb[k])) out.push(k === 'label' ? 'label' : 'note ' + k);
    }
    return out;
  }

  function diffFeatures(fa, fb, edits) {
    const A = fa.map((f, i) => ({ f, i, used: false, mapped: parts(f).map(l => ({ from: mapPos(l.from, false, edits), to: mapPos(l.to, true, edits), strand: l.strand })) }));
    const B = fb.map((f, i) => ({ f, i, used: false, ps: parts(f) }));
    const pairs = [];
    const take = (x, y, kind, extra) => { x.used = y.used = true; pairs.push(Object.assign({ x, y, kind }, extra || {})); };
    const pass = (match, decide) => {
      for (const x of A) {
        if (x.used) continue;
        const y = B.find(c => !c.used && match(x, c));
        if (y) take(x, y, decide(x, y));
      }
    };
    const sameType = (x, y) => (x.f.type || '') === (y.f.type || '');
    const sameName = (x, y) => nameOf(x.f) === nameOf(y.f);
    const place = (x, y) => sig(x.mapped) === sig(y.ps);
    // 1. the same thing, in the place the edits carry it to
    pass((x, y) => sameType(x, y) && sameName(x, y) && place(x, y), () => 'unchanged');
    // 2. the same place and type under another name, or the same name and place with the type changed
    pass((x, y) => place(x, y) && (sameType(x, y) || sameName(x, y)), () => 'changed');
    // 3. the same type and name elsewhere: nearest first (a feature of the same length is moved, another is resized or has its parts changed)
    const dist = (x, y) => Math.abs((x.mapped[0] ? x.mapped[0].from : 0) - (y.ps[0] ? y.ps[0].from : 0));
    for (const x of A) {
      if (x.used) continue;
      const cands = B.filter(c => !c.used && sameType(x, c) && sameName(x, c) && nameOf(x.f) !== '').sort((p, q) => dist(x, p) - dist(x, q));
      if (cands.length) take(x, cands[0], 'moved');
    }
    // features with no name are paired only by place; what is left is added or removed
    const out = [];
    let shifted = 0;
    for (const p of pairs) {
      const base = { a: p.x.f, b: p.y.f };
      const sizeSame = p.x.mapped.length === p.y.ps.length && p.x.mapped.every((l, k) => l.to - l.from === p.y.ps[k].to - p.y.ps[k].from);
      const changes = featureChanges(p.x.f, p.y.f);
      if (p.kind === 'unchanged') {
        const moved = sig(parts(p.x.f)) !== sig(p.y.ps);
        if (!changes.length) { if (moved) shifted++; out.push(Object.assign(base, { kind: 'unchanged', shifted: moved || undefined, changes: [] })); continue; }
        out.push(Object.assign(base, { kind: 'changed', changes }));
        continue;
      }
      if (p.kind === 'moved') {
        const by = (p.y.ps[0] ? p.y.ps[0].from : 0) - (p.x.mapped[0] ? p.x.mapped[0].from : 0);
        const strandSame = (p.x.f.strand || 0) === (p.y.f.strand || 0);
        if (sizeSame && strandSame && p.x.mapped.length === p.y.ps.length) out.push(Object.assign(base, { kind: 'moved', by, changes: changes }));
        else out.push(Object.assign(base, { kind: 'changed', by, changes: ['position or size'].concat(changes) }));
        continue;
      }
      out.push(Object.assign(base, { kind: 'changed', changes: changes.length ? changes : ['annotation'] }));
    }
    for (const x of A) if (!x.used) out.push({ kind: 'removed', a: x.f, b: null, changes: [] });
    for (const y of B) if (!y.used) out.push({ kind: 'added', a: null, b: y.f, changes: [] });
    const at = e => (e.b && e.b.locations && e.b.locations[0] ? e.b.locations[0].from : e.a && e.a.locations && e.a.locations[0] ? e.a.locations[0].from : 0);
    out.sort((p, q) => at(p) - at(q));
    return { list: out, shifted };
  }

  // ── primers: paired by name; a primer whose name is shared but whose bases or binding differ is changed ──
  function diffPrimers(pa, pb) {
    const out = [], used = new Set();
    for (const p of pa || []) {
      const j = (pb || []).findIndex((q, k) => !used.has(k) && q.name === p.name);
      if (j < 0) { out.push({ kind: 'removed', a: p, b: null }); continue; }
      used.add(j);
      const q = pb[j];
      out.push({ kind: p.seq === q.seq ? 'unchanged' : 'changed', a: p, b: q });
    }
    (pb || []).forEach((q, k) => { if (!used.has(k)) out.push({ kind: 'added', a: null, b: q }); });
    return out;
  }

  const trunc = (t, n) => (t.length > n ? t.slice(0, n) : t);
  function diff(a, b, opts) {
    const maxText = (opts && opts.maxText) || 60;
    const sa = a.seq || '', sb = b.seq || '';
    const se = seqEdits(sa, sb);
    const document = [];
    for (const field of ['name', 'circular', 'molecule']) {
      const x = a[field], y = b[field];
      if ((x || false) !== (y || false) && !(field === 'name' && !x && !y)) document.push({ field, from: x, to: y });
    }
    const fd = diffFeatures(a.features || [], b.features || [], se.edits);
    const pr = diffPrimers(a.primers, b.primers);
    const counts = { added: 0, removed: 0, moved: 0, changed: 0, unchanged: 0, shifted: fd.shifted, primersAdded: 0, primersRemoved: 0, primersChanged: 0 };
    for (const f of fd.list) counts[f.kind]++;
    for (const p of pr) { if (p.kind === 'added') counts.primersAdded++; else if (p.kind === 'removed') counts.primersRemoved++; else if (p.kind === 'changed') counts.primersChanged++; }
    const sequence = {
      lengthA: sa.length, lengthB: sb.length, identical: sa === sb, changed: sa !== sb, coarse: !!se.coarse,
      edits: se.edits.slice(0, MAX_EDITS).map(e => ({ at: e.at, del: trunc(e.del, maxText), ins: trunc(e.ins, maxText), delLength: e.del.length, insLength: e.ins.length })),
      truncated: se.edits.length > MAX_EDITS
    };
    const lines = [];
    const u = a.molecule === 'protein' ? 'aa' : 'bp';
    for (const d of document) lines.push(d.field === 'circular' ? (d.to ? 'Made circular' : 'Made linear') : d.field === 'name' ? 'Renamed from ' + d.from + ' to ' + d.to : d.field + ' changed from ' + d.from + ' to ' + d.to);
    if (sequence.changed) {
      const ins = se.edits.reduce((s, e) => s + e.ins.length, 0), del = se.edits.reduce((s, e) => s + e.del.length, 0);
      lines.push('Sequence ' + sa.length + ' to ' + sb.length + ' ' + u + ': ' + se.edits.length + (se.edits.length === 1 ? ' change' : ' changes') + ', ' + ins + ' inserted, ' + del + ' removed' + (se.coarse ? ' (the sequences differ too much to line up base by base; shown as one block)' : ''));
    } else lines.push('The sequence is the same.');
    const bits = [];
    if (counts.added) bits.push(counts.added + ' added');
    if (counts.removed) bits.push(counts.removed + ' removed');
    if (counts.moved) bits.push(counts.moved + ' moved');
    if (counts.changed) bits.push(counts.changed + ' changed');
    lines.push(bits.length ? 'Annotations: ' + bits.join(', ') + (counts.unchanged ? '; ' + counts.unchanged + ' unchanged' : '') : 'Annotations are the same' + (counts.shifted ? ' (' + counts.shifted + ' moved along with the bases)' : ''));
    if (counts.primersAdded || counts.primersRemoved || counts.primersChanged) lines.push('Primers: ' + counts.primersAdded + ' added, ' + counts.primersRemoved + ' removed, ' + counts.primersChanged + ' changed');
    const same = !document.length && !sequence.changed && !counts.added && !counts.removed && !counts.moved && !counts.changed && !counts.primersAdded && !counts.primersRemoved && !counts.primersChanged;
    return { same, document, sequence, features: fd.list, primers: pr.filter(p => p.kind !== 'unchanged'), counts, lines };
  }

  return { diff, seqEdits, mapPos };
});
