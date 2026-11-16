const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const cp = require('node:child_process');
const O = require('../app/js/core/onboarding.js');
const dig = require('../app/js/core/digest.js');
const T = require('../app/js/core/transfer.js');
const help = require('../app/js/data/help.js');

const root = path.join(__dirname, '..');

test('the embedded example plasmid is the repository file, and a check catches drift', () => {
  const r = cp.spawnSync(process.execPath, [path.join(root, 'scripts', 'gen-examples.js'), '--check']);
  assert.strictEqual(r.status, 0, 'run node scripts/gen-examples.js');
});

test('the checklist keeps only steps it knows, never repeats one, never changes what it was given, and finishes', () => {
  assert.deepStrictEqual(O.progress(null), { done: [] });
  assert.deepStrictEqual(O.progress({ done: ['open', 'open', 'nonsense', 7] }), { done: ['open'] });
  const a = { done: ['open'] }, b = O.mark(a, 'map');
  assert.deepStrictEqual(a, { done: ['open'] });
  assert.deepStrictEqual(b, { done: ['open', 'map'] });
  assert.deepStrictEqual(O.mark(b, 'map'), b);
  assert.deepStrictEqual(O.mark(b, 'bogus'), b);
  assert.strictEqual(O.finished(b), false);
  let s = null;
  for (const st of O.STEPS) s = O.mark(s, st.id);
  assert.strictEqual(O.finished(s), true);
  assert.deepStrictEqual(O.remaining(s), []);
  assert.strictEqual(O.remaining(b).length, O.STEPS.length - 2);
});

test('the gel example says what the code gives: one site each, 51 and 2,606 bp', () => {
  const b = O.benches().find(x => x.id === 'digest'), d = b.items[0].doc;
  assert.strictEqual(d.seq.length, 2657);
  const r = dig.digest(d, ['EcoRI', 'HindIII']);
  assert.deepStrictEqual(r.fragments.map(f => f.length).sort((x, y) => x - y), [51, 2606]);
  assert.ok(r.perEnzyme.every(e => e.sites === 1));
  const text = help.find(t => t.id === 'examples').html;
  assert.match(text, /<b>51 bp<\/b>/);
  assert.match(text, /<b>2,606 bp<\/b>/);
  assert.match(text, /2,657 bases/);
  assert.ok(b.steps.some(s => /51 bp fragment and a 2,606 bp fragment/.test(s)));
});

test('the annotation example gives exactly the results its explanation states', () => {
  const b = O.benches().find(x => x.id === 'transfer'), [src, tgt] = b.items.map(i => i.doc);
  assert.strictEqual(tgt.features.length, 0);
  const r = T.transfer(src, tgt), by = (n, t) => r.features.find(e => e.source.name === n && (!t || e.source.type === t));
  assert.strictEqual(by('MCS').status, 'identical');
  const cds = by('synR', 'CDS');
  assert.strictEqual(cds.status, 'mutated');
  assert.strictEqual(cds.mismatches, 1);
  assert.strictEqual(cds.protein.aaDifferences, 1);
  assert.deepStrictEqual(cds.protein.internalStops, []);
  const ori = by('ori');
  assert.strictEqual(ori.status, 'truncated');
  assert.strictEqual(ori.missing5, 40);
  assert.strictEqual(ori.missing3, 0);
  const text = help.find(t => t.id === 'examples').html;
  assert.match(text, /40 bases are missing at its 5&prime; end/);
  assert.match(text, /one base differs/);
});

test('the example benches hold new documents each time and the variant has no annotations', () => {
  const a = O.benches(), b = O.benches();
  assert.notStrictEqual(a[0].items[0].doc, b[0].items[0].doc);
  assert.strictEqual(a[0].items[0].doc.seq, b[0].items[0].doc.seq);
  assert.strictEqual(a[1].items[1].doc.circular, true);
  assert.ok(a.every(x => x.steps.length >= 3 && x.blurb && x.name));
});
