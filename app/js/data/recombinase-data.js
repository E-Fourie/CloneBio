// Recognition sequences for the recombinase planners (Wave 3 slice D, C10). These are facts reported in papers; nothing is copied from a vendor's
// documents. Every entry says whether it was compared with a source:
//
//   verified: true   only with a `source` (the paper that reports it), `checkedAgainst` (what the sequence was compared with) and `dateChecked` (YYYY-MM-DD).
//                    test/recombinase.test.js fails if an entry is marked verified without all three.
//   verified: false  written from memory and NOT compared with its source. The planner still uses it but says UNVERIFIED wherever it shows it.
//
// What is deliberately absent: the long Gateway sites attP, attL and attR (hundreds of bases, not given here from memory) and the other Gateway
// numbered variants. The Gateway planner works on named sites placed by the person; it never writes those sequences. Vector sequences of any kit are not here.
// Cite as: Hoess RH, Ziese M, Sternberg N (1982) Proc Natl Acad Sci USA 79:3398-3402 (loxP); Senecoff JF, Bruckner RC, Cox MM (1985) Proc Natl Acad Sci
// USA 82:7270-7274 (FRT); Hartley JL, Temple GF, Brasch MA (2000) Genome Res 10:1788-1795 (att sites); Shuman S (1991) J Biol Chem 266:1796-1803 (topoisomerase I site).
(function (root) {
  const data = {
    sites: [
      { id: 'loxP', system: 'cre', seq: 'ATAACTTCGTATAATGTATGCTATACGAAGTTAT', arm: 13, spacer: 8, kind: 'recognition', verified: true,
        source: 'Hoess RH, Ziese M, Sternberg N (1982) Proc Natl Acad Sci USA 79:3398-3402',
        checkedAgainst: 'a printed description of the site: arms ATAACTTCGTATA and TATACGAAGTTAT around the spacer ATGTATGC (a secondary description, not the 1982 paper itself)', dateChecked: '2026-11-18',
        note: 'Two 13-base inverted repeats around an 8-base asymmetric spacer; the spacer gives the site its direction.' },
      { id: 'FRT', system: 'flp', seq: 'GAAGTTCCTATTCTCTAGAAAGTATAGGAACTTC', arm: 13, spacer: 8, kind: 'recognition', verified: false,
        source: 'Senecoff JF, Bruckner RC, Cox MM (1985) Proc Natl Acad Sci USA 82:7270-7274', checkedAgainst: null, dateChecked: null,
        note: 'UNVERIFIED: written from memory. A web page checked on 2026-11-18 printed the right-hand arm differently (GAATAGGAACTTC); the two disagree, so check this against the paper before relying on it. The 34-base minimal site; the 48-base form has one more repeat.' },
      { id: 'attB1', system: 'gateway', seq: 'ACAAGTTTGTACAAAAAAGCAGGCT', kind: 'att', side: 'B', number: 1, verified: false,
        source: 'Hartley JL, Temple GF, Brasch MA (2000) Genome Res 10:1788-1795', checkedAgainst: null, dateChecked: null,
        note: 'UNVERIFIED: written from memory (25 bases).' },
      { id: 'attB2', system: 'gateway', seq: 'ACCACTTTGTACAAGAAAGCTGGGT', kind: 'att', side: 'B', number: 2, verified: false,
        source: 'Hartley JL, Temple GF, Brasch MA (2000) Genome Res 10:1788-1795', checkedAgainst: null, dateChecked: null,
        note: 'UNVERIFIED: written from memory (25 bases).' }
    ],
    topo: {
      directionalOverhang: { id: 'CACC', seq: 'CACC', where: "5' end of the forward primer", pairsWith: 'GTGG', verified: false, source: 'a vendor manual for directional topoisomerase cloning (not named here)', checkedAgainst: null, dateChecked: null,
        note: 'UNVERIFIED: written from memory. The forward primer starts CACC so that the insert enters the vector in one direction.' },
      topoisomeraseSite: { id: 'CCCTT', seq: 'CCCTT', where: "the vaccinia topoisomerase I cuts after the 3' T of this pentamer", verified: false, source: 'Shuman S (1991) J Biol Chem 266:1796-1803', checkedAgainst: null, dateChecked: null,
        note: 'UNVERIFIED: written from memory; the preferred site is usually given as (C/T)CCTT.' }
    },
    gateway: {
      reactions: { BP: { donors: ['attB', 'attP'], makes: ['attL', 'attR'], note: 'attB x attP gives attL (the entry clone) and attR (a by-product)' }, LR: { donors: ['attL', 'attR'], makes: ['attB', 'attP'], note: 'attL x attR gives attB (the expression clone) and attP (a by-product)' } },
      numbers: [1, 2],
      note: 'Sites react only with the same number (1 with 1, 2 with 2). This is how the system keeps the insert in one direction.'
    }
  };
  if (typeof module === 'object' && module.exports) module.exports = data;
  else (root.CloneBioData = root.CloneBioData || {}).recombinase = data;
})(typeof self !== 'undefined' ? self : this);
