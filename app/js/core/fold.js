// Nearest-neighbour fold of short oligos: the most stable hairpin, the most stable duplex of two oligos, and the
// stability of a primer's 3' end. For ranking and flagging primers; it is not a full thermodynamic fold.
//
// Model (energies in kcal/mol at 37 °C):
//   stacks      thermo.stackDG, the nearest-neighbour table in thermo.js (SantaLucia 1998)
//   hairpin loops of 3 to 10 bases from SantaLucia and Hicks 2004 (Annu Rev Biophys Biomol Struct 33:415), log extrapolation above 10
//   one internal mismatch costs a flat 1.0 and replaces the two stacks beside it (an approximation)
//   each terminal A-T pair at a helix end costs 0.05 (SantaLucia and Hicks 2004)
//   a duplex of two oligos pays the helix initiation of 0.98 once (as in primers.js before this module)
// A stem needs at least 3 base pairs and at most 2 mismatches, and two mismatches are never next to each other.
// Not modelled: dangling ends, bulges, multi-branch folds, salt and temperature other than 37 °C.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const thermo = (typeof module === 'object' && module.exports) ? require('./thermo.js') : root.CloneBio.thermo;
  const api = factory(dna, thermo);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).fold = api;
})(typeof self !== 'undefined' ? self : this, function (dna, thermo) {
  const LIMITS = { mismatch: 1.0, terminalAT: 0.05, init: 0.98, minPairs: 3, maxMismatches: 2, minLoop: 3, maxLoop: 30, minDuplexPairs: 3 };
  const LOOP = { 3: 3.5, 4: 3.5, 5: 3.3, 6: 4.0, 7: 4.2, 8: 4.3, 9: 4.5, 10: 4.6 };
  const loopPenalty = l => (LOOP[l] !== undefined ? LOOP[l] : 4.6 + 0.3 * Math.log(l / 10));
  const clean = s => thermo.clean(s);
  const pairs = (x, y) => dna.COMPLEMENT[x] === y;
  const isAT = b => b === 'A' || b === 'T';
  const terminal = (x, y) => (isAT(x) && isAT(y) ? LIMITS.terminalAT : 0);
  const round = v => Math.round(v * 1e6) / 1e6;

  // ── hairpin ───────────────────────────────────────────────

  // The most stable hairpin of `seq`: { dg, stem (pairs), loop (bases), pairs: [[i, j]], structure: dot-bracket }.
  // dg is 0 and the other fields empty when no stem of 3 pairs can form.
  function hairpin(seq) {
    const s = clean(seq), n = s.length;
    const none = { dg: 0, stem: 0, loop: 0, pairs: [], structure: '.'.repeat(n) };
    if (n < 2 * LIMITS.minPairs + LIMITS.minLoop) return none;
    const memo = new Map();
    // Best stem whose outer pair is (i, j) and which closes inward to the loop; counted from the inside out is awkward, so
    // this works from the outside in: stem(i, j, c, m) is the best energy of the helix from pair (i, j) inward, where c is the
    // number of pairs still to be counted (capped at minPairs) and m the mismatches still allowed.
    function inner(i, j, need, mm) {
      // pair (i, j) is paired. Either it closes the loop, or the next step inward is a stack or a single mismatch.
      const key = i + ',' + j + ',' + need + ',' + mm;
      if (memo.has(key)) return memo.get(key);
      let best = null;
      const loop = j - i - 1;
      if (loop >= LIMITS.minLoop && loop <= LIMITS.maxLoop && need <= 1) {
        best = { e: loopPenalty(loop) + terminal(s[i], s[j]), list: [[i, j]], loop };
      }
      // a stack: the next pair inward is also a pair
      if (loop - 2 >= LIMITS.minLoop && pairs(s[i + 1], s[j - 1])) {
        const r = inner(i + 1, j - 1, Math.max(0, need - 1), mm);
        if (r) { const e = r.e + thermo.stackDG(s[i], s[i + 1]); if (!best || e < best.e) best = { e, list: [[i, j]].concat(r.list), loop: r.loop }; }
      }
      // one mismatch, then a pair
      if (mm > 0 && loop - 4 >= LIMITS.minLoop && !pairs(s[i + 1], s[j - 1]) && pairs(s[i + 2], s[j - 2])) {
        const r = inner(i + 2, j - 2, Math.max(0, need - 1), mm - 1);
        if (r) { const e = r.e + LIMITS.mismatch; if (!best || e < best.e) best = { e, list: [[i, j]].concat(r.list), loop: r.loop }; }
      }
      memo.set(key, best);
      return best;
    }
    let best = null;
    for (let i = 0; i < n; i++) for (let j = i + LIMITS.minLoop + 1 + 2 * (LIMITS.minPairs - 1); j < n; j++) {
      if (!pairs(s[i], s[j])) continue;
      // an outermost pair at an end of a stem next to a mismatch would be a loop, so it must be followed by a stack or the loop
      const r = inner(i, j, LIMITS.minPairs, LIMITS.maxMismatches);
      if (!r) continue;
      const e = r.e + terminal(s[i], s[j]) - 0;   // outer terminal AT penalty (the inner one is in the loop term)
      if (!best || e < best.e - 1e-9) best = { e, list: r.list, loop: r.loop };
    }
    if (!best || best.e >= 0) return none;
    const st = ('.').repeat(n).split('');
    for (const [a, b] of best.list) { st[a] = '('; st[b] = ')'; }
    return { dg: round(best.e), stem: best.list.length, loop: best.loop, pairs: best.list, structure: st.join('') };
  }

  // ── duplex of two oligos ──────────────────────────────────

  // The most stable way oligo `a` can pair with oligo `b` (both written 5' to 3'): { dg, length (pairs), endsAt3, pairs: [[i in a, j in b]] }.
  // endsAt3 says the paired stretch reaches the last base of `a`, so a polymerase could extend `a` from there.
  function dimer(a, b) {
    const x = clean(a), yb = clean(b), y = dna.reverseComplement(yb);
    let best = { dg: 0, length: 0, endsAt3: false, pairs: [] };
    for (let shift = -(y.length - 1); shift < x.length; shift++) {
      // walk this diagonal: x[i] against y[i - shift]
      const lo = Math.max(0, shift), hi = Math.min(x.length, y.length + shift);
      for (let start = lo; start < hi; start++) {
        if (x[start] !== y[start - shift]) continue;
        let e = LIMITS.init + terminal(x[start], y[start - shift]), mm = 0, np = 1, list = [[start, start - shift]], last = start;
        const consider = end => {
          if (np < LIMITS.minDuplexPairs) return;
          const total = e + terminal(x[end], y[end - shift]);
          if (total < best.dg - 1e-9) best = { dg: round(total), length: np, endsAt3: end === x.length - 1, pairs: list.map(([i, jy]) => [i, yb.length - 1 - jy]) };
        };
        consider(start);
        for (let i = start + 1; i < hi; i++) {
          if (x[i] === y[i - shift]) {
            if (x[i - 1] === y[i - 1 - shift]) e += thermo.stackDG(x[i - 1], x[i]);
            else e += LIMITS.mismatch;        // the mismatch cost stands in for the two stacks beside it
            np++; list = list.concat([[i, i - shift]]); last = i;
            consider(i);
          } else {
            // one mismatch is allowed, never two in a row, never past the allowed count
            if (mm >= LIMITS.maxMismatches || i - 1 !== last || i + 1 >= hi) break;
            if (x[i + 1] !== y[i + 1 - shift]) break;
            mm++;
          }
        }
      }
    }
    return best;
  }

  // ── 3' stability ──────────────────────────────────────────

  // Free energy (kcal/mol, 37 °C, no salt term) of the last `n` bases (default 5) paired with their complement: the "end stability"
  // that primer design programs limit, so a primer is not so sticky at its 3' end that it mis-primes. More negative is stickier.
  function threePrimeStability(seq, n) {
    const s = clean(seq), k = n || 5;
    if (s.length < 2) return 0;
    return round(thermo.duplexDG(s.slice(-k)));
  }

  return { LIMITS, LOOP, loopPenalty, hairpin, dimer, threePrimeStability };
});
