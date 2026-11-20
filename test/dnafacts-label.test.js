// dnaFacts names the model it used, so the step between 70 and 71 bases is no longer unlabelled (spec 04, R16).
const test = require('node:test');
const assert = require('node:assert');
const P = require('../app/js/core/primers.js');

const base = 'GATCGGCTAGCTTAGGCATCGACGGATTCAGCTAGGACTTCAGGCTAAGCTTGCAGGATCCAGTCAAGTCATGCGGACTAGGT';

test('dnaFacts labels the nearest-neighbour method and the rough long-DNA formula', () => {
  // Owner decision 2026-11-21 (spec 04, Q6): nearest-neighbour to 120 bases, rough above 60, the long formula beyond.
  const long2 = (base + base).slice(0, 121), mid = (base + base).slice(0, 120);
  const nn = P.dnaFacts(base.slice(0, 40)), edge = P.dnaFacts(base.slice(0, 60)), rough = P.dnaFacts(base.slice(0, 70)), top = P.dnaFacts(mid), long = P.dnaFacts(long2);
  assert.strictEqual(nn.label, 'nearest-neighbour');
  assert.strictEqual(edge.label, 'nearest-neighbour');
  assert.strictEqual(nn.rough, false);
  assert.strictEqual(edge.rough, false);
  assert.match(nn.note, /Nearest-neighbour \(SantaLucia 1998\)/);
  assert.strictEqual(rough.method, 'nearest-neighbour');
  assert.strictEqual(rough.rough, true);
  assert.match(rough.label, /rough above 60/);
  assert.match(rough.note, /up to 60 bases/);
  assert.strictEqual(top.method, 'nearest-neighbour');
  assert.strictEqual(long.label, 'long-DNA formula (rough)');
  assert.strictEqual(long.rough, true);
  assert.match(long.note, /rough guide/);
  assert.strictEqual(P.dnaFacts('ACG').label, '');
  assert.ok(Number.isNaN(P.dnaFacts('ACGTNACGTACGT').tm) || P.dnaFacts('ACGTNACGTACGT').method === '');   // letters other than A, C, G, T: no nearest-neighbour Tm
});
