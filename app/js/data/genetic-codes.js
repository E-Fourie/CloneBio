// The NCBI genetic codes (translation tables 1 to 6, 9 to 16 and 21 to 25), as the 64-letter strings the NCBI Taxonomy page prints.
// Source: Elzanowski A, Ostell J, "The Genetic Codes", NCBI Taxonomy, https://www.ncbi.nlm.nih.gov/Taxonomy/Utils/wprintgc.cgi
// Codons run in the order T, C, A, G for each of the three positions (the same order as the standard-code string in dna.js).
//
// Each table says whether its strings were compared with that source:
//   status 'verified'    the `aas` and `starts` strings were compared with the source page on `checkedOn`, and `source` says how;
//   status 'UNVERIFIED'  not compared. test/gencode.test.js fails if a table is marked 'verified' without a source and a check date,
//                        so a table cannot become verified by editing the label alone.
// How the check was done on 2026-11-17: the page was read through a summarising web-fetch tool (not by eye on the page), and every
// `aas` string was then compared in a test with an independently written list of the differences from table 1 that each table is
// documented to have. A reader who wants more than that should compare the strings with the page; `starts` has no second list.
// `starts` has M at codons that can start translation and * at stop codons; '-' elsewhere.
(function (root) {
  const SRC = 'Elzanowski A, Ostell J, The Genetic Codes, NCBI Taxonomy (wprintgc.cgi), read 2026-11-17 through a summarising fetch tool; aas strings cross-checked against an independent list of differences from table 1';
  const T = (id, name, aas, starts) => ({ id, name, aas, starts, status: 'verified', checkedOn: '2026-11-17', source: SRC });
  const tables = [
    T(1, 'Standard', 'FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '---M------**--*----M---------------M----------------------------'),
    T(2, 'Vertebrate Mitochondrial', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIMMTTTTNNKKSS**VVVVAAAADDEEGGGG', '----------**--------------------MMMM----------**---M------------'),
    T(3, 'Yeast Mitochondrial', 'FFLLSSSSYY**CCWWTTTTPPPPHHQQRRRRIIMMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '----------**----------------------MM---------------M------------'),
    T(4, 'Mold, Protozoan and Coelenterate Mitochondrial; Mycoplasma and Spiroplasma', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '--MM------**-------M------------MMMM---------------M------------'),
    T(5, 'Invertebrate Mitochondrial', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIMMTTTTNNKKSSSSVVVVAAAADDEEGGGG', '---M------**--------------------MMMM---------------M------------'),
    T(6, 'Ciliate, Dasycladacean and Hexamita Nuclear', 'FFLLSSSSYYQQCC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '--------------*--------------------M----------------------------'),
    T(9, 'Echinoderm and Flatworm Mitochondrial', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIIMTTTTNNNKSSSSVVVVAAAADDEEGGGG', '----------**-----------------------M---------------M------------'),
    T(10, 'Euplotid Nuclear', 'FFLLSSSSYY**CCCWLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '----------**-----------------------M----------------------------'),
    T(11, 'Bacterial, Archaeal and Plant Plastid', 'FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '---M------**--*----M------------MMMM---------------M------------'),
    T(12, 'Alternative Yeast Nuclear', 'FFLLSSSSYY**CC*WLLLSPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '----------**--*----M---------------M----------------------------'),
    T(13, 'Ascidian Mitochondrial', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIMMTTTTNNKKSSGGVVVVAAAADDEEGGGG', '---M------**----------------------MM---------------M------------'),
    T(14, 'Alternative Flatworm Mitochondrial', 'FFLLSSSSYYY*CCWWLLLLPPPPHHQQRRRRIIIMTTTTNNNKSSSSVVVVAAAADDEEGGGG', '-----------*-----------------------M----------------------------'),
    T(15, 'Blepharisma Nuclear', 'FFLLSSSSYY*QCC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '----------*---*--------------------M----------------------------'),
    T(16, 'Chlorophycean Mitochondrial', 'FFLLSSSSYY*LCC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '----------*---*--------------------M----------------------------'),
    T(21, 'Trematode Mitochondrial', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIMMTTTTNNNKSSSSVVVVAAAADDEEGGGG', '----------**-----------------------M---------------M------------'),
    T(22, 'Scenedesmus obliquus Mitochondrial', 'FFLLSS*SYY*LCC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '------*---*---*--------------------M----------------------------'),
    T(23, 'Thraustochytrium Mitochondrial', 'FF*LSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '--*-------**--*-----------------M--M---------------M------------'),
    T(24, 'Rhabdopleuridae Mitochondrial', 'FFLLSSSSYY**CCWWLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSSKVVVVAAAADDEEGGGG', '---M------**-------M---------------M---------------M------------'),
    T(25, 'Candidate Division SR1 and Gracilibacteria', 'FFLLSSSSYY**CCGWLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG', '---M------**-----------------------M---------------M------------')
  ];
  if (typeof module === 'object' && module.exports) module.exports = tables;
  else (root.CloneBioData = root.CloneBioData || {}).geneticCodes = tables;
})(typeof self !== 'undefined' ? self : this);
