const test = require('node:test');
const assert = require('node:assert');
const { align } = require('../app/js/core/primeralign.js');
const kinds = a => a.ops.map(o => o.t).join('');

test('a perfect primer pairs everywhere', () => {
  const a = align('GATTACAGG', 'GATTACAGG');
  assert.strictEqual(kinds(a), 'mmmmmmmmm');
  assert.strictEqual(a.tail, 0);
});
test('a mismatch is marked where it is', () => {
  const a = align('GATTTCAGG', 'GATTACAGG');
  assert.strictEqual(kinds(a), 'mmmmxmmmm');
  assert.strictEqual(a.ops[4].j, 4);
});
test('a 5′ overhang is a tail, not a run of mismatches', () => {
  const a = align('GGATCCGATTACAGG', 'GATTACAGG');
  assert.strictEqual(a.tail, 6);
  assert.strictEqual(kinds(a), 'tttttt' + 'mmmmmmmmm');
});
test('extra primer letters inside are a bulge between two template bases', () => {
  const a = align('GATTAAACAGGTCC', 'GATTACAGGTCC');
  assert.strictEqual(a.insertions, 2);
  assert.strictEqual(a.tail, 0);
  const ins = a.ops.filter(o => o.t === 'i');
  assert.strictEqual(ins.length, 2);
  assert.ok(ins.every(o => o.after >= 3 && o.after <= 5));
});
test('a template base the primer lacks is a gap in the primer', () => {
  const a = align('GATTCAGGTCC', 'GATTACAGGTCC');
  assert.strictEqual(a.deletions, 1);
  assert.strictEqual(a.tail, 0);
  assert.strictEqual(a.ops.filter(o => o.t === 'd').length, 1);
});
test('a reverse primer is read against the reverse complement of the top strand', () => {
  const dna = require('../app/js/core/dna.js');
  const top = 'TTGGACCTAGGCATC';                       // the stretch the primer sits on
  const primer = dna.reverseComplement(top);
  const a = align(primer, dna.reverseComplement(top));
  assert.strictEqual(a.mismatches + a.insertions + a.deletions + a.tail, 0);
  const b = align(primer.slice(0, 5) + 'A' + primer.slice(6), dna.reverseComplement(top));
  assert.strictEqual(b.mismatches, primer[5] === 'A' ? 0 : 1);
});

test('a primer with two single-base insertions still binds (gapped search)', () => {
  const pcr = require('../app/js/core/pcr.js'), dna = require('../app/js/core/dna.js');
  let seed = 7; const rnd = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
  let seq = ''; for (let i = 0; i < 600; i++) seq += 'ACGT'[Math.floor(rnd() * 4)];
  const site = seq.slice(200, 240);
  const primer = site.slice(0, 10) + 'A' + site.slice(10, 31) + 'G' + site.slice(31);
  assert.equal(pcr.bindingSites({ seq, circular: false }, primer, { minExact: 12 }).length, 0);
  const hits = pcr.bindingSites({ seq, circular: false }, primer, { minExact: 12, gapped: true });
  assert.equal(hits.length, 1);
  assert.equal(hits[0].strand, 1); assert.equal(hits[0].from, 200); assert.equal(hits[0].to, 240);
  const rc = pcr.bindingSites({ seq, circular: false }, dna.reverseComplement(primer), { minExact: 12, gapped: true });
  assert.equal(rc.length, 1); assert.equal(rc[0].strand, -1); assert.equal(rc[0].from, 200); assert.equal(rc[0].to, 240);
});

// how much a primer may differ from the DNA and still count as binding there
{
  const pcr = require('../app/js/core/pcr.js');
  let s = 5; let seq = ''; for (let i = 0; i < 400; i++) { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; seq += 'ACGT'[s >>> 30]; }
  const exactSite = seq.slice(100, 134);                  // a 34-base stretch; shorter primers are cut from its 3' end
  const hits = primer => pcr.bindingSites({ seq, circular: false }, primer, { minExact: 12, gapped: true }).length;
  const flip = c => (c === 'A' ? 'C' : 'A');
  const mutate = (str, at) => str.slice(0, at) + flip(str[at]) + str.slice(at + 1);
  const p24 = exactSite.slice(10);                        // 24 bases, 3' end at 134
  test('up to three changes away from the 3\' end still bind', () => {
    assert.strictEqual(hits(mutate(p24, 3)), 1);
    assert.strictEqual(hits(mutate(mutate(mutate(p24, 3), 7), 11)), 1);
  });
  const sitesOf = primer => pcr.bindingSites({ seq, circular: false }, primer, { minExact: 12, gapped: true });
  test('too many changes at the 5\' end make that part a tail, and the clean 3\' part still binds', () => {
    const messy = mutate(mutate(mutate(mutate(p24, 2), 5), 9), 13);      // four changes: more than a short primer may carry
    const [site] = sitesOf(messy);
    assert.ok(site, 'the 3\' part pairs, so there is a site');
    assert.strictEqual(site.to, 134);                                    // the 3' end is where it was
    assert.ok(site.tail >= 10, 'the messy 5\' part is a tail, not part of the pairing');
    assert.ok(site.edits <= 3);
  });
  test('when too little clean DNA is left at the 3\' end there is no site', () => {
    const messy = mutate(mutate(mutate(mutate(p24, 12), 14), 16), 18);   // the mess reaches close to the 3' end
    assert.strictEqual(sitesOf(messy).length, 0);
  });
  test('a mismatch within the last five bases does not bind', () => {
    assert.strictEqual(hits(mutate(p24, p24.length - 4)), 0);
  });
  test('three gaps: the part past the third becomes a tail; a gap just before a clean 3\' end is fine, one inside it is not', () => {
    const del = (str, at) => str.slice(0, at) + str.slice(at + 1);
    const [site] = sitesOf(del(del(del(p24, 3), 7), 12));
    assert.ok(site && site.tail > 0 && site.to === 134);
    assert.strictEqual(hits(del(p24, p24.length - 6)), 1);               // a base missing just before five exact bases at the 3' end
    assert.strictEqual(hits(del(del(p24, p24.length - 6), p24.length - 8)), 1);   // two of them
    assert.strictEqual(hits(del(p24, p24.length - 4)), 0);               // a gap with fewer than five exact bases after it
    assert.strictEqual(hits(del(p24, 4)), 1);
    assert.strictEqual(sitesOf(del(p24, 4))[0].to, 134);                 // it binds with its 3' end where it was
  });
}

// primers over the origin of a circular sequence
{
  const pcr = require('../app/js/core/pcr.js'), dna = require('../app/js/core/dna.js'), F = require('../app/js/core/formats.js');
  let s = 11; let seq = ''; for (let i = 0; i < 300; i++) { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; seq += 'ACGT'[s >>> 30]; }
  const flip = c => (c === 'A' ? 'C' : 'A');
  const wrapped = (from, to) => seq.slice(from) + seq.slice(0, to);          // the bases of a site that runs over the origin
  test('the 3\' end check reads round the origin', () => {
    const top = wrapped(285, 8);                                              // 23 bases, 3' end at base 8 (over the origin)
    assert.strictEqual(F.threePrimePairs(top, seq, 285, 8, 1), true);
    assert.strictEqual(F.threePrimePairs(top.slice(0, -1) + flip(top.at(-1)), seq, 285, 8, 1), false);
    const bottom = dna.reverseComplement(top);                                 // a primer on the other strand: its 3' end is at base 285
    assert.strictEqual(F.threePrimePairs(bottom, seq, 285, 8, -1), true);
    assert.strictEqual(F.threePrimePairs(bottom.slice(0, -1) + flip(bottom.at(-1)), seq, 285, 8, -1), false);
  });
  const docWith = (note, loc, strand) => F.makeDoc({ name: 'c', molecule: 'DNA', seq, circular: true, features: [{ type: 'primer_bind', name: 'p', strand, locations: [Object.assign({ strand }, loc)], qualifiers: { note: ['primer ' + note] } }] });
  const kept = d => F.parseGenBank(F.writeGenBank(d))[0].features.length;      // a wrapped feature comes back as a joined one, in two parts
  test('a primer feature over the origin is kept when its 3\' end pairs and dropped when it does not', () => {
    const top = wrapped(285, 8), bottom = dna.reverseComplement(top);
    assert.strictEqual(kept(docWith(top, { from: 285, to: 8 }, 1)), 1);
    assert.strictEqual(kept(docWith(top.slice(0, -1) + flip(top.at(-1)), { from: 285, to: 8 }, 1)), 0);
    assert.strictEqual(kept(docWith(bottom, { from: 285, to: 8 }, -1)), 1);
    assert.strictEqual(kept(docWith(bottom.slice(0, -1) + flip(bottom.at(-1)), { from: 285, to: 8 }, -1)), 0);
  });
  test('the gapped search finds a site over the origin, on either strand', () => {
    const top = wrapped(280, 14);                                              // 34 bases
    const hit = primer => pcr.bindingSites({ seq, circular: true }, primer, { minExact: 12, gapped: true });
    const bent = str => str.slice(0, str.length - 8) + flip(str[str.length - 8]) + str.slice(str.length - 7);   // a mismatch 8 from the 3' end: no exact run of 12
    const f = hit(bent(top));
    assert.strictEqual(f.length, 1); assert.strictEqual(f[0].strand, 1); assert.strictEqual(f[0].to, 14); assert.ok(f[0].from > f[0].to);
    const r = hit(bent(dna.reverseComplement(top)));
    assert.strictEqual(r.length, 1); assert.strictEqual(r[0].strand, -1); assert.strictEqual(r[0].from, 280); assert.ok(r[0].from > r[0].to);
    // a site at the very start of a circular molecule is found once, whole
    const start = seq.slice(0, 34), atStart = hit(bent(start));
    assert.strictEqual(atStart.length, 1); assert.strictEqual(atStart[0].from, 0); assert.strictEqual(atStart[0].to, 34); assert.strictEqual(atStart[0].tail, 0);
    // and it finds nothing on a linear molecule, where there is no such place
    assert.strictEqual(pcr.bindingSites({ seq, circular: false }, bent(top), { minExact: 12, gapped: true }).filter(x => x.from > x.to).length, 0);
  });
}

// clicking a primer selects what it pairs with, not the tail that sits over its site
{
  const PL = require('../app/js/core/primerlist.js'), dna = require('../app/js/core/dna.js'), F = require('../app/js/core/formats.js');
  let s = 21; let seq = ''; for (let i = 0; i < 300; i++) { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; seq += 'ACGT'[s >>> 30]; }
  const opp = c => ({ A: 'C', C: 'A', G: 'T', T: 'G' }[c]);                  // a letter that never matches
  const docOf = (f) => F.makeDoc({ name: 'd', molecule: 'DNA', seq, circular: true, features: [f] });
  const feature = (strand, from, to, primer) => ({ type: 'primer_bind', name: 'p', strand, locations: [{ from, to, strand }], qualifiers: { note: ['primer ' + primer] } });
  test('a top-strand primer whose site starts with unpaired bases selects only the paired part', () => {
    const site = seq.slice(100, 131), junk = site.slice(0, 8).split('').map(opp).join('');
    const d = docOf(feature(1, 100, 131, junk + site.slice(8)));
    const r = PL.boundRange(d, d.features[0]);
    assert.ok(r.from >= 106 && r.from <= 108, 'starts after the unpaired bases'); assert.strictEqual(r.to, 131);
  });
  test('a bottom-strand primer loses its unpaired bases from the right end of its site', () => {
    const site = seq.slice(100, 131), primer = dna.reverseComplement(site), junk = primer.slice(0, 8).split('').map(opp).join('');
    const d = docOf(feature(-1, 100, 131, junk + primer.slice(8)));
    const r = PL.boundRange(d, d.features[0]);
    assert.strictEqual(r.from, 100); assert.ok(r.to >= 123 && r.to <= 125, 'ends before the unpaired bases');
  });
  test('a primer that pairs all along, or has no letters in its note, selects its whole site', () => {
    const whole = seq.slice(50, 80);
    const a = docOf(feature(1, 50, 80, whole)); assert.deepStrictEqual(PL.boundRange(a, a.features[0]), { from: 50, to: 80 });
    const b = docOf({ type: 'primer_bind', name: 'p', strand: 1, locations: [{ from: 50, to: 80, strand: 1 }], qualifiers: {} }); assert.deepStrictEqual(PL.boundRange(b, b.features[0]), { from: 50, to: 80 });
  });
  test('over the origin, the selection still starts after the unpaired bases', () => {
    const from = 290, to = 20, site = seq.slice(from) + seq.slice(0, to), junk = site.slice(0, 8).split('').map(opp).join('');
    const d = docOf(feature(1, from, to, junk + site.slice(8)));
    const r = PL.boundRange(d, d.features[0]);
    assert.ok(r.from >= 296 && r.from <= 298); assert.strictEqual(r.to, 20);
    const late = 280, site2 = seq.slice(late) + seq.slice(0, 12), junk2 = site2.slice(0, 30).split('').map(opp).join('');
    const d2 = docOf(feature(1, late, 12, junk2 + site2.slice(30)));
    const r2 = PL.boundRange(d2, d2.features[0]);
    assert.ok(r2.from < r2.to + 300 && r2.from < 20, 'a start pushed past the end of the sequence wraps to the first bases');
  });
}
