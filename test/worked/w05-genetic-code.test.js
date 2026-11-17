// WORKED EXAMPLE W05: the standard genetic code (NCBI translation table 1) and the vertebrate mitochondrial code (table 2).
// Source: Elzanowski A, Ostell J, "The Genetic Codes", NCBI Taxonomy (https://www.ncbi.nlm.nih.gov/Taxonomy/Utils/wprintgc.cgi), tables 1 and 2;
//   Crick FHC (1968) J Mol Biol 38:367-379 for the code itself. Documented in 1999 and since revised on the site.
// Derivation: NCBI prints each table as three base rows over an amino-acid row, codon n being the nth column. Table 1 is transcribed below
//   in that printed form; every one of the 64 codons is compared. Table 2 differs from table 1 in four codons: AGA and AGG are stops, ATA is
//   Met, TGA is Trp.
// Checked: 2026-11-11 by the test author. Table 2 is now checked through core/gencode.js (data/genetic-codes.js records how the strings were read). Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const dna = require('../../app/js/core/dna.js');

const AAS = 'FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG';
const B1 = 'TTTTTTTTTTTTTTTTCCCCCCCCCCCCCCCCAAAAAAAAAAAAAAAAGGGGGGGGGGGGGGGG';
const B2 = 'TTTTCCCCAAAAGGGGTTTTCCCCAAAAGGGGTTTTCCCCAAAAGGGGTTTTCCCCAAAAGGGG';
const B3 = 'TCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAGTCAG';

test('W05 the standard code has 64 codons and each translates as NCBI table 1 prints it', () => {
  const table = {};
  for (let i = 0; i < 64; i++) table[B1[i] + B2[i] + B3[i]] = AAS[i];
  assert.strictEqual(Object.keys(table).length, 64);
  for (const [codon, aa] of Object.entries(table)) assert.strictEqual(dna.codonToAa(codon), aa, codon);
  assert.strictEqual(dna.CODON.ATG, 'M');
  for (const stop of ['TAA', 'TAG', 'TGA']) assert.strictEqual(dna.CODON[stop], '*');
});

test('W05 vertebrate mitochondrial code (table 2): TGA W, ATA M, AGA and AGG stop; table 2 differs from table 1 in exactly these four codons', () => {
  const G = require('../../app/js/core/gencode.js');
  const diff = [];
  for (const codon of Object.keys(dna.CODON)) if (G.codonAa(codon, 2) !== G.codonAa(codon, 1)) diff.push(codon + '=' + G.codonAa(codon, 2));
  assert.deepStrictEqual(diff.sort(), ['AGA=*', 'AGG=*', 'ATA=M', 'TGA=W']);
});
