const test = require('node:test');
const assert = require('node:assert');
const m = require('../app/js/core/methylation.js');
const enz = require('../app/js/core/enzymes.js');
const dig = require('../app/js/core/digest.js');

const blockedAt = (seq, name, circular, opts) => enz.findSites(seq, !!circular, enz.byName[name]).map(s => m.blocked(seq, !!circular, s, name, opts));

test('XbaI is blocked only when its site is followed by TC (or preceded by GA)', () => {
  assert.deepStrictEqual(blockedAt('AAAATCTAGATCAAAA', 'XbaI'), [['Dam']]);
  assert.deepStrictEqual(blockedAt('AAGATCTAGAAAAA', 'XbaI'), [['Dam']]);
  assert.deepStrictEqual(blockedAt('AAAATCTAGAAAAA', 'XbaI'), [[]]);
});

test('an enzyme whose site contains GATC but is not sensitive is not marked', () => {
  assert.deepStrictEqual(blockedAt('AAGGATCCAA', 'BamHI'), [[]]);
});

test('ClaI is blocked when GATCGAT overlaps it, MboI whenever GATC is present', () => {
  assert.deepStrictEqual(blockedAt('AAGATCGATAA', 'ClaI'), [['Dam']]);
  assert.deepStrictEqual(blockedAt('AAAATCGATAA', 'ClaI'), [[]]);
  assert.deepStrictEqual(blockedAt('AAGATCAA', 'MboI'), [['Dam']]);
});

test('Dcm: StuI next to CCTGG, and a site over the origin', () => {
  assert.deepStrictEqual(blockedAt('AAAAGGCCTGGAAAA', 'StuI'), [['Dcm']]);
  assert.deepStrictEqual(blockedAt('AAAAGGCCTAAAAA', 'StuI'), [[]]);
  // XbaI TCTAGA split over the origin of a circle, followed by TC
  assert.deepStrictEqual(blockedAt('GATCAAAAAAAATCTA', 'XbaI', true), [['Dam']]);
});

test('the Dam and Dcm settings switch the marks off', () => {
  assert.deepStrictEqual(blockedAt('AAAATCTAGATCAAAA', 'XbaI', false, { dam: false }), [[]]);
  assert.deepStrictEqual(blockedAt('AAAAGGCCTGGAAAA', 'StuI', false, { dcm: false }), [[]]);
});

test('a digest can leave blocked sites uncut', () => {
  const doc = { seq: 'AAAATCTAGATCAAAA', circular: false };
  assert.strictEqual(dig.digest(doc, ['XbaI']).cuts.length, 1);
  const r = dig.digest(doc, ['XbaI'], { skipBlocked: true });
  assert.strictEqual(r.cuts.length, 0);
  assert.ok(r.notes.some(n => /blocked by Dam/.test(n)));
});
