// Element masses, residue formulae and modification changes for peptide and intact-protein masses (Wave 1 spec 05, P4).
//
// Monoisotopic masses (the mass of the most abundant isotope of each element):
//   Audi G, Wapstra AH, Thibault C (2003) Nucl Phys A 729:337-676 (atomic mass evaluation 2003):
//   1H 1.00782503207, 12C 12 (exactly, by definition), 14N 14.0030740048, 16O 15.99491461956, 31P 30.97376163, 32S 31.97207100.
// Average masses (abundance-weighted, standard atomic weights as conventionally rounded):
//   Wieser ME (2006) Pure Appl Chem 78:2051-2066 (atomic weights of the elements 2005): H 1.00794, C 12.0107, N 14.0067, O 15.9994, P 30.973762, S 32.065.
// Proton mass 1.00727646688 u: Mohr PJ, Newell DB, Taylor BN (2016) Rev Mod Phys 88:035009 (CODATA 2014).
// STATUS: these numbers were written from the author's recollection of those sources and have not been compared with the printed tables
// (listed as unverified in the spec). They are cross-checked by test/proteolysis.test.js against the residue masses already in protein-constants.js.
//
// A residue is an amino acid less one water, written as counts of C, H, N, O, S. A modification is the change in counts when it is added.
(function (root) {
  const d = {
    mono: { H: 1.00782503207, C: 12, N: 14.0030740048, O: 15.99491461956, P: 30.97376163, S: 31.97207100 },
    average: { H: 1.00794, C: 12.0107, N: 14.0067, O: 15.9994, P: 30.973762, S: 32.065 },
    proton: 1.00727646688,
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
