// Wave 1 spec 01 (F5): the feature-aware comparison of two versions.
const test = require('node:test');
const assert = require('node:assert');
const D = require('../app/js/core/docdiff.js');
const edit = require('../app/js/core/edit.js');
const fmt = require('../app/js/core/formats.js');

const feat = (name, from, to, o) => Object.assign({ type: 'misc_feature', name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: { label: [name] } }, o);
const make = (seq, features, extra) => fmt.makeDoc(Object.assign({ name: 't', seq, circular: false, features }, extra));
const SEQ = 'ATGCGTACGTTAGCCGATCGATTACGGATCCGATTACAGGCTTAAGCTAGCATCGATCGGGATCCATATGCCGTAGCTAGGCTA';
const kinds = d => d.features.map(f => f.kind + ':' + ((f.b || f.a).name));

test('R-20 identical documents are the same', () => {
  const a = make(SEQ, [feat('f', 2, 9)]);
  const d = D.diff(a, make(SEQ, [feat('f', 2, 9)]));
  assert.strictEqual(d.same, true);
  assert.deepStrictEqual(d.counts.added + d.counts.removed + d.counts.moved + d.counts.changed, 0);
});

test('R-21 an insertion before a feature moves it along with the bases: it is unchanged, not moved', () => {
  const a = make(SEQ, [feat('f', 20, 30)]);
  const b = edit.insert(a, 5, 'GGGGG');
  const d = D.diff(a, b);
  assert.deepStrictEqual(d.sequence.edits.map(e => [e.at, e.del, e.ins]), [[5, '', 'GGGGG']]);
  assert.deepStrictEqual(kinds(d), ['unchanged:f']);
  assert.strictEqual(d.counts.shifted, 1);
  assert.strictEqual(d.same, false);
});

test('R-22 added, removed, renamed and re-typed features are told apart', () => {
  const a = make(SEQ, [feat('keep', 0, 6), feat('gone', 10, 16), feat('old', 20, 26), feat('typed', 30, 36)]);
  const b = make(SEQ, [feat('keep', 0, 6), feat('old2', 20, 26), feat('typed', 30, 36, { type: 'CDS' }), feat('new', 40, 50)]);
  const d = D.diff(a, b);
  assert.deepStrictEqual(kinds(d).sort(), ['added:new', 'changed:old2', 'changed:typed', 'removed:gone', 'unchanged:keep'].sort());
  const renamed = d.features.find(f => f.b && f.b.name === 'old2');
  assert.ok(renamed.changes.some(c => /name old to old2/.test(c)));
});

test('R-23 a feature of the same size somewhere else (not carried by an edit) is moved, with the distance; a resized one is changed', () => {
  const a = make(SEQ, [feat('m', 10, 20), feat('r', 40, 50)]);
  const b = make(SEQ, [feat('m', 30, 40), feat('r', 40, 55)]);
  const d = D.diff(a, b);
  const m = d.features.find(f => f.a && f.a.name === 'm'), r = d.features.find(f => f.a && f.a.name === 'r');
  assert.strictEqual(m.kind, 'moved'); assert.strictEqual(m.by, 20);
  assert.strictEqual(r.kind, 'changed');
});

test('R-24 a feature whose notes changed is changed, and a stale translation is not counted as a change', () => {
  const a = make(SEQ, [feat('f', 2, 9, { qualifiers: { label: ['f'], note: ['one'], translation: ['M'] } })]);
  const b = make(SEQ, [feat('f', 2, 9, { qualifiers: { label: ['f'], note: ['two'], translation: ['K'] } })]);
  const d = D.diff(a, b);
  assert.deepStrictEqual(d.features.map(f => [f.kind, f.changes.join()]), [['changed', 'note note']]);
});

test('R-25 a deletion that takes a feature with it shows as the sequence change plus the removed feature', () => {
  const a = make(SEQ, [feat('f', 10, 20), feat('after', 40, 50)]);
  const b = edit.remove(a, 8, 24);
  const d = D.diff(a, b);
  assert.deepStrictEqual(d.sequence.edits.map(e => [e.at, e.del.length, e.ins.length]), [[8, 16, 0]]);
  assert.deepStrictEqual(kinds(d).sort(), ['removed:f', 'unchanged:after'].sort());
});

test('R-26 several separate sequence changes are found one by one, with substitutions and an indel', () => {
  const a = make('ACGTACGTACGTAAACCCGGGTTTACGTACGTACGT', []);
  const b = make('ACGTACGTTCGTAAACCCGGTTTACGTACGTACGTAA', []);
  const d = D.diff(a, b);
  assert.deepStrictEqual(d.sequence.edits.map(e => [e.at, e.del, e.ins]), [[8, 'A', 'T'], [20, 'G', ''], [36, '', 'AA']]);
  assert.ok(/3 changes/.test(d.lines.join(' ')));
});

test('R-27 sequences too different to line up are reported as one block, and long text is cut with its real size kept', () => {
  const a = make('A'.repeat(300), []);
  const b = make('C'.repeat(200), []);
  const d = D.diff(a, b, { maxText: 20 });
  assert.strictEqual(d.sequence.coarse, true);
  assert.strictEqual(d.sequence.edits.length, 1);
  assert.strictEqual(d.sequence.edits[0].del.length, 20);
  assert.strictEqual(d.sequence.edits[0].delLength, 300);
  assert.strictEqual(d.sequence.edits[0].insLength, 200);
});

test('R-28 name, topology and primers are compared too', () => {
  const p = (name, seq) => ({ name, seq, binding: [{ from: 0, to: seq.length, strand: 1 }] });
  const a = make(SEQ, [], { name: 'pOne', circular: false, primers: [p('fw', 'ACGTACGT'), p('rv', 'TTGGCCAA')] });
  const b = make(SEQ, [], { name: 'pTwo', circular: true, primers: [p('fw', 'ACGTACGA'), p('new', 'GGGG')] });
  const d = D.diff(a, b);
  assert.deepStrictEqual(d.document.map(x => x.field).sort(), ['circular', 'name']);
  assert.deepStrictEqual([d.counts.primersAdded, d.counts.primersRemoved, d.counts.primersChanged], [1, 1, 1]);
  assert.ok(d.lines.some(l => /Made circular/.test(l)));
});

test('R-29 an edit and the comparison agree: after any edit, every feature is unchanged, moved along, resized, or gone, never wrongly added', () => {
  const a = make(SEQ, [feat('a', 5, 15), feat('b', 20, 30), feat('c', 40, 60)]);
  for (const [from, to, text] of [[0, 3, ''], [12, 12, 'GGGG'], [18, 35, 'TT'], [58, 70, 'A'], [0, 0, 'CCC']]) {
    const d = D.diff(a, edit.replaceRange(a, from, to, text));
    assert.strictEqual(d.counts.added, 0, 'edit ' + from + ',' + to);
  }
});
