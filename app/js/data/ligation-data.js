// Overhang pairing data for Golden Gate fidelity (Wave 1 spec 04, section 5.1).
//
// STATUS: UNVERIFIED PLACEHOLDER. The measured four-base overhang ligation data this module is meant to hold is the matrix of
// ligation counts in
//   Potapov V, Ong JL, Kucera RB, Langhorst BW, Bilotti K, Pryor JM, Cantor EJ, Canton B, Knight TF, Evans TC Jr, Lohman GJS.
//   "Comprehensive Profiling of Four Base Overhang Ligation Fidelity by T4 DNA Ligase and Application to DNA Assembly."
//   ACS Synthetic Biology 2018, 7(11):2665-2674. doi:10.1021/acssynbio.8b00333
// That table could not be checked against the paper, so no count is entered here. Until it is, the affinity of two overhangs comes
// from a three-number structural model (below). The three numbers are NOT measured values and are not taken from the paper. They
// only say that a perfect pair beats a G-with-T pair, which beats any other mismatch.
//
// To replace the placeholder: fill `counts` (an object keyed by overhang x, each value an object keyed by overhang y, the number of
// ligation events of x with y, all 256 x 256 or the 4^4 rows the paper reports), then set meta.verified to true and fill
// meta.source.checkedAgainst and meta.source.checkedBy. test/cloning-fidelity.test.js fails if verified is true without these.
(function (root) {
  const data = {
    meta: {
      verified: false,
      kind: 'structural-placeholder',
      source: {
        citation: 'Potapov et al. 2018, ACS Synth Biol 7(11):2665-2674, doi:10.1021/acssynbio.8b00333',
        checkedAgainst: null,
        checkedBy: null
      },
      note: 'UNVERIFIED: pair weights below are placeholders, not measured data.'
    },
    // weight of one base pairing, used four times per overhang pair (UNVERIFIED placeholders)
    model: { wc: 1, wobble: 0.15, mismatch: 0.01 },
    counts: null
  };
  if (typeof module === 'object' && module.exports) module.exports = data;
  else (root.CloneBioData = root.CloneBioData || {}).ligation = data;
})(typeof self !== 'undefined' ? self : this);
