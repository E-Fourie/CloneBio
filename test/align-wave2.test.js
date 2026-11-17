// Wave 2 slice A, Q13: profile alignment (adding to an alignment) and codon-aware alignment. Hand-worked examples first, then invariants.
const test = require('node:test');
const assert = require('node:assert');
const A = require('../app/js/core/align.js');
const K = require('../app/js/core/codonalign.js');
const G = require('../app/js/core/gencode.js');
const P = require('./lib/prng.js');

const strip = r => r.replace(/-/g, '');

test('profile: ACGT x2 against AGT puts the one gap where the C is (a gap costs 10, any other choice adds a mismatch as well)', () => {
  const r = A.alignProfiles(['ACGT', 'ACGT'], ['AGT']);
  assert.deepStrictEqual(r.rowsA, ['ACGT', 'ACGT']);
  assert.deepStrictEqual(r.rowsB, ['A-GT']);
  assert.deepStrictEqual(r.rows, ['ACGT', 'ACGT', 'A-GT']);
});

test('profile: gaps already in the first group are kept, and a new sequence that fits needs no new gap', () => {
  const r = A.alignProfiles(['AC-GT', 'ACAGT'], ['ACAGT']);
  assert.deepStrictEqual(r.rowsA, ['AC-GT', 'ACAGT']);
  assert.deepStrictEqual(r.rowsB, ['ACAGT']);
});

test('profile: a base the first group lacks adds a gap-only column to every row of that group', () => {
  const r = A.alignProfiles(['ACGT', 'ACGT'], ['ACTTGT']);
  assert.ok(r.rowsA[0].includes('--') && r.rowsA[0] === r.rowsA[1]);
  assert.strictEqual(strip(r.rowsA[0]), 'ACGT'); assert.strictEqual(strip(r.rowsB[0]), 'ACTTGT');
  assert.strictEqual(new Set(r.rows.map(x => x.length)).size, 1);
});

test('addToAlignment adds sequences one by one and never realigns the existing rows against each other', () => {
  const start = ['ACGTACGT', 'ACGTACGT'];
  const r = A.addToAlignment(start, ['ACGTCGT', 'ACGTACCGT']);
  assert.strictEqual(r.rows.length, 4);
  assert.strictEqual(new Set(r.rows.map(x => x.length)).size, 1);
  assert.deepStrictEqual(r.existing.map(strip), start);
  assert.deepStrictEqual(r.added.map(strip), ['ACGTCGT', 'ACGTACCGT']);
  // the two original rows were identical and stay identical
  assert.strictEqual(r.existing[0], r.existing[1]);
});

test('profile alignment of proteins uses BLOSUM62 and errors say what is wrong', () => {
  const r = A.alignProfiles(['MKV', 'MKV'], ['MV'], { molecule: 'protein' });
  assert.deepStrictEqual(r.rowsB, ['M-V']);
  assert.throws(() => A.alignProfiles([], ['AC']), /first group has no sequences/);
  assert.throws(() => A.alignProfiles(['AC', 'ACG'], ['AC']), /not all the same length/);
  assert.throws(() => A.alignProfiles(['AC'], ['']), /no columns/);
  assert.throws(() => A.alignProfiles(['A'.repeat(3000)], ['A'.repeat(3000)]), /too long to join/);
  assert.throws(() => A.addToAlignment(['ACGT'], ['---']), /empty/);
});

test('profile invariants over random sequences: removing gaps restores every input and all rows have one length', () => {
  const r = P.mulberry32(11);
  for (let t = 0; t < 40; t++) {
    const mk = n => Array.from({ length: n }, () => 'ACGT'[P.int(r, 0, 3)]).join('');
    const base = mk(P.int(r, 8, 40));
    const mut = s => s.split('').filter(() => r() > 0.1).join('');
    const group = [base, mut(base), mut(base)];
    const al = A.progressive(group, {}).rows;
    const extra = mut(base) || 'A';
    const m = A.alignProfiles(al, [extra]);
    assert.strictEqual(new Set(m.rows.map(x => x.length)).size, 1);
    assert.deepStrictEqual(m.rows.map(strip), group.concat([extra]));
    // the first group, with the columns that are all gaps removed, is the alignment it was
    const keep = [...m.rowsA[0]].map((_, c) => m.rowsA.some(x => x[c] !== '-'));
    assert.deepStrictEqual(m.rowsA.map(x => [...x].filter((_, c) => keep[c]).join('')), al);
  }
});

// ── codon-aware ──
test('codon alignment: M K P G against M P G gives a three-base gap, never a split codon', () => {
  const r = K.codonAlign(['ATGAAACCCGGG', 'ATGCCCGGG']);
  assert.deepStrictEqual(r.proteinRows, ['MKPG', 'M-PG']);
  assert.deepStrictEqual(r.rows, ['ATGAAACCCGGG', 'ATG---CCCGGG']);
  assert.strictEqual(r.codons, 4);
});

test('codon alignment: a final stop is dropped, a partial codon is left out with a note, an inner stop is noted', () => {
  const r = K.codonAlign(['ATGAAACCCGGGTAA', 'ATGCCCGGGTGAAA']);        // second: ATG CCC GGG TGA + A (one extra base)
  assert.deepStrictEqual(r.rows, ['ATGAAACCCGGG', 'ATG---CCCGGG']);
  assert.ok(r.notes.some(n => /Sequence 2 is 14 bases/.test(n)));
  const kept = K.codonAlign(['ATGAAATAA', 'ATGAAATAA'], { keepStops: true });
  assert.deepStrictEqual(kept.rows, ['ATGAAATAA', 'ATGAAATAA']);
  const inner = K.codonAlign(['ATGTAAAAA', 'ATGTAAAAA']);
  assert.ok(inner.notes.some(n => /stop codon inside/.test(n)));
});

test('codon alignment honours the genetic code: TGA is a stop in table 1 but W in table 2', () => {
  const t1 = K.codonAlign(['ATGTGAAAA', 'ATGAAA']);
  assert.ok(t1.notes.some(n => /stop codon inside/.test(n)));
  const t2 = K.codonAlign(['ATGTGAAAA', 'ATGAAA'], { table: 2 });
  assert.deepStrictEqual(t2.proteinRows, ['MWK', 'M-K']);
  assert.deepStrictEqual(t2.rows, ['ATGTGAAAA', 'ATG---AAA']);
  assert.throws(() => K.codonAlign(['ATG', 'ATG'], { table: 7 }), /no genetic code table 7/);
  assert.throws(() => K.codonAlign(['ATG']), /at least two/);
  assert.throws(() => K.codonAlign(['ATG', 'TAA']), /only a stop codon/);
});

test('codon invariants: DNA gaps come in threes, removing them restores each coding sequence, and translating the rows gives the protein rows', () => {
  const r = P.mulberry32(5);
  for (let t = 0; t < 30; t++) {
    const prot = Array.from({ length: P.int(r, 6, 25) }, () => 'ACDEFGHIKLMNPQRSTVWY'[P.int(r, 0, 19)]).join('');
    const back = p => p.split('').map(a => ({ A: 'GCT', C: 'TGT', D: 'GAT', E: 'GAA', F: 'TTT', G: 'GGT', H: 'CAT', I: 'ATT', K: 'AAA', L: 'CTG', M: 'ATG', N: 'AAT', P: 'CCT', Q: 'CAA', R: 'CGT', S: 'TCT', T: 'ACT', V: 'GTT', W: 'TGG', Y: 'TAT' }[a])).join('');
    const drop = p => p.split('').filter(() => r() > 0.15).join('') || 'M';
    const seqs = [back(prot), back(drop(prot)), back(drop(prot))];
    const res = K.codonAlign(seqs);
    for (let i = 0; i < 3; i++) {
      assert.strictEqual(strip(res.rows[i]), seqs[i]);
      assert.strictEqual(G.translate(res.rows[i].replace(/---/g, '')), strip(res.proteinRows[i]));
      for (let c = 0; c < res.rows[i].length; c += 3) { const cod = res.rows[i].slice(c, c + 3); assert.ok(cod === '---' || !cod.includes('-'), 'a codon is whole or all gap'); }
    }
  }
});
