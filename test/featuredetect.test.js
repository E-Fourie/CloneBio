const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/featuredetect.js');
const dna = require('../app/js/core/dna.js');
const lib = require('../app/js/data/feature-library.js');

let seed = 5;
const rnd = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
const rand = n => Array.from({ length: n }, () => 'ACGT'[Math.floor(rnd() * 4)]).join('');
const byName = n => lib.find(x => x.name === n);

test('the built-in library has complete, plain sequences', () => {
  assert.ok(lib.length >= 30);
  for (const e of lib) { assert.match(e.seq, /^[ACGT]+$/); assert.ok(e.seq.length >= 17); assert.ok(e.name && e.type && e.support >= 0); }
  assert.strictEqual(byName('T7 promoter').seq, 'TAATACGACTCACTATAGGG');
});

test('a feature is found on either strand', () => {
  const amp = byName('AmpR (bla, beta-lactamase)').seq, t7 = byName('T7 promoter').seq;
  const seq = rand(300) + amp + rand(200) + dna.reverseComplement(t7) + rand(100);
  const hits = F.detect({ seq, circular: false, features: [] }, lib);
  const a = hits.find(h => h.name.startsWith('AmpR')), p = hits.find(h => h.name === 'T7 promoter');
  assert.deepStrictEqual([a.from, a.to, a.strand, a.mismatches], [300, 300 + amp.length, 1, 0]);
  assert.deepStrictEqual([p.from, p.to, p.strand], [300 + amp.length + 200, 300 + amp.length + 200 + t7.length, -1]);
});

test('a few substitutions are tolerated, too many are not', () => {
  const amp = byName('AmpR (bla, beta-lactamase)').seq.split('');
  for (const i of [10, 200, 400]) amp[i] = amp[i] === 'A' ? 'C' : 'A';
  let hits = F.detect({ seq: rand(100) + amp.join('') + rand(100), circular: false, features: [] }, lib);
  const found = hits.find(h => h.name.startsWith('AmpR'));
  assert.strictEqual(found.mismatches, 3);
  for (let i = 0; i < 861; i += 6) amp[i] = amp[i] === 'G' ? 'T' : 'G';
  hits = F.detect({ seq: rand(100) + amp.join('') + rand(100), circular: false, features: [] }, lib);
  assert.ok(!hits.some(h => h.name.startsWith('AmpR')));
});

test('a match over the origin of a circular sequence is found, and a linear one is not', () => {
  const t7 = byName('T7 promoter').seq, seq = t7.slice(8) + rand(400) + t7.slice(0, 8);
  const hits = F.detect({ seq, circular: true, features: [] }, lib);
  const p = hits.find(h => h.name === 'T7 promoter');
  assert.ok(p && p.from > p.to, JSON.stringify(p));
  assert.strictEqual(p.from, seq.length - 8);
  assert.ok(!F.detect({ seq, circular: false, features: [] }, lib).some(h => h.name === 'T7 promoter'));
});

test('random sequence has no false matches against the library', () => {
  for (let k = 0; k < 5; k++) assert.deepStrictEqual(F.detect({ seq: rand(20000), circular: false, features: [] }, lib), []);
});

test('features already annotated are marked as existing', () => {
  const t7 = byName('T7 promoter').seq, seq = rand(100) + t7 + rand(100);
  const doc = { seq, circular: false, features: [{ type: 'promoter', name: 'mine', strand: 1, locations: [{ from: 100, to: 120, strand: 1 }] }] };
  assert.strictEqual(F.detect(doc, lib).find(h => h.name === 'T7 promoter').existing, true);
});

test('learning takes each distinct annotated sequence once, in its own direction', () => {
  const g = rand(60), docA = { molecule: 'DNA', seq: rand(50) + g + rand(50), features: [{ type: 'promoter', name: 'pX', strand: 1, locations: [{ from: 50, to: 110, strand: 1 }] }, { type: 'source', name: 'source', strand: 0, locations: [{ from: 0, to: 160 }] }] };
  const docB = { molecule: 'DNA', seq: rand(30) + dna.reverseComplement(g) + rand(30), features: [{ type: 'promoter', name: 'pX again', strand: -1, locations: [{ from: 30, to: 90, strand: -1 }] }] };
  const learned = F.learn([docA, docB]);
  assert.strictEqual(learned.length, 1);
  assert.strictEqual(learned[0].seq, g);
  assert.strictEqual(F.merge(lib, learned).length, lib.length + 1);
  assert.strictEqual(F.merge(learned, learned).length, 1);
});

test('proteins are found by their amino acids, whatever codons they are written in, on either strand', () => {
  const codon = require('../app/js/core/codon.js');
  const prots = require('../app/js/data/protein-features.js');
  const cas9 = prots.find(p => p.name === 'SpCas9'), gfp = prots.find(p => p.name.startsWith('GFP'));
  const mutate = (s, pos, to) => s.slice(0, pos - 1) + to + s.slice(pos);
  const dead = mutate(mutate(cas9.seq, 10, 'A'), 840, 'A');
  const cds = codon.backTranslate(dead, { table: 'human', mode: 'weighted', seed: 7, stop: true }).dna;
  const seq = rand(500) + dna.reverseComplement(cds) + rand(300) + codon.backTranslate(gfp.seq, { table: 'yeast', stop: true }).dna + rand(200);
  const hits = F.detectProteins({ seq, circular: false, features: [] }, prots);
  const c = hits.find(h => /Cas9/.test(h.name)), g = hits.find(h => /GFP/.test(h.name));
  assert.strictEqual(c.name, 'dCas9 (D10A, H840A)');
  assert.deepStrictEqual([c.from, c.to, c.strand], [500, 500 + cds.length, -1]);
  assert.strictEqual(g.strand, 1);
  assert.strictEqual(hits.length, 2, hits.map(h => h.name).join(', '));
});

test('a nuclease with one active site changed is a nickase, an unchanged one keeps its plain name, random DNA finds nothing', () => {
  const codon = require('../app/js/core/codon.js');
  const prots = require('../app/js/data/protein-features.js');
  const cas9 = prots.find(p => p.name === 'SpCas9');
  const nick = cas9.seq.slice(0, 9) + 'A' + cas9.seq.slice(10);
  const find = p => F.detectProteins({ seq: rand(100) + codon.backTranslate(p, { table: 'e_coli', stop: true }).dna + rand(100), circular: false, features: [] }, prots).map(h => h.name);
  assert.deepStrictEqual(find(nick), ['Cas9 nickase (D10A)']);
  assert.deepStrictEqual(find(cas9.seq), ['Cas9']);
  assert.deepStrictEqual(F.detectProteins({ seq: rand(15000), circular: false, features: [] }, prots), []);
});

test('peptide tags are found in any frame, on either strand and over the origin', () => {
  const F = require('../app/js/core/featuredetect.js');
  const tags = require('../app/js/data/protein-tags.js');
  const dnaM = require('../app/js/core/dna.js');
  const back = aa => aa.split('').map(c => ({ D: 'GAT', Y: 'TAT', K: 'AAA', H: 'CAT', P: 'CCG', V: 'GTT', A: 'GCG', E: 'GAA', Q: 'CAG', I: 'ATT', S: 'TCT', M: 'ATG', L: 'CTG', T: 'ACC', R: 'CGT', G: 'GGT', N: 'AAT', W: 'TGG', F: 'TTT', C: 'TGT' }[c])).join('');
  const flag = back('DYKDDDDK'), ha = back('YPYDVPDYA');
  const pad = 'TTTTTTTTTTTTTTTTTTT'.slice(0, 11);
  let seq = pad + flag + 'CCCCCCCC' + dnaM.reverseComplement(ha) + 'GGGGGGGGGG';
  let hits = F.detectTags({ seq, circular: false, features: [] }, tags);
  const f1 = hits.find(h => h.name === 'FLAG tag'), h1 = hits.find(h => h.name === 'HA tag');
  assert.deepStrictEqual([f1.from, f1.to, f1.strand], [11, 11 + flag.length, 1]);
  assert.strictEqual(h1.strand, -1);
  assert.strictEqual(seq.slice(h1.from, h1.to), dnaM.reverseComplement(ha));
  // over the origin of a circle
  const cut = 9, rotated = flag.slice(cut) + 'AAAAAAAAAAAAAAAAAAAAAAAA'.slice(0, 20) + flag.slice(0, cut);
  hits = F.detectTags({ seq: rotated, circular: true, features: [] }, tags);
  const w = hits.find(h => h.name === 'FLAG tag');
  assert.ok(w && w.from > w.to, JSON.stringify(w));
  assert.strictEqual(w.length, flag.length);
});
