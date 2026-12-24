'use strict';
// phylo: distances, neighbour-joining, Newick (write and read, with malformed text), tip distances, midpoint root and the drawing.
const path = require('node:path');
module.exports = function ({ A, run, mutate, PROT, write, makeRng, core }) {
  const P = require(path.join(core, 'phylo.js'));
  const { rnd, int, pick, randSeq } = makeRng(0x7ee5);
  const out = { distances: [], nj: [], newick: [], parse: [], paths: [], midpoint: [], scene: [] };
  const alnOf = (k, prot, len) => { const al = prot ? PROT : 'ACGT', base = randSeq(len, al); return A.multiple(Array.from({ length: k }, () => mutate(base, 0.2, al) || 'A'), { molecule: prot ? 'protein' : 'DNA' }).rows; };

  // distances
  const dist = (rows, opts) => out.distances.push(Object.assign({ rows, opts }, run(() => P.distances(rows, opts))));
  dist([], {}); dist(['ACGT'], {}); dist(['ACGT', 'ACG'], {}); dist(['', ''], {}); dist(['ACGT', 'ACGT'], {}); dist(['----', 'ACGT'], {}); dist(['NNNN', 'ACGT'], {});
  dist(['ACGT', 'TGCA'], { model: 'jc' }); dist(['ACGT', 'TGCA'], {}); dist(['ACGT', 'ACGA'], { model: 'jc' }); dist(['AAAA', 'AAAA'], { model: 'jc' });
  dist(['ACDE', 'ACDF'], { molecule: 'protein', model: 'jc' }); dist(['ACXB', 'ACZB'], { molecule: 'protein' }); dist(['acgt', 'ACGA'], {});
  dist(Array(501).fill('A'), {}); dist(['ACGU', 'ACGT'], {});
  for (let i = 0; i < 70; i++) {
    const prot = i % 3 === 2, k = int(2, 9), rows = alnOf(k, prot, int(5, 60));
    dist(rows, { model: pick(['p', 'jc']), molecule: prot ? 'protein' : 'DNA' });
    if (i % 6 === 0) dist(rows.map(r => r.replace(/[ACGT]/g, c => (rnd() < 0.5 ? c : 'N'))), { model: 'jc' });
  }

  // neighbour-joining
  const nj = (matrix, names) => out.nj.push(Object.assign({ matrix, names }, run(() => P.neighbourJoining(matrix, names))));
  nj([[0]], ['a']); nj([], []); nj([[0, 1], [1, 0]], ['a', 'b']); nj([[0, 1], [1, 0]], ['a']); nj([[0, 1], [2, 0]], ['a', 'b']); nj([[0, -1], [-1, 0]], ['a', 'b']);
  nj([[0, 1, 2], [1, 0, 3], [2, 3, 0]], ['a', 'b', 'c']); nj([[0, 1, 5], [1, 0, 1], [5, 1, 0]], ['a', 'b', 'c']); nj([[0, 1, 1], [1, 0, 9], [1, 9, 0]], ['a', 'b', 'c']);
  nj([[0, 1], [1, 0], [0]], ['a', 'b']); nj([[1, 1], [1, 0]], ['a', 'b']);
  for (let i = 0; i < 60; i++) {
    const n = int(2, 12), names = Array.from({ length: n }, (_, k) => 'T' + (k + 1) + (i % 7 === 0 ? ' x' : ''));
    let m;
    if (i % 3 === 0) { m = Array.from({ length: n }, () => new Array(n).fill(0)); for (let a = 0; a < n; a++) for (let b = a + 1; b < n; b++) m[a][b] = m[b][a] = Math.round(rnd() * 1000) / 1000; }
    else { try { m = P.distances(alnOf(n, i % 4 === 1, int(10, 50)), { model: i % 2 ? 'jc' : 'p', molecule: i % 4 === 1 ? 'protein' : 'DNA' }).matrix; } catch (e) { continue; } }
    nj(m, names);
  }
  // a tree with a negative branch: distances that do not fit a tree
  nj([[0, 1, 1, 8], [1, 0, 1, 8], [1, 1, 0, 1], [8, 8, 1, 0]], ['a', 'b', 'c', 'd']); nj([[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]], ['a', 'b', 'c', 'd']);

  // trees to work on: neighbour-joining results, parsed text, and hand-made shapes
  const trees = [];
  for (const c of out.nj) if (c.out && trees.length < 40) trees.push(c.out);
  const texts = ['A;', '(A,B);', '(A:1,B:2);', '((A:1,B:2):3,C:4);', '(A,(B,C));', "('a b':1,'it''s':2);", '(A_b:0.5,C:1e-3,(D,E)F:2);', '((A:0.1,B:0.2):0.05,(C:0.1,D:0.1):0.05);', ' (A,B) ; ', '(,);', '();', '((A));', '(A)B:1;',
    '(A:1.5e2,B:-1);', '(A:,B:2);', '(A:1,B:2)', '(A,B', "('A,B);", '(A:x,B);', '(A:1e999,B);', '(A:.,B);', '(A:+.5,B:1.);', ';', '', '(A,B);;', '(A,B)(C);', '(A[x],B);', '((((A))));', "('':1,B);", '(é:1,😀:2);', '(A:1,B:2):0;',
    '((A:1,B:1):1,(C:1,D:1):1,(E:1,F:1):1);', '((A:2,B:2):1,C:5);', '(A:0,B:0,C:0);'];
  for (const t of texts) out.parse.push(Object.assign({ text: t }, run(() => P.parseNewick(t))));
  out.parse.push(Object.assign({ text: '(' .repeat(2001) + 'A' + ')'.repeat(2001) + ';' }, run(() => P.parseNewick('('.repeat(2001) + 'A' + ')'.repeat(2001) + ';'))));
  out.parse.push(Object.assign({ text: '('.repeat(40) + 'A' + ')'.repeat(40) + ';' }, run(() => P.parseNewick('('.repeat(40) + 'A' + ')'.repeat(40) + ';'))));
  // the deepest tree that is allowed (2000 levels) is read, but its JSON is too deep to store: only the outcome is pinned
  out.deep = { text: '('.repeat(2000) + 'A' + ')'.repeat(2000) + ';', ok: !!run(() => P.parseNewick('('.repeat(2000) + 'A' + ')'.repeat(2000) + ';')).out };
  { const big = '(' + Array(100001).fill('a').join(',') + ');'; out.parse.push({ text: big, err: run(() => P.parseNewick(big)).err }); }
  for (const t of texts) { const r = run(() => P.parseNewick(t)); if (r.out) trees.push(r.out); }
  // fuzz: mutate valid text
  const base = ["((A:1,B:2):3,(C:4,D:5):6,E:7);", "(('x y':1,B:2)n:3,C:4);", '(A:1e-3,B:2.5,(C,D):0.1);'];
  for (let i = 0; i < 160; i++) {
    let t = pick(base).split('');
    for (let k = int(1, 3); k > 0; k--) { const at = int(0, t.length - 1), op = int(0, 2), ch = pick('(),:;\' _.e-x0 [A'.split('')); if (op === 0) t[at] = ch; else if (op === 1) t.splice(at, 0, ch); else t.splice(at, 1); }
    const s = t.join(''); out.parse.push(Object.assign({ text: s }, run(() => P.parseNewick(s))));
  }
  for (let i = 0; i < 20; i++) { const r = run(() => P.parseNewick(randSeq(int(0, 30), '(),:; AB1.\''))); }
  // hand-made trees (also with no length, a NaN-like missing length, empty children)
  trees.push({ name: 'x', length: 1 }, { name: '', length: 0, children: [] }, { name: '', children: [{ name: 'a' }, { name: 'b', length: 0.25 }] }, { name: 'r', length: 0, children: [{ name: 'only', length: 2, children: [{ name: 'a', length: 1 }, { name: 'b', length: 1 }] }] });
  trees.push({ name: '', length: 0, children: [{ name: 'a b', length: 0.1234567891 }, { name: "c'd", length: 1e-9 }, { name: 'e(f)', length: 123456.789 }] });

  // newick
  for (const t of trees) { out.newick.push({ tree: t, out: P.newick(t) }); }
  for (const d of [0, 1, 3, 10]) for (const t of trees.slice(0, 6)) out.newick.push(Object.assign({ tree: t, opts: { digits: d } }, run(() => P.newick(t, { digits: d }))));
  // round trip: what newick writes, parseNewick reads
  for (const t of trees.slice(0, 20)) { const s = P.newick(t); out.parse.push(Object.assign({ text: s }, run(() => P.parseNewick(s)))); }

  for (const t of trees) {
    out.paths.push(Object.assign({ tree: t }, run(() => P.pathDistances(t))));
    out.midpoint.push(Object.assign({ tree: t }, run(() => P.midpointRoot(t))));
  }
  // chains, stars and a tree with zero lengths (ties in the longest path)
  const chain = n => { let t = { name: 'T0', length: 1 }; for (let i = 1; i < n; i++) t = { name: '', length: 1, children: [t, { name: 'T' + i, length: 1 }] }; return { name: '', length: 0, children: t.children }; };
  for (const t of [chain(3), chain(6), { name: '', length: 0, children: [{ name: 'a', length: 0 }, { name: 'b', length: 0 }, { name: 'c', length: 0 }] }]) {
    out.paths.push(Object.assign({ tree: t }, run(() => P.pathDistances(t)))); out.midpoint.push(Object.assign({ tree: t }, run(() => P.midpointRoot(t))));
  }
  const sceneOpts = [undefined, { root: false }, { width: 300, rowHeight: 14, size: 10, margin: 8, title: 'T' }, { width: 1000 }];
  for (const t of trees.concat([chain(5)])) {
    for (const o of sceneOpts.slice(0, 1 + (trees.indexOf(t) % 4))) out.scene.push(Object.assign({ tree: t, opts: o }, run(() => P.treeScene(t, o))));
  }
  // lengths across many magnitudes, for the scale bar
  for (const s of [1e-4, 3e-3, 0.04, 0.5, 1, 7, 90, 1234, 5e5]) { const t = { name: '', length: 0, children: [{ name: 'a', length: s }, { name: 'b', length: s * 0.7 }, { name: 'c', length: s * 1.9 }] }; out.scene.push(Object.assign({ tree: t }, run(() => P.treeScene(t)))); }
  out.scene.push(Object.assign({ tree: { name: 'solo', length: 0 } }, run(() => P.treeScene({ name: 'solo', length: 0 }))));
  for (const k of Object.keys(out)) write('tests/fixtures/parity-align-phylo-' + k + '.json', out[k]);
};
