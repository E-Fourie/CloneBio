const test = require('node:test');
const assert = require('node:assert');
const A = require('../app/js/core/aacodes.js');

test('one-letter to three-letter', () => {
  assert.equal(A.toThree('MAG'), 'MetAlaGly');
  assert.equal(A.toThree('MAG*'), 'MetAlaGlyTer');
  assert.equal(A.toThree('mag'), 'MetAlaGly');
  assert.equal(A.toThree('MAG', { sep: '-' }), 'Met-Ala-Gly');
});
test('every standard residue has its three-letter name', () => {
  const std = 'ARNDCQEGHILKMFPSTWYV', names = 'AlaArgAsnAspCysGlnGluGlyHisIleLeuLysMetPheProSerThrTrpTyrVal';
  assert.equal(A.toThree(std), names);
});
test('ambiguous, rare and unknown letters', () => {
  assert.equal(A.toThree('BZJUOX'), 'AsxGlxXleSecPylXaa');
  assert.equal(A.toThree('M?K'), 'MetXaaLys');
  assert.equal(A.toThree('M A\n10 G-'), 'MetAlaGly');
  assert.equal(A.toThree(''), '');
});
test('three-letter back to one-letter', () => {
  assert.equal(A.toOne('MetAlaGlyTer'), 'MAG*');
  assert.equal(A.toOne('met ala GLY'), 'MAG');
  assert.equal(A.toOne('MetAl'), '');
  assert.equal(A.toOne(A.toThree('ARNDCQEGHILKMFPSTWYVBZJUOX*')), 'ARNDCQEGHILKMFPSTWYVBZJUOX*');
});
test('translation for copying', () => {
  assert.equal(A.translate('ATGGCTTAA', 0), 'MA*');
  assert.equal(A.translate('AATGGCT', 1), 'MA');
  assert.equal(A.toThree(A.translate('ATGGCTTAA', 0)), 'MetAlaTer');
  assert.equal(A.translate('AUGGCU', 0), 'MA');
});
