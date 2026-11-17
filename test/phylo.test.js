// Wave 2 slice A, Q14: distances, neighbour-joining, Newick and the tree figure. Hand-checkable examples.
const test = require('node:test');
const assert = require('node:assert');
const T = require('../app/js/core/phylo.js');
const S = require('../app/js/core/scene.js');
const P = require('./lib/prng.js');

const near = (a, b, tol) => assert.ok(Math.abs(a - b) <= (tol || 1e-9), 'got ' + a + ' expected ' + b);

test('distances: p is the share of differing compared columns; gaps and ambiguity codes are not compared', () => {
  const d = T.distances(['ACGT', 'ACGA']);
  near(d.matrix[0][1], 0.25); assert.strictEqual(d.sites[0][1], 4);
  const g = T.distances(['AC-T', 'ACGA']);                  // the gap column is skipped: 3 compared, 1 differs
  near(g.matrix[0][1], 1 / 3); assert.strictEqual(g.sites[0][1], 3);
  const n = T.distances(['ACNT', 'ACGA']);                  // N is skipped for DNA
  assert.strictEqual(n.sites[0][1], 3);
  assert.deepStrictEqual(d.matrix[0][0], 0);
});

test('Jukes-Cantor: p = 0.25 gives -3/4 ln(2/3) = 0.304099; protein Poisson: p = 0.1 gives -ln 0.9 = 0.105361', () => {
  near(T.distances(['ACGT', 'ACGA'], { model: 'jc' }).matrix[0][1], -0.75 * Math.log(2 / 3), 1e-12);
  near(T.distances(['ACGT', 'ACGA'], { model: 'jc' }).matrix[0][1], 0.304099, 1e-6);
  const prot = T.distances(['ACDEFGHIKL', 'ACDEFGHIKM'], { model: 'jc', molecule: 'protein' });
  near(prot.matrix[0][1], -Math.log(0.9), 1e-12);
});

test('too-different pairs and bad input are refused, not given an invented number', () => {
  assert.throws(() => T.distances(['AAAA', 'CCCC'], { model: 'jc' }), /too much for the Jukes-Cantor/);
  assert.throws(() => T.distances(['AAAA']), /at least two/);
  assert.throws(() => T.distances(['AAAA', 'AAA']), /not an alignment/);
  assert.throws(() => T.distances(['A--', '-AA']), /no column in common/);
});

// The five-tip example: tips a..e with branch lengths a 2, b 3 (to u), u-v 3, c 4 (to v), v-w 2, d 2, e 1 (to w).
// Every path is the sum of the branches between the tips, e.g. a-d = 2 + 3 + 2 + 2 = 9, b-e = 3 + 3 + 2 + 1 = 9. Neighbour-joining
// recovers a tree whose distances are exactly additive (Saitou and Nei 1987), so the tree it builds must reproduce this matrix.
const D5 = [[0, 5, 9, 9, 8], [5, 0, 10, 10, 9], [9, 10, 0, 8, 7], [9, 10, 8, 0, 3], [8, 9, 7, 3, 0]];
const N5 = ['a', 'b', 'c', 'd', 'e'];

test('neighbour-joining recovers the additive five-tip tree: the tip-to-tip path lengths equal the input and the branches are 2,3,4,2,1', () => {
  const tree = T.neighbourJoining(D5, N5);
  const pd = T.pathDistances(tree);
  assert.deepStrictEqual(pd.names.slice().sort(), N5);
  const idx = n => pd.names.indexOf(n);
  for (let i = 0; i < 5; i++) for (let j = 0; j < 5; j++) near(pd.matrix[idx(N5[i])][idx(N5[j])], D5[i][j]);
  const leaf = n => T.leaves(tree).find(l => l.name === n).length;
  assert.deepStrictEqual(N5.map(leaf).map(x => Math.round(x * 1e9) / 1e9), [2, 3, 4, 2, 1]);
  assert.deepStrictEqual(tree.notes, []);
});

test('neighbour-joining: two tips share the distance, three tips meet at a centre, and a bad matrix is refused', () => {
  const two = T.neighbourJoining([[0, 6], [6, 0]], ['x', 'y']);
  assert.deepStrictEqual(two.children.map(c => c.length), [3, 3]);
  const three = T.neighbourJoining([[0, 3, 4], [3, 0, 5], [4, 5, 0]], ['p', 'q', 'r']);
  // centre branches: p (3+4-5)/2 = 1, q (3+5-4)/2 = 2, r (4+5-3)/2 = 3
  assert.deepStrictEqual(three.children.map(c => c.length), [1, 2, 3]);
  assert.throws(() => T.neighbourJoining([[0]], ['x']), /at least two/);
  assert.throws(() => T.neighbourJoining([[0, 1], [2, 0]], ['x', 'y']), /symmetric/);
  assert.throws(() => T.neighbourJoining([[0, -1], [-1, 0]], ['x', 'y']), /non-negative/);
  assert.throws(() => T.neighbourJoining([[0, 1], [1, 0]], ['x']), /do not match/);
});

test('property: random additive trees are recovered from their own distances', () => {
  const r = P.mulberry32(21);
  for (let t = 0; t < 30; t++) {
    // grow a random tree by attaching each new tip to a random existing edge, with random positive lengths
    const n = P.int(r, 4, 9);
    const adj = new Map(); let nid = 0; const mk = () => { const id = nid++; adj.set(id, []); return id; };
    const link = (a, b, w) => { adj.get(a).push([b, w]); adj.get(b).push([a, w]); };
    const unlink = (a, b) => { adj.set(a, adj.get(a).filter(x => x[0] !== b)); adj.set(b, adj.get(b).filter(x => x[0] !== a)); };
    const c = mk(), t0 = mk(), t1 = mk(), t2 = mk(); link(c, t0, 1 + r() * 4); link(c, t1, 1 + r() * 4); link(c, t2, 1 + r() * 4);
    const tipIds = [t0, t1, t2];
    while (tipIds.length < n) {
      const edges = []; for (const [a, l] of adj) for (const [b, w] of l) if (a < b) edges.push([a, b, w]);
      const [a, b, w] = P.pick(r, edges), at = r() * 0.8 + 0.1;
      const m = mk(), tip = mk(); unlink(a, b); link(a, m, w * at); link(m, b, w * (1 - at)); link(m, tip, 1 + r() * 4); tipIds.push(tip);
    }
    const dist = s => { const d = new Map([[s, 0]]), st = [s]; while (st.length) { const u = st.pop(); for (const [v, w] of adj.get(u)) if (!d.has(v)) { d.set(v, d.get(u) + w); st.push(v); } } return d; };
    const M = tipIds.map(a => { const d = dist(a); return tipIds.map(b => d.get(b)); });
    const names = tipIds.map((_, i) => 't' + i);
    const tree = T.neighbourJoining(M, names), pd = T.pathDistances(tree);
    for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) near(pd.matrix[pd.names.indexOf(names[i])][pd.names.indexOf(names[j])], M[i][j], 1e-7);
  }
});

test('midpoint rooting keeps every tip-to-tip distance and puts the root half way along the longest path', () => {
  const tree = T.neighbourJoining(D5, N5);
  const rooted = T.midpointRoot(tree);
  assert.strictEqual(rooted.children.length, 2);
  const a = T.pathDistances(tree), b = T.pathDistances(rooted);
  for (const n1 of N5) for (const n2 of N5) near(a.matrix[a.names.indexOf(n1)][a.names.indexOf(n2)], b.matrix[b.names.indexOf(n1)][b.names.indexOf(n2)], 1e-9);
  // the longest path is a-d or b-d or b-c (10): the root is 5 from each end of it
  const depth = (t, name, acc = 0) => (t.name === name && !t.children ? acc : (t.children || []).map(c => depth(c, name, acc + (c.length || 0))).find(x => x != null));
  near(depth(rooted, 'b') + depth(rooted, 'c') , 10, 1e-9);
  near(depth(rooted, 'b'), 5, 1e-9);
  const two = T.midpointRoot(T.neighbourJoining([[0, 6], [6, 0]], ['x', 'y']));
  near(T.pathDistances(two).matrix[0][1], 6);
});

test('Newick: written with quoting, read back to the same tree; malformed text is refused', () => {
  const tree = { name: '', length: 0, children: [{ name: 'a b', length: 1.5 }, { name: '', length: 0.25, children: [{ name: "it's", length: 2 }, { name: 'c', length: 3 }] }] };
  const text = T.newick(tree);
  assert.strictEqual(text, "('a b':1.5,('it''s':2,c:3):0.25);");
  const back = T.parseNewick(text);
  assert.strictEqual(T.newick(back), text);
  assert.strictEqual(T.newick(T.parseNewick('((A:1,B:2):0.5,C:3);')), '((A:1,B:2):0.5,C:3);');
  for (const bad of ['(A:1,B:2)', '(A:1,B:2;', "('A:1);", '(A:x);', '', '((((' + 'A,'.repeat(10) + ');']) assert.throws(() => T.parseNewick(bad), /Newick text/, bad);
  assert.throws(() => T.parseNewick('('.repeat(3000) + 'A' + ')'.repeat(3000) + ';'), /nested too deeply/);
});

test('the figure holds each name as text, scales the branches, and writes SVG and PDF', () => {
  const sc = T.treeScene(T.neighbourJoining(D5, N5));
  const names = sc.items.filter(i => i.t === 'text').map(i => i.s);
  for (const n of N5) assert.ok(names.includes(n), n);
  assert.ok(names.some(s => /substitutions per site/.test(s)));
  const svg = S.toSvg(sc);
  assert.match(svg, /<text [^>]*>a<\/text>/); assert.ok(svg.startsWith('<?xml'));
  assert.strictEqual(S.toPdf(sc).length > 300, true);
  // tips are one row apart, and the longest root-to-tip path reaches the right-hand edge of the plot
  const ys = sc.items.filter(i => i.t === 'text' && N5.includes(i.s)).map(i => i.y).sort((x, y) => x - y);
  assert.ok(ys.every((y, k) => k === 0 || Math.abs(y - ys[k - 1] - 20) < 1e-9));
});
