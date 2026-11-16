// Sanger reads put together (Wave 1 spec 05, Q1, Q4 and Q5): a contig with a quality-weighted consensus, a verdict on whether reads
// match an expected plasmid, and a plan for primers that close the gaps.
//
//   const C = CloneBio.contig;
//   C.assemble(reads, opts)       reads: [{ name, bases, quality }]  ->  { contigs: [...], unplaced: [name] }
//   C.verify(reference, reads, opts) -> report (verdict, evidence, depth, thresholds, uncovered regions)
//   C.reportText(report)          -> plain text of the report, 1-based positions
//   C.planGaps(reference, report, opts) -> [{ gap, options: [{ direction, steps: [{ primer, covers }], complete }], best }]
//   C.consensusCall(calls)        the column rule on its own: calls [{ base, q }] -> { base, q }
//
// Consensus rule (one column). Each read's call is right with probability 1 - e, e = 10^(-q/10) (the Phred definition, Ewing and Green 1998).
// For every possible truth t (A, C, G, T, and a gap when some read has a gap there) the likelihood is the product over reads of (1 - e) when the
// read says t and e / k otherwise, where k is the number of other possible truths (3, or 4 with a gap). The posterior P(t) is the likelihood
// divided by the sum, the consensus is the t with the largest posterior, and its quality is -10 log10(1 - P), capped at 60.
//
// Positions are 0-based; ranges are half-open; on a circular reference a range with from > to runs over the origin.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const align = (typeof module === 'object' && module.exports) ? require('./align.js') : root.CloneBio.align;
  const primers = (typeof module === 'object' && module.exports) ? require('./primers.js') : root.CloneBio.primers;
  const api = factory(dna, align, primers);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).contig = api;
})(typeof self !== 'undefined' ? self : this, function (dna, align, primers) {
  const QCAP = 60;
  const mod = (a, n) => ((a % n) + n) % n;
  const isBase = c => c === 'A' || c === 'C' || c === 'G' || c === 'T';

  // ── one column ──
  function consensusCall(calls) {
    const usable = calls.filter(c => (isBase(c.base) || c.base === '-') && c.q >= 0);
    if (!usable.length) return { base: 'N', q: 0, posterior: {} };
    const symbols = 'ACGT'.split('');
    if (usable.some(c => c.base === '-')) symbols.push('-');
    const alt = symbols.length - 1;
    const logL = {};
    for (const t of symbols) {
      let l = 0;
      for (const c of usable) { const e = Math.max(1e-6, Math.pow(10, -c.q / 10)); l += Math.log(c.base === t ? 1 - e : e / alt); }
      logL[t] = l;
    }
    const top = Math.max(...symbols.map(t => logL[t]));
    let sum = 0;
    const p = {};
    for (const t of symbols) { p[t] = Math.exp(logL[t] - top); sum += p[t]; }
    let best = symbols[0];
    for (const t of symbols) { p[t] /= sum; if (p[t] > p[best] + 1e-12) best = t; }
    const err = Math.max(1 - p[best], Math.pow(10, -QCAP / 10));
    return { base: best, q: Math.min(QCAP, -10 * Math.log10(err)), posterior: p };
  }

  // ── placing a read on a string, either strand ──
  // Returns the read as aligned (turned round when it fits the other strand) with, for each of its bases, the position it sits on in the
  // reference (-1 where it has no partner). On a circular reference the reference is extended past its end by the read's length so a read can run over the origin.
  function place(ref, read, circular) {
    const n = ref.length;
    const target = circular ? ref + ref.slice(0, Math.min(n, read.bases.length)) : ref;
    let al;
    try { al = align.readAgainstReference(target, read.bases, { mode: 'overlap' }); } catch (e) { return null; }
    const reversed = !!al.reversed;
    const bases = reversed ? dna.reverseComplement(read.bases) : read.bases;
    const quality = reversed ? read.quality.slice().reverse() : read.quality.slice();
    const map = new Array(bases.length).fill(-1), gapsAt = [];
    let ri = 0, ti = 0, first = -1, last = -1;
    const cols = [];
    for (let i = 0; i < al.a.length; i++) {
      const x = al.a[i], y = al.b[i];
      if (x !== '-' && y !== '-') { map[ri] = circular ? ti % n : ti; if (first < 0) first = i; last = i; cols.push(i); ri++; ti++; }
      else if (x === '-') { ri++; }
      else { ti++; }
    }
    // deletions: reference positions skipped by the read inside its aligned span; insertions: read bases with no partner inside the span
    ri = 0; ti = 0;
    const deletions = [], insertions = [];
    for (let i = 0; i < al.a.length; i++) {
      const x = al.a[i], y = al.b[i], inside = i > first && i < last;
      if (x !== '-' && y !== '-') { ri++; ti++; }
      else if (x === '-') { if (inside) insertions.push({ readIndex: ri, after: (circular ? mod(ti - 1, n) : ti - 1) }); ri++; }
      else { if (inside) deletions.push(circular ? ti % n : ti); ti++; }
    }
    const alignedCols = al.aligned || cols.length;
    return { reversed, bases, quality, map, deletions, insertions, aligned: alignedCols, matches: al.matches, identity: alignedCols ? al.matches / alignedCols : 0, score: al.score, alignment: al };
  }

  // ── assembly ──
  function assemble(reads, opts) {
    const o = Object.assign({ minOverlap: 20, minIdentity: 0.85, flagQ: 20, highQ: 30, weakQ: 20 }, opts || {});
    const clean = reads.map((r, i) => {
      const bases = String(r.bases || '').toUpperCase().replace(/[^ACGTN]/g, 'N');
      const q = Array.from(r.quality || [], Number);
      while (q.length < bases.length) q.push(0);
      return { name: r.name || 'read ' + (i + 1), bases, quality: q.slice(0, bases.length), index: i };
    }).filter(r => r.bases.length);
    const left = new Set(clean.map(r => r.index));
    const byIndex = new Map(clean.map(r => [r.index, r]));
    const contigs = [];
    const weight = r => r.quality.reduce((s, x) => s + x, 0);
    while (left.size) {
      const seed = [...left].map(i => byIndex.get(i)).sort((a, b) => weight(b) - weight(a) || a.index - b.index)[0];
      left.delete(seed.index);
      const ct = { cols: [], members: [] };
      addRead(ct, seed, { reversed: false, bases: seed.bases, quality: seed.quality, map: null });
      for (;;) {
        const cons = consensusString(ct, o);
        let best = null;
        for (const i of left) {
          const r = byIndex.get(i), p = place(cons.string, r, false);
          if (!p || p.aligned < o.minOverlap || p.identity < o.minIdentity) continue;
          if (!best || p.score > best.p.score) best = { r, p };
        }
        if (!best) break;
        left.delete(best.r.index);
        mergeRead(ct, cons, best.r, best.p);
      }
      contigs.push(finish(ct, o));
    }
    const unplaced = contigs.filter(c => c.reads.length === 1).map(c => c.reads[0].name);
    contigs.sort((a, b) => b.consensus.length - a.consensus.length);
    return { contigs, unplaced };
  }

  function addRead(ct, r, p) {
    ct.members.push({ name: r.name, index: r.index, strand: p.reversed ? '-' : '+', length: r.bases.length });
    const id = ct.members.length - 1;
    for (let i = 0; i < p.bases.length; i++) ct.cols.push({ calls: [{ read: id, base: p.bases[i], q: p.quality[i] }] });
    return id;
  }

  // The consensus as a plain string, and which column each of its letters sits in.
  function consensusString(ct, o) {
    let s = '';
    const colOf = [];
    ct.cols.forEach((c, i) => { const k = consensusCall(c.calls); if (k.base !== '-') { s += k.base; colOf.push(i); } });
    return { string: s, colOf };
  }

  function mergeRead(ct, cons, r, p) {
    ct.members.push({ name: r.name, index: r.index, strand: p.reversed ? '-' : '+', length: r.bases.length });
    const id = ct.members.length - 1, old = ct.cols, out = [];
    let oldPtr = 0, ci = 0, ri = 0;
    const flushTo = k => { while (oldPtr < k) out.push(old[oldPtr++]); };
    const al = p.alignment;
    for (let i = 0; i < al.a.length; i++) {
      const x = al.a[i], y = al.b[i];
      if (x !== '-' && y !== '-') {
        const col = cons.colOf[ci]; flushTo(col);
        const c = old[col]; c.calls.push({ read: id, base: p.bases[ri], q: p.quality[ri] });
        out.push(c); oldPtr = col + 1; ci++; ri++;
      } else if (x === '-') {
        flushTo(ci < cons.colOf.length ? cons.colOf[ci] : old.length);
        out.push({ calls: [{ read: id, base: p.bases[ri], q: p.quality[ri] }] }); ri++;
      } else { ci++; }
    }
    flushTo(old.length);
    ct.cols = out;
  }

  // Fills the gaps inside each read's span, takes the consensus of every column, and lists what a person should look at.
  function finish(ct, o) {
    const span = ct.members.map(() => ({ from: Infinity, to: -1 }));
    ct.cols.forEach((c, i) => { for (const k of c.calls) { span[k.read].from = Math.min(span[k.read].from, i); span[k.read].to = Math.max(span[k.read].to, i); } });
    ct.cols.forEach((c, i) => {
      const have = new Set(c.calls.map(k => k.read));
      span.forEach((s, id) => {
        if (have.has(id) || i < s.from || i > s.to) return;
        let before = 0, after = 0;
        for (let j = i - 1; j >= s.from; j--) { const k = ct.cols[j].calls.find(x => x.read === id); if (k) { before = k.q; break; } }
        for (let j = i + 1; j <= s.to; j++) { const k = ct.cols[j].calls.find(x => x.read === id); if (k) { after = k.q; break; } }
        c.calls.push({ read: id, base: '-', q: Math.min(before, after) });
      });
    });
    let consensus = '';
    const quality = [], depth = [], strands = [], flags = [], colIndex = [];
    ct.cols.forEach((c, i) => {
      const k = consensusCall(c.calls);
      if (k.base === '-') return;
      const real = c.calls.filter(x => isBase(x.base));
      const pos = consensus.length;
      consensus += k.base; quality.push(k.q); depth.push(real.length); colIndex.push(i);
      strands.push((real.some(x => ct.members[x.read].strand === '+') ? 1 : 0) | (real.some(x => ct.members[x.read].strand === '-') ? 2 : 0));
      const dissent = c.calls.filter(x => x.base !== k.base && x.q >= o.flagQ);
      if (dissent.length) {
        const agree = c.calls.filter(x => x.base === k.base && x.q >= o.highQ), strong = dissent.some(x => x.q >= o.highQ) && agree.length > 0;
        flags.push({ type: 'disagreement', severity: strong ? 'high' : 'medium', pos, consensus: k.base, quality: k.q, calls: c.calls.map(x => ({ read: ct.members[x.read].name, base: x.base, q: x.q })) });
      } else if (k.q < o.weakQ) flags.push({ type: 'weak', severity: 'low', pos, consensus: k.base, quality: k.q, calls: c.calls.map(x => ({ read: ct.members[x.read].name, base: x.base, q: x.q })) });
    });
    const reads = ct.members.map((m, id) => ({ name: m.name, strand: m.strand, length: m.length, fromPos: span[id].from, toPos: span[id].to }));
    // convert column spans to positions in the consensus (nearest consensus letter at or after the column)
    const posOfCol = new Array(ct.cols.length);
    let nxt = consensus.length;
    for (let i = ct.cols.length - 1; i >= 0; i--) { const at = colIndex.indexOf(i); if (at >= 0) nxt = at; posOfCol[i] = nxt; }
    for (const r of reads) { r.from = posOfCol[r.fromPos]; r.to = Math.min(consensus.length, posOfCol[r.toPos] + 1); delete r.fromPos; delete r.toPos; }
    return { consensus, quality, depth, strands, flags, reads, columns: ct.cols.length };
  }

  // ── verification against an expected sequence ──
  const defaults = { circular: true, minQ: 20, minDepth: 1, bothStrands: false, minIdentity: 0.8, minAligned: 30 };

  function verify(reference, reads, opts) {
    const o = Object.assign({}, defaults, opts || {});
    const ref = String(reference).toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, 'N'), n = ref.length;
    const required = (o.required && o.required.length ? o.required : [{ from: 0, to: n, label: 'whole sequence' }]).map(r => ({ label: r.label || 'region', from: mod(r.from, n || 1), to: r.to === n ? n : mod(r.to, n || 1) }));
    const good = new Array(n).fill(0), fwd = new Array(n).fill(0), rev = new Array(n).fill(0);
    const agree = new Array(n).fill(0), alt = Array.from({ length: n }, () => null), del = Array.from({ length: n }, () => null);
    const ins = new Map(), junction = new Array(n).fill(0);
    const readInfo = [], unplaced = [];
    for (const raw of reads) {
      const read = { name: raw.name || 'read', bases: String(raw.bases || '').toUpperCase().replace(/[^ACGTN]/g, 'N'), quality: Array.from(raw.quality || [], Number) };
      while (read.quality.length < read.bases.length) read.quality.push(0);
      const p = read.bases.length >= o.minAligned ? place(ref, read, o.circular) : null;
      if (!p || p.aligned < o.minAligned || p.identity < o.minIdentity) { unplaced.push({ name: read.name, reason: !p ? 'too short or no alignment' : 'matches the reference too poorly (' + Math.round(p.identity * 100) + '% over ' + p.aligned + ' bases)' }); continue; }
      const strand = p.reversed ? '-' : '+';
      let from = -1, to = -1, goodBases = 0;
      for (let i = 0; i < p.bases.length; i++) {
        const rp = p.map[i];
        if (rp < 0) continue;
        if (from < 0) from = rp; to = rp + 1;
        const q = p.quality[i], b = p.bases[i];
        if (b === 'N') continue;
        const ok = q >= o.minQ;
        if (ok && i + 1 < p.bases.length && p.map[i + 1] === (rp + 1) % n && p.quality[i + 1] >= o.minQ) junction[rp]++;
        if (ok) { good[rp]++; (strand === '+' ? fwd : rev)[rp]++; goodBases++; }
        const same = ref[rp] === b || (dna.IUPAC[ref[rp]] && dna.IUPAC[ref[rp]].length > 1 && dna.IUPAC[ref[rp]].includes(b));
        if (same) { if (ok) agree[rp]++; }
        else { const a = alt[rp] || (alt[rp] = {}); const e = a[b] || (a[b] = { good: [], low: [] }); e[ok ? 'good' : 'low'].push({ read: read.name, strand, q }); }
      }
      for (const rp of p.deletions) { const e = del[rp] || (del[rp] = { good: [], low: [] }); e.good.push({ read: read.name, strand, q: 0 }); }
      for (const x of p.insertions) {
        const q = p.quality[x.readIndex], key = x.after + ':' + p.bases[x.readIndex];
        const e = ins.get(key) || { after: x.after, base: p.bases[x.readIndex], good: [], low: [] };
        e[q >= o.minQ ? 'good' : 'low'].push({ read: read.name, strand, q }); ins.set(key, e);
      }
      readInfo.push({ name: read.name, strand, from, to, aligned: p.aligned, identity: p.identity, goodBases });
    }
    // coverage
    const covered = new Array(n);
    for (let i = 0; i < n; i++) covered[i] = good[i] >= o.minDepth && (!o.bothStrands || (fwd[i] > 0 && rev[i] > 0));
    const inRequired = i => required.some(r => (r.from <= r.to ? i >= r.from && i < r.to : i >= r.from || i < r.to));
    const missing = new Array(n).fill(false);
    for (let i = 0; i < n; i++) missing[i] = inRequired(i) && !covered[i];
    const uncoveredAll = rangesOf(covered.map(x => !x), true, o.circular);
    const uncovered = rangesOf(missing, true, o.circular);
    const regions = required.map(r => {
      let len = 0, cov = 0, minD = Infinity;
      const miss = new Array(n).fill(false);
      for (let i = 0; i < n; i++) { if (!(r.from <= r.to ? i >= r.from && i < r.to : i >= r.from || i < r.to)) continue; len++; miss[i] = !covered[i]; if (covered[i]) cov++; minD = Math.min(minD, good[i]); }
      return { label: r.label, from: r.from, to: r.to, length: len, covered: cov, fraction: len ? cov / len : 1, minDepth: len ? minD : 0, uncovered: rangesOf(miss, true, o.circular) };
    });
    // differences
    const differences = [];
    const verdictOf = (g, agreeN) => (g.good.length && !agreeN ? 'confirmed' : g.good.length ? 'conflict' : 'unconfirmed');
    for (let i = 0; i < n; i++) {
      if (alt[i]) for (const b of Object.keys(alt[i]).sort()) {
        const g = alt[i][b];
        differences.push({ type: 'substitution', pos: i, ref: ref[i], alt: b, status: verdictOf(g, agree[i]), reads: g.good.concat(g.low), goodSupport: g.good.length, lowSupport: g.low.length, agreeing: agree[i], depth: good[i], inRequired: inRequired(i) });
      }
      if (del[i]) differences.push({ type: 'deletion', pos: i, ref: ref[i], alt: '', status: verdictOf(del[i], agree[i]), reads: del[i].good, goodSupport: del[i].good.length, lowSupport: 0, agreeing: agree[i], depth: good[i], inRequired: inRequired(i) });
    }
    for (const e of ins.values()) {
      const at = mod(e.after, n || 1), agreeN = junction[at];
      differences.push({ type: 'insertion', pos: e.after, ref: '', alt: e.base, status: verdictOf(e, agreeN), reads: e.good.concat(e.low), goodSupport: e.good.length, lowSupport: e.low.length, agreeing: agreeN, depth: good[at] || 0, inRequired: inRequired(at) });
    }
    differences.sort((a, b) => a.pos - b.pos);
    const live = differences.filter(d => d.inRequired);
    let verdict, why;
    if (live.some(d => d.status === 'confirmed')) { verdict = 'MISMATCH'; why = live.filter(d => d.status === 'confirmed').length + ' confirmed difference(s) from the reference'; }
    else if (live.some(d => d.status === 'conflict')) { verdict = 'REVIEW'; why = 'reads disagree with each other at ' + live.filter(d => d.status === 'conflict').length + ' position(s)'; }
    else if (!readInfo.length) { verdict = 'INCOMPLETE'; why = 'no read matched the reference'; }
    else if (uncovered.length) { verdict = 'INCOMPLETE'; why = 'part of the sequence to check is not covered to the required depth'; }
    else { verdict = 'MATCH'; why = 'every position to check is covered to the required depth and no confirmed difference was found'; }
    const reqLen = regions.reduce((s, r) => s + r.length, 0), reqCov = regions.reduce((s, r) => s + r.covered, 0);
    return {
      verdict, why, reference: { length: n, circular: o.circular }, thresholds: { minQ: o.minQ, minDepth: o.minDepth, bothStrands: o.bothStrands, minIdentity: o.minIdentity, minAligned: o.minAligned },
      reads: readInfo, unplaced, depth: good, covered, regions, uncovered, uncoveredAll, differences, fractionCovered: reqLen ? reqCov / reqLen : 1
    };
  }

  // Runs of positions where `flags[i] === value`; on a circular sequence a run touching both ends is one range over the origin.
  function rangesOf(flags, value, circular) {
    const n = flags.length, out = [];
    let start = -1;
    for (let i = 0; i <= n; i++) {
      const hit = i < n && flags[i] === value;
      if (hit && start < 0) start = i;
      if (!hit && start >= 0) { out.push({ from: start, to: i }); start = -1; }
    }
    if (circular && out.length > 1 && out[0].from === 0 && out[out.length - 1].to === n) { const last = out.pop(); out[0] = { from: last.from, to: out[0].to }; }
    else if (circular && out.length === 1 && out[0].from === 0 && out[0].to === n) return out;
    return out;
  }

  const lenOf = (r, n) => (r.from < r.to ? r.to - r.from : n - r.from + r.to);
  const show = (r) => (r.from + 1).toLocaleString('en-US') + '-' + (r.to === 0 ? 0 : r.to).toLocaleString('en-US');

  function reportText(rep) {
    const n = rep.reference.length, t = rep.thresholds, L = [];
    L.push('Verdict: ' + rep.verdict + '. ' + rep.why + '.');
    L.push('Reference: ' + n.toLocaleString('en-US') + ' bp, ' + (rep.reference.circular ? 'circular' : 'linear') + '.');
    L.push('Thresholds: base quality at least ' + t.minQ + ', depth at least ' + t.minDepth + (t.bothStrands ? ' with both strands' : '') + '; a read must match over at least ' + t.minAligned + ' bases at ' + Math.round(t.minIdentity * 100) + '% or better.');
    L.push('Covered: ' + (rep.fractionCovered * 100).toFixed(1) + '% of the sequence to check.');
    for (const r of rep.reads) L.push('Read ' + r.name + ': ' + r.strand + ' strand, reference ' + (r.from + 1) + '-' + r.to + ', identity ' + (r.identity * 100).toFixed(1) + '%, ' + r.goodBases + ' bases at or above the quality threshold.');
    for (const u of rep.unplaced) L.push('Not used: ' + u.name + ' (' + u.reason + ').');
    if (rep.uncovered.length) L.push('Not covered: ' + rep.uncovered.map(r => show(r) + ' (' + lenOf(r, n) + ' bp)').join(', ') + '.');
    for (const d of rep.differences) {
      const what = d.type === 'substitution' ? d.ref + (d.pos + 1) + d.alt : d.type === 'deletion' ? 'deletion of ' + d.ref + ' at ' + (d.pos + 1) : 'insertion of ' + d.alt + ' after ' + (d.pos + 1);
      L.push('Difference: ' + what + ' [' + d.status + '], supported by ' + d.goodSupport + ' read(s) at quality ' + t.minQ + ' or more' + (d.lowSupport ? ' and ' + d.lowSupport + ' below it' : '') + '; ' + d.agreeing + ' good read(s) agree with the reference; depth ' + d.depth + (d.inRequired ? '' : '; outside the sequence to check') + '.');
    }
    return L.join('\n');
  }

  // ── primer walking ──
  const planDefaults = { skip: 40, readLen: 700, margin: 20, primerLen: 20, window: 12, tmMin: 52, tmMax: 64, gcMin: 40, gcMax: 60, maxSteps: 20 };

  function countOccurrences(ref, seq, circular) {
    const hay = circular ? ref + ref.slice(0, seq.length - 1) : ref;
    let c = 0;
    for (let i = hay.indexOf(seq); i >= 0; i = hay.indexOf(seq, i + 1)) c++;
    return c;
  }

  // Scores a candidate primer; lower is better. Everything that counts against it is listed in `notes`.
  function judge(ref, seq, o, circular) {
    const notes = [];
    let pen = 0;
    if (/[^ACGT]/.test(seq)) return { penalty: Infinity, notes: ['contains an ambiguous base'] };
    const f = primers.dnaFacts(seq, null);
    if (f.tm < o.tmMin || f.tm > o.tmMax) { pen += 2 * Math.min(Math.abs(f.tm - o.tmMin), Math.abs(f.tm - o.tmMax)); notes.push('Tm ' + f.tm.toFixed(1) + ' outside ' + o.tmMin + '-' + o.tmMax); }
    if (f.gc < o.gcMin || f.gc > o.gcMax) { pen += Math.min(Math.abs(f.gc - o.gcMin), Math.abs(f.gc - o.gcMax)) / 5; notes.push('GC ' + f.gc.toFixed(0) + '% outside ' + o.gcMin + '-' + o.gcMax); }
    if (!/[GC]$/.test(seq)) { pen += 1; notes.push('3′ end is not G or C'); }
    if (/(.)\1{3,}/.test(seq)) { pen += 3; notes.push('run of four or more of one base'); }
    if ((seq.slice(-5).match(/[GC]/g) || []).length > 3) { pen += 1; notes.push('more than three G or C in the last five bases'); }
    const occ = countOccurrences(ref, seq, circular) + countOccurrences(ref, dna.reverseComplement(seq), circular);
    if (occ > 1) { pen += 10; notes.push('binds ' + occ + ' places in the reference'); }
    return { penalty: pen, notes, tm: f.tm, gc: f.gc };
  }

  // Best primer whose 3' end is at `p` or within the search window of it. dir +1: primer on the top strand ends at p. dir -1: primer on the bottom strand, 3' end at p.
  function pickPrimer(ref, p, dir, o, circular) {
    const n = ref.length;
    let best = null;
    for (let d = 0; d <= o.window; d++) {
      for (const sgn of d ? [-1, 1] : [1]) {
        // a candidate moved away from the ideal in the direction that keeps its read start before the gap (towards the known sequence) costs nothing extra
        const e = p + sgn * d;
        const lo = dir > 0 ? e - o.primerLen + 1 : e, hi = dir > 0 ? e + 1 : e + o.primerLen;
        if (!circular && (lo < 0 || hi > n)) continue;
        const win = [];
        for (let i = lo; i < hi; i++) win.push(ref[mod(i, n)]);
        const top = win.join(''), seq = dir > 0 ? top : dna.reverseComplement(top);
        const j = judge(ref, seq, o, circular), pen = j.penalty + d * 0.05 + (dir > 0 ? (sgn > 0 ? 0.5 : 0) : (sgn < 0 ? 0.5 : 0));
        if (!isFinite(pen)) continue;
        if (!best || pen < best.penalty) best = { seq, from: lo, to: hi, end3: e, strand: dir > 0 ? '+' : '-', tm: j.tm, gc: j.gc, penalty: pen, notes: j.notes };
      }
    }
    return best;
  }

  function planGaps(reference, report, opts) {
    const o = Object.assign({}, planDefaults, opts || {});
    const ref = String(reference).toUpperCase(), n = ref.length, circular = !!report.reference.circular;
    const out = [];
    for (const g of report.uncovered) {
      const len = lenOf(g, n), start = g.from, end = g.from + len;       // unrolled coordinates: the gap is start..end
      const options = [];
      for (const dir of [1, -1]) {
        const steps = [];
        let frontier = dir > 0 ? start : end, complete = false, note = '';
        for (let s = 0; s < o.maxSteps; s++) {
          // forward: the read is reliable from 3' end + 1 + skip to 3' end + 1 + readLen; choose the end so reliability starts `margin` before the frontier
          const p = dir > 0 ? frontier - 1 - o.skip - o.margin : frontier + o.skip + o.margin;
          const pr = pickPrimer(ref, p, dir, o, circular);
          if (!pr) { note = 'No primer can be placed near ' + (mod(p, n) + 1) + (circular ? '' : ' (the end of the sequence)') + '.'; break; }
          const cover = dir > 0 ? { from: pr.end3 + 1 + o.skip, to: pr.end3 + 1 + o.readLen } : { from: pr.end3 - o.readLen, to: pr.end3 - o.skip };
          steps.push({ primer: pr, covers: { from: mod(cover.from, n), to: mod(cover.to, n), length: cover.to - cover.from } });
          if (dir > 0 ? cover.to >= end + o.margin : cover.from <= start - o.margin) { complete = true; break; }
          const next = dir > 0 ? cover.to : cover.from;
          if (dir > 0 ? next <= frontier : next >= frontier) { note = 'The read length leaves no room to move on.'; break; }
          frontier = next;
        }
        options.push({ direction: dir > 0 ? 'forward' : 'reverse', steps, complete, note, penalty: steps.reduce((t, x) => t + x.primer.penalty, 0) });
      }
      options.sort((a, b) => (b.complete - a.complete) || (a.steps.length - b.steps.length) || (a.penalty - b.penalty));
      out.push({ gap: { from: g.from, to: g.to, length: len }, options, best: options[0] });
    }
    return out;
  }

  return { consensusCall, place, assemble, verify, reportText, planGaps, planDefaults, defaults, rangesOf };
});
