// Sequence letters: defects D19, D20, D21 and the molecule guess.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const dna = require('../app/js/core/dna.js');
const edit = require('../app/js/core/edit.js');

const gb = (seq, n) => ['LOCUS       t   ' + (n || seq.length) + ' bp    DNA     linear   SYN 01-JAN-2020', 'FEATURES             Location/Qualifiers', 'ORIGIN', '        1 ' + seq, '//', ''].join('\n');
const codes = d => (d.meta.warnings || []).map(w => w.code);

test('D19: case is kept as runs and written back, in FASTA, GenBank and EMBL', () => {
  const d = F.parseFasta('>a\nacgtNNnnacgt\n')[0];
  assert.strictEqual(d.seq, 'ACGTNNNNACGT');
  assert.strictEqual(d.meta.caseStyle, 'mixed');
  assert.deepStrictEqual(d.meta.caseRuns, [[0, 4], [6, 12]]);
  assert.strictEqual(F.writeFasta(d), '>a\nacgtNNnnacgt\n');
  assert.strictEqual(F.parseGenBank(F.writeGenBank(d))[0].meta.caseStyle, 'mixed');
  assert.match(F.writeGenBank(d), /acgtNNnnac gt/);
  assert.match(F.writeEmbl(d), /acgtNNnnac gt/);
  assert.strictEqual(F.writeFasta(F.parseFasta('>a\nACGTACGTACGTAC\n')[0]), '>a\nACGTACGTACGTAC\n');
  assert.strictEqual(F.writeFasta(F.parseFasta('>a\nacgtacgtacgtac\n')[0]), '>a\nacgtacgtacgtac\n');
  // soft-mask runs follow an edit
  const e = edit.insert(d, 0, 'AA');
  assert.deepStrictEqual(e.meta.caseRuns, [[2, 6], [8, 14]]);
});

test('D20: gaps and odd letters in a nucleotide record become N and are counted, nothing is deleted', () => {
  const g = F.parseGenBank(gb('acgt-acgt..acgt', 15))[0];
  assert.strictEqual(g.seq, 'ACGTNACGTNNACGT');
  assert.ok(codes(g).includes('SEQ_GAP'));
  assert.ok(!codes(g).includes('SEQ_LENGTH_MISMATCH'));
  const x = F.parseGenBank(gb('acgtxzacgt'))[0];
  assert.strictEqual(x.seq, 'ACGTNNACGT');
  assert.match(x.meta.warnings.find(w => w.code === 'SEQ_INVALID').message, /^2 /);
  const short = F.parseGenBank(gb('acgtacgt', 12))[0];
  assert.ok(codes(short).includes('SEQ_LENGTH_MISMATCH'));
});

test('D20: U is read as T with an RNA flag, written back as U, and a mix is warned about', () => {
  const r = F.parseGenBank(gb('acguacgu'))[0];
  assert.strictEqual(r.seq, 'ACGTACGT');
  assert.strictEqual(r.meta.rna, true);
  assert.match(F.writeGenBank(r), /acguacgu/);
  assert.match(F.writeEmbl(r), /acguacgu/);
  const f = F.parseFasta('>r\nACGUACGUACGUACGU\n')[0];
  assert.strictEqual(f.seq, 'ACGTACGTACGTACGT');
  assert.strictEqual(f.meta.rna, true);
  assert.match(F.writeFasta(f), /ACGUACGUACGUACGU/);
  const mixed = F.parseFasta('>m\nACGUACGTACGTACGT\n')[0];
  assert.strictEqual(mixed.seq, 'ACGTACGTACGTACGT');
  assert.ok(!mixed.meta.rna);
  assert.ok(codes(mixed).includes('SEQ_MIXED_UT'));
});

test('D20: a gap in FASTA is removed and counted', () => {
  const d = F.parseFasta('>g\nACGTACGT-ACGTACGT\n')[0];
  assert.strictEqual(d.seq, 'ACGTACGTACGTACGT');
  assert.ok(codes(d).includes('SEQ_GAP'));
});

test('D21: the DNA or protein guess, comments and header text in FASTA', () => {
  const guess = s => F.parseFasta('>x\n' + s + '\n')[0];
  const low = guess('GAGAGAG');
  assert.deepStrictEqual([low.molecule, low.meta.guess, codes(low)], ['DNA', 'low', ['GUESS_MOLECULE']]);
  assert.strictEqual(guess('ACGTX').meta.guess, 'low');
  assert.strictEqual(guess('MKV').molecule, 'protein');
  assert.strictEqual(guess('MKV').meta.guess, undefined);
  assert.strictEqual(guess('ACGTACGTACGTACGTACGTACGTACGTM').meta.guess, 'low');
  assert.strictEqual(guess('ACGTACGTACGTACGT').meta.guess, undefined);
  assert.strictEqual(F.parseFasta('>NP_000001.1 thing\nACGTACGTACGTACGT\n')[0].molecule, 'protein');
  assert.strictEqual(F.parseFasta('>NC_000001.1 thing\nMKVLAAGIVG\n')[0].molecule, 'DNA');
  assert.strictEqual(F.guessMolecule('ACGTACGTACGT', '').molecule, 'DNA');
  const c = F.parseFasta('>seq1 some desc circular\n;comment line\nACGTACGTACGT\n;another\nACGTACGTACGT\n')[0];
  assert.strictEqual(c.seq, 'ACGTACGTACGTACGTACGTACGT');
  assert.strictEqual(c.circular, true);
  assert.strictEqual(c.meta.definition, 'seq1 some desc circular');
  assert.strictEqual(F.writeFasta(c).split('\n')[0], '>seq1 some desc circular');
  assert.strictEqual(F.parseFasta(F.writeFasta(c))[0].meta.definition, 'seq1 some desc circular');
  const five = F.parseFasta('>s5\nACGTA\n')[0];
  assert.strictEqual(five.seq, 'ACGTA');
});

test('FASTA and plain text say when annotations are not written', () => {
  const d = F.makeDoc({ name: 'x', seq: 'ACGT'.repeat(5), features: [{ type: 'CDS', name: 'c', strand: 1, locations: [{ from: 0, to: 6, strand: 1 }], qualifiers: {} }] });
  for (const w of [F.writeFasta, F.writePlain]) { const warnings = []; w(d, { warnings }); assert.deepStrictEqual(warnings.map(x => x.code), ['FMT_UNSUPPORTED_BY_TARGET']); }
  const none = []; F.writeFasta(F.makeDoc({ name: 'x', seq: 'ACGT' }), { warnings: none }); assert.deepStrictEqual(none, []);
});

test('cleanDna keeps its old behaviour and gains file options', () => {
  assert.deepStrictEqual(dna.cleanDna('ac-g u1 x'), { seq: 'ACGNN', invalid: 2 });
  assert.deepStrictEqual(dna.cleanDna('acg-u.t', { gaps: 'n', rna: true }), { seq: 'ACGNTNT', invalid: 0, gaps: 2, rna: false, mixedUT: true });
  assert.strictEqual(dna.cleanDna('ac-gu', { gaps: 'drop', rna: true }).seq, 'ACGT');
  assert.strictEqual(dna.cleanDna('acgu', { rna: true }).rna, true);
});

test('plain text goes through the same guess', () => {
  const d = F.parsePlain('ACGTACGTACGTACGT', 'p')[0];
  assert.strictEqual(d.molecule, 'DNA');
  assert.strictEqual(F.parsePlain('MKTAYIAKQR', 'p')[0].molecule, 'protein');
  assert.strictEqual(F.parsePlain('GAGAGAG', 'p')[0].meta.guess, 'low');
});
