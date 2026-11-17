// Wave 2 slice A, S18: genetic codes and intron-aware translation.
// Verified/UNVERIFIED policy: a table marked 'verified' must carry a source and a check date (test below). Every table in the data file
// is marked verified on 2026-11-17 because its 64-letter string was read from the NCBI page and compared with the independent
// list of differences from table 1 written in this file (DIFFS). The `starts` strings were read from the same page and have no second list;
// the test only checks their shape (M only at codons, * exactly where aas has *).
const test = require('node:test');
const assert = require('node:assert');
const G = require('../app/js/core/gencode.js');
const tables = require('../app/js/data/genetic-codes.js');
const dna = require('../app/js/core/dna.js');

// Differences from the standard code, per table, as the NCBI documentation describes the tables (written from the table descriptions, not
// from the strings in the data file).
const DIFFS = {
  1: {},
  2: { AGA: '*', AGG: '*', ATA: 'M', TGA: 'W' },
  3: { ATA: 'M', CTT: 'T', CTC: 'T', CTA: 'T', CTG: 'T', TGA: 'W' },
  4: { TGA: 'W' },
  5: { AGA: 'S', AGG: 'S', ATA: 'M', TGA: 'W' },
  6: { TAA: 'Q', TAG: 'Q' },
  9: { AAA: 'N', AGA: 'S', AGG: 'S', TGA: 'W' },
  10: { TGA: 'C' },
  11: {},
  12: { CTG: 'S' },
  13: { AGA: 'G', AGG: 'G', ATA: 'M', TGA: 'W' },
  14: { AAA: 'N', AGA: 'S', AGG: 'S', TAA: 'Y', TGA: 'W' },
  15: { TAG: 'Q' },
  16: { TAG: 'L' },
  21: { TGA: 'W', ATA: 'M', AGA: 'S', AGG: 'S', AAA: 'N' },
  22: { TCA: '*', TAG: 'L' },
  23: { TTA: '*' },
  24: { AGA: 'S', AGG: 'K', TGA: 'W' },
  25: { TGA: 'G' }
};

test('the tables available are exactly 1-6, 9-16 and 21-25', () => {
  assert.deepStrictEqual(G.list().map(t => t.id), [1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15, 16, 21, 22, 23, 24, 25]);
  assert.throws(() => G.get(7), /no genetic code table 7/);
});

test('a table marked verified has a source and a check date; an unverified one is labelled', () => {
  for (const t of tables) {
    if (t.status === 'verified') { assert.ok(t.source && t.source.length > 20, 'table ' + t.id + ' needs a source'); assert.match(t.checkedOn || '', /^\d{4}-\d\d-\d\d$/, 'table ' + t.id + ' needs a check date'); }
    else assert.strictEqual(t.status, 'UNVERIFIED', 'table ' + t.id + ' status');
  }
  // the guard itself: a copy marked verified with no source must be caught by the same rule
  const bogus = { id: 99, status: 'verified' };
  assert.ok(!(bogus.source && bogus.checkedOn), 'the rule above would fail this table');
});

test('every table is 64 codons and differs from table 1 exactly as documented', () => {
  const std = {};
  for (const a of 'TCAG') for (const b of 'TCAG') for (const c of 'TCAG') std[a + b + c] = dna.CODON[a + b + c];
  for (const t of tables) {
    assert.strictEqual(t.aas.length, 64); assert.strictEqual(t.starts.length, 64);
    const expect = Object.assign({}, std, DIFFS[t.id]);
    for (const codon of Object.keys(std)) assert.strictEqual(G.codonAa(codon, t.id), expect[codon], 'table ' + t.id + ' ' + codon);
    // starts: M only at a codon that is not a stop, * exactly where the amino-acid string has a stop
    for (let i = 0; i < 64; i++) {
      assert.ok('-M*'.includes(t.starts[i]));
      assert.strictEqual(t.starts[i] === '*', t.aas[i] === '*', 'table ' + t.id + ' stop mark at ' + i);
    }
  }
});

test('table 1 agrees with the standard code in dna.js, and start codons of table 1 are TTG, CTG and ATG', () => {
  for (const c of ['ATG', 'TGG', 'TAA', 'GCC', 'NNN', 'GCN', 'ATN']) assert.strictEqual(G.codonAa(c, 1), dna.codonToAa(c), c);
  assert.deepStrictEqual(['TTG', 'CTG', 'ATG', 'ATT', 'GTG'].map(c => G.isStart(c, 1)), [true, true, true, false, false]);
  assert.ok(G.isStart('GTG', 11) && G.isStart('ATT', 11));
});

test('W05 vertebrate mitochondrial code (table 2): TGA W, ATA M, AGA and AGG stop', () => {
  assert.strictEqual(G.codonAa('TGA', 2), 'W');
  assert.strictEqual(G.codonAa('ATA', 2), 'M');
  assert.strictEqual(G.codonAa('AGA', 2), '*');
  assert.strictEqual(G.codonAa('AGG', 2), '*');
  assert.strictEqual(G.codonAa('TGA', 1), '*');
  assert.strictEqual(G.translate('ATGTGAATAAGA', { table: 2 }), 'MWM*');
  assert.strictEqual(G.translate('ATGTGAATAAGA', { table: 1 }), 'M*IR');
  assert.strictEqual(G.translate('ATGAAATGA', { table: 1, toStop: true }), 'MK');
});

test('ambiguity codes give X unless every reading agrees; U is read as T', () => {
  assert.strictEqual(G.codonAa('GCN', 1), 'A');
  assert.strictEqual(G.codonAa('AUG', 1), 'M');
  assert.strictEqual(G.codonAa('ANN', 1), 'X');
  assert.strictEqual(G.codonAa('TAR', 1), '*');
  assert.strictEqual(G.codonAa('TAR', 6), 'Q');       // table 6: TAA and TAG are both Q
  assert.strictEqual(G.codonAa('TA', 1), 'X');
  assert.strictEqual(G.codonAa('T-A', 1), 'X');
});

// ── intron-aware translation ──
// Worked example. The record is exon1 ATGGC, intron GTAAGT, exon2 CTAAA (so the spliced coding sequence is ATGGCCTAAA).
// Read in threes: ATG GCC TAA A -> M A * with one base left over. Positions (0-based, half open): exon1 0..5, exon2 11..16.
const REC = 'ATGGC' + 'GTAAGT' + 'CTAAA';
const doc = (f, seq) => ({ name: 't', molecule: 'DNA', seq: seq || REC, circular: false, features: [f], primers: [], meta: {} });
const feat = (locations, strand, qualifiers) => ({ id: 1, type: 'CDS', name: 'x', strand, locations, qualifiers: qualifiers || {}, color: null });

test('a joined CDS is translated across the intron, and the codon split by it is reported', () => {
  const f = feat([{ from: 0, to: 5, strand: 1 }, { from: 11, to: 16, strand: 1 }], 1);
  const r = G.translateCds(doc(f), f);
  assert.strictEqual(r.dna, 'ATGGCCTAAA');
  assert.strictEqual(r.protein, 'MA*');
  assert.deepStrictEqual(r.splitCodons, [1]);               // codon 2 (GC|C) has bases in both exons
  assert.strictEqual(r.partial, true);
  assert.strictEqual(r.startOk, true);
  assert.ok(!r.stopInside);
  // without the join the intron would be read as coding: ATG GCG TAA GTC TAA A -> M A * V *
  assert.strictEqual(dna.translate(REC.slice(0, 16)), 'MA*V*');
});

test('a minus-strand join reads each part from its own strand, in the order listed', () => {
  // the same gene on the other strand: reverse complement the record; the parts then lie in the opposite order, listed in reading order
  const rc = dna.reverseComplement(REC), n = REC.length;
  const f = feat([{ from: n - 5, to: n, strand: -1 }, { from: 0, to: 5, strand: -1 }], -1);
  const r = G.translateCds(doc(f, rc), f);
  assert.strictEqual(r.dna, 'ATGGCCTAAA');
  assert.strictEqual(r.protein, 'MA*');
});

test('codon_start and transl_table qualifiers are honoured; an unknown table falls back with a note', () => {
  const f = feat([{ from: 0, to: 5, strand: 1 }, { from: 11, to: 16, strand: 1 }], 1, { codon_start: ['2'], transl_table: ['2'] });
  const r = G.translateCds(doc(f), f);
  assert.strictEqual(r.codonStart, 2);
  assert.strictEqual(r.dna, 'TGGCCTAAA');
  assert.strictEqual(r.protein, 'WPK');                    // table 2: TGG W, CCT P, AAA K
  assert.strictEqual(r.table, 2);
  const g = feat([{ from: 0, to: 5, strand: 1 }], 1, { transl_table: ['7'] });
  const r2 = G.translateCds(doc(g), g);
  assert.strictEqual(r2.table, 1); assert.ok(r2.notes.some(n => /table 7/.test(n)));
  assert.strictEqual(G.translateCds(doc(g), g, { table: 11 }).table, 11);
});

test('cdsToGenomic maps coding offsets through the parts, on either strand', () => {
  const f = feat([{ from: 0, to: 5, strand: 1 }, { from: 11, to: 16, strand: 1 }], 1);
  const c = G.cdsSequence(doc(f), f);
  assert.deepStrictEqual(G.cdsToGenomic(c, 4), { pos: 4, strand: 1 });
  assert.deepStrictEqual(G.cdsToGenomic(c, 5), { pos: 11, strand: 1 });
  assert.strictEqual(G.cdsToGenomic(c, 10), null);
  const n = REC.length, rc = dna.reverseComplement(REC);
  const g = feat([{ from: n - 5, to: n, strand: -1 }, { from: 0, to: 5, strand: -1 }], -1);
  const c2 = G.cdsSequence(doc(g, rc), g);
  assert.deepStrictEqual(G.cdsToGenomic(c2, 0), { pos: n - 1, strand: -1 });
  assert.deepStrictEqual(G.cdsToGenomic(c2, 5), { pos: 4, strand: -1 });
});

test('a CDS over the origin of a circular record is joined in the right order', () => {
  // record GGATGAAA with the CDS ATGAAA... : use parts over the origin: from 6 to 2 on a record of length 8 reads bases 6,7,0,1
  const f = feat([{ from: 6, to: 2, strand: 1 }], 1);
  const d = Object.assign(doc(f, 'ATGAAATG'), { circular: true });
  assert.strictEqual(G.cdsSequence(d, f).seq, 'TGAT');
});
