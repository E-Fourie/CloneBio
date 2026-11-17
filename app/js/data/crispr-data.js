// PAM table for the CRISPR guide finder (Wave 2 spec 02, section 5.4).
//
// STATUS: EVERY ENTRY IS marked verified: false. The PAM sequences and citations were written from memory and have not been looked up
// again; a volume or page could be wrong. Entries can be edited here (add a row, or correct one). An entry may be marked verified: true
// only with a `checkedAgainst` note naming what it was compared with; test/cloning-crispr.test.js fails otherwise.
//
// Fields:
//   id          short name used by the finder
//   nuclease    the enzyme (or engineered variant) the PAM belongs to
//   pam         the PAM in IUPAC letters, written 5' to 3' on the strand that carries the protospacer
//   side        'after': the PAM follows the protospacer (3' of it); 'before': the PAM precedes it (5' of it)
//   guideLength protospacer length in bases
//   cutOffset   for blunt cutters with a PAM that follows: bases between the cut and the PAM (null when the cut is not modelled)
//   note        what to keep in mind
//   source      the paper that describes it
(function (root) {
  const E = (id, nuclease, pam, side, guideLength, cutOffset, note, source) => ({ id, nuclease, pam, side, guideLength, cutOffset, note, source, verified: false, checkedAgainst: null });
  const data = {
    meta: { verified: false, note: 'UNVERIFIED: written from memory, not checked against the papers.' },
    pams: [
      E('spcas9', 'SpCas9', 'NGG', 'after', 20, 3, 'The usual choice. Cuts 3 bases before the PAM.', 'Jinek M et al. Science 2012;337:816-821'),
      E('spcas9-nag', 'SpCas9 (weak PAM)', 'NAG', 'after', 20, 3, 'A weaker PAM of the same enzyme; listed because it can cause off-target cuts.', 'Hsu PD et al. Nat Biotechnol 2013;31:827-832'),
      E('spcas9-ng', 'SpCas9-NG', 'NG', 'after', 20, 3, 'An engineered variant that accepts a shorter PAM.', 'Nishimasu H et al. Science 2018;361:1259-1262'),
      E('spg', 'SpG', 'NGN', 'after', 20, 3, 'An engineered variant that accepts NGN.', 'Walton RT et al. Science 2020;368:290-296'),
      E('spry', 'SpRY', 'NNN', 'after', 20, 3, 'An engineered variant with almost no PAM requirement (R is preferred over Y at the second base). Many guides result; the finder lists every position.', 'Walton RT et al. Science 2020;368:290-296'),
      E('spcas9-vqr', 'SpCas9-VQR', 'NGAN', 'after', 20, 3, 'An engineered variant for NGA PAMs.', 'Kleinstiver BP et al. Nature 2015;523:481-485'),
      E('spcas9-vrer', 'SpCas9-VRER', 'NGCG', 'after', 20, 3, 'An engineered variant for NGCG PAMs.', 'Kleinstiver BP et al. Nature 2015;523:481-485'),
      E('sacas9', 'SaCas9', 'NNGRRT', 'after', 21, 3, 'A smaller enzyme; the guide is usually 21 to 23 bases.', 'Ran FA et al. Nature 2015;520:186-191'),
      E('sacas9-kkh', 'SaCas9-KKH', 'NNNRRT', 'after', 21, 3, 'An engineered variant that accepts NNNRRT.', 'Kleinstiver BP et al. Nat Biotechnol 2015;33:1293-1298'),
      E('cas12a', 'Cas12a', 'TTTV', 'before', 23, null, 'The PAM comes before the guide, and the cut is staggered and far from the PAM (not modelled here).', 'Zetsche B et al. Cell 2015;163:759-771')
    ]
  };
  if (typeof module === 'object' && module.exports) module.exports = data;
  else (root.CloneBioData = root.CloneBioData || {}).crispr = data;
})(typeof self !== 'undefined' ? self : this);
