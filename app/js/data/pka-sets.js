// Sets of pK values for the ionising groups of a protein, used to show the charge-versus-pH curve and the isoelectric point as a range
// (Wave 1 spec 05, P2). Different sets give different answers; showing the spread is the honest thing to do.
//
// Each set says where it comes from and whether the numbers were checked against that source:
//   status 'verified'    every number was compared with the cited source (or with the table already in protein-constants.js, which is
//                        tested against an independent calculation) on `checkedOn`;
//   status 'UNVERIFIED'  the numbers were written down from memory or from a summary of a data file and have NOT been checked against the
//                        cited source. They are shown with that label in the program. test/pka-sets.test.js fails if a set is marked
//                        'verified' without a source and a check date, so a set cannot become verified by editing the label alone.
// A set holds: nterm, cterm (free ends) and side: pK of K, R, H (positive) and D, E, C, Y (negative). A set may also hold
// ntermByResidue and ctermByResidue: end pK values that depend on the residue at that end.
(function (root) {
  const sets = [
    {
      id: 'expasy', name: 'Bjellqvist (ExPASy)', status: 'verified', checkedOn: '2026-11-12',
      source: 'Bjellqvist B et al. (1993) Electrophoresis 14:1023-1031; end values depending on the end residue from Bjellqvist B et al. (1994) Electrophoresis 15:529-539; as tabulated in the ExPASy ProtParam and Biopython tables already held in protein-constants.js',
      note: 'The same table the program has always used for its pI. Checked by test against protein-constants.js and against the independent bisection in protein.js.',
      nterm: 7.5, cterm: 3.55, side: { K: 10.0, R: 12.0, H: 5.98, D: 4.05, E: 4.45, C: 9.0, Y: 10.0 },
      ntermByResidue: { A: 7.59, M: 7.0, S: 6.93, P: 8.36, T: 6.82, V: 7.44, E: 7.7 }, ctermByResidue: { D: 4.55, E: 4.75 }
    },
    {
      id: 'iep-table', name: 'Open-suite iep table', status: 'UNVERIFIED', checkedOn: null,
      source: 'the iep data file (Epk.dat) of an open sequence-analysis suite, which the project\u2019s naming rule keeps from being named; the file itself was not read in full, and a summary of it gave the amino end as 7.5 whereas the author remembered 8.6',
      note: 'The two recollections of the amino-end value disagree, so this set stays UNVERIFIED until the data file is read.',
      nterm: 7.5, cterm: 3.6, side: { K: 10.8, R: 12.5, H: 6.5, D: 3.9, E: 4.1, C: 8.5, Y: 10.1 }
    },
    {
      id: 'lehninger', name: 'Textbook values (Lehninger)', status: 'UNVERIFIED', checkedOn: null,
      source: 'Nelson DL, Cox MM, Lehninger Principles of Biochemistry (table of side-chain pK values); edition and page not checked',
      note: 'Written from memory; textbook editions differ in the second decimal.',
      nterm: 9.69, cterm: 2.34, side: { K: 10.53, R: 12.48, H: 6.0, D: 3.65, E: 4.25, C: 8.18, Y: 10.07 }
    },
    {
      id: 'sillero', name: 'Sillero and Ribeiro', status: 'UNVERIFIED', checkedOn: null,
      source: 'Sillero A, Ribeiro JM (1989) Anal Biochem 179:319-325; values not checked against the paper',
      note: 'Written from memory.',
      nterm: 8.2, cterm: 3.2, side: { K: 10.4, R: 12.0, H: 6.4, D: 4.0, E: 4.5, C: 9.0, Y: 10.0 }
    },
    {
      id: 'grimsley', name: 'Grimsley, Scholtz and Pace', status: 'UNVERIFIED', checkedOn: null,
      source: 'Grimsley GR, Scholtz JM, Pace CN (2009) Protein Sci 18:247-251; values not checked against the paper (the paper gives both model-compound and average-in-protein values and it is not known here which are written below)',
      note: 'Written from memory; which of the paper’s two sets this is has not been established.',
      nterm: 7.7, cterm: 3.3, side: { K: 10.5, R: 12.04, H: 6.6, D: 3.5, E: 4.2, C: 6.8, Y: 10.3 }
    }
  ];
  if (typeof module === 'object' && module.exports) module.exports = sets;
  else (root.CloneBioData = root.CloneBioData || {}).pkaSets = sets;
})(typeof self !== 'undefined' ? self : this);
