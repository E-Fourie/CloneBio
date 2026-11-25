// Recognition sequences for the recombinase planners (Wave 3 slice D, C10). Every entry says whether it was compared with a source:
//
//   verified: true   only with a `source` (the original paper or manual), `checkedAgainst` (the text actually read and compared, with its place) and `dateChecked` (YYYY-MM-DD).
//                    test/recombinase.test.js fails if an entry is marked verified without all three.
//   verified: false  not compared with a source; the planner says UNVERIFIED wherever it shows it. (None at present.)
//
// Checked on 2026-11-21 by reading the texts named in each entry. The original 1982 and 1985 papers print their sequences in figure images that could not be
// read as text, so loxP and FRT were compared with later open-access papers that print them as text; this is stated in each entry.
// What is deliberately absent: the long Gateway sites attP, attL and attR. Two printed copies of attL1 (a database record of an entry vector and the supplier's
// recombination-region figure) differ by one base, so no single sequence could be confirmed. The Gateway planner works on named sites placed by the person
// or taken from feature annotations; it never writes those sequences. Read on 2026-11-21 to settle the attL1 difference: the phage lambda genome record J02459 (NCBI) has CAACAAATTG here (as its reverse complement CAATTTGTTG next to the attP core), and Gateway entry vector records LC090755, LC090754 and LT739448 print CAACAAATTG, while only LC217877 prints CAACACATTG; so CAACAAATTG is the likely one. Hartley 2000 (PMC310948, read) prints no attL, attR or attP text (its figure is an image) and no supplier manual with the attL1 text could be read, so no att site longer than attB was restored. Other records differ elsewhere in the attL1 flank (TTGATGAGC in most, TTGATAAGC in one), so even the 100-base extent is not settled. Vector sequences of any kit are not here.
// Cite as: Hoess RH, Ziese M, Sternberg N (1982) Proc Natl Acad Sci USA 79:3398-3402 (loxP); Senecoff JF, Bruckner RC, Cox MM (1985) Proc Natl Acad Sci
// USA 82:7270-7274 (FRT); Hartley JL, Temple GF, Brasch MA (2000) Genome Res 10:1788-1795 (att sites); Shuman S (1991) J Biol Chem 266:1796-1803 (topoisomerase I site).
(function (root) {
  const data = {
    sites: [
      { id: 'loxP', system: 'cre', seq: 'ATAACTTCGTATAATGTATGCTATACGAAGTTAT', arm: 13, spacer: 8, kind: 'recognition', verified: true,
        source: 'Hoess RH, Ziese M, Sternberg N (1982) Proc Natl Acad Sci USA 79:3398-3402',
        checkedAgainst: 'Sheren J, Langer SJ, Leinwand LA (2007) Nucleic Acids Res 35:5464-5473 (PMC2018622), methods oligonucleotides: the full 34-base site printed twice as ATAACTTCGTATAATGTATGCTATACGAAGTTAT and once as its reverse complement (read as Europe PMC full text; the 1982 paper itself only as an abstract, its figures are images)', dateChecked: '2026-11-21',
        note: 'Two 13-base inverted repeats around an 8-base asymmetric spacer; the spacer gives the site its direction.' },
      { id: 'FRT', system: 'flp', seq: 'GAAGTTCCTATTCTCTAGAAAGTATAGGAACTTC', arm: 13, spacer: 8, kind: 'recognition', verified: true,
        source: 'Senecoff JF, Bruckner RC, Cox MM (1985) Proc Natl Acad Sci USA 82:7270-7274', checkedAgainst: 'Two open-access papers that print the 34-base site as GAAGTTCCTATTCTCTAGAAAGTATAGGAACTTC: STAR Protocols 2020, 1:100199 (PMC7757563, MADR protocol, FRT sequence line) and a 2022 paper on genetically attenuated malaria parasites (PMC9636417, Methods, 34 bp frt); the 1985 paper itself was not readable as text', dateChecked: '2026-11-21',
        note: 'The 34-base minimal site: 13-base arm GAAGTTCCTATTC, 8-base spacer TCTAGAAA, 13-base arm GTATAGGAACTTC. The two arms differ at one base (the right arm is not the exact reverse complement of the left). The earlier note about a page that printed GAATAGGAACTTC was not reproduced by either paper read on 2026-11-21. The 48-base form has one more repeat.' },
      { id: 'attB1', system: 'gateway', seq: 'ACAAGTTTGTACAAAAAAGCAGGCT', kind: 'att', side: 'B', number: 1, verified: true,
        source: 'Hartley JL, Temple GF, Brasch MA (2000) Genome Res 10:1788-1795', checkedAgainst: 'Hartley et al. 2000 (PMC310948) Methods: primer tails printed as ggggacaagtttgtacaaaaaagcaggct (attB1 part) and ggggaccactttgtacaagaaagctgggt (attB2 part), the text states the sites are 25 bp preceded by 4 G; and Invitrogen MultiSite Gateway Three-Fragment manual (25-0541, rev. 3 Jan 2012) primer table: attB1 GGGG ACA AGT TTG TAC AAA AAA GCA GGC T, attB2 GGGG AC CAC TTT GTA CAA GAA AGC TGG GT', dateChecked: '2026-11-21',
        note: '25 bases; the bold type that marks the site in the paper was lost in the text, so the 25-base boundary was taken from the stated length and the supplier primer table.' },
      { id: 'attB2', system: 'gateway', seq: 'ACCACTTTGTACAAGAAAGCTGGGT', kind: 'att', side: 'B', number: 2, verified: true,
        source: 'Hartley JL, Temple GF, Brasch MA (2000) Genome Res 10:1788-1795', checkedAgainst: 'Hartley et al. 2000 (PMC310948) Methods: primer tails printed as ggggacaagtttgtacaaaaaagcaggct (attB1 part) and ggggaccactttgtacaagaaagctgggt (attB2 part), the text states the sites are 25 bp preceded by 4 G; and Invitrogen MultiSite Gateway Three-Fragment manual (25-0541, rev. 3 Jan 2012) primer table: attB1 GGGG ACA AGT TTG TAC AAA AAA GCA GGC T, attB2 GGGG AC CAC TTT GTA CAA GAA AGC TGG GT', dateChecked: '2026-11-21',
        note: '25 bases; the bold type that marks the site in the paper was lost in the text, so the 25-base boundary was taken from the stated length and the supplier primer table.' }
    ],
    topo: {
      directionalOverhang: { id: 'CACC', seq: 'CACC', where: "5' end of the forward primer", pairsWith: 'GTGG', verified: true, source: 'Invitrogen pENTR Directional TOPO Cloning Kits manual, version G, 6 April 2006 (25-0434)', checkedAgainst: 'the same manual, How Directional TOPO Cloning Works and Design PCR Primers sections: forward primer gets the four bases CACC; the vector overhang is GTGG; read from the manual PDF text', dateChecked: '2026-11-21',
        note: 'The forward primer starts CACC so that the insert enters the vector in one direction. Insertion in the right direction is stated as 90 percent or better.' },
      topoisomeraseSite: { id: 'CCCTT', seq: 'CCCTT', where: "the vaccinia topoisomerase I cuts after the 3' T of this pentamer", verified: true, source: 'Shuman S (1991) J Biol Chem 266:1796-1803, as cited by the Invitrogen pENTR Directional TOPO Cloning Kits manual, version G, 6 April 2006 (25-0434)', checkedAgainst: 'the manual text: vaccinia topoisomerase I binds duplex DNA at CCCTT and cleaves one strand (the cited paper itself was not read); the manual also notes a TCCTT form in one vector', dateChecked: '2026-11-21',
        note: 'CCCTT as written in the supplier manual; one supplied vector uses TCCTT, so the site is not always CCCTT. The wider (C/T)CCTT form was not confirmed from a source and is not claimed.' }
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
