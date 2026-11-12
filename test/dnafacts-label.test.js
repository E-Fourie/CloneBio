// dnaFacts names the model it used, so the step between 70 and 71 bases is no longer unlabelled (spec 04, R16).
const test = require('node:test');
const assert = require('node:assert');
const P = require('../app/js/core/primers.js');

const base = 'GATCGGCTAGCTTAGGCATCGACGGATTCAGCTAGGACTTCAGGCTAAGCTTGCAGGATCCAGTCAAGTCATGCGGACTAGGT';

test('dnaFacts labels the nearest-neighbour method and the rough long-DNA formula', () => {
  const nn = P.dnaFacts(base.slice(0, 40)), edge = P.dnaFacts(base.slice(0, 70)), long = P.dnaFacts(base.slice(0, 71));
  assert.strictEqual(nn.label, 'nearest-neighbour');
  assert.strictEqual(edge.label, 'nearest-neighbour');
  assert.strictEqual(nn.rough, false);
  assert.match(nn.note, /Nearest-neighbour \(SantaLucia 1998\)/);
  assert.strictEqual(long.label, 'long-DNA formula (rough)');
  assert.strictEqual(long.rough, true);
  assert.match(long.note, /rough guide/);
  assert.ok(Math.abs(edge.tm - long.tm) > 1, 'the known step between the two methods is still there, and now labelled');
  assert.strictEqual(P.dnaFacts('ACG').label, '');
  assert.ok(Number.isNaN(P.dnaFacts('ACGTNACGTACGT').tm) || P.dnaFacts('ACGTNACGTACGT').method === '');   // letters other than A, C, G, T: no nearest-neighbour Tm
});
