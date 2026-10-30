// Lines a primer's own letters up against the DNA it is said to bind.
//
//   align(primer, template) -> { ops, tail, trim, mismatches, insertions, deletions }
//
// `primer` is 5′→3′. `template` is the bound stretch read in the primer's direction (for a reverse primer, the reverse complement of
// the top strand between the primer's two ends). The whole template stretch is used, the primer's 3′ end finishes it, and any letters
// at the primer's 5′ end that come before it are a tail (an overhang that does not pair). Inside the stretch a letter can be:
//   { t: 'm', p, j }  pairs with template base j        { t: 'x', p, j }  sits against base j but does not match (mismatch)
//   { t: 'i', p, after } is in the primer only (a bulge in the primer), between template base `after` and the next one
//   { t: 'd', j }     template base j has no primer letter (a gap in the primer)       { t: 't', p } a tail letter
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).primeralign = api;
})(typeof self !== 'undefined' ? self : this, function () {
  // A letter that does not pair costs more than a pair earns, so a stretch at the primer's 5′ end that does not really pair drops out
  // of the alignment and is shown as tail instead of being forced against the DNA across gaps and mismatches.
  const MATCH = 2, MISS = -3, GAP = -3;
  const same = (a, b) => a === b || a === 'N' || b === 'N';

  function align(primer, template) {
    const P = String(primer).toUpperCase(), T = String(template).toUpperCase(), m = P.length, n = T.length;
    const H = [];
    for (let i = 0; i <= m; i++) H.push(new Float64Array(n + 1));
    for (let i = 1; i <= m; i++) {
      for (let j = 1; j <= n; j++) {
        const diag = H[i - 1][j - 1] + (same(P[i - 1], T[j - 1]) ? MATCH : MISS);
        H[i][j] = Math.max(0, diag, H[i - 1][j] + GAP, H[i][j - 1] + GAP);
      }
    }
    const ops = [];
    let i = m, j = n;
    while (i > 0 && j > 0 && H[i][j] > 0) {
      const eq = same(P[i - 1], T[j - 1]);
      if (H[i][j] === H[i - 1][j - 1] + (eq ? MATCH : MISS)) { ops.push({ t: eq ? 'm' : 'x', p: i - 1, j: j - 1 }); i--; j--; }
      else if (H[i][j] === H[i - 1][j] + GAP) { ops.push({ t: 'i', p: i - 1, after: j - 1 }); i--; }
      else { ops.push({ t: 'd', j: j - 1 }); j--; }
    }
    // what is left at the primer's 5′ end is tail; template bases left of where the pairing starts are not part of the site (`trim`)
    const trim = j;
    while (i > 0) { ops.push({ t: 't', p: i - 1 }); i--; }
    ops.reverse();
    const count = k => ops.filter(o => o.t === k).length;
    // a polymerase extends a primer from its 3′ end, so a primer whose last three letters do not all pair is flagged
    const last3 = ops.filter(o => o.t !== 't' && o.t !== 'd').slice(-3);
    return { ops, tail: count('t'), trim, mismatches: count('x'), insertions: count('i'), deletions: count('d'), threePrimeOk: last3.length === 3 && last3.every(o => o.t === 'm') };
  }

  return { align };
});
