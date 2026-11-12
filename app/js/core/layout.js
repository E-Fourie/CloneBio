// @ts-check
// Layout helpers shared by the views. Pure functions with no DOM, so they can be tested.
(/** @param {{ CloneBio?: any, CloneBioData?: any }} root @param {Function} factory */ function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).layout = api;
})(typeof self !== 'undefined' ? self : this, function () {
  // Splits a range into plain intervals; one that runs over the origin gives two.
  function intervals(r, n) { return r.from > r.to ? [[r.from, n], [0, r.to]] : [[r.from, r.to]]; }

  // Gives each item a lane (0, 1, 2 ...) so that items sharing a lane never overlap.
  // items: [{ parts: [{ from, to }] }]. Returns an array of lane numbers in the same order.
  // Earlier-starting and longer items get the lower lanes.
  function assignLanes(items, n) {
    const order = items.map((it, i) => ({ i, start: Math.min(...it.parts.map(p => p.from)), len: it.parts.reduce((t, p) => t + Math.abs(p.to - p.from), 0) }))
      .sort((a, b) => a.start - b.start || b.len - a.len);
    const lanes = [];   // each lane is a list of [from, to] intervals already placed
    const out = new Array(items.length).fill(0);
    for (const o of order) {
      const iv = [].concat(...items[o.i].parts.map(p => intervals(p, n)));
      let k = 0;
      for (; k < lanes.length; k++) if (!iv.some(a => lanes[k].some(b => a[0] < b[1] && b[0] < a[1]))) break;
      if (k === lanes.length) lanes.push([]);
      lanes[k].push(...iv);
      out[o.i] = k;
    }
    return out;
  }

  // Moves angles (radians, on a circle) apart until neighbours are at least `minGap` apart, where the
  // room allows. Order around the circle is kept. Returns new angles in the input order.
  function spreadAngles(angles, minGap) {
    const n = angles.length;
    if (n < 2) return angles.slice();
    const TAU = Math.PI * 2;
    const idx = angles.map((a, i) => i).sort((p, q) => angles[p] - angles[q]);
    const pos = idx.map(i => angles[i]);
    if (n * minGap >= TAU) { for (let k = 0; k < n; k++) pos[k] = pos[0] + (k * TAU) / n; } else {
      for (let pass = 0; pass < 200; pass++) {
        let moved = false;
        for (let k = 0; k < n; k++) {
          const next = (k + 1) % n;
          const gap = k === n - 1 ? pos[next] + TAU - pos[k] : pos[next] - pos[k];
          if (gap < minGap - 1e-9) {
            const push = (minGap - gap) / 2;
            pos[k] -= push; pos[next] += push; moved = true;
          }
        }
        if (!moved) break;
      }
    }
    const out = new Array(n);
    idx.forEach((orig, k) => { out[orig] = pos[k]; });
    return out;
  }

  // Same for positions on a line: keeps at least `minGap` between neighbours, within [lo, hi].
  function spreadLine(values, minGap, lo, hi) {
    const n = values.length;
    const idx = values.map((v, i) => i).sort((a, b) => values[a] - values[b]);
    const pos = idx.map(i => values[i]);
    for (let pass = 0; pass < 200; pass++) {
      let moved = false;
      for (let k = 0; k + 1 < n; k++) {
        const gap = pos[k + 1] - pos[k];
        if (gap < minGap - 1e-9) { const push = (minGap - gap) / 2; pos[k] -= push; pos[k + 1] += push; moved = true; }
      }
      if (pos[0] < lo) { const d = lo - pos[0]; for (let k = 0; k < n; k++) pos[k] += d; moved = true; }
      if (pos[n - 1] > hi) { const d = pos[n - 1] - hi; for (let k = 0; k < n; k++) pos[k] -= d; moved = true; }
      if (!moved) break;
    }
    const out = new Array(n);
    idx.forEach((orig, k) => { out[orig] = pos[k]; });
    return out;
  }

  // A round tick spacing that gives roughly `target` ticks across `n` bases.
  function tickStep(n, target) {
    const raw = n / (target || 10);
    const pow = Math.pow(10, Math.floor(Math.log10(Math.max(raw, 1))));
    for (const m of [1, 2, 5, 10]) if (m * pow >= raw) return Math.max(1, m * pow);
    return pow * 10;
  }

  // Human text for a position range, 1-based: "101..250", or "2601..3000, 1..50" over the origin.
  function rangeText(r, n) {
    if (r.from === r.to) return 'between ' + r.from + ' and ' + (r.from + 1);
    return r.from > r.to ? (r.from + 1) + '..' + n + ', 1..' + r.to : (r.from + 1) + '..' + r.to;
  }

  function locationsText(locs, n) {
    return locs.map(l => rangeText(l, n)).join(', ');
  }

  // Stack labels in a column: each wants to sit at `wanted[i]` (a height), none may sit closer than `gap` to the next, and the
  // order is kept. Labels that crowd each other are moved together as a block about their own wishes, so nothing overlaps and
  // each label strays as little as it must. Returns the heights in the order given.
  function packColumn(wanted, gap) {
    const order = wanted.map((v, i) => i).sort((a, b) => wanted[a] - wanted[b] || a - b);
    const blocks = [];                      // { first, count, top }: a run of labels packed `gap` apart from `top`
    order.forEach((idx, k) => {
      blocks.push({ first: k, count: 1, top: wanted[idx] });
      while (blocks.length > 1) {
        const b = blocks[blocks.length - 1], a = blocks[blocks.length - 2];
        if (a.top + a.count * gap <= b.top + 1e-9) break;
        // merge b into a: their wishes, each less its place in the run, are averaged
        let sum = 0;
        for (let j = a.first; j < b.first + b.count; j++) sum += wanted[order[j]] - (j - a.first) * gap;
        a.count += b.count; a.top = sum / a.count; blocks.pop();
      }
    });
    const out = new Array(wanted.length);
    for (const b of blocks) for (let j = 0; j < b.count; j++) out[order[b.first + j]] = b.top + j * gap;
    return out;
  }

  // The room a primer takes along the sequence, as plain stretches that do not wrap: its own bases, a 5′ tail beyond them, and `label` bases for the
  // arrowhead and name past the 3′ end. On a circular sequence a tail or a name that reaches past one end carries on at the other, so it is split
  // there; on a linear one it stops at the end. `locations` is the primer's site ({ from, to }, from > to when it runs over the origin),
  // `fwd` says which strand, `trim` is how many bases of the site's 5′ side do not pair, and `tail` how many unpaired bases hang off the 5′ end.
  function primerSpans(locations, n, circular, o) {
    const out = [];
    for (const l of locations) {
      const own = l.from <= l.to ? l.to - l.from : n - l.from + l.to;
      const start = o.fwd ? l.from + o.trim - o.tail : l.from - o.label;
      const len = Math.min(n, own - o.trim + o.tail + o.label);
      if (!circular) { const a = Math.max(0, start), b = Math.min(n, start + len); if (b > a) out.push({ from: a, to: b }); continue; }
      const a = ((start % n) + n) % n;
      if (a + len <= n) out.push({ from: a, to: a + len });
      else { out.push({ from: a, to: n }); out.push({ from: 0, to: a + len - n }); }
    }
    return out;
  }

  // The parts of one annotation may not share bases. `parts` are as typed in the annotation window: { from, to } counting from 1, both ends
  // included, with from > to for a part that runs over the end of a circular sequence and carries on from the start. Returns null when no two
  // parts overlap; otherwise { a, b } (indexes of the first pair that do) and, when one part simply runs on into the other's start,
  // { part, endAtMost }: the last position that part can end at.
  function partsOverlap(parts, n) {
    const spans = g => (g.from <= g.to ? [[g.from, g.to]] : [[g.from, n], [1, g.to]]);        // included ends, counting from 1
    const covers = (g, pos) => spans(g).some(([x, y]) => pos >= x && pos <= y);
    for (let i = 0; i < parts.length; i++) for (let j = i + 1; j < parts.length; j++) {
      const A = parts[i], B = parts[j];
      if (!spans(A).some(([a1, a2]) => spans(B).some(([b1, b2]) => a1 <= b2 && b1 <= a2))) continue;
      const found = { a: i, b: j };
      // A runs on over B's first base (without having started inside B): it must stop just before it, and the other way round
      if (covers(A, B.from) && !covers(B, A.from)) { found.part = i; found.endAtMost = B.from - 1 || n; }
      else if (covers(B, A.from) && !covers(A, B.from)) { found.part = j; found.endAtMost = A.from - 1 || n; }
      return found;
    }
    return null;
  }

  return { intervals, assignLanes, spreadAngles, spreadLine, packColumn, tickStep, rangeText, locationsText, primerSpans, partsOverlap };
});
