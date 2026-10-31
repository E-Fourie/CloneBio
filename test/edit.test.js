const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const edit = require('../app/js/core/edit.js');
const fmt = require('../app/js/core/formats.js');

const feat = (name, from, to, strand) => ({ type: 'misc_feature', name, strand: strand || 1, locations: [{ from, to, strand: strand || 1 }], qualifiers: { label: [name] } });
const make = (seq, features, circular) => fmt.makeDoc({ name: 't', seq, circular: !!circular, features });
const spans = d => d.features.map(f => f.name + ':' + f.locations.map(l => l.from + '-' + l.to).join('+'));

test('typing around a feature: inside extends it, at its edges does not', () => {
  const d = make('AAAAACCCCCGGGGG', [feat('f', 5, 10)]);   // the Cs
  assert.deepStrictEqual(spans(edit.insert(d, 7, 'TT')), ['f:5-12']);     // inside: grows
  assert.deepStrictEqual(spans(edit.insert(d, 5, 'TT')), ['f:7-12']);     // at its start: moves right
  assert.deepStrictEqual(spans(edit.insert(d, 10, 'TT')), ['f:5-10']);    // at its end: unchanged
  assert.deepStrictEqual(spans(edit.insert(d, 2, 'TT')), ['f:7-12']);     // before: moves right
  assert.deepStrictEqual(spans(edit.insert(d, 12, 'TT')), ['f:5-10']);    // after: unchanged
});

test('deleting: shrinks, trims, moves or removes a feature', () => {
  const d = make('AAAAACCCCCGGGGG', [feat('f', 5, 10)]);
  assert.deepStrictEqual(spans(edit.remove(d, 6, 8)), ['f:5-8']);          // inside
  assert.deepStrictEqual(spans(edit.remove(d, 3, 7)), ['f:3-6']);          // over its start
  assert.deepStrictEqual(spans(edit.remove(d, 8, 12)), ['f:5-8']);         // over its end
  assert.deepStrictEqual(spans(edit.remove(d, 0, 2)), ['f:3-8']);          // before
  assert.deepStrictEqual(spans(edit.remove(d, 5, 10)), []);                // all of it
  assert.deepStrictEqual(spans(edit.remove(d, 4, 11)), []);                // more than all of it
});

test('replacing all of a feature keeps it over the new bases', () => {
  const d = make('AAAAACCCCCGGGGG', [feat('f', 5, 10)]);
  const r = edit.replaceRange(d, 5, 10, 'TTT');
  assert.deepStrictEqual(spans(r), ['f:5-8']);
  assert.strictEqual(r.seq, 'AAAAATTTGGGGG');
});

test('features untouched by random edits still cover exactly the same bases', () => {
  let x = 12345;
  const rnd = n => { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; return x % n; };
  const seq = Array.from({ length: 300 }, () => 'ACGT'[rnd(4)]).join('');
  let d = make(seq, Array.from({ length: 12 }, (_, i) => feat('f' + i, i * 24 + rnd(10), i * 24 + 12 + rnd(10), i % 2 ? 1 : -1)));
  for (let step = 0; step < 400; step++) {
    const n = d.seq.length;
    const a = rnd(n + 1), b = Math.min(n, a + rnd(4));
    const text = Array.from({ length: rnd(5) }, () => 'ACGT'[rnd(4)]).join('');
    const next = edit.replaceRange(d, a, b, text);
    for (const f of d.features) {
      const l = f.locations[0];
      const clear = l.to <= a || l.from >= Math.max(b, a);   // edit sits entirely outside, not even touching inside it
      if (!clear) continue;
      const g = next.features.find(y => y.id === f.id);
      assert.ok(g, 'feature lost');
      assert.strictEqual(dna.sliceRange(next.seq, g.locations[0]), dna.sliceRange(d.seq, l), 'feature content changed at step ' + step);
    }
    d = next;
  }
});

test('a feature over the origin follows edits elsewhere', () => {
  const d = make('AAAAAAAAAACCCCCCCCCC', [{ type: 'misc_feature', name: 'w', strand: 1, locations: [{ from: 15, to: 5, strand: 1 }], qualifiers: {} }], true);
  assert.deepStrictEqual(edit.insert(d, 10, 'TT').features[0].locations.map(l => [l.from, l.to]), [[17, 5]]);   // typed in the gap
  assert.deepStrictEqual(edit.remove(d, 8, 12).features[0].locations.map(l => [l.from, l.to]), [[11, 5]]);     // removed from the gap
  const back = edit.remove(d, 8, 12);
  assert.strictEqual(dna.sliceRange(back.seq, back.features[0].locations[0]), dna.sliceRange(d.seq, d.features[0].locations[0]));
  // removing the whole gap leaves the feature covering the entire sequence
  const gone = edit.remove(d, 5, 15);
  assert.deepStrictEqual(gone.features[0].locations.map(l => [l.from, l.to]), [[0, 10]]);
});

test('a translation note is dropped from a coding feature that is edited, kept otherwise', () => {
  const d = make('ATGAAATAGCCCC', [{ type: 'CDS', name: 'c', strand: 1, locations: [{ from: 0, to: 9, strand: 1 }], qualifiers: { translation: ['MK'] } }]);
  assert.strictEqual(edit.insert(d, 3, 'GGG').features[0].qualifiers.translation, undefined);
  assert.deepStrictEqual(edit.insert(d, 12, 'GGG').features[0].qualifiers.translation, ['MK']);
  assert.deepStrictEqual(d.features[0].qualifiers.translation, ['MK']);   // the original is never changed
});

test('primer binding sites move with the sequence', () => {
  const d = Object.assign(make('AAAAACCCCCGGGGG', []), { primers: [{ name: 'p', seq: 'CCCCC', binding: [{ from: 5, to: 10, strand: 1 }] }] });
  assert.deepStrictEqual(edit.insert(d, 0, 'TT').primers[0].binding.map(b => [b.from, b.to]), [[7, 12]]);
});

test('typed text is checked against the alphabet and nothing is dropped silently', () => {
  const dnaDoc = make('ACGT', []), prot = fmt.makeDoc({ name: 'p', molecule: 'protein', seq: 'MKT' });
  assert.deepStrictEqual(edit.checkInsert(dnaDoc, 'ac gt\n12'), { text: 'ACGT', rejected: [] });
  assert.deepStrictEqual(edit.checkInsert(dnaDoc, 'acgu'), { text: 'ACGT', rejected: [] });   // RNA pasted into DNA reads as T
  assert.deepStrictEqual(edit.checkInsert(dnaDoc, 'ACXQE'), { text: 'AC', rejected: ['X', 'Q', 'E'] });
  assert.deepStrictEqual(edit.checkInsert(prot, 'mkx*'), { text: 'MKX*', rejected: [] });
  assert.deepStrictEqual(edit.checkInsert(prot, 'm-k'), { text: 'MK', rejected: ['-'] });
});

test('undo and redo', () => {
  const d0 = make('ACGT', []);
  const h = edit.createHistory(d0, null);
  assert.strictEqual(h.canUndo(), false);
  const d1 = edit.insert(d0, 4, 'A'), d2 = edit.insert(d1, 0, 'G');
  h.commit(d1, { from: 5, to: 5 }); h.commit(d2, { from: 1, to: 1 });
  assert.strictEqual(h.undo().doc.seq, 'ACGTA');
  assert.strictEqual(h.undo().doc.seq, 'ACGT');
  assert.strictEqual(h.undo(), null);
  assert.strictEqual(h.redo().doc.seq, 'ACGTA');
  const d3 = edit.insert(d1, 5, 'C');
  h.commit(d3, null);   // a new edit after undo discards the redo branch
  assert.strictEqual(h.canRedo(), false);
  assert.strictEqual(h.current().doc.seq, 'ACGTAC');
});

test('a bad range is refused', () => {
  const d = make('ACGT', []);
  assert.throws(() => edit.replaceRange(d, 2, 9, ''), /outside the sequence/);
  assert.throws(() => edit.replaceRange(d, 3, 1, ''), /outside the sequence/);
});

test('steps that fall off the front of the history are kept for the saved record', () => {
  let d = { seq: 'A', features: [], molecule: 'DNA' };
  const h = edit.createHistory(d, null, 5);
  for (let i = 0; i < 9; i++) { d = Object.assign({}, d, { seq: d.seq + 'A' }); h.commit(d, null, null, 'step ' + i); }
  assert.strictEqual(h.list().length, 5);
  assert.deepStrictEqual(h.archive().map(x => x.label), ['Opened'].slice(1).concat(['step 0', 'step 1', 'step 2', 'step 3']));
});
