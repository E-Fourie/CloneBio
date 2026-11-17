// @ts-check
// Distance trees from an alignment (Wave 2 slice A, Q14): distances, neighbour-joining, Newick text and a drawing.
//
//   const T = CloneBio.phylo;
//   T.distances(rows, { model: 'p' | 'jc', molecule: 'DNA' | 'protein' }) -> { matrix, sites, notes[] }
//   T.neighbourJoining(matrix, names) -> tree        tree = { name, length, children: [tree] } (leaves have name and no children)
//   T.newick(tree) / T.parseNewick(text)             Newick text, with quoting for names that need it
//   T.midpointRoot(tree)                             an unrooted tree drawn from the middle of its longest path
//   T.pathDistances(tree) -> { names, matrix }       tip-to-tip distances along the tree (used to check a tree against its input)
//   T.treeScene(tree, opts) -> scene                 a figure for core/scene.js (SVG or PDF), names as text
//
// Distances. p is the share of compared columns where the two rows differ; a column is compared when neither row has a gap there and, for
// DNA, both letters are A, C, G or T. jc corrects p for repeated changes at one site: DNA, Jukes and Cantor (1969), d = -3/4 ln(1 - 4p/3);
// protein, the Poisson correction (Zuckerkandl and Pauling 1965), d = -ln(1 - p). A pair that is too different for the correction
// (the logarithm's argument is not above 0) is an error, not an invented number.
// Neighbour-joining is the algorithm of Saitou and Nei (1987), Mol Biol Evol 4:406-425: with n tips and r_i the sum of the distances from i,
// join the pair minimising (n-2) d(i,j) - r_i - r_j; the new node is at (d(i,j) + (r_i - r_j)/(n-2)) / 2 from i, and its distance to every
// other tip k is (d(i,k) + d(j,k) - d(i,j)) / 2. A branch length that comes out below zero is set to zero and the tree's note says so.
// It builds a tree that is unrooted; it is drawn here rooted at the midpoint of its longest path, which is a drawing choice, not a finding.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('scene'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).phylo = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ scene) {
  const MAX_TIPS = 500;

  function distances(rows, opts) {
    const o = Object.assign({ model: 'p', molecule: 'DNA' }, opts || {});
    if (!Array.isArray(rows) || rows.length < 2) throw new Error('A tree needs at least two aligned sequences.');
    if (rows.length > MAX_TIPS) throw new Error('Trees are limited to ' + MAX_TIPS + ' sequences.');
    const len = rows[0].length;
    if (!len || rows.some((/** @type {string} */ r) => r.length !== len)) throw new Error('The sequences are not an alignment (the rows differ in length).');
    const R = rows.map((/** @type {string} */ r) => r.toUpperCase());
    const ok = o.molecule === 'protein' ? (/** @type {string} */ c) => c >= 'A' && c <= 'Z' && c !== 'X' && c !== 'B' && c !== 'Z' : (/** @type {string} */ c) => c === 'A' || c === 'C' || c === 'G' || c === 'T';
    const n = R.length, matrix = Array.from({ length: n }, () => new Array(n).fill(0)), sites = Array.from({ length: n }, () => new Array(n).fill(0));
    const notes = [];
    for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) {
      let cmp = 0, diff = 0;
      for (let c = 0; c < len; c++) { const x = R[i][c], y = R[j][c]; if (ok(x) && ok(y)) { cmp++; if (x !== y) diff++; } }
      if (!cmp) throw new Error('Sequences ' + (i + 1) + ' and ' + (j + 1) + ' have no column in common where both have a letter, so no distance can be worked out.');
      const p = diff / cmp;
      let d = p;
      if (o.model === 'jc') {
        const b = o.molecule === 'protein' ? 1 : 3 / 4, arg = 1 - p / b;
        if (!(arg > 0)) throw new Error('Sequences ' + (i + 1) + ' and ' + (j + 1) + ' differ at ' + (Math.round(p * 1000) / 10) + '% of the columns, too much for the Jukes-Cantor correction. Use the plain proportion (p) instead.');
        d = -b * Math.log(arg);
      }
      matrix[i][j] = matrix[j][i] = d; sites[i][j] = sites[j][i] = cmp;
    }
    return { matrix, sites, notes };
  }

  function neighbourJoining(matrix, names) {
    const n0 = matrix.length;
    if (n0 < 2) throw new Error('A tree needs at least two sequences.');
    if (n0 > MAX_TIPS) throw new Error('Trees are limited to ' + MAX_TIPS + ' sequences.');
    if (names.length !== n0 || matrix.some((/** @type {number[]} */ r) => r.length !== n0)) throw new Error('The distance matrix and the names do not match.');
    for (let i = 0; i < n0; i++) for (let j = 0; j < n0; j++) if (!Number.isFinite(matrix[i][j]) || matrix[i][j] < 0 || Math.abs(matrix[i][j] - matrix[j][i]) > 1e-9) throw new Error('The distance matrix must be symmetric with finite, non-negative distances.');
    let clamped = 0;
    const len = (/** @type {number} */ x) => { if (x < 0) { clamped++; return 0; } return x; };
    /** @type {any[]} */ let nodes = names.map((/** @type {string} */ name) => ({ name, length: 0, children: undefined }));
    let D = matrix.map((/** @type {number[]} */ r) => r.slice());
    if (n0 === 2) { nodes[0].length = D[0][1] / 2; nodes[1].length = D[0][1] / 2; return { name: '', length: 0, children: nodes, notes: [] }; }
    while (nodes.length > 3) {
      const n = nodes.length, r = D.map((/** @type {number[]} */ row) => row.reduce((s, x) => s + x, 0));
      let bi = 0, bj = 1, best = Infinity;
      for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) { const q = (n - 2) * D[i][j] - r[i] - r[j]; if (q < best - 1e-12) { best = q; bi = i; bj = j; } }
      const dij = D[bi][bj], li = len(dij / 2 + (r[bi] - r[bj]) / (2 * (n - 2))), lj = len(dij - (dij / 2 + (r[bi] - r[bj]) / (2 * (n - 2))));
      nodes[bi].length = li; nodes[bj].length = lj;
      const u = { name: '', length: 0, children: [nodes[bi], nodes[bj]] };
      const keep = nodes.map((_, k) => k).filter(k => k !== bi && k !== bj);
      const nd = keep.map(k => (D[bi][k] + D[bj][k] - dij) / 2);
      const newD = keep.map(a => keep.map(b => D[a][b]));
      for (let k = 0; k < keep.length; k++) { newD[k].push(nd[k]); }
      newD.push(nd.concat([0]));
      nodes = keep.map(k => nodes[k]).concat([u]);
      D = newD;
    }
    // three left: each is joined to the centre
    const d01 = D[0][1], d02 = D[0][2], d12 = D[1][2];
    nodes[0].length = len((d01 + d02 - d12) / 2); nodes[1].length = len((d01 + d12 - d02) / 2); nodes[2].length = len((d02 + d12 - d01) / 2);
    return { name: '', length: 0, children: nodes, notes: clamped ? [clamped + ' branch length' + (clamped === 1 ? '' : 's') + ' came out below zero and ' + (clamped === 1 ? 'was' : 'were') + ' set to zero.'] : [] };
  }

  const isLeaf = (/** @type {any} */ t) => !t.children || !t.children.length;
  function leaves(/** @type {any} */ t, out = []) { if (isLeaf(t)) out.push(t); else for (const c of t.children) leaves(c, out); return out; }

  // Newick (Felsenstein 1986 / the PHYLIP convention): names with spaces or ( ) , : ; [ ] ' are written in single quotes with '' for a quote.
  const needsQuote = (/** @type {string} */ s) => /[\s(),:;\[\]']/.test(s);
  const quote = (/** @type {string} */ s) => (needsQuote(s) ? "'" + s.replace(/'/g, "''") + "'" : s);
  function newick(/** @type {any} */ tree, /** @type {any} */ opts) {
    const dp = opts && opts.digits != null ? opts.digits : 6;
    const num = (/** @type {number} */ x) => String(Number(x.toFixed(dp)));
    const w = (/** @type {any} */ t, /** @type {boolean} */ top) => (isLeaf(t) ? '' : '(' + t.children.map((/** @type {any} */ c) => w(c, false)).join(',') + ')') + (t.name ? quote(t.name) : '') + (top ? '' : ':' + num(t.length || 0));
    return w(tree, true) + ';';
  }

  function parseNewick(/** @type {string} */ text) {
    const s = String(text).trim();
    if (s.length > 1000000) throw new Error('The Newick text is too long.');
    let i = 0, depth = 0, count = 0;
    const err = (/** @type {string} */ m) => { throw new Error('Newick text: ' + m + ' (at character ' + (i + 1) + ').'); };
    function name() {
      if (s[i] === "'") { i++; let o = ''; for (;;) { if (i >= s.length) err('a quoted name is not closed'); if (s[i] === "'") { if (s[i + 1] === "'") { o += "'"; i += 2; continue; } i++; break; } o += s[i++]; } return o; }
      const a = i; while (i < s.length && !/[(),:;\[\]]/.test(s[i])) i++; return s.slice(a, i).trim().replace(/_/g, ' ');
    }
    function node() {
      if (++count > 100000) err('too many nodes');
      const t = { name: '', length: 0, children: /** @type {any[]|undefined} */ (undefined) };
      if (s[i] === '(') {
        if (++depth > 2000) err('nested too deeply');
        i++; t.children = [];
        for (;;) { t.children.push(node()); if (s[i] === ',') { i++; continue; } if (s[i] === ')') { i++; break; } err('expected , or )'); }
        depth--;
      }
      t.name = name();
      if (s[i] === ':') { i++; const a = i; while (i < s.length && /[0-9eE+.\-]/.test(s[i])) i++; const v = Number(s.slice(a, i)); if (!Number.isFinite(v)) err('a branch length is not a number'); t.length = v; }
      return t;
    }
    const t = node();
    if (s[i] !== ';') err('the text must end with ;');
    return t;
  }

  // Tip-to-tip distances along the tree.
  function pathDistances(/** @type {any} */ tree) {
    const tips = leaves(tree);
    const names = tips.map((/** @type {any} */ t) => t.name);
    /** @type {Map<any, any[]>} */ const up = new Map();
    (function walk(/** @type {any} */ t, /** @type {any[]} */ chain) { const c = chain.concat([t]); up.set(t, c); if (!isLeaf(t)) for (const k of t.children) walk(k, c); })(tree, []);
    const matrix = tips.map(() => tips.map(() => 0));
    for (let a = 0; a < tips.length; a++) for (let b = a + 1; b < tips.length; b++) {
      const pa = up.get(tips[a]) || [], pb = up.get(tips[b]) || [];
      let k = 0; while (k < pa.length && k < pb.length && pa[k] === pb[k]) k++;
      let d = 0; for (let x = k; x < pa.length; x++) d += pa[x].length || 0; for (let x = k; x < pb.length; x++) d += pb[x].length || 0;
      matrix[a][b] = matrix[b][a] = d;
    }
    return { names, matrix };
  }

  // Re-roots an unrooted tree (a root with three or more children, or two) at the middle of the longest tip-to-tip path.
  function midpointRoot(/** @type {any} */ tree) {
    // flatten into an undirected graph
    /** @type {any[]} */ const nodes = [];
    /** @type {{a:number,b:number,w:number}[]} */ const edges = [];
    (function walk(/** @type {any} */ t, /** @type {number} */ parent) { const id = nodes.length; nodes.push(t); if (parent >= 0) edges.push({ a: parent, b: id, w: t.length || 0 }); if (!isLeaf(t)) for (const c of t.children) walk(c, id); })(tree, -1);
    const adj = nodes.map(() => /** @type {{to:number,w:number}[]} */ ([]));
    for (const e of edges) { adj[e.a].push({ to: e.b, w: e.w }); adj[e.b].push({ to: e.a, w: e.w }); }
    const far = (/** @type {number} */ s) => { const d = new Array(nodes.length).fill(-1), prev = new Array(nodes.length).fill(-1); d[s] = 0; const st = [s]; while (st.length) { const u = /** @type {number} */ (st.pop()); for (const { to, w } of adj[u]) if (d[to] < 0) { d[to] = d[u] + w; prev[to] = u; st.push(to); } } let m = s; for (let k = 0; k < d.length; k++) if (d[k] > d[m]) m = k; return { m, d, prev }; };
    const tips = nodes.map((t, k) => (isLeaf(t) ? k : -1)).filter(k => k >= 0);
    if (tips.length < 2) return tree;
    const a = far(tips[0]).m, f = far(a), b = f.m, total = f.d[b];
    // path from b back to a
    const path = [b]; while (path[path.length - 1] !== a) path.push(f.prev[path[path.length - 1]]);
    path.reverse();                                   // a ... b
    let acc = 0, at = 0, off = 0;
    for (let k = 0; k + 1 < path.length; k++) { const w = adj[path[k]].find(x => x.to === path[k + 1])?.w || 0; if (acc + w >= total / 2 - 1e-12) { at = k; off = total / 2 - acc; break; } acc += w; }
    const u = path[at], v = path[at + 1] === undefined ? path[at] : path[at + 1];
    const wuv = adj[u].find(x => x.to === v)?.w || 0;
    // build a rooted copy from a new root placed `off` along u-v
    const build = (/** @type {number} */ id, /** @type {number} */ from, /** @type {number} */ len) => {
      const kids = adj[id].filter(x => x.to !== from).map(x => build(x.to, id, x.w));
      return Object.assign({ name: nodes[id].name || '', length: len }, kids.length ? { children: kids } : {});
    };
    if (u === v) return tree;
    const left = build(u, v, off), right = build(v, u, wuv - off);
    const rooted = { name: '', length: 0, children: [left, right] };
    // an interior node left with a single child (a root that had only two) is merged into that child
    const tidy = (/** @type {any} */ t) => {
      if (isLeaf(t)) return t;
      t.children = t.children.map(tidy);
      if (t.children.length === 1) { const c = t.children[0]; return Object.assign({}, c, { length: (t.length || 0) + (c.length || 0) }); }
      return t;
    };
    return tidy(rooted);
  }

  // A rectangular tree: tips down the left-to-right order, branch lengths along x.
  function treeScene(/** @type {any} */ tree, /** @type {any} */ opts) {
    const o = Object.assign({ width: 640, rowHeight: 20, size: 12, margin: 16, title: 'Neighbour-joining tree', root: true }, opts || {});
    const t = o.root ? midpointRoot(tree) : tree;
    const tips = leaves(t);
    const maxLabel = Math.max(...tips.map((/** @type {any} */ x) => scene.textWidth(x.name || '', o.size, 'sans', false)));
    /** @type {Map<any, number>} */ const depth = new Map();
    let maxDepth = 0;
    (function d(/** @type {any} */ n, /** @type {number} */ acc) { depth.set(n, acc); maxDepth = Math.max(maxDepth, acc); if (!isLeaf(n)) for (const c of n.children) d(c, acc + (c.length || 0)); })(t, 0);
    const plotW = Math.max(60, o.width - 2 * o.margin - maxLabel - 12);
    const sx = maxDepth > 0 ? plotW / maxDepth : 0;
    const height = o.margin * 2 + tips.length * o.rowHeight + 24;
    /** @type {any[]} */ const items = [];
    let row = 0;
    const ink = '#222222';
    const place = (/** @type {any} */ n) => {
      const x = o.margin + (depth.get(n) || 0) * sx;
      if (isLeaf(n)) { const y = o.margin + row++ * o.rowHeight + o.rowHeight / 2; items.push({ t: 'text', x: x + 6, y: y + o.size / 3, s: n.name || '', size: o.size, anchor: 'start', fill: ink, font: 'sans' }); return { x, y }; }
      const kids = n.children.map(place);
      const ys = kids.map((/** @type {any} */ k) => k.y), y = (Math.min(...ys) + Math.max(...ys)) / 2;
      items.push({ t: 'line', x1: x, y1: Math.min(...ys), x2: x, y2: Math.max(...ys), stroke: ink, sw: 1.2 });
      n.children.forEach((/** @type {any} */ c, /** @type {number} */ k) => items.push({ t: 'line', x1: x, y1: kids[k].y, x2: kids[k].x, y2: kids[k].y, stroke: ink, sw: 1.2, title: (c.name || 'branch') + ': ' + (Math.round((c.length || 0) * 1e6) / 1e6) }));
      return { x, y };
    };
    place(t);
    // scale bar: a round length near a fifth of the plot
    const target = maxDepth / 5 || 1, mag = Math.pow(10, Math.floor(Math.log10(target)));
    const bar = [1, 2, 5, 10].map(m => m * mag).reduce((best, v) => (Math.abs(v - target) < Math.abs(best - target) ? v : best), mag);
    const by = height - o.margin;
    items.push({ t: 'line', x1: o.margin, y1: by, x2: o.margin + bar * sx, y2: by, stroke: ink, sw: 1.5 });
    items.push({ t: 'text', x: o.margin + bar * sx + 6, y: by + o.size / 3, s: String(Number(bar.toPrecision(2))) + ' substitutions per site', size: o.size - 1, anchor: 'start', fill: ink, font: 'sans' });
    return { width: o.width, height, title: o.title, description: 'A tree of ' + tips.length + ' sequences, drawn from the middle of its longest path. Branch lengths are to scale.', items };
  }

  return { distances, neighbourJoining, newick, parseNewick, pathDistances, midpointRoot, treeScene, leaves, MAX_TIPS };
});
