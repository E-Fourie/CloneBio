// Wave 2 spec 02, C8: domestication (silent codon changes that remove enzyme sites).
const test = require('node:test');
const assert = require('node:assert');
const D = require('../app/js/core/domesticate.js');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');

function rng(seed) { let a = seed; return () => { a = (a * 1103515245 + 12345) & 0x7fffffff; return a / 0x7fffffff; }; }
const SENSE = Object.keys(dna.CODON).filter(c => dna.CODON[c] !== '*');
function randomCds(n, r) { let s = ''; for (let i = 0; i < n; i++) s += SENSE[Math.floor(r() * SENSE.length)]; return s; }
const sitesOf = (seq, circular, names) => D.listSites(seq, circular, names.map(n => enz.byName[n]));

test('worked example: ATG GGT CTC AAA TAA has a BsaI site at base 4; one silent base change removes it and the protein stays MGLK*', () => {
  const seq = 'ATGGGTCTCAAATAA';
  assert.strictEqual(sitesOf(seq, false, ['BsaI']).length, 1);
  assert.strictEqual(sitesOf(seq, false, ['BsaI'])[0].from, 3);
  const r = D.domesticate(seq, { enzymes: ['BsaI'] });
  // GGT to GGC/GGA/GGG or CTC to CTA/CTT/CTG all break GGTCTC with one base; ties go to the alphabetical codon, so CTC becomes CTA
  assert.strictEqual(r.seq, 'ATGGGTCTAAAATAA');
  assert.deepStrictEqual(r.remaining, []);
  assert.strictEqual(dna.translate(r.seq, 0), 'MGLK*');
  assert.strictEqual(r.changes.length, 1);
  assert.deepStrictEqual([r.changes[0].position, r.changes[0].from, r.changes[0].to, r.changes[0].aa], [6, 'CTC', 'CTA', 'L']);
  assert.ok(r.proteinSame);
  assert.ok(r.notes.some(n => /synonymous/.test(n)), 'the caveat about silent changes is stated');
});

test('a site made only of Met and Trp codons cannot be removed: it is listed with a reason and nothing unsafe is done', () => {
  const seq = 'ATGTGGATGTGGAAATAA';        // ATG TGG ATG TGG AAA TAA: FokI recognises GGATG, spanning TGG and ATG
  assert.strictEqual(sitesOf(seq, false, ['FokI']).length, 1);
  const r = D.domesticate(seq, { enzymes: ['FokI'] });
  assert.strictEqual(r.seq, seq);
  assert.strictEqual(r.remaining.length, 1);
  assert.match(r.remaining[0].reason, /only one codon/);
  assert.ok(r.notes.some(n => /could not be removed/.test(n)));
});

test('a site outside the coding range is left alone and reported as such', () => {
  const seq = 'ATGTGGATGTGGGGTCTC';          // BsaI site at 12 to 18; coding range 0 to 12
  const r = D.domesticate(seq, { enzymes: ['BsaI'], cds: { from: 0, to: 12 } });
  assert.strictEqual(r.seq, seq);
  assert.match(r.remaining[0].reason, /outside the coding range/);
  // when the range includes it, it is fixed
  const r2 = D.domesticate(seq, { enzymes: ['BsaI'], cds: { from: 0, to: 18 } });
  assert.deepStrictEqual(r2.remaining, []);
  assert.strictEqual(dna.translate(r2.seq, 0), dna.translate(seq, 0));
});

test('the reading frame is respected: a coding range that starts at base 1 reads codons from there', () => {
  const seq = 'C' + 'ATGGGTCTCAAATAA';
  const r = D.domesticate(seq, { enzymes: ['BsaI'], cds: { from: 1, to: seq.length } });
  assert.strictEqual(r.seq[0], 'C');
  assert.strictEqual(dna.translate(r.seq.slice(1), 0), 'MGLK*');
  assert.deepStrictEqual(r.remaining, []);
});

test('a site on the bottom strand (reverse complement) is found and removed too', () => {
  const seq = 'ATGGGAGACCAAATAA'.replace('GGAGACC', 'GGAGACC');     // GAGACC is the reverse complement of GGTCTC
  assert.strictEqual(sitesOf(seq, false, ['BsaI']).length, 1);
  const r = D.domesticate(seq, { enzymes: ['BsaI'] });
  assert.deepStrictEqual(r.remaining, []);
  assert.strictEqual(sitesOf(r.seq, false, ['BsaI']).length, 0);
  assert.strictEqual(dna.translate(r.seq, 0), dna.translate(seq, 0));
});

test('a coding sequence on the bottom strand gives the reverse complement of the forward answer', () => {
  const r0 = mk(5);
  const fwd = D.domesticate(r0, { enzymes: ['BsaI', 'BsmBI'] });
  const rev = D.domesticate(dna.reverseComplement(r0), { enzymes: ['BsaI', 'BsmBI'], strand: -1 });
  assert.strictEqual(rev.seq, dna.reverseComplement(fwd.seq));
  assert.ok(rev.proteinSame);
  function mk(seed) { const r = rng(seed); return 'ATG' + randomCds(60, r).slice(0, 30) + 'GGTCTC' + randomCds(60, r).slice(0, 30) + 'CGTCTC' + 'AAATAA'; }
});

test('lower-case bases keep their case and the host table only breaks ties', () => {
  const seq = 'atgggtctcaaataa';
  const r = D.domesticate(seq, { enzymes: ['BsaI'], host: 'e_coli' });
  assert.strictEqual(r.seq, r.seq.toLowerCase());
  assert.strictEqual(dna.translate(r.seq.toUpperCase(), 0), 'MGLK*');
  assert.deepStrictEqual(D.domesticate(seq, { enzymes: ['BsaI'], host: 'e_coli' }), r, 'the same answer twice');
});

test('a circular sequence is read over its origin', () => {
  // GGTCTC split over the origin: the last 3 bases are GGT and the first 3 are CTC
  const seq = 'CTCAAAATGAAAAAAAAAGGT';          // codons from base 0: CTC AAA ATG AAA AAA AAA GGT
  assert.strictEqual(sitesOf(seq, true, ['BsaI']).length, 1);
  const r = D.domesticate(seq, { enzymes: ['BsaI'], circular: true, cds: { from: 0, to: 21 } });
  assert.strictEqual(sitesOf(r.seq, true, ['BsaI']).length, 0);
  assert.strictEqual(dna.translate(r.seq, 0), dna.translate(seq, 0));
});

test('property: for random coding sequences with planted sites the protein never changes, only whole codons inside the range change, no site is created, and remaining equals the sites still present', () => {
  const names = ['BsaI', 'BsmBI', 'BbsI', 'SapI'];
  const r = rng(2026);
  for (let trial = 0; trial < 60; trial++) {
    let cds = 'ATG' + randomCds(100 + Math.floor(r() * 200), r);
    // plant sites at random codon-aligned or off-frame positions
    for (let k = 0; k < 3; k++) { const site = enz.byName[names[Math.floor(r() * names.length)]].site; const at = Math.floor(r() * (cds.length - 9)); cds = cds.slice(0, at) + (r() < 0.5 ? site : dna.reverseComplement(site)) + cds.slice(at + site.length); }
    cds = cds.slice(0, cds.length - (cds.length % 3));
    const before = sitesOf(cds, false, names);
    const out = D.domesticate(cds, { enzymes: names, host: r() < 0.5 ? 'e_coli' : null });
    assert.strictEqual(out.seq.length, cds.length);
    assert.strictEqual(dna.translate(out.seq, 0), dna.translate(cds, 0), 'protein equal (trial ' + trial + ')');
    const after = sitesOf(out.seq, false, names);
    assert.ok(after.length <= before.length, 'never more sites than before');
    const keys = new Set(before.map(s => s.enzyme + s.from + s.strand));
    for (const s of after) assert.ok(keys.has(s.enzyme + s.from + s.strand), 'no new site was made');
    assert.strictEqual(out.remaining.length, after.length, 'remaining equals the sites still present');
    for (const x of out.remaining) assert.ok(x.reason.length > 10);
    // only whole codons changed
    for (let i = 0; i < cds.length; i += 3) if (cds.slice(i, i + 3) !== out.seq.slice(i, i + 3)) assert.ok(out.changes.some(c => c.position === i), 'a changed codon is listed');
    assert.ok(out.proteinSame);
  }
});

test('nothing to do and unknown enzymes are said plainly', () => {
  const r = D.domesticate('ATGAAATAA', { enzymes: ['BsaI'] });
  assert.strictEqual(r.seq, 'ATGAAATAA');
  assert.ok(r.notes.some(n => /nothing to remove/i.test(n)));
  const r2 = D.domesticate('ATGAAATAA', { enzymes: ['NoSuchEnzyme'] });
  assert.ok(r2.notes.some(n => /not an enzyme/.test(n)));
});
