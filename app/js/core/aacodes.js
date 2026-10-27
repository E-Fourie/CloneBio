// Amino acid letter codes: one-letter to three-letter and back, for copying a protein (or a translation) in either form.
//
//   const A = CloneBio.aacodes;
//   A.toThree('MAG*')        -> 'MetAlaGlyTer'           A.toThree('MAG', { sep: '-' }) -> 'Met-Ala-Gly'
//   A.toOne('MetAlaGlyTer')  -> 'MAG*'
//   A.translate('ATGGCT', 0) -> 'MA'  (the reading frame is 0, 1 or 2; a stop is '*')
//
// Besides the 20 standard residues: B Asx, Z Glx, J Xle, U Sec, O Pyl, X Xaa and the stop * Ter. Anything else is Xaa.
// Spaces, digits and dashes in the input are ignored.
(function (root, factory) {
  const dna = (typeof module === 'object' && module.exports) ? require('./dna.js') : root.CloneBio.dna;
  const api = factory(dna);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).aacodes = api;
})(typeof self !== 'undefined' ? self : this, function (dna) {
  const THREE = {
    A: 'Ala', R: 'Arg', N: 'Asn', D: 'Asp', C: 'Cys', Q: 'Gln', E: 'Glu', G: 'Gly', H: 'His', I: 'Ile', L: 'Leu', K: 'Lys', M: 'Met', F: 'Phe',
    P: 'Pro', S: 'Ser', T: 'Thr', W: 'Trp', Y: 'Tyr', V: 'Val', B: 'Asx', Z: 'Glx', J: 'Xle', U: 'Sec', O: 'Pyl', X: 'Xaa', '*': 'Ter'
  };
  const ONE = {};
  for (const k of Object.keys(THREE)) ONE[THREE[k].toUpperCase()] = k;

  function toThree(seq, opts) {
    const sep = (opts && opts.sep) || '';
    const out = [];
    for (const c of String(seq == null ? '' : seq).toUpperCase().replace(/[\s\d-]/g, '')) out.push(THREE[c] || 'Xaa');
    return out.join(sep);
  }

  // Three-letter names back to letters. Unknown names become X. Returns '' for text that is not made of three-letter names.
  function toOne(text) {
    const t = String(text == null ? '' : text).replace(/[\s\d-]/g, '');
    if (t.length % 3) return '';
    let out = '';
    for (let i = 0; i < t.length; i += 3) out += ONE[t.slice(i, i + 3).toUpperCase()] || 'X';
    return out;
  }

  function translate(seq, frame) { return dna.translate(String(seq).toUpperCase().replace(/U/g, 'T'), frame || 0); }

  return { THREE, toThree, toOne, translate };
});
