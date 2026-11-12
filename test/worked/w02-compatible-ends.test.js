// WORKED EXAMPLE W02: compatible cohesive ends make hybrid sites that neither enzyme cuts.
// Source: Roberts RJ, Vincze T, Posfai J, Macelis D (2015) "REBASE: a database for DNA restriction and modification: enzymes, genes and
//   genomes", Nucleic Acids Res 43:D298-D299 (BamHI G^GATCC and BglII A^GATCT, both leaving a 5' GATC overhang).
// Derivation: cut BamHI at G^GATCC and BglII at A^GATCT. Left piece of BamHI ends ...G with the bottom strand extending by GATC; right piece
//   of BglII starts GATCT.... Their overhangs pair (GATC is its own reverse complement), so they ligate to ...G GATCT... = GGATCT, which is
//   neither GGATCC (BamHI) nor AGATCT (BglII). The other hybrid is AGATCC. Neither hybrid is cut by either enzyme.
// Checked: 2026-11-11 by the test author. Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const enz = require('../../app/js/core/enzymes.js');
const asm = require('../../app/js/core/assembly.js');

test('W02 BamHI and BglII leave the same 5-prime GATC overhang', () => {
  for (const n of ['BamHI', 'BglII']) {
    assert.strictEqual(enz.overhangOf(enz.byName[n]), 4);
    assert.strictEqual(enz.overhangKind(enz.byName[n]), "5'");
  }
});

test('W02 the two kinds of end join, and the joined site is cut by neither enzyme, while the original sites are', () => {
  const bamSide = { seq: 'CCCCGGATCCAAAA', circular: false, features: [] };
  const bglSide = { seq: 'TTTTAGATCTGGGG', circular: false, features: [] };
  const left = asm.fragmentsFromDigest(bamSide, ['BamHI']).fragments[0];       // ...CCCCG with a GATC overhang on the bottom strand
  const right = asm.fragmentsFromDigest(bglSide, ['BglII']).fragments[1];      // GATCTGGGG...
  assert.ok(asm.canJoin(left, right), 'the ends are compatible');
  const joined = asm.join(left, right);
  assert.ok(asm.isPaired(joined));
  assert.ok(joined.top.includes('GGATCT'));
  const bam = enz.byName.BamHI, bgl = enz.byName.BglII;
  for (const hybrid of ['GGATCT', 'AGATCC']) {
    const s = 'TTT' + hybrid + 'TTT';
    assert.strictEqual(enz.findSites(s, false, bam).length, 0, hybrid + ' is not a BamHI site');
    assert.strictEqual(enz.findSites(s, false, bgl).length, 0, hybrid + ' is not a BglII site');
  }
  assert.strictEqual(enz.findSites('TTTGGATCCTTT', false, bam).length, 1);
  assert.strictEqual(enz.findSites('TTTAGATCTTTT', false, bgl).length, 1);
});
