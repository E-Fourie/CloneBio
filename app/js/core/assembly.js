// Assembly: modelling DNA pieces with their real ends and joining them, for restriction cloning, Golden Gate,
// TA / blunt cloning and homology (overlap) assembly.
//
// A fragment is double-stranded DNA with explicit single-stranded ends:
//   top, bot   the two strands as strings, with the position of the first base of each along a shared line
//   topFrom, botFrom   those positions (the smaller is 0)
//   segments, botSegments   where each base of each strand came from: [{ doc, from, to, reversed }] in order, so features can follow
// `top` is the top strand 5′→3′ left to right; `bot` holds, for each position where the bottom strand has a base, that
// base, also left to right (so the bottom strand reads 5′→3′ from right to left). Where both strands are present the
// bases are complementary. An end is blunt when both strands stop together, or has a 5′ or 3′ overhang.
//
// Two fragments can be joined end to end when their ends match: both blunt, or overhangs of the same kind where the
// right fragment's overhang is the reverse complement of the left one's. A product is a ring of fragments.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const enz = (typeof module === 'object' && module.exports) ? require('./enzymes.js') : root.CloneBio.enzymes;
  const dig = (typeof module === 'object' && module.exports) ? require('./digest.js') : root.CloneBio.digest;
  const loc = (typeof module === 'object' && module.exports) ? require('./location.js') : root.CloneBio.location;
  const api = factory(dna, enz, dig, loc);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).assembly = api;
})(typeof self !== 'undefined' ? self : this, function (dna, enz, dig, loc) {
  const mod = (a, n) => ((a % n) + n) % n;
  const rev = s => s.split('').reverse().join('');
  const comp = s => dna.complement(s);
  const rc = s => dna.reverseComplement(s);

  // Bases start..end-1 of the sequence laid out as a line: on a circular sequence positions outside 0..n-1 wrap round.
  function unrolled(seq, start, end, circular) {
    if (!circular) return seq.slice(start, end);
    const n = seq.length;
    let out = '';
    for (let i = start; i < end; i++) out += seq[mod(i, n)];
    return out;
  }

  // ── building fragments ─────────────────────────────────────

  function makeFragment(p) {
    const shift = Math.min(p.topFrom, p.botFrom);
    return {
      name: p.name || 'fragment', top: p.top, bot: p.bot, topFrom: p.topFrom - shift, botFrom: p.botFrom - shift,
      // where each base of each strand came from; the bottom strand's pieces are named by the top-strand position they pair with
      segments: p.segments || [{ doc: null, from: 0, to: p.top.length, reversed: false }],
      botSegments: p.botSegments || p.segments || [{ doc: null, from: 0, to: p.bot.length, reversed: false }],
      origin: p.origin || null
    };
  }

  // A fragment from a fully paired stretch `ds` plus its two ends. An end is { kind: 'blunt' } or
  // { kind: '5' | '3', seq } where seq is the overhang read 5′→3′ on the strand that carries it.
  function fragmentWithEnds(ds, left, right, extra) {
    const l = left || { kind: 'blunt', seq: '' }, r = right || { kind: 'blunt', seq: '' };
    let top = ds, bot = comp(ds), topFrom = 0, botFrom = 0;
    if (l.kind === '5') { top = l.seq + top; botFrom = l.seq.length; }          // the top strand reaches further left
    else if (l.kind === '3') { bot = rev(l.seq) + bot; topFrom = l.seq.length; }   // the bottom strand reaches further left
    if (r.kind === '3') top = top + r.seq;                                     // the top strand reaches further right
    else if (r.kind === '5') bot = bot + rev(r.seq);                           // the bottom strand reaches further right
    return makeFragment(Object.assign({ top, bot, topFrom, botFrom }, extra || {}));
  }

  // A blunt double-stranded piece of `seq`, remembering which part of `doc` it is (for carrying features).
  function bluntFragment(doc, from, to, name) {
    // from === to on a circular sequence is the whole circle opened at that one place
    const whole = from === to && doc.circular;
    const seq = whole ? doc.seq.slice(from) + doc.seq.slice(0, from) : dna.sliceRange(doc.seq, { from, to });
    const segments = [];
    if (from < to) segments.push({ doc, from, to, reversed: false });
    else { segments.push({ doc, from, to: doc.seq.length, reversed: false }); if (to > 0) segments.push({ doc, from: 0, to, reversed: false }); }
    return makeFragment({ name: name || doc.name, top: seq, bot: comp(seq), topFrom: 0, botFrom: 0, segments, botSegments: segments.map(x => Object.assign({}, x)), origin: { doc, from, to } });
  }

  // Cuts the pieces out of `doc` with the named enzymes, keeping each piece's real ends. Returns
  // { fragments, unknown, notes }. A circular sequence cut once gives one linear piece; an uncut one gives none.
  function fragmentsFromDigest(doc, names) {
    const r = dig.digest(doc, names);
    const n = doc.seq.length, circular = !!doc.circular, seq = doc.seq;
    const half = Math.floor(n / 2);
    const cuts = r.cuts.map(p => ({ top: p.pos, delta: mod(p.site.cutBottom - p.site.cutTop + half, n) - half, enzymes: p.enzymes }));
    const out = [];
    const notes = r.notes.slice();
    const piece = (a, b, topEnd, nameBits) => {
      const topStart = a.top, len = topEnd - topStart;
      const botStart = topStart + a.delta, botEnd = topEnd + b.delta;
      if (len <= 0 || botEnd - botStart <= 0) { notes.push('Two cuts are too close together to leave a fragment (' + nameBits + ').'); return; }
      const top = unrolled(seq, topStart, topEnd, circular), bot = comp(unrolled(seq, botStart, botEnd, circular));
      const L = Math.min(topStart, botStart);
      const pieces = (begin, count) => {
        const segs = [];
        let at = mod(begin, n), remaining = count;
        while (remaining > 0) { const chunk = Math.min(remaining, n - at); segs.push({ doc, from: at, to: at + chunk, reversed: false }); remaining -= chunk; at = 0; }
        return segs;
      };
      out.push(makeFragment({
        name: doc.name + ' (' + (mod(topStart, n) + 1) + '..' + (mod(topEnd - 1, n) + 1) + ')', top, bot, topFrom: topStart - L, botFrom: botStart - L,
        segments: pieces(topStart, len), botSegments: pieces(botStart, botEnd - botStart),
        origin: { doc, from: mod(topStart, n), to: mod(topEnd, n), left: a.enzymes || null, right: b.enzymes || null }
      }));
    };
    if (cuts.length === 0) return { fragments: [], unknown: r.unknown, notes: notes.concat(['No enzyme cuts ' + doc.name + '.']) };
    if (circular) {
      for (let i = 0; i < cuts.length; i++) {
        const a = cuts[i], b = cuts[(i + 1) % cuts.length];
        const topEnd = cuts.length === 1 ? a.top + n : (b.top > a.top ? b.top : b.top + n);
        piece(a, b, topEnd, a.enzymes.join('/') + ' to ' + b.enzymes.join('/'));
      }
    } else {
      const pts = [{ top: 0, delta: 0, enzymes: null }].concat(cuts, [{ top: n, delta: 0, enzymes: null }]);
      for (let i = 0; i + 1 < pts.length; i++) piece(pts[i], pts[i + 1], pts[i + 1].top, 'piece ' + (i + 1));
    }
    return { fragments: out, unknown: r.unknown, notes };
  }

  // ── ends and joining ───────────────────────────────────────

  // What an end looks like: { kind: 'blunt' } or { kind: '5' | '3', seq } (see the top of the file).
  function endInfo(f, side) {
    const topEnd = f.topFrom + f.top.length, botEnd = f.botFrom + f.bot.length;
    if (side === 'left') {
      if (f.topFrom === f.botFrom) return { kind: 'blunt', seq: '' };
      if (f.topFrom < f.botFrom) return { kind: '5', seq: f.top.slice(0, f.botFrom - f.topFrom) };
      return { kind: '3', seq: rev(f.bot.slice(0, f.topFrom - f.botFrom)) };
    }
    if (topEnd === botEnd) return { kind: 'blunt', seq: '' };
    if (topEnd > botEnd) return { kind: '3', seq: f.top.slice(f.top.length - (topEnd - botEnd)) };
    return { kind: '5', seq: rev(f.bot.slice(f.bot.length - (botEnd - topEnd))) };
  }

  // The same molecule turned end for end.
  function flip(f) {
    const topEnd = f.topFrom + f.top.length, botEnd = f.botFrom + f.bot.length, W = Math.max(topEnd, botEnd);
    return makeFragment({
      name: f.name, top: rev(f.bot), bot: rev(f.top), topFrom: W - botEnd, botFrom: W - topEnd,
      // the new top strand is the old bottom strand, read the other way, and vice versa
      segments: f.botSegments.slice().reverse().map(s => Object.assign({}, s, { reversed: !s.reversed })),
      botSegments: f.segments.slice().reverse().map(s => Object.assign({}, s, { reversed: !s.reversed })), origin: f.origin
    });
  }

  // Can the right end of `a` be joined to the left end of `b`?
  function canJoin(a, b) {
    const x = endInfo(a, 'right'), y = endInfo(b, 'left');
    if (x.kind !== y.kind) return false;
    return x.kind === 'blunt' || y.seq === rc(x.seq);
  }

  function join(a, b) {
    return makeFragment({ name: a.name + ' + ' + b.name, top: a.top + b.top, bot: a.bot + b.bot, topFrom: a.topFrom, botFrom: a.botFrom, segments: a.segments.concat(b.segments), botSegments: a.botSegments.concat(b.botSegments) });
  }

  // Checks that wherever both strands are present they pair. Used to test the model.
  function isPaired(f) {
    for (let i = 0; i < f.top.length; i++) {
      const col = f.topFrom + i, j = col - f.botFrom;
      if (j >= 0 && j < f.bot.length && dna.COMPLEMENT[f.top[i]] !== f.bot[j]) return false;
    }
    return true;
  }

  // ── rings of fragments ─────────────────────────────────────

  // Every ring that uses each fragment once, each in either orientation, where neighbouring ends match. The first
  // fragment is held in its given orientation (the same ring turned over is not listed again). Returns
  // [{ order: [{ index, flipped }], seq, junctions: [{ from, to, kind, overhang }] }]. Options: limit (products).
  function assembleCircular(frags, opts) {
    const o = Object.assign({ limit: 200, budget: 300000, join: canJoin }, opts || {});
    const n = frags.length, results = [];
    if (!n) return results;
    const first = frags[0];
    const used = new Array(n).fill(false);
    used[0] = true;
    const path = [{ index: 0, flipped: false, f: first }];
    let steps = 0;
    const record = () => {
      const junctions = [];
      for (let i = 0; i < path.length; i++) {
        const a = path[i], b = path[(i + 1) % path.length];
        const e = endInfo(a.f, 'right');
        junctions.push({ from: a.index, to: b.index, kind: e.kind, overhang: e.seq });
      }
      results.push({ order: path.map(p => ({ index: p.index, flipped: p.flipped })), frags: path.map(p => p.f), seq: path.map(p => p.f.top).join(''), junctions });
    };
    (function dfs(count) {
      if (results.length >= o.limit || ++steps > o.budget) return;
      const last = path[path.length - 1].f;
      if (count === n) { if (o.join(last, first)) record(); return; }
      for (let i = 1; i < n; i++) {
        if (used[i]) continue;
        for (const flipped of [false, true]) {
          const cand = flipped ? flip(frags[i]) : frags[i];
          if (!o.join(last, cand)) continue;
          used[i] = true; path.push({ index: i, flipped, f: cand });
          dfs(count + 1);
          path.pop(); used[i] = false;
        }
      }
    })(1);
    return results;
  }

  // ── turning a ring into a sequence with its features ───────

  // The product as a document: the pieces' top strands joined, with every feature of every source that
  // falls inside a piece, moved to its new place (and turned round for a flipped piece). A feature keeps its parts in the order
  // it reads them; parts are never sorted by position, and only the pieces of one part that meet end to end are joined again.
  function buildDoc(product, name) {
    const recs = new Map();         // a source feature -> the pieces of it that ended up in the product
    let offset = 0;
    for (const f of product.frags) {
      let segOffset = offset;
      for (const seg of f.segments) {
        if (seg.doc) {
          const srcLen = seg.doc.seq.length;
          for (const feat of seg.doc.features) {
            feat.locations.forEach((part, pi) => {
              const add = (key, piece, len) => {
                let rec = recs.get(feat);
                if (!rec) { rec = { feat, hits: [], covered: 0, srcLen }; recs.set(feat, rec); }
                rec.hits.push({ pi, key, piece });
                rec.covered += len;
              };
              if (loc.isSite(part)) {
                const b = part.from;
                if (b < seg.from || b > seg.to) return;
                const site = Object.assign({}, part, { site: true });
                add([0, 0], seg.reversed ? loc.flipPart(site, segOffset + seg.to) : loc.shiftPart(site, segOffset - seg.from), 0);
                return;
              }
              loc.physicalParts([part], srcLen).forEach((ph, k) => {
                const lo = Math.max(ph.from, seg.from), hi = Math.min(ph.to, seg.to);
                if (hi <= lo) return;
                const cp = loc.cutPart(ph, lo, hi, lo);
                const piece = seg.reversed ? loc.flipPart(cp, segOffset + seg.to) : loc.shiftPart(cp, segOffset - seg.from);
                add([k, (part.strand || 0) < 0 ? -lo : lo], piece, hi - lo);
              });
            });
          }
        }
        segOffset += seg.to - seg.from;
      }
      offset += f.top.length;
    }
    const features = [];
    for (const rec of recs.values()) {
      // parts in the order the feature reads them; the pieces of one part in the order of the source, then joined where they meet
      const hits = rec.hits.map((h, i) => Object.assign({ i }, h)).sort((p, q) => p.pi - q.pi || p.key[0] - q.key[0] || p.key[1] - q.key[1] || p.i - q.i);
      const locations = [];
      let lastPart = -1, lastKey = -1;
      for (const h of hits) {
        const prev = locations[locations.length - 1], s = h.piece.strand || 0;
        const touches = prev && lastPart === h.pi && lastKey === h.key[0] && !loc.isSite(h.piece) && !loc.isSite(prev) && (prev.strand || 0) === s &&
          (s < 0 ? prev.from === h.piece.to : prev.to === h.piece.from);
        if (touches) {
          // the pieces meet: one part again, with the far end's flag
          if (s < 0) { prev.from = h.piece.from; if (h.piece.openFrom) prev.openFrom = true; else delete prev.openFrom; } else { prev.to = h.piece.to; if (h.piece.openTo) prev.openTo = true; else delete prev.openTo; }
        } else locations.push(Object.assign({}, h.piece));
        lastPart = h.pi; lastKey = h.key[0];
      }
      const origLen = rec.feat.locations.reduce((t, l) => t + (loc.isSite(l) ? 0 : (l.from > l.to ? rec.srcLen - l.from + l.to : l.to - l.from)), 0);
      const partial = rec.covered < origLen;
      const qualifiers = JSON.parse(JSON.stringify(rec.feat.qualifiers));
      if (partial) qualifiers.note = (qualifiers.note || []).concat(['partial: the original feature continues beyond this piece']);
      const out = Object.assign({}, rec.feat, { id: undefined, strand: locations[0].strand, locations, qualifiers });
      delete out.remote;
      if (rec.feat.qOrder) out.qOrder = JSON.parse(JSON.stringify(rec.feat.qOrder));
      features.push(out);
    }
    return { name: name || 'Assembly', molecule: 'DNA', circular: true, seq: product.seq, features, primers: [], meta: {} };
  }

  return { makeFragment, fragmentWithEnds, bluntFragment, fragmentsFromDigest, endInfo, flip, canJoin, join, isPaired, assembleCircular, buildDoc };
});
