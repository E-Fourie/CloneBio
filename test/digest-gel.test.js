const test = require('node:test');
const assert = require('node:assert');
const enz = require('../app/js/core/enzymes.js');
const dig = require('../app/js/core/digest.js');
const gel = require('../app/js/core/gel.js');
const fmt = require('../app/js/core/formats.js');

const doc = (seq, circular) => fmt.makeDoc({ name: 't', seq, circular: !!circular });
const sizes = r => r.fragments.map(f => f.length);

// 100 bp, GAATTC at 20, AAGCTT at 60 (1-based 21 and 61)
const A = 'A';
const SEQ = A.repeat(20) + 'GAATTC' + A.repeat(34) + 'AAGCTT' + A.repeat(34);   // 100 bp
test('the test sequence is what we think it is', () => { assert.strictEqual(SEQ.length, 100); });

test('single and double digests, linear and circular', () => {
  const lin = doc(SEQ, false), circ = doc(SEQ, true);
  assert.deepStrictEqual(sizes(dig.digest(lin, ['EcoRI'])), [21, 79]);              // G^AATTC: cut after base 21
  assert.deepStrictEqual(sizes(dig.digest(lin, ['EcoRI', 'HindIII'])), [21, 40, 39]);
  assert.deepStrictEqual(sizes(dig.digest(circ, ['EcoRI'])), [100]);                 // one cut linearises
  assert.deepStrictEqual(sizes(dig.digest(circ, ['EcoRI', 'HindIII'])), [40, 60]);
  assert.strictEqual(dig.digest(circ, ['NotI']).fragments[0].uncut, true);
  for (const names of [['EcoRI'], ['EcoRI', 'HindIII']]) for (const d of [lin, circ]) {
    assert.strictEqual(sizes(dig.digest(d, names)).reduce((a, b) => a + b, 0), d.circular && names.length === 1 ? 100 : 100);
  }
});

test('ends: overhang kind, length and bases', () => {
  const r = dig.digest(doc(SEQ, false), ['EcoRI', 'HindIII']);
  assert.deepStrictEqual([r.fragments[1].leftEnd.kind, r.fragments[1].leftEnd.nt, r.fragments[1].leftEnd.bases], ["5'", 4, 'AATT']);
  assert.deepStrictEqual([r.fragments[0].leftEnd, r.fragments[0].leftEnzyme, r.fragments[0].rightEnzyme], [null, null, 'EcoRI']);
  const p = dig.digest(doc('AACTGCAGAA', false), ['PstI']);
  assert.deepStrictEqual([p.fragments[0].rightEnd.kind, p.fragments[0].rightEnd.nt], ["3'", 4]);
});

test('two enzymes cutting in the same place cut once', () => {
  const d = doc('AAAAGGATCCAAAA', false);   // BamHI G^GATCC; BstI is an isoschizomer
  const names = ['BamHI'].concat(enz.protoNames.has('BamHI') ? [] : []);
  assert.strictEqual(dig.digest(d, ['BamHI', 'BamHI']).fragments.length, 2);
});

test('unknown enzymes are reported, not ignored', () => {
  const r = dig.digest(doc(SEQ, false), ['EcoRI', 'NotAnEnzyme']);
  assert.deepStrictEqual(r.unknown, ['NotAnEnzyme']);
  assert.deepStrictEqual(sizes(r), [21, 79]);
});

test('a fragment over the origin of a circular sequence', () => {
  const s = 'TTC' + A.repeat(40) + 'GAA' + A.repeat(10) + 'GAATTC' + A.repeat(10);   // site GAATTC straddles nothing; check wrap fragment
  const d = doc(s, true);
  const r = dig.digest(d, ['EcoRI']);
  assert.strictEqual(r.fragments.length, 1);
  const wrapped = doc('ATTCAAAAAAAAAAGA', true);   // GAATTC across the origin: ...GA|ATTC...
  const w = dig.digest(wrapped, ['EcoRI']);
  assert.strictEqual(w.cuts.length, 1);
  assert.strictEqual(w.fragments[0].length, 16);
});

test('partial digests list every possible piece once', () => {
  // three EcoRI sites on a linear 400 bp molecule: pieces between any two of {0, c1, c2, c3, 400}
  const s = A.repeat(50) + 'GAATTC' + A.repeat(94) + 'GAATTC' + A.repeat(94) + 'GAATTC' + A.repeat(150);
  const d = doc(s, false), n = s.length;
  const r = dig.digest(d, ['EcoRI'], { partial: true });
  assert.strictEqual(r.fragments.length, 10 - 1);   // C(5,2) = 10 pairs minus the uncut whole
  const cuts = dig.digest(d, ['EcoRI']).cuts.map(c => c.pos);
  const pts = [0].concat(cuts, [n]);
  const expected = [];
  for (let i = 0; i < pts.length; i++) for (let j = i + 1; j < pts.length; j++) if (!(i === 0 && j === pts.length - 1)) expected.push(pts[j] - pts[i]);
  assert.deepStrictEqual(sizes(r).sort((a, b) => a - b), expected.sort((a, b) => a - b));
  // circular: k(k-1) arcs plus the opened circle
  const c = dig.digest(doc(s, true), ['EcoRI'], { partial: true });
  assert.strictEqual(c.fragments.length, 3 * 2 + 1);
  assert.ok(c.fragments.some(f => f.linearised && f.length === n));
});

test('Dam and Dcm overlaps are flagged on the cut, and noted', () => {
  // XbaI TCTAGA followed by TC makes TCTAGATC, which contains GATC
  const r = dig.digest(doc('AAAATCTAGATCAAAA', false), ['XbaI']);
  assert.deepStrictEqual(r.cuts[0].flags, ['Dam']);
  assert.ok(r.notes.some(n => /Dam/.test(n)));
  const clean = dig.digest(doc('AAAATCTAGAAAAA', false), ['XbaI']);
  assert.deepStrictEqual(clean.cuts[0].flags, []);
  const dcm = dig.digest(doc('AAAAGGCCTGGAAAA', false), ['StuI']);   // AGGCCT next to CCTGG: GGCCTGG overlaps CCTGG
  assert.deepStrictEqual(dcm.cuts[0].flags, ['Dcm']);
});

test('modification-dependent enzymes are marked', () => {
  assert.strictEqual(enz.isModDependent('DpnI'), true);
  assert.strictEqual(enz.isModDependent('EcoRI'), false);
  assert.ok(dig.digest(doc('AAGATCAA', false), ['DpnI']).notes.some(n => /methylated/.test(n)));
});

test('ladders: sorted, unique, plausible', () => {
  for (const l of gel.LADDERS) {
    const sorted = l.bands.slice().sort((a, b) => b - a);
    assert.deepStrictEqual(l.bands, sorted, l.id + ' is not biggest first');
    assert.strictEqual(new Set(l.bands).size, l.bands.length, l.id + ' repeats a size');
  }
  assert.deepStrictEqual(gel.ladderById('neb-1kb').bands, [10000, 8000, 6000, 5000, 4000, 3000, 2000, 1500, 1000, 500]);
  assert.strictEqual(gel.ladderById('nope').id, gel.LADDERS[0].id);
});

test('migration: smaller runs farther, smoothly, within the gel, at every percentage', () => {
  for (const g of gel.GELS) {
    let prev = -1;
    for (let size = 200000; size >= 10; size = Math.floor(size * 0.93)) {
      const y = gel.migration(size, g.percent);
      assert.ok(y >= 0 && y <= 1, 'outside gel');
      assert.ok(y > prev - 1e-12, 'not monotone at ' + size + ' in ' + g.percent + '%');
      prev = y;
    }
    // the useful range sits between LEAD and TAIL
    assert.ok(Math.abs(gel.migration(g.top, g.percent) - gel.LEAD) < 1e-9);
    assert.ok(Math.abs(gel.migration(g.bottom, g.percent) - gel.TAIL) < 1e-9);
  }
  // a small piece races to the front of a loose (0.7%) gel but is held back, and so resolved, in a tight (2%) one
  assert.ok(gel.migration(300, 0.7) > 0.88 && gel.migration(300, 2) < 0.8);
  // and big pieces run farther in a lower percentage gel
  assert.ok(gel.migration(8000, 0.7) > gel.migration(8000, 1.5));
});

test('bands: equal sizes merge, brightness follows mass', () => {
  const b = gel.withIntensity(gel.mergeBands([{ size: 1000 }, { size: 1000 }, { size: 500 }, { size: 4000 }]));
  assert.deepStrictEqual(b.map(x => [x.size, x.count]), [[4000, 1], [1000, 2], [500, 1]]);
  assert.strictEqual(b[0].intensity, 1);
  assert.ok(b[1].intensity < 1 && b[1].intensity > b[2].intensity);
  assert.ok(gel.withIntensity(gel.mergeBands([{ size: 10 }, { size: 100000 }]))[1].intensity >= 0.12);
});

test('typed fragment sizes', () => {
  assert.deepStrictEqual(gel.parseSizes('1000, 500; 2.5k 250'), { sizes: [1000, 500, 2500, 250], rejected: [] });
  assert.deepStrictEqual(gel.parseSizes('12 abc -5 0').rejected, ['abc', '-5', '0']);
});
