// Cloning methods built on the assembly engine (assembly.js): what each one needs, what it makes, and what to
// look out for.
//
//   restrictionClone({ vector, insert })     cut a vector and an insert with enzymes and ligate
//   restrictionClone({ vector, inserts })    the same with several inserts, joined in the order given
//   goldenGate({ parts, enzyme })            Type IIS assembly of several parts
//   overlapAssemble(pieces, opts)            homology-based (overlap) assembly
//   designOverlapPrimers(pieces, opts)       primers with overlapping tails for such an assembly
//   endClone({ vector, insert, mode })       TA or blunt insertion into a vector at a chosen place
// Every method returns products as { doc, seq, notes[] } ready to open as a new sequence.
(function (root, factory) {
  const load = n => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('dna'), load('enzymes'), load('digest'), load('assembly'), load('primers'), load('pcr'), load('thermo'), load('fidelity'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).cloning = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, dig, A, pr, pcr, thermo, fid) {
  const rc = dna.reverseComplement;
  const mod = (a, n) => ((a % n) + n) % n;

  // Product positions where one fragment ends and the next begins (the ring's own start included).
  function junctionPositions(product) {
    const out = [];
    let at = 0;
    product.frags.forEach(f => { out.push(at); at += f.top.length; });
    return out;
  }

  // Which of the enzymes cut within a few bases of each junction of a product (so a joint is a recognisable site).
  function sitesAtJunctions(product, names, doc) {
    const ring = { seq: product.seq, circular: true };
    const found = [];
    const pos = junctionPositions(product);
    const E = enz.enzymesNamed(names);
    return pos.map(p => {
      const hits = [];
      for (const e of E) for (const s of enz.findSites(ring.seq, true, e)) {
        const a = s.from, b = s.from + e.site.length, shifted = [p, p + ring.seq.length];
        if (shifted.some(q => a < q + 2 && b > q - 2) || (s.to < s.from && (p < 6 || p > ring.seq.length - 6))) hits.push(e.name);
      }
      return [...new Set(hits)];
    });
  }

  const fragLabel = f => f.name + ', ' + f.top.length.toLocaleString('en-US') + ' bp';

  // ── restriction cloning ────────────────────────────────────

  // spec: { vector: { doc, enzymes, pick }, insert: { doc, enzymes, pick } }; pick is the index of the fragment to use
  // (the largest vector piece and the smallest insert piece when not given).
  function restrictionClone(spec) {
    if (spec.inserts && spec.inserts.length > 1) return restrictionCloneMulti(spec);
    if (spec.inserts && spec.inserts.length === 1 && !spec.insert) spec = Object.assign({}, spec, { insert: spec.inserts[0] });
    const v = A.fragmentsFromDigest(spec.vector.doc, spec.vector.enzymes), i = A.fragmentsFromDigest(spec.insert.doc, spec.insert.enzymes);
    const notes = [].concat(v.notes, i.notes);
    const out = { vectorFragments: v.fragments, insertFragments: i.fragments, products: [], notes, unknown: v.unknown.concat(i.unknown) };
    if (!v.fragments.length || !i.fragments.length) return out;
    const pickV = spec.vector.pick != null ? spec.vector.pick : v.fragments.reduce((b, f, k) => (f.top.length > v.fragments[b].top.length ? k : b), 0);
    // the default insert is the smallest piece cut at both ends (not a piece running to the end of the molecule)
    const bothCut = i.fragments.map((f, k) => k).filter(k => i.fragments[k].origin && i.fragments[k].origin.left && i.fragments[k].origin.right);
    const pool = bothCut.length ? bothCut : i.fragments.map((f, k) => k);
    const pickI = spec.insert.pick != null ? spec.insert.pick : pool.reduce((b, k) => (i.fragments[k].top.length < i.fragments[b].top.length ? k : b), pool[0]);
    out.vectorPick = pickV; out.insertPick = pickI;
    const vf = v.fragments[pickV], inf = i.fragments[pickI];
    const names = [...new Set(spec.vector.enzymes.concat(spec.insert.enzymes))];
    const rings = A.assembleCircular([vf, inf]);
    // the same ends on both sides of the vector let it close on itself without the insert
    out.selfLigation = A.canJoin(vf, vf);
    out.directional = rings.length === 1;
    for (const p of rings) {
      const flipped = p.order[1].flipped;
      const sites = sitesAtJunctions(p, names, null);
      const productNotes = [];
      // sites[0] is where the ring starts (the insert → vector joint) and sites[1] where the insert begins (vector → insert)
      [1, 0].forEach(k => { const hits = sites[k]; productNotes.push((k === 1 ? 'Joint 1 (vector → insert)' : 'Joint 2 (insert → vector)') + ': ' + (hits.length ? hits.join(', ') + ' site made again' : 'no site made again, so this joint is not cut by these enzymes')); });
      out.products.push({ doc: A.buildDoc(p, spec.vector.doc.name + ' + ' + spec.insert.doc.name + (flipped ? ' (insert reversed)' : '')), seq: p.seq, orientation: flipped ? 'reverse' : 'forward', notes: productNotes, ring: p });
    }
    if (!rings.length) notes.push('These two pieces cannot be joined: their ends do not match. ' + fragLabel(vf) + ' ends with ' + describeEnd(A.endInfo(vf, 'left')) + ' and ' + describeEnd(A.endInfo(vf, 'right')) + '; ' + fragLabel(inf) + ' has ' + describeEnd(A.endInfo(inf, 'left')) + ' and ' + describeEnd(A.endInfo(inf, 'right')) + '.');
    if (out.selfLigation && rings.length) notes.push('The vector\'s two ends match each other, so it can close up again without the insert. Dephosphorylating the vector (phosphatase) before ligation reduces this.');
    if (rings.length > 1) notes.push('The insert can go in either direction (both ends match the vector the same way), so expect both products.');
    else if (rings.length === 1 && !out.selfLigation) notes.push('Only one orientation fits, so the insert goes in one direction.');
    return out;
  }

  // Several inserts, joined vector → insert 1 → insert 2 → … → vector. Each insert is cut with its own enzymes and may go in
  // either direction; only the orders of ends that really match make a ring. spec.inserts: [{ doc, enzymes, pick, name }].
  function restrictionCloneMulti(spec) {
    const N = spec.inserts.length;
    const v = A.fragmentsFromDigest(spec.vector.doc, spec.vector.enzymes);
    const sets = spec.inserts.map(x => A.fragmentsFromDigest(x.doc, x.enzymes));
    const notes = [].concat(v.notes, ...sets.map(x => x.notes));
    const out = { vectorFragments: v.fragments, insertSets: [], insertFragments: sets[0].fragments, products: [], notes, junctions: [], unknown: v.unknown.concat(...sets.map(x => x.unknown)) };
    const insName = k => 'Insert ' + (k + 1);
    sets.forEach((x, k) => out.insertSets.push({ fragments: x.fragments, pick: null }));
    if (!v.fragments.length || sets.some(x => !x.fragments.length)) return out;
    const pickV = spec.vector.pick != null ? spec.vector.pick : v.fragments.reduce((b, f, i) => (f.top.length > v.fragments[b].top.length ? i : b), 0);
    out.vectorPick = pickV;
    const chosen = sets.map((x, k) => {
      const fr = x.fragments, bothCut = fr.map((f, i) => i).filter(i => fr[i].origin && fr[i].origin.left && fr[i].origin.right), pool = bothCut.length ? bothCut : fr.map((f, i) => i);
      const pick = spec.inserts[k].pick != null ? spec.inserts[k].pick : pool.reduce((b, i) => (fr[i].top.length < fr[b].top.length ? i : b), pool[0]);
      out.insertSets[k].pick = pick;
      return fr[pick];
    });
    out.insertPick = out.insertSets[0].pick;
    const vf = v.fragments[pickV];
    const names = [...new Set(spec.vector.enzymes.concat(...spec.inserts.map(x => x.enzymes)))];
    const parts = [vf].concat(chosen);                                  // parts[0] is the vector, parts[k + 1] insert k
    const pname = i => (i === 0 ? 'Vector' : insName(i - 1));
    // which direction pairs fit at each joint, for the report (a joint is part i → part i + 1, the last one back to the vector)
    const orient = f => [['forward', f], ['reversed', A.flip(f)]];
    const total = parts.length;
    for (let i = 0; i < total; i++) {
      const j = (i + 1) % total, A0 = i === 0 ? [['', parts[0]]] : orient(parts[i]), B0 = j === 0 ? [['', parts[0]]] : orient(parts[j]);
      const fits = [];
      for (const [la, a] of A0) for (const [lb, b] of B0) if (A.canJoin(a, b)) fits.push({ a: la, b: lb });
      const label = pname(i) + ' → ' + pname(j);
      let text;
      if (!fits.length) text = 'does not fit in any direction (' + pname(i) + ' can end with ' + [...new Set(A0.map(([, f]) => describeEnd(A.endInfo(f, 'right'))))].join(' or ') + ', ' + pname(j) + ' can start with ' + [...new Set(B0.map(([, f]) => describeEnd(A.endInfo(f, 'left'))))].join(' or ') + ')';
      else text = 'fits when ' + fits.map(f => [f.a && pname(i) + ' ' + f.a, f.b && pname(j) + ' ' + f.b].filter(Boolean).join(' and ') || 'as they are').join(', or ');
      out.junctions.push({ from: i, to: j, label, ok: fits.length > 0, fits, text });
    }
    // every ring in the order given: each insert forward or reversed
    const rings = [];
    for (let mask = 0; mask < (1 << N); mask++) {
      const path = [{ index: 0, flipped: false, f: vf }];
      let ok = true;
      for (let k = 0; k < N && ok; k++) {
        const flipped = !!(mask & (1 << k)), cand = flipped ? A.flip(chosen[k]) : chosen[k];
        if (!A.canJoin(path[path.length - 1].f, cand)) ok = false; else path.push({ index: k + 1, flipped, f: cand });
      }
      if (!ok || !A.canJoin(path[path.length - 1].f, vf)) continue;
      const junctions = path.map((a, i) => { const e = A.endInfo(a.f, 'right'); return { from: a.index, to: path[(i + 1) % path.length].index, kind: e.kind, overhang: e.seq }; });
      rings.push({ order: path.map(x => ({ index: x.index, flipped: x.flipped })), frags: path.map(x => x.f), seq: path.map(x => x.f.top).join(''), junctions });
    }
    out.selfLigation = A.canJoin(vf, vf);
    out.directional = rings.length === 1;
    const nameOf = x => x.name || x.doc.name;
    for (const p of rings) {
      const sites = sitesAtJunctions(p, names, null);
      // sites[k] is the joint where piece k begins, so joint k (piece k → k + 1) is read from sites[k + 1]
      const productNotes = out.junctions.map((j, k) => { const hits = sites[(k + 1) % sites.length]; return 'Joint ' + (k + 1) + ' (' + j.label + '): ' + (hits.length ? hits.join(', ') + ' site made again' : 'no site made again, so this joint is not cut by these enzymes'); });
      const dirs = p.order.slice(1).map(o => o.index + ' ' + (o.flipped ? 'reversed' : 'forward'));
      out.products.push({ doc: A.buildDoc(p, nameOf(spec.vector) + ' + ' + spec.inserts.map(nameOf).join(' + ') + (p.order.some(o => o.flipped) ? ' (' + p.order.slice(1).map(o => o.index + (o.flipped ? 'R' : 'F')).join(' ') + ')' : '')), seq: p.seq, orientation: '', orientationText: 'inserts ' + dirs.join(', '), notes: productNotes, ring: p });
    }
    if (!rings.length) {
      const bad = out.junctions.filter(j => !j.ok);
      if (bad.length) notes.push('These pieces cannot be joined in this order: ' + bad.map(j => 'joint ' + (out.junctions.indexOf(j) + 1) + ' (' + j.label + ') ' + j.text).join('; ') + '. Change the order, the enzymes or the pieces used.');
      else notes.push('Every joint fits on its own, but no choice of directions closes the whole ring: the directions needed at neighbouring joints contradict each other. Try a different order or other enzymes.');
    } else {
      if (out.selfLigation) notes.push('The vector\'s two ends match each other, so it can close up again without the inserts. Dephosphorylating the vector (phosphatase) before ligation reduces this.');
      if (rings.length > 1) notes.push(rings.length + ' products are possible because some inserts can go in more than one direction; the directions are listed on each.');
      else notes.push('Only one combination of directions fits, so every insert goes in one way.');
    }
    return out;
  }
  function describeEnd(e) { return e.kind === 'blunt' ? 'a blunt end' : 'a ' + e.kind + '′ overhang ' + e.seq; }

  // ── Golden Gate ────────────────────────────────────────────

  // Does the fragment still hold a recognition site of the enzyme on either strand?
  function hasSite(f, e) {
    const re = new RegExp(e.site.split('').map(c => ({ A: 'A', C: 'C', G: 'G', T: 'T', R: '[AG]', Y: '[CT]', S: '[CG]', W: '[AT]', K: '[GT]', M: '[AC]', B: '[CGT]', D: '[AGT]', H: '[ACT]', V: '[ACG]', N: '[ACGT]' })[c]).join(''));
    return re.test(f.top) || re.test(rc(f.top));
  }

  // spec: { enzyme, parts: [{ doc, name, pick }] }. The first part is the destination vector. Each part is cut with the
  // enzyme and the piece that has lost every recognition site is kept (that is how a Golden Gate part is released).
  function goldenGate(spec) {
    const e = enz.byName[spec.enzyme];
    const out = { parts: [], products: [], ends: [], notes: [], errors: [] };
    if (!e) { out.errors.push(spec.enzyme + ' is not an enzyme in the list.'); return out; }
    if (!enz.isTypeIIS(e)) { out.errors.push(spec.enzyme + ' is not a Type IIS enzyme (it cuts inside its own site), so it cannot be used for Golden Gate. Use one such as BsaI, BsmBI, BbsI or SapI.'); return out; }
    const chosen = [];
    spec.parts.forEach((p, index) => {
      // a part may name its own enzyme (for example a vector cut with a different one from the parts); otherwise the shared one is used
      const pname = p.enzyme || spec.enzyme, ep = enz.byName[pname];
      if (ep && !enz.isTypeIIS(ep)) { const msg = pname + ' is not a Type IIS enzyme, so it cannot be used for Golden Gate.'; out.errors.push(msg); out.parts.push({ name: p.name || p.doc.name, fragments: [], candidates: [], pick: null, problem: msg }); return; }
      if (!ep) { out.errors.push(pname + ' is not an enzyme in the list.'); out.parts.push({ name: p.name || p.doc.name, fragments: [], candidates: [], pick: null, problem: pname + ' is not an enzyme in the list.' }); return; }
      const r = A.fragmentsFromDigest(p.doc, [pname]);
      const info = { name: p.name || p.doc.name, fragments: r.fragments, candidates: [], pick: null, problem: '', enzyme: pname };
      r.fragments.forEach((f, k) => { if (!hasSite(f, ep)) info.candidates.push(k); });
      const sites = enz.findSites(p.doc.seq, !!p.doc.circular, ep).length;
      info.sites = sites;
      if (!sites) info.problem = pname + ' does not cut ' + info.name + '.';
      else if (!info.candidates.length) info.problem = 'Every piece of ' + info.name + ' still carries a ' + pname + ' site, so none can be used.';
      else if (p.pick != null) info.pick = p.pick;
      else info.pick = info.candidates.length === 1 ? info.candidates[0] : info.candidates.reduce((b, k) => (r.fragments[k].top.length > r.fragments[b].top.length ? k : b), info.candidates[0]);
      if (info.candidates.length > 1 && p.pick == null) out.notes.push(info.name + ' gives ' + info.candidates.length + ' pieces without a site; the largest is used. Choose another if that is wrong.');
      if (info.problem) out.errors.push(info.problem); else chosen.push(r.fragments[info.pick]);
      out.parts.push(info);
    });
    if (out.errors.length || chosen.length < 2) return out;
    // the ends of every chosen piece, and which other ends they can join
    chosen.forEach((f, i) => {
      for (const side of ['left', 'right']) {
        const end = A.endInfo(f, side);
        const partners = [];
        chosen.forEach((g, j) => {
          for (const flip of [false, true]) {
            const h = flip ? A.flip(g) : g;
            if (side === 'right' && !(i === j && !flip) && A.canJoin(f, h)) partners.push((j + 1) + (flip ? ' (turned round)' : ''));
            if (side === 'left' && !(i === j && !flip) && A.canJoin(h, f)) partners.push((j + 1) + (flip ? ' (turned round)' : ''));
          }
        });
        out.ends.push({ part: i, side, kind: end.kind, seq: end.seq, partners, palindromic: end.kind !== 'blunt' && end.seq === rc(end.seq) });
      }
    });
    for (const x of out.ends) {
      if (x.kind === 'blunt') out.notes.push('Part ' + (x.part + 1) + ' has a blunt ' + x.side + ' end, which cannot be joined by an overhang.');
      else if (!x.partners.length) out.notes.push('Part ' + (x.part + 1) + '\'s ' + x.side + ' overhang (' + x.seq + ') matches no other part, so no complete assembly can form.');
      if (x.palindromic) out.notes.push('Part ' + (x.part + 1) + '\'s ' + x.side + ' overhang (' + x.seq + ') reads the same on both strands, so it can join to itself.');
    }
    // the same overhang at two different joints makes the order ambiguous
    const seen = {};
    for (const x of out.ends.filter(y => y.kind !== 'blunt')) {
      const key = x.side === 'left' ? x.seq : rc(x.seq);
      seen[key] = (seen[key] || 0) + 1;
    }
    for (const k of Object.keys(seen)) if (seen[k] > 2) out.notes.push('The overhang ' + k + ' is used at more than one joint, so the parts can join in more than one order.');
    // how well the overhangs keep each part to its own neighbour (fidelity.js; an estimate unless measured data has been entered)
    const lefts = out.ends.filter(x => x.side === 'left' && x.kind !== 'blunt' && x.seq.length === 4).map(x => x.seq);
    // the ligation counts measured with this very enzyme are used when there are some for it
    if (fid && lefts.length === chosen.length) out.fidelity = fid.setFidelity(lefts, { enzyme: spec.enzyme });
    const rings = A.assembleCircular(chosen);
    for (const p of rings) out.products.push({ doc: A.buildDoc(p, 'Golden Gate assembly' + (rings.length > 1 ? ' ' + (out.products.length + 1) : '')), seq: p.seq, order: p.order, ring: p });
    if (!rings.length && !out.notes.length) out.notes.push('No complete assembly forms from these parts.');
    if (rings.length > 1) out.notes.push(rings.length + ' different assemblies are possible, so the overhangs are not unique to one order.');
    out.chosen = chosen;
    return out;
  }

  // ── homology (overlap) assembly ────────────────────────────

  function overlapLength(a, b, min) {
    const max = Math.min(a.length, b.length);
    for (let k = max; k >= min; k--) if (a.endsWith(b.slice(0, k))) return k;
    return 0;
  }

  // Keeps bases [left, length - right) of a fragment's top strand, with the pieces that say where they came from.
  function trimFragment(f, left, right) {
    const segs = [];
    let at = 0;
    const lo = left, hi = f.top.length - right;
    for (const s of f.segments) {
      const len = s.to - s.from, a = Math.max(lo, at), b = Math.min(hi, at + len);
      if (b > a) {
        const x = a - at, y = b - at;
        segs.push(s.reversed ? Object.assign({}, s, { from: s.to - y, to: s.to - x }) : Object.assign({}, s, { from: s.from + x, to: s.from + y }));
      }
      at += len;
    }
    const top = f.top.slice(lo, hi);
    return A.makeFragment({ name: f.name, top, bot: dna.complement(top), topFrom: 0, botFrom: 0, segments: segs, botSegments: segs, origin: f.origin });
  }

  // pieces: blunt fragments (A.bluntFragment). Options: minOverlap (15), limit. Returns rings in which neighbouring
  // pieces share at least `minOverlap` bases, each piece used once in either direction, with the overlaps removed once.
  function overlapAssemble(frags, opts) {
    const o = Object.assign({ minOverlap: 15, limit: 100, budget: 200000 }, opts || {});
    const n = frags.length, out = [];
    if (!n) return out;
    const used = new Array(n).fill(false);
    used[0] = true;
    const path = [{ index: 0, flipped: false, f: frags[0] }];
    let steps = 0;
    (function dfs(count) {
      if (out.length >= o.limit || ++steps > o.budget) return;
      const last = path[path.length - 1].f;
      if (count === n) {
        const close = overlapLength(last.top, frags[0].top, o.minOverlap);
        if (!close || (n === 1 && close >= last.top.length)) return;      // one piece cannot close on itself by its whole length
        // each joint's overlap is counted once: trim it from the start of the piece that follows
        const trimmed = path.map((p, k) => {
          const ov = k === 0 ? 0 : overlapLength(path[k - 1].f.top, p.f.top, o.minOverlap);
          return trimFragment(p.f, ov, k === path.length - 1 ? close : 0);
        });
        const overlaps = path.map((p, k) => { const nx = path[(k + 1) % path.length]; return overlapLength(p.f.top, nx.f.top, o.minOverlap); });
        out.push({ order: path.map(p => ({ index: p.index, flipped: p.flipped })), frags: trimmed, seq: trimmed.map(t => t.top).join(''), overlaps });
        return;
      }
      for (let i = 1; i < n; i++) {
        if (used[i]) continue;
        for (const flipped of [false, true]) {
          const cand = flipped ? A.flip(frags[i]) : frags[i];
          if (!overlapLength(last.top, cand.top, o.minOverlap)) continue;
          used[i] = true; path.push({ index: i, flipped, f: cand });
          dfs(count + 1);
          path.pop(); used[i] = false;
        }
      }
    })(1);
    return out;
  }

  // pieces: [{ doc, from, to, flip, mode: 'pcr' | 'fixed', name }] in ring order. Each piece's sequence is the region of its
  // document (turned round if `flip`). Options: overlap (total bases shared at each joint, default 30), targetTm,
  // minLen, maxLen, conditions. Returns { pieces: [{ name, fwd, rev, ... }], junctions: [{ overlap, tm }], notes }.
  function designOverlapPrimers(pieces, opts) {
    const o = Object.assign({ overlap: 30, targetTm: 60, minLen: 18, maxLen: 30, conditions: null }, opts || {});
    const n = pieces.length;
    const S = pieces.map(p => { const s = p.from === p.to && p.doc.circular ? p.doc.seq.slice(p.from) + p.doc.seq.slice(0, p.from) : dna.sliceRange(p.doc.seq, { from: p.from, to: p.to }); return p.flip ? rc(s) : s; });
    const half = Math.floor(o.overlap / 2);
    const out = { pieces: [], junctions: [], notes: [] };
    // how many bases a primer on each side of a piece must borrow from its neighbour
    const borrow = (self, other) => (self.mode === 'pcr' ? (other.mode === 'pcr' ? half : o.overlap) : 0);
    const bindBest = (doc, seq, side) => {
      let best = null;
      for (let len = o.minLen; len <= Math.min(o.maxLen, seq.length); len++) {
        const b = side === 'start' ? seq.slice(0, len) : rc(seq.slice(seq.length - len));
        if (/[^ACGT]/.test(b)) continue;
        const sc = pcr.primerPenalty(b, { targetTm: o.targetTm, conditions: o.conditions }, pcr.bindingSites(doc, b, { minExact: Math.min(b.length, 14) }).length);
        if (!best || sc.pen < best.pen) best = { binding: b, pen: sc.pen, notes: sc.notes, tm: sc.info.tm };
      }
      return best;
    };
    pieces.forEach((p, i) => {
      const prev = pieces[(i + n - 1) % n], next = pieces[(i + 1) % n];
      const info = { name: p.name || p.doc.name, mode: p.mode, length: S[i].length };
      if (p.mode === 'pcr') {
        const left = borrow(p, prev), right = borrow(p, next);
        const prevSeq = S[(i + n - 1) % n], nextSeq = S[(i + 1) % n];
        const f = bindBest(p.doc, S[i], 'start'), r = bindBest(p.doc, S[i], 'end');
        if (!f || !r) { out.notes.push(info.name + ': no primer with a usable melting temperature could be made from the piece\'s ends.'); }
        else {
          const ftail = prevSeq.slice(Math.max(0, prevSeq.length - left)), rtail = rc(nextSeq.slice(0, right));
          info.fwd = { name: info.name + '_F', tail: ftail, binding: f.binding, seq: ftail + f.binding, tm: f.tm, notes: f.notes };
          info.rev = { name: info.name + '_R', tail: rtail, binding: r.binding, seq: rtail + r.binding, tm: r.tm, notes: r.notes };
          info.productLength = left + S[i].length + right;
        }
      }
      out.pieces.push(info);
    });
    // What each joint shares. Two PCR pieces each carry half of it; next to a piece that is already cut to length, the PCR
    // piece carries all of it, taken from that neighbour's end.
    const L = o.overlap;
    for (let i = 0; i < n; i++) {
      const a = pieces[i], b = pieces[(i + 1) % n], next = (i + 1) % n;
      let overlap, note = '';
      if (a.mode === 'pcr' && b.mode === 'pcr') overlap = S[i].slice(S[i].length - half) + S[next].slice(0, L - half);
      else if (a.mode === 'fixed' && b.mode === 'pcr') overlap = S[i].slice(S[i].length - L);
      else if (a.mode === 'pcr' && b.mode === 'fixed') overlap = S[next].slice(0, L);
      else { const k = overlapLength(S[i], S[next], 10); overlap = k ? S[i].slice(S[i].length - k) : ''; note = k ? 'these two pieces already overlap' : 'these two pieces do not overlap and are not amplified, so they cannot join'; if (!k) out.notes.push('Pieces ' + (i + 1) + ' and ' + (next + 1) + ' do not overlap and neither is amplified, so no primers can create the overlap.'); }
      out.junctions.push({ between: [i, next], overlap, tm: overlap ? thermo.tmOverlap(overlap, o.conditions).tm : NaN, note });
    }
    return out;
  }

  // ── TA and blunt insertion ─────────────────────────────────

  // spec: { vector: { doc, from, to }, insert: { doc }, mode: 'ta' | 'blunt' }. The vector is opened by removing bases
  // [from, to) (nothing, when from === to). For 'ta' the vector ends carry a single 3′ T and the insert a single 3′ A
  // (as a Taq product does); for 'blunt' neither has an overhang. Returns the products, both directions.
  function endClone(spec) {
    const v = spec.vector.doc, n = v.seq.length, from = spec.vector.from, to = spec.vector.to;
    const removed = to >= from ? to - from : to + n - from;
    const armLen = n - removed, armStart = to % n;
    const arm = (v.seq + v.seq).slice(armStart, armStart + armLen);
    const segs = [];
    let at = armStart, left = armLen;
    while (left > 0) { const chunk = Math.min(left, n - at); segs.push({ doc: v, from: at, to: at + chunk, reversed: false }); left -= chunk; at = 0; }
    const filler = { doc: null, from: 0, to: 1, reversed: false };
    const ta = spec.mode !== 'blunt';
    const vector = ta
      ? A.makeFragment({ name: v.name, top: arm + 'T', bot: 'T' + dna.complement(arm), topFrom: 1, botFrom: 0, segments: segs.concat([filler]), botSegments: [filler].concat(segs.map(s => Object.assign({}, s))) })
      : A.makeFragment({ name: v.name, top: arm, bot: dna.complement(arm), topFrom: 0, botFrom: 0, segments: segs, botSegments: segs.map(s => Object.assign({}, s)) });
    const ins = spec.insert.doc, isegs = [{ doc: ins, from: 0, to: ins.seq.length, reversed: false }];
    const insert = ta
      ? A.makeFragment({ name: ins.name, top: ins.seq + 'A', bot: 'A' + dna.complement(ins.seq), topFrom: 1, botFrom: 0, segments: isegs.concat([filler]), botSegments: [filler].concat(isegs.map(s => Object.assign({}, s))) })
      : A.makeFragment({ name: ins.name, top: ins.seq, bot: dna.complement(ins.seq), topFrom: 0, botFrom: 0, segments: isegs, botSegments: isegs.map(s => Object.assign({}, s)) });
    const rings = A.assembleCircular([vector, insert]);
    const notes = [];
    if (ta) notes.push('TA cloning needs the insert to have a single 3′ A on each end, which Taq-type polymerases add and proofreading polymerases do not. The vector must carry single 3′ T ends at the chosen place.');
    notes.push('Both directions are possible, so expect a mixture and check the orientation.');
    return {
      products: rings.map(p => ({ doc: A.buildDoc(p, v.name + ' + ' + ins.name + (p.order[1].flipped ? ' (insert reversed)' : '')), seq: p.seq, orientation: p.order[1].flipped ? 'reverse' : 'forward', ring: p })),
      notes, vector, insert
    };
  }

  // ── making an insert from a coding sequence ────────────────

  const CLAMP = 'TCA';
  const siteCount = (seq, e) => enz.findSites(seq, false, e).length;

  // Wraps `cds` so that cutting with a Type IIS enzyme releases it with the overhangs `left` and `right` (top-strand letters,
  // each as long as the enzyme's overhang). Returns { dna, warnings } or throws a message that says what to fix.
  function goldenGatePart(spec) {
    const e = enz.byName[spec.enzyme];
    if (!e) throw new Error(spec.enzyme + ' is not an enzyme in the list.');
    if (!enz.isTypeIIS(e)) throw new Error(spec.enzyme + ' is not a Type IIS enzyme, so it cannot be used for Golden Gate.');
    const ov = Math.abs(enz.overhangOf(e)), spacer = e.top - e.site.length;
    if (!(spacer >= 0) || !ov) throw new Error(spec.enzyme + ' does not cut downstream of its site with an overhang, so it cannot be used to release a part.');
    const left = String(spec.left || '').toUpperCase(), right = String(spec.right || '').toUpperCase(), clamp = spec.clamp == null ? CLAMP : String(spec.clamp).toUpperCase();
    for (const [name, o] of [['left', left], ['right', right]]) if (!/^[ACGT]+$/.test(o) || o.length !== ov) throw new Error('The ' + name + ' overhang must be ' + ov + ' bases (A, C, G or T) for ' + spec.enzyme + '.');
    const pad = 'A'.repeat(spacer);
    const dna = clamp + e.site + pad + left + spec.cds + right + rc(pad) + rc(e.site) + rc(clamp);
    const warnings = [];
    if (siteCount(dna, e) !== 2) warnings.push('The finished part has ' + siteCount(dna, e) + ' ' + spec.enzyme + ' sites instead of the two that release it.');
    return { dna, warnings };
  }

  // Wraps `cds` with the sites of the two enzymes that will cut it (the first at the 5′ end, the second at the 3′ end).
  function restrictionInsert(spec) {
    const names = spec.enzymes, e5 = enz.byName[names[0]], e3 = enz.byName[names[1] || names[0]];
    if (!e5 || !e3) throw new Error('Choose enzymes from the list for the insert.');
    const clamp = spec.clamp == null ? CLAMP : String(spec.clamp).toUpperCase();
    const dna = clamp + e5.site + spec.cds + rc(e3.site) + rc(clamp);
    const warnings = [];
    for (const e of [e5, e3]) {
      const expected = e5 === e3 ? 2 : 1;
      const n = siteCount(dna, e);
      if (n !== expected) warnings.push('The finished insert has ' + n + ' ' + e.name + ' site' + (n === 1 ? '' : 's') + ', not ' + expected + '.');
    }
    return { dna, warnings };
  }

  // How much insert gives a chosen insert:vector molar ratio. Moles of double-stranded DNA = mass / (length x 650 g/mol per bp), the usual
  // average for a base pair (the same figure the common ligation calculators use). Masses in ng, amounts in pmol.
  const BP_MASS = 650;
  function ligation({ vectorBp, vectorNg, insertBp, ratio }) {
    const ok = v => Number.isFinite(v) && v > 0;
    if (![vectorBp, vectorNg, insertBp, ratio].every(ok)) return null;
    const pmol = (ng, bp) => ng * 1000 / (bp * BP_MASS);
    const vectorPmol = pmol(vectorNg, vectorBp), insertPmol = vectorPmol * ratio;
    return { insertNg: insertPmol * insertBp * BP_MASS / 1000, vectorPmol, insertPmol };
  }

  return { ligation, goldenGatePart, restrictionInsert, restrictionClone, goldenGate, overlapAssemble, designOverlapPrimers, endClone, hasSite, trimFragment, overlapLength, sitesAtJunctions };
});
