// Element masses, residue formulae and modification changes for peptide and intact-protein masses (Wave 1 spec 05, P4).
//
// STATUS (checked 2026-11-18): these numbers were compared, value by value, with the sources below, which were fetched and read that day.
//
// Monoisotopic masses (the mass of the most abundant isotope of each element), NIST "Atomic Weights and Isotopic Compositions for All
// Elements" (https://physics.nist.gov/cgi-bin/Compositions/stand_alone.pl?ele=&ascii=ascii2&isotype=some), Relative Atomic Mass column:
//   1H 1.00782503223(9), 12C 12 exactly, 14N 14.00307400443(20), 16O 15.99491461957(17), 31P 30.97376199842(70), 32S 31.9720711744(14).
//   CORRECTED on 2026-11-18: the earlier values were the 2003 atomic mass evaluation (Audi et al. 2003) as remembered, and differed from
//   NIST in the 8th to 10th decimal place (H, N, O, S) and the 7th (P: 30.97376163 against 30.97376199842). All six now follow NIST.
// Average masses (abundance-weighted conventional atomic weights): H 1.00794, C 12.0107, N 14.0067, O 15.9994, P 30.973762, S 32.065
//   (the IUPAC 2005 values, Wieser 2006 Pure Appl Chem 78:2051-2066). The NIST page above gives the current standard atomic weights as
//   intervals (H [1.00784,1.00811], C [12.0096,12.0116], N [14.00643,14.00728], O [15.99903,15.99977], S [32.059,32.076]) and P as
//   30.973761998(5); every value used here lies inside its interval (P agrees to 6 decimals), so all are VERIFIED as valid conventional weights.
//   Wieser 2006 itself was not read; the NIST page is the source of this check.
// Proton mass 1.007276466579 u: NIST CODATA "proton mass in u", 1.007 276 466 5789(83) u, 2022 CODATA recommended values
//   (https://physics.nist.gov/cgi-bin/cuu/Value?mpu). CORRECTED from 1.00727646688 (CODATA 2014).
// Residues (C, H, N, O, S counts) and modification changes: the masses they give (with the values above) were compared in
//   test/proteolysis.test.js with the 20 residue masses (mono and average) in SIB FindMod "Mass values used"
//   (page findmod/findmod_masses.html on the SIB web server, section 2), with its modification table for acetylation, amidation, deamidation,
//   dimethylation, formylation, hydroxylation, methylation, myristoylation, palmitoylation, phosphorylation, both pyrrolidone carboxylic
//   acids, sulfation, trimethylation and S-farnesyl (monoisotopic to the digits printed; average masses agree within 0.002 for residues and 0.02 for the larger modifications, the difference being FindMod's older carbon weight 12.011 against 12.0107 here), with Cys_CAM (carbamidomethyl) and Met
//   sulfoxide, and with Unimod records 121 (GG) and 354 (Nitro) (https://www.unimod.org/modifications_view.php?editid1=121 and ...=354).
//   All monoisotopic values agreed. Not covered by any source read: the disulfide change (-2 H) is chemical arithmetic, not a looked-up value.
//
// A residue is an amino acid less one water, written as counts of C, H, N, O, S. A modification is the change in counts when it is added.
(function (root) {
  const d = {
    mono: { H: 1.00782503223, C: 12, N: 14.00307400443, O: 15.99491461957, P: 30.97376199842, S: 31.9720711744 },
    average: { H: 1.00794, C: 12.0107, N: 14.0067, O: 15.9994, P: 30.973762, S: 32.065 },
    proton: 1.007276466579,
    residues: {
      G: { C: 2, H: 3, N: 1, O: 1 }, A: { C: 3, H: 5, N: 1, O: 1 }, S: { C: 3, H: 5, N: 1, O: 2 }, P: { C: 5, H: 7, N: 1, O: 1 },
      V: { C: 5, H: 9, N: 1, O: 1 }, T: { C: 4, H: 7, N: 1, O: 2 }, C: { C: 3, H: 5, N: 1, O: 1, S: 1 }, L: { C: 6, H: 11, N: 1, O: 1 },
      I: { C: 6, H: 11, N: 1, O: 1 }, N: { C: 4, H: 6, N: 2, O: 2 }, D: { C: 4, H: 5, N: 1, O: 3 }, Q: { C: 5, H: 8, N: 2, O: 2 },
      K: { C: 6, H: 12, N: 2, O: 1 }, E: { C: 5, H: 7, N: 1, O: 3 }, M: { C: 5, H: 9, N: 1, O: 1, S: 1 }, H: { C: 6, H: 7, N: 3, O: 1 },
      F: { C: 9, H: 9, N: 1, O: 1 }, R: { C: 6, H: 12, N: 4, O: 1 }, Y: { C: 9, H: 9, N: 1, O: 2 }, W: { C: 11, H: 10, N: 2, O: 1 }
    },
    water: { H: 2, O: 1 },
    // id, name, the change in element counts, the residues it can sit on ('' = any, 'N-term' / 'C-term' for the ends), and a plain note
    modifications: [
      { id: 'phospho', name: 'Phosphorylation', delta: { H: 1, P: 1, O: 3 }, on: 'STY', note: 'adds HPO3 (+79.966 monoisotopic)' },
      { id: 'acetyl', name: 'Acetylation', delta: { C: 2, H: 2, O: 1 }, on: 'K N-term', note: 'adds C2H2O' },
      { id: 'methyl', name: 'Methylation', delta: { C: 1, H: 2 }, on: 'KR', note: 'adds CH2' },
      { id: 'dimethyl', name: 'Dimethylation', delta: { C: 2, H: 4 }, on: 'KR', note: 'adds C2H4' },
      { id: 'trimethyl', name: 'Trimethylation', delta: { C: 3, H: 6 }, on: 'K', note: 'adds C3H6' },
      { id: 'oxidation', name: 'Oxidation', delta: { O: 1 }, on: 'MW', note: 'adds one oxygen (Met sulfoxide, Trp hydroxylation)' },
      { id: 'hydroxyl', name: 'Hydroxylation', delta: { O: 1 }, on: 'PK', note: 'adds one oxygen' },
      { id: 'carbamidomethyl', name: 'Carbamidomethyl (iodoacetamide)', delta: { C: 2, H: 3, N: 1, O: 1 }, on: 'C', note: 'adds C2H3NO; the usual fixed change after reducing and alkylating' },
      { id: 'deamidation', name: 'Deamidation', delta: { N: -1, H: -1, O: 1 }, on: 'NQ', note: 'Asn or Gln becomes Asp or Glu: swaps NH for O' },
      { id: 'formyl', name: 'N-terminal formyl', delta: { C: 1, O: 1 }, on: 'N-term', note: 'adds CO' },
      { id: 'amidation', name: 'C-terminal amide', delta: { N: 1, H: 1, O: -1 }, on: 'C-term', note: 'replaces the C-terminal OH with NH2' },
      { id: 'pyroglu-q', name: 'Pyroglutamate from Gln', delta: { N: -1, H: -3 }, on: 'N-term', note: 'loses NH3; only when Gln is the first residue' },
      { id: 'pyroglu-e', name: 'Pyroglutamate from Glu', delta: { H: -2, O: -1 }, on: 'N-term', note: 'loses H2O; only when Glu is the first residue' },
      { id: 'myristoyl', name: 'Myristoylation', delta: { C: 14, H: 26, O: 1 }, on: 'N-term', note: 'adds C14H26O' },
      { id: 'palmitoyl', name: 'Palmitoylation', delta: { C: 16, H: 30, O: 1 }, on: 'C', note: 'adds C16H30O' },
      { id: 'farnesyl', name: 'Farnesylation', delta: { C: 15, H: 24 }, on: 'C', note: 'adds C15H24' },
      { id: 'gg', name: 'Ubiquitin remnant (Gly-Gly on Lys)', delta: { C: 4, H: 6, N: 2, O: 2 }, on: 'K', note: 'adds C4H6N2O2' },
      { id: 'sulfo', name: 'Sulfation', delta: { S: 1, O: 3 }, on: 'Y', note: 'adds SO3' },
      { id: 'nitro', name: 'Nitration', delta: { N: 1, O: 2, H: -1 }, on: 'Y', note: 'swaps H for NO2' }
    ],
    // a disulfide bond between two Cys removes two hydrogens
    disulfide: { H: -2 },
    // the C-terminal Met of a peptide cut by cyanogen bromide becomes homoserine lactone: it loses CH3SH
    homoserineLactone: { C: -1, H: -4, S: -1 }
  };
  if (typeof module === 'object' && module.exports) module.exports = d;
  else (root.CloneBioData = root.CloneBioData || {}).mass = d;
})(typeof self !== 'undefined' ? self : this);
