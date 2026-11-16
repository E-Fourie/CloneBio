const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');
const P = require('../app/js/core/provenance.js');
const SC = require('../app/js/store/sidecar.js');
const fmt = require('../app/js/core/formats.js');
const ids = require('../app/js/core/ids.js');

function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
function clean(n, seed, names) {
  const E = enz.enzymesNamed(names);
  for (let s = seed; ; s++) { const t = randomSeq(n, s); if (E.every(e => enz.findSites(t, true, e).length === 0)) return t; }
}
const doc = (name, seq, circular) => fmt.makeDoc({ name, seq, circular: !!circular, features: [] });
const rc = dna.reverseComplement;
const ENV = { version: '0.3.0' };
const record = run => Object.assign({ kind: 'run', schema: 1, id: ids.next ? ids.next() : '0'.repeat(8) + '-0000-4000-8000-' + '0'.repeat(12), created: '2026-11-12T10:00:00.000Z', attachments: [] }, run);

const L = clean(120, 21, ['EcoRI', 'BamHI']), R = clean(120, 22, ['EcoRI', 'BamHI']), stuffer = clean(60, 23, ['EcoRI', 'BamHI']);
const X = clean(40, 24, ['EcoRI', 'BamHI']), payload = clean(150, 25, ['EcoRI', 'BamHI']), Y = clean(40, 26, ['EcoRI', 'BamHI']);
const vec = () => doc('vec', L + 'GAATTC' + stuffer + 'GGATCC' + R, true), ins = () => doc('ins', X + 'GAATTC' + payload + 'GGATCC' + Y, false);

test('a fingerprint depends on the letters and the shape, not on the name or the case', () => {
  const a = doc('one', 'ACGTACGT', false), b = doc('two', 'acgtacgt', false), c = doc('one', 'ACGTACGT', true), d = doc('one', 'ACGTACGA', false);
  assert.strictEqual(P.fingerprint(a), P.fingerprint(b));
  assert.notStrictEqual(P.fingerprint(a), P.fingerprint(c));
  assert.notStrictEqual(P.fingerprint(a), P.fingerprint(d));
  assert.match(P.fingerprint(a), /^[0-9a-f]{64}$/);
});

test('a PCR run records inputs, settings, tool version and outputs, holds no sequence of the person, and replays to the same result', () => {
  const t = randomSeq(600, 1), d = doc('tmpl', t, false);
  const settings = { primers: [{ name: 'F', seq: t.slice(100, 122) }, { name: 'R', seq: rc(t.slice(400, 420)) }], minExact: 12, maxProduct: 20000, conditions: null };
  const run = P.makeRun({ method: 'pcr', inputs: [{ role: 'template', doc: d }], settings }, ENV);
  assert.strictEqual(run.tool, 'pcr');
  assert.strictEqual(run.params.app.version, '0.3.0');
  assert.strictEqual(run.params.deterministic, true);
  assert.strictEqual(run.params.inputs[0].sha256, P.fingerprint(d));
  assert.strictEqual(run.result.count, 1);
  assert.ok(!JSON.stringify(run).includes(t.slice(200, 260)), 'the template letters are not in the record');
  const back = P.replay(JSON.parse(JSON.stringify(run)), [d], ENV);
  assert.strictEqual(back.status, 'same');
  assert.match(P.describe(run), /^PCR of tmpl · 1 result · CloneBio 0.3.0$/);
  // the record is one the sidecar accepts
  const rec = record(Object.assign({ inputs: [{ id: '11111111-2222-4333-8444-555555555555' }], params: run.params, result: run.result }, { tool: run.tool }));
  assert.deepStrictEqual(SC.validate(rec), []);
});

test('every method is recorded and replays to the same outputs, and records survive being written as text and read back', () => {
  const v = vec(), i = ins();
  const runs = [
    { method: 'restriction', inputs: [{ role: 'vector', doc: v }, { role: 'insert', doc: i }], settings: { vector: { input: 0, enzymes: ['EcoRI', 'BamHI'], pick: null }, inserts: [{ input: 1, enzymes: ['EcoRI', 'BamHI'], pick: null }] } },
    { method: 'digest', inputs: [{ role: 'sequence', doc: v }], settings: { enzymes: ['EcoRI', 'BamHI'], partial: false } },
    { method: 'ends', inputs: [{ role: 'vector', doc: v }, { role: 'insert', doc: doc('blunt', payload, false) }], settings: { vector: { input: 0, from: 10, to: 10 }, insert: { input: 1 }, mode: 'blunt' } },
    { method: 'overlap-primers', inputs: [{ role: 'a', doc: doc('a', clean(300, 5, ['EcoRI']), false) }, { role: 'b', doc: doc('b', clean(300, 6, ['EcoRI']), false) }], settings: { overlap: 30, conditions: null, pieces: [{ input: 0, from: 0, to: 300, flip: false, mode: 'pcr', name: 'a' }, { input: 1, from: 0, to: 300, flip: false, mode: 'pcr', name: 'b' }] } }
  ];
  // overlap assembly: two pieces that share 24 bases at both ends of the ring
  const ov1 = clean(200, 31, ['EcoRI']), ov2 = clean(200, 32, ['EcoRI']), sh1 = clean(24, 33, ['EcoRI']), sh2 = clean(24, 34, ['EcoRI']);
  const pa = doc('pa', sh1 + ov1 + sh2, false), pb = doc('pb', sh2 + ov2 + sh1, false);
  runs.push({ method: 'overlap-assemble', inputs: [{ role: 'a', doc: pa }, { role: 'b', doc: pb }], settings: { minOverlap: 20, pieces: [{ input: 0, from: 0, to: pa.seq.length, flip: false, name: 'pa' }, { input: 1, from: 0, to: pb.seq.length, flip: false, name: 'pb' }] } });
  for (const spec of runs) {
    const run = P.makeRun(spec, ENV);
    assert.ok(run.result.outputs.length >= 1, spec.method);
    assert.strictEqual(run.tool, P.toolFor(spec.method));
    const text = SC.canonical(run);
    const back = P.replay(SC.parseStrict(text), spec.inputs.map(x => x.doc), ENV);
    assert.strictEqual(back.status, 'same', spec.method + ': ' + back.message);
  }
  assert.strictEqual(P.makeRun(runs[0], ENV).result.count, 1);
  assert.strictEqual(P.makeRun(runs[4], ENV).result.count, 1, 'the overlap assembly made a ring');
});

test('replay says which input is missing, when an input was edited, and notices a different result and a different version', () => {
  const v = vec(), i = ins();
  const run = P.makeRun({ method: 'restriction', inputs: [{ role: 'vector', doc: v }, { role: 'insert', doc: i }], settings: { vector: { input: 0, enzymes: ['EcoRI', 'BamHI'] }, inserts: [{ input: 1, enzymes: ['EcoRI', 'BamHI'] }] } }, ENV);
  const gone = P.replay(run, [v], ENV);
  assert.strictEqual(gone.status, 'missing-input');
  assert.deepStrictEqual(gone.missing, ['ins']);
  assert.match(gone.message, /ins/);
  const edited = P.replay(run, [v, doc('ins', i.seq.slice(1), false)], ENV);
  assert.strictEqual(edited.status, 'missing-input', 'an edited input is not the same input');
  // a changed setting changes the outcome
  const tampered = JSON.parse(JSON.stringify(run));
  tampered.params.settings.inserts[0].enzymes = ['EcoRI'];
  const diff = P.replay(tampered, [v, i], { version: '0.4.0' });
  assert.strictEqual(diff.status, 'different');
  assert.strictEqual(diff.toolChanged, true);
  assert.match(diff.message, /version 0\.3\.0 and this is 0\.4\.0/);
  // a changed output hash is noticed too
  const forged = JSON.parse(JSON.stringify(run));
  forged.result.outputs[0].sha256 = '0'.repeat(64);
  assert.strictEqual(P.replay(forged, [v, i], ENV).status, 'different');
  // a record that is not one of ours cannot be replayed
  assert.strictEqual(P.replay({ tool: 'gel', params: { lanes: 3 }, result: {} }, [], ENV).status, 'not-replayable');
  assert.strictEqual(P.replay(null, [], ENV).status, 'not-replayable');
  assert.throws(() => P.makeRun({ method: 'nope', inputs: [], settings: {} }, ENV), /Unknown method/);
});

test('running the same thing twice gives the same record apart from nothing: no clock and no random numbers are used', () => {
  const t = randomSeq(600, 8), d = doc('tmpl', t, false);
  const spec = { method: 'pcr', inputs: [{ role: 'template', doc: d }], settings: { primers: [{ name: 'F', seq: t.slice(50, 72) }, { name: 'R', seq: rc(t.slice(300, 322)) }], minExact: 12, maxProduct: 20000, conditions: null } };
  assert.strictEqual(SC.canonical(P.makeRun(spec, ENV)), SC.canonical(P.makeRun(spec, ENV)));
});

test('the sidecar knows the assembly tool', () => {
  assert.ok(SC.TOOLS.includes('assembly'));
  for (const m of P.METHODS) assert.ok(SC.TOOLS.includes(P.toolFor(m)), m);
});
