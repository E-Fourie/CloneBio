// Synthesis limits for the synthesis feasibility check (Wave 2 spec 02, section 5.1).
//
// STATUS: EVERY VALUE BELOW IS AN UNVERIFIED GENERIC STARTING VALUE chosen for this program. None is a supplier's published limit, none was
// checked against a supplier's page, and the file makes no claim about any supplier. Each limit carries:
//   value        the number
//   unit         what it counts
//   status       'UNVERIFIED' (all of them today) or 'VERIFIED'
//   source       where a person checked it (a page address or document name); null until someone has
//   dateChecked  the date (YYYY-MM-DD) the person checked it; null until then
//   dateEntered  the date the starting value was written here
// To record a limit you have checked: change the value, set status to 'VERIFIED', name the source and the date. test/cloning-synthesis.test.js
// fails if a limit is VERIFIED without a source and a real date, so a number cannot look checked when it is not.
// The file is plain data: add a profile of your own (for example for the supplier you use) by copying one and renaming it. Do not put a
// supplier's name in the id or label of a profile unless every limit in it is VERIFIED.
(function (root) {
  const ENTERED = '2026-11-17';
  const L = (value, unit) => ({ value, unit, status: 'UNVERIFIED', source: null, dateChecked: null, dateEntered: ENTERED });
  const BASIS = 'UNVERIFIED generic starting values written for this program: not a supplier\'s limits. Check your supplier\'s current limits before ordering.';
  const profiles = [
    {
      id: 'generic-oligo', label: 'Generic oligonucleotide', kind: 'oligo', basisText: BASIS,
      limits: {
        minLength: L(15, 'nt'), maxLength: L(100, 'nt'),
        gcMin: L(20, '% of the whole sequence'), gcMax: L(80, '% of the whole sequence'),
        homopolymerMax: L(6, 'bases in a row'),
        repeatMin: L(12, 'bases (a repeated stretch this long or longer is reported)'),
        windowSize: L(40, 'bases'), windowGcMin: L(15, '% inside one window'), windowGcMax: L(85, '% inside one window')
      }
    },
    {
      id: 'generic-gene-fragment', label: 'Generic double-stranded gene fragment', kind: 'fragment', basisText: BASIS,
      limits: {
        minLength: L(200, 'bp'), maxLength: L(1500, 'bp'),
        gcMin: L(25, '% of the whole sequence'), gcMax: L(65, '% of the whole sequence'),
        homopolymerMax: L(10, 'bases in a row'),
        repeatMin: L(20, 'bases (a repeated stretch this long or longer is reported)'),
        windowSize: L(50, 'bases'), windowGcMin: L(15, '% inside one window'), windowGcMax: L(80, '% inside one window'),
        overlap: L(30, 'bp shared by neighbouring fragments when splitting')
      }
    },
    {
      id: 'generic-long-fragment', label: 'Generic long double-stranded fragment', kind: 'fragment', basisText: BASIS,
      limits: {
        minLength: L(300, 'bp'), maxLength: L(3000, 'bp'),
        gcMin: L(25, '% of the whole sequence'), gcMax: L(65, '% of the whole sequence'),
        homopolymerMax: L(10, 'bases in a row'),
        repeatMin: L(20, 'bases (a repeated stretch this long or longer is reported)'),
        windowSize: L(50, 'bases'), windowGcMin: L(15, '% inside one window'), windowGcMax: L(80, '% inside one window'),
        overlap: L(30, 'bp shared by neighbouring fragments when splitting')
      }
    }
  ];
  const data = { meta: { kind: 'generic-starting-values', verified: false, note: BASIS }, profiles };
  if (typeof module === 'object' && module.exports) module.exports = data;
  else (root.CloneBioData = root.CloneBioData || {}).synthesisProfiles = data;
})(typeof self !== 'undefined' ? self : this);
