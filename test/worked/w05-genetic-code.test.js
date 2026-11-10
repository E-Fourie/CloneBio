// WORKED EXAMPLE W05: the standard genetic code (NCBI translation table 1) and the vertebrate mitochondrial code (table 2).
// Source: Elzanowski A, Ostell J, "The Genetic Codes", NCBI Taxonomy (https://www.ncbi.nlm.nih.gov/Taxonomy/Utils/wprintgc.cgi), tables 1 and 2;
//   Crick FHC (1968) J Mol Biol 38:367-379 for the code itself. Documented in 1999 and since revised on the site.
// Derivation: NCBI prints each table as three base rows over an amino-acid row, codon n being the nth column. Table 1 is transcribed below
//   in that printed form; every one of the 64 codons is compared. Table 2 differs from table 1 in four codons: AGA and AGG are stops, ATA is
//   Met, TGA is Trp.
// Checked: 2026-11-11 by the test author. VERIFY the transcription of both tables against the NCBI page; the check of table 2 is a pending
//   test because the app has no alternative genetic codes yet. Tolerance: exact.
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

test('W05 vertebrate mitochondrial code (table 2): TGA W, ATA M, AGA and AGG stop', { todo: 'the app has only the standard code so far; add this when alternative codes are implemented' }, () => {
  const mito = Object.assign({}, dna.CODON, { AGA: '*', AGG: '*', ATA: 'M', TGA: 'W' });
  assert.strictEqual(dna.CODON.TGA, mito.TGA);          // fails today: the standard code reads TGA as a stop
});
