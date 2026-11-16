// Q1 contig assembly with quality-weighted consensus, Q4 plasmid verification report, Q5 gap and primer-walk planner (Wave 1 spec 05).
const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/contig.js');
const dna = require('../app/js/core/dna.js');

// a repeatable pseudo-random sequence (a linear congruential generator; no clock, no Math.random)
function randomDna(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[x >>> 30]; }
  return s;
}
const q = (n, v) => new Array(n).fill(v);
const read = (name, bases, v) => ({ name, bases, quality: q(bases.length, v == null ? 40 : v) });
const rc = dna.reverseComplement;
const flip = (s, i) => s.slice(0, i) + ({ A: 'C', C: 'G', G: 'T', T: 'A' }[s[i]]) + s.slice(i + 1);

test('Q1 the column rule: two agreeing Q20 calls give Q45; Q30 against Q10 gives the Q30 base at about Q20.2', () => {
  // two reads say A at Q20: e = 0.01. L(A) = 0.99^2 = 0.9801; L(C) = L(G) = L(T) = (0.01/3)^2 = 1.1111e-5; P(A) = 0.9801 / (0.9801 + 3.3333e-5) = 0.99996599
  const two = C.consensusCall([{ base: 'A', q: 20 }, { base: 'A', q: 20 }]);
  assert.strictEqual(two.base, 'A');
  assert.ok(Math.abs(two.q - 44.68) < 0.05, 'got ' + two.q);                  // -10 log10(3.4009e-5) = 44.68
  // A at Q30 (e 0.001) against G at Q10 (e 0.1): L(A) = 0.999 x 0.1/3 = 0.0333; L(G) = 0.001/3 x 0.9 = 0.0003; L(C) = L(T) = 0.001/3 x 0.1/3 = 1.11e-5
  const split = C.consensusCall([{ base: 'A', q: 30 }, { base: 'G', q: 10 }]);
  assert.strictEqual(split.base, 'A');
  assert.ok(Math.abs(split.q - 20.19) < 0.05, 'got ' + split.q);
  // an exact tie is broken in the order A C G T and has very low quality
  const tie = C.consensusCall([{ base: 'G', q: 30 }, { base: 'C', q: 30 }]);
  assert.strictEqual(tie.base, 'C');
  assert.ok(tie.q < 4);
  // the quality is capped at 60
  assert.strictEqual(C.consensusCall(Array.from({ length: 10 }, () => ({ base: 'T', q: 40 }))).q, 60);
});

test('Q1 two reads from opposite strands join into one contig that equals the source, with depth and strand evidence', () => {
  const g = randomDna(300, 7);
  const r = C.assemble([read('fwd', g.slice(0, 180)), read('rev', rc(g.slice(120, 300)))]);
  assert.strictEqual(r.contigs.length, 1);
  const c = r.contigs[0];
  assert.strictEqual(c.consensus, g);
  assert.deepStrictEqual(c.reads.map(x => x.strand).sort(), ['+', '-']);
  assert.strictEqual(c.depth[10], 1); assert.strictEqual(c.depth[150], 2); assert.strictEqual(c.depth[290], 1);
  assert.strictEqual(c.strands[150], 3, 'both strands over the overlap');
  assert.strictEqual(c.strands[10], 1);
  assert.deepStrictEqual(c.flags, []);
  assert.ok(c.quality[150] > c.quality[10], 'agreement raises the quality');
});

test('Q1 a high-quality disagreement is flagged high; a low-quality dissent is outvoted and not flagged', () => {
  const g = randomDna(300, 11);
  const bad = flip(g, 150);
  let r = C.assemble([read('a', g.slice(0, 200), 35), read('b', rc(bad.slice(100, 300)), 35)]);
  let c = r.contigs[0];
  assert.strictEqual(c.flags.length, 1);
  assert.strictEqual(c.flags[0].type, 'disagreement'); assert.strictEqual(c.flags[0].severity, 'high'); assert.strictEqual(c.flags[0].pos, 150);
  assert.deepStrictEqual(c.flags[0].calls.map(x => x.read).sort(), ['a', 'b']);
  const lowQ = new Array(200).fill(35); lowQ[50] = 10;                  // base 150 of the source is base 50 of read b
  r = C.assemble([read('a', g.slice(0, 200), 40), { name: 'b', bases: rc(bad.slice(100, 300)), quality: lowQ.slice().reverse() }]);
  c = r.contigs[0];
  assert.strictEqual(c.consensus[150], g[150], 'the confident read wins');
  assert.strictEqual(c.flags.filter(f => f.type === 'disagreement').length, 0);
});

test('Q1 a one-base insertion in a read becomes its own column and the confident calls decide', () => {
  const g = randomDna(240, 3);
  const withIns = g.slice(100, 240).slice(0, 60) + 'A' + g.slice(100, 240).slice(60);   // extra A after source base 160 in read b
  const r = C.assemble([read('a', g.slice(0, 160), 40), read('b', withIns, 20), read('c', g.slice(80, 240), 40)]);
  assert.strictEqual(r.contigs.length, 1);
  assert.strictEqual(r.contigs[0].consensus, g, 'two confident reads outvote the single weaker one');
});

test('Q1 reads that do not overlap stay in separate contigs and are listed', () => {
  const r = C.assemble([read('x', randomDna(120, 1)), read('y', randomDna(120, 2))]);
  assert.strictEqual(r.contigs.length, 2);
  assert.deepStrictEqual(r.unplaced.sort(), ['x', 'y']);
});

// ── Q4 ──
const P = randomDna(500, 21);
const slice = (from, to) => P.slice(from, to);

test('Q4 full coverage by two opposite reads with no differences is a MATCH, with depth and thresholds in the report', () => {
  const rep = C.verify(P, [read('A', slice(0, 260)), read('B', rc(slice(240, 500)))]);
  assert.strictEqual(rep.verdict, 'MATCH');
  assert.deepStrictEqual(rep.uncovered, []);
  assert.strictEqual(rep.depth[100], 1); assert.strictEqual(rep.depth[250], 2);
  assert.deepStrictEqual(rep.thresholds, { minQ: 20, minDepth: 1, bothStrands: false, minIdentity: 0.8, minAligned: 30 });
  assert.ok(/Verdict: MATCH/.test(C.reportText(rep)) && /Thresholds: base quality at least 20/.test(C.reportText(rep)));
});

test('Q4 uncovered regions are reported and make the verdict INCOMPLETE; they are 1-based in the text', () => {
  const rep = C.verify(P, [read('A', slice(0, 200)), read('B', rc(slice(250, 450)))], { circular: true });
  assert.strictEqual(rep.verdict, 'INCOMPLETE');
  assert.deepStrictEqual(rep.uncovered, [{ from: 200, to: 250 }, { from: 450, to: 500 }]);
  assert.ok(/Not covered: 201-250 \(50 bp\), 451-500 \(50 bp\)/.test(C.reportText(rep)), C.reportText(rep));
});

test('Q4 on a circular reference a gap over the origin is one range, and a read over the origin counts', () => {
  const over = P.slice(450) + P.slice(0, 50);                           // 450..500 then 0..50
  const rep = C.verify(P, [read('A', slice(60, 440)), read('W', over)]);
  assert.deepStrictEqual(rep.uncovered, [{ from: 50, to: 60 }, { from: 440, to: 450 }]);
  const rep2 = C.verify(P, [read('A', slice(60, 400))]);
  assert.deepStrictEqual(rep2.uncovered, [{ from: 400, to: 60 }], 'one range over the origin');
  const lin = C.verify(P, [read('A', slice(60, 400))], { circular: false });
  assert.deepStrictEqual(lin.uncovered, [{ from: 0, to: 60 }, { from: 400, to: 500 }]);
});

test('Q4 one confident difference is MISMATCH; the same difference seen only at low quality is not; a reference-agreeing confident read makes it REVIEW', () => {
  const bad = flip(P, 100);
  const B = read('B', rc(slice(240, 500)));
  let rep = C.verify(P, [read('A', bad.slice(0, 260)), B]);
  assert.strictEqual(rep.verdict, 'MISMATCH');
  const d = rep.differences.find(x => x.status === 'confirmed');
  assert.strictEqual(d.pos, 100); assert.strictEqual(d.ref, P[100]); assert.strictEqual(d.alt, bad[100]); assert.strictEqual(d.goodSupport, 1);
  assert.ok(new RegExp('Difference: ' + P[100] + '101' + bad[100] + ' \\[confirmed\\]').test(C.reportText(rep)));
  const lowQ = q(260, 40); lowQ[100] = 8;
  rep = C.verify(P, [{ name: 'A', bases: bad.slice(0, 260), quality: lowQ }, read('R', rc(slice(60, 300))), B]);
  assert.strictEqual(rep.verdict, 'MATCH');
  assert.strictEqual(rep.differences[0].status, 'unconfirmed');
  rep = C.verify(P, [read('A', bad.slice(0, 260)), read('A2', rc(slice(60, 300))), B]);
  assert.strictEqual(rep.verdict, 'REVIEW');
  assert.strictEqual(rep.differences.find(x => x.pos === 100).status, 'conflict');
});

test('Q4 a one-base deletion and a one-base insertion in a read are found', () => {
  const B = read('B', rc(slice(240, 500)));
  let rep = C.verify(P, [read('A', slice(0, 100) + slice(101, 260)), B]);
  assert.strictEqual(rep.verdict, 'MISMATCH');
  assert.ok(rep.differences.some(d => d.type === 'deletion' && d.status === 'confirmed'));
  rep = C.verify(P, [read('A', slice(0, 100) + 'T' + slice(100, 260)), B]);
  assert.strictEqual(rep.verdict, 'MISMATCH');
  assert.ok(rep.differences.some(d => d.type === 'insertion' && d.alt === 'T'));
});

test('Q4 only the regions to check decide the verdict; depth and strand requirements change coverage', () => {
  const A = read('A', slice(0, 260));
  let rep = C.verify(P, [A], { required: [{ from: 100, to: 200, label: 'insert' }] });
  assert.strictEqual(rep.verdict, 'MATCH');
  assert.strictEqual(rep.regions[0].fraction, 1);
  rep = C.verify(P, [A], { required: [{ from: 100, to: 200 }], minDepth: 2 });
  assert.strictEqual(rep.verdict, 'INCOMPLETE');
  rep = C.verify(P, [A, read('A2', slice(0, 260))], { required: [{ from: 100, to: 200 }], bothStrands: true });
  assert.strictEqual(rep.verdict, 'INCOMPLETE', 'two reads on the same strand do not satisfy both strands');
  rep = C.verify(P, [A, read('R', rc(slice(60, 260)))], { required: [{ from: 100, to: 200 }], bothStrands: true });
  assert.strictEqual(rep.verdict, 'MATCH');
});

test('Q4 a read that does not match the reference is listed as not used, and no usable read means INCOMPLETE', () => {
  const rep = C.verify(P, [read('junk', randomDna(200, 99))]);
  assert.strictEqual(rep.verdict, 'INCOMPLETE');
  assert.strictEqual(rep.unplaced.length, 1);
});

// ── Q5 ──
test('Q5 a 700 bp gap on a linear reference needs two steps either way; primers are exact reference text, unique, with the read starting before the gap', () => {
  const ref = randomDna(3000, 5);
  const report = { reference: { length: 3000, circular: false }, uncovered: [{ from: 800, to: 1500 }] };
  const plan = C.planGaps(ref, report);
  assert.strictEqual(plan.length, 1);
  assert.deepStrictEqual(plan[0].gap, { from: 800, to: 1500, length: 700 });
  const fwd = plan[0].options.find(o => o.direction === 'forward'), rev = plan[0].options.find(o => o.direction === 'reverse');
  for (const o of [fwd, rev]) { assert.ok(o.complete); assert.strictEqual(o.steps.length, 2); }
  for (const s of fwd.steps) assert.strictEqual(s.primer.seq, ref.slice(s.primer.from, s.primer.to));
  for (const s of rev.steps) assert.strictEqual(s.primer.seq, rc(ref.slice(s.primer.from, s.primer.to)));
  // forward: the first read is reliable from 3' end + 41, which must be at or before the gap start less the margin (780)
  assert.ok(fwd.steps[0].covers.from <= 800 && fwd.steps[0].covers.from >= 760, 'starts ' + fwd.steps[0].covers.from);
  assert.ok(fwd.steps[1].covers.from <= fwd.steps[0].covers.to, 'the second read starts inside the first');
  assert.ok(fwd.steps[1].covers.to + 0 >= 1500);
  assert.ok(plan[0].best.complete);
});

test('Q5 a short gap needs one primer; a gap at the very start of a linear sequence cannot be walked from the left', () => {
  const ref = randomDna(2000, 9);
  const plan = C.planGaps(ref, { reference: { length: 2000, circular: false }, uncovered: [{ from: 900, to: 1000 }] });
  assert.strictEqual(plan[0].best.steps.length, 1);
  const edge = C.planGaps(ref, { reference: { length: 2000, circular: false }, uncovered: [{ from: 0, to: 40 }] });
  const f = edge[0].options.find(o => o.direction === 'forward');
  assert.strictEqual(f.complete, false);
  assert.ok(edge[0].best.direction === 'reverse' && edge[0].best.complete);
});

test('Q5 on a circular reference a gap over the origin is planned with primers that wrap', () => {
  const ref = randomDna(2500, 13);
  const plan = C.planGaps(ref, { reference: { length: 2500, circular: true }, uncovered: [{ from: 2450, to: 100 }] });
  assert.strictEqual(plan[0].gap.length, 150);
  assert.ok(plan[0].best.complete);
  for (const s of plan[0].best.steps) { const t = s.primer.seq; assert.ok((ref + ref).includes(s.primer.strand === '+' ? t : rc(t))); }
});

test('Q5 a primer in a repeated stretch is marked, not hidden', () => {
  const unit = 'GATTACAGATTACAGATTACAGATTACA';
  const ref = randomDna(400, 17) + unit.repeat(6) + randomDna(400, 18);
  const plan = C.planGaps(ref, { reference: { length: ref.length, circular: false }, uncovered: [{ from: 560, to: 600 }] }, { window: 2 });
  const notes = plan[0].options.flatMap(o => o.steps.flatMap(s => s.primer.notes));
  assert.ok(notes.some(n => /binds \d+ places/.test(n)) || plan[0].options.some(o => o.steps.some(s => s.primer.penalty > 0)));
});
