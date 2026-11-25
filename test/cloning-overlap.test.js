// Wave 1 spec 04, C9: overlap design optimiser and generic kit presets.
const test = require('node:test');
const assert = require('node:assert');
const O = require('../app/js/core/overlapdesign.js');
const dna = require('../app/js/core/dna.js');
const thermo = require('../app/js/core/thermo.js');
const rc = dna.reverseComplement;

function rnd(n, seed) { let a = seed, s = ''; for (let i = 0; i < n; i++) { a = (a * 1103515245 + 12345) & 0x7fffffff; s += 'ACGT'[Math.floor((a / 0x7fffffff) * 4)]; } return s; }
const A = rnd(400, 11), B = rnd(500, 22), C = rnd(300, 33);

test('PRESETS: every preset is generic, has a citation, a sane range and its unchecked state recorded (not dropped silently)', () => {
  assert.deepStrictEqual(Object.keys(O.PRESETS).sort(), ['cpec', 'gibson', 'hifi', 'infusion', 'slic', 'user']);
  for (const p of Object.values(O.PRESETS)) {
    assert.strictEqual(p.status, 'generic', p.id);
    assert.ok(p.citation && /\d{4}/.test(p.citation), p.id + ' needs a citation with a year');
    assert.ok(p.minOverlap >= 8 && p.maxOverlap > p.minOverlap && p.maxOverlap <= 80, p.id);
    assert.ok(p.targetTm > 20 && p.targetTm < 80, p.id);
    assert.strictEqual(p.rangeChecked, ['gibson', 'hifi'].includes(p.id), p.id + ': a range is marked checked only for the two read in the maker\'s pages (NEB, 2026-11-21)');
    assert.ok(typeof p.evidence === 'string' && p.evidence.length > 20, p.id + ': says what was or was not read');
    if (p.rangeChecked) assert.ok(/\d{4}/.test(p.evidence) && /read/.test(p.evidence), p.id + ': a checked range names what was read');
    assert.match(p.note, /not a manufacturer protocol/);
    assert.ok(!/guarantee|certified|recommended by|official/i.test(p.about + p.note), p.id + ' makes a claim it cannot support');
  }
});

test('a junction between two amplified pieces: the overlap is last a bases of the left plus first b of the right, inside the preset range', () => {
  const r = O.optimiseJunction(A, B, 'gibson');
  assert.ok(!r.error);
  assert.strictEqual(r.overlap, A.slice(A.length - r.a) + B.slice(0, r.b));
  assert.strictEqual(r.length, r.a + r.b);
  assert.ok(r.length >= 15 && r.length <= 25);
  assert.strictEqual(r.tm, thermo.tmOverlap(r.overlap).tm);
  assert.ok(r.alternatives.length === 3);
});

test('the optimiser picks the lowest penalty: no alternative is better, and Tm moves toward the target', () => {
  const r = O.optimiseJunction(A, B, 'gibson');
  for (const alt of r.alternatives) assert.ok(alt.pen >= r.pen - 1e-9);
  const worst = O.scoreOverlap('A'.repeat(20), O.PRESETS.gibson);
  assert.ok(worst.pen > r.pen, 'a poly-A overlap scores worse');
  assert.ok(worst.notes.some(n => /run of/.test(n)) && worst.notes.some(n => /GC/.test(n)));
});

test('shorter presets give shorter overlaps and a lower Tm than longer ones', () => {
  const user = O.optimiseJunction(A, B, 'user'), cpec = O.optimiseJunction(A, B, 'cpec');
  assert.ok(user.length <= 14 && cpec.length >= 20);
  assert.ok(user.tm < cpec.tm);
});

test('a fixed side cannot take a tail: the amplified side carries the whole overlap', () => {
  const rightAmp = O.optimiseJunction(A, B, 'hifi', { leftMode: 'fixed' });
  assert.strictEqual(rightAmp.b, 0); assert.strictEqual(rightAmp.overlap, A.slice(A.length - rightAmp.a));
  const leftAmp = O.optimiseJunction(A, B, 'hifi', { rightMode: 'fixed' });
  assert.strictEqual(leftAmp.a, 0); assert.strictEqual(leftAmp.overlap, B.slice(0, leftAmp.b));
  assert.match(O.optimiseJunction(A, B, 'hifi', { leftMode: 'fixed', rightMode: 'fixed' }).error, /Neither piece is amplified/);
});

test('an overlap that also occurs inside a piece is penalised', () => {
  const r = O.optimiseJunction(A, B, 'gibson');
  const clash = O.scoreOverlap(r.overlap, O.PRESETS.gibson, { others: [rnd(50, 5) + r.overlap + rnd(50, 6)] });
  assert.ok(clash.pen >= r.pen + 19);
  assert.ok(clash.notes.some(n => /also occurs inside a piece/.test(n)));
});

test('planAssembly: three pieces in a ring; each tail equals the overlap on the right strand and the products overlap by exactly the overlap', () => {
  const pieces = [{ name: 'A', seq: A, mode: 'pcr' }, { name: 'B', seq: B, mode: 'pcr' }, { name: 'C', seq: C, mode: 'pcr' }];
  const plan = O.planAssembly(pieces, 'gibson');
  assert.strictEqual(plan.junctions.length, 3);
  const S = [A, B, C];
  plan.junctions.forEach(j => {
    const [i, k] = j.between, Oseq = j.overlap;
    assert.strictEqual(Oseq, S[i].slice(S[i].length - j.a) + S[k].slice(0, j.b));
    const left = plan.pieces[i], right = plan.pieces[k];
    // left product = S_i + first b of S_k, from the reverse tail; right product = last a of S_i + S_k, from the forward tail
    const leftProduct = S[i] + rc(left.rev.tail);
    const rightProduct = right.fwd.tail + S[k];
    assert.ok(leftProduct.endsWith(Oseq), 'left product ends with the overlap');
    assert.ok(rightProduct.startsWith(Oseq), 'right product starts with the overlap');
    assert.strictEqual(right.fwd.tail, S[i].slice(S[i].length - j.a));
    assert.strictEqual(left.rev.tail, rc(S[k].slice(0, j.b)));
  });
  for (const p of plan.pieces) {
    assert.ok(S.some(s => s.startsWith(p.fwd.binding)), 'forward binding part is the start of the piece');
    assert.ok(S.some(s => s.endsWith(rc(p.rev.binding))), 'reverse binding part is the end of the piece, reversed');
    assert.strictEqual(p.fwd.seq, p.fwd.tail + p.fwd.binding);
    assert.strictEqual(p.productLength, p.fwd.tail.length + p.length + p.rev.tail.length);
  }
  assert.match(plan.notes[0], /not a manufacturer protocol/);
});

test('planAssembly: a fixed piece (a cut vector) gets no primers and its neighbours carry the overlap in full', () => {
  const plan = O.planAssembly([{ name: 'vec', seq: A, mode: 'fixed' }, { name: 'ins', seq: B, mode: 'pcr' }], 'infusion');
  assert.strictEqual(plan.pieces[0].fwd, undefined);
  const j0 = plan.junctions.find(j => j.between[0] === 0), j1 = plan.junctions.find(j => j.between[0] === 1);
  assert.strictEqual(j0.b, 0);   // vector is the left side: the insert's forward primer takes the vector's end
  assert.strictEqual(j1.a, 0);   // insert is the left side of the closing joint, vector is fixed on the right: insert's reverse primer takes the vector's start
  assert.strictEqual(plan.pieces[1].fwd.tail, A.slice(A.length - j0.a));
  assert.strictEqual(plan.pieces[1].rev.tail, rc(A.slice(0, j1.b)));
});

test('planAssembly with linear: true makes one fewer joint; fewer than two pieces is a note, not a crash; an unknown preset throws', () => {
  assert.strictEqual(O.planAssembly([{ seq: A }, { seq: B }, { seq: C }], 'slic', { linear: true }).junctions.length, 2);
  assert.ok(O.planAssembly([{ seq: A }], 'slic').notes.some(n => /at least two/.test(n)));
  assert.throws(() => O.planAssembly([{ seq: A }, { seq: B }], 'nope'), /Unknown preset/);
});

test('the USER preset says where the uracil goes', () => {
  assert.ok(O.planAssembly([{ seq: A }, { seq: B }], 'user').notes.some(n => /uracil/.test(n)));
});

test('the plan is repeatable', () => {
  const p = [{ name: 'A', seq: A }, { name: 'B', seq: B }];
  assert.deepStrictEqual(O.planAssembly(p, 'cpec'), O.planAssembly(p, 'cpec'));
});
