//! Distance trees from an alignment: distances, neighbour-joining, Newick text and a drawing. Port of `main:app/js/core/phylo.js`.
//!
//! Distances. `p` is the share of compared columns where the two rows differ; a column is compared when neither row has a gap
//! there and, for DNA, both letters are A, C, G or T. `jc` corrects p for repeated changes at one site: DNA, Jukes and Cantor
//! (1969), d = -3/4 ln(1 - 4p/3); protein, the Poisson correction (Zuckerkandl and Pauling 1965), d = -ln(1 - p). A pair that is
//! too different for the correction (the logarithm's argument is not above 0) is an error, not an invented number.
//! Neighbour-joining is the algorithm of Saitou and Nei (1987), Mol Biol Evol 4:406-425. A branch length that comes out below
//! zero is set to zero and the tree's note says so. The tree is unrooted; it is drawn rooted at the midpoint of its longest path,
//! which is a drawing choice, not a finding.

use crate::numfmt::is_js_space as js_space;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::align::jsnum;
use crate::logo::text_width;

/// The most sequences a tree may have.
pub const MAX_TIPS: usize = 500;

/// A tree node: leaves have a name and no `children`. Only the root of a neighbour-joining tree has `notes`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Tree {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub length: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<Tree>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}

impl Tree {
    fn leaf(name: &str, length: f64) -> Tree { Tree { name: name.to_string(), length, children: None, notes: None } }
    /// A node with no children, or an empty list of them, is a tip.
    pub fn is_leaf(&self) -> bool { self.children.as_ref().is_none_or(|c| c.is_empty()) }
}

/// `x || 0`: NaN becomes 0.
fn or0(x: f64) -> f64 { if x.is_nan() { 0.0 } else { x } }

/// The distance model and the kind of letters.
#[derive(Clone, Copy, Debug, Default)]
pub struct DistOpts {
    /// Jukes-Cantor (DNA) or Poisson (protein) correction instead of the plain proportion.
    pub jc: bool,
    pub protein: bool,
}

/// Pairwise distances and the number of compared columns.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Distances {
    pub matrix: Vec<Vec<f64>>,
    pub sites: Vec<Vec<usize>>,
    pub notes: Vec<String>,
}

/// Distances between the rows of an alignment.
pub fn distances(rows: &[String], opts: &DistOpts) -> Result<Distances, String> {
    if rows.len() < 2 { return Err("A tree needs at least two aligned sequences.".into()) }
    if rows.len() > MAX_TIPS { return Err(format!("Trees are limited to {} sequences.", MAX_TIPS)) }
    let len = rows[0].chars().count();
    if len == 0 || rows.iter().any(|r| r.chars().count() != len) { return Err("The sequences are not an alignment (the rows differ in length).".into()) }
    let r: Vec<Vec<char>> = rows.iter().map(|r| r.to_uppercase().chars().collect()).collect();
    let ok = |c: char| if opts.protein { c.is_ascii_uppercase() && c != 'X' && c != 'B' && c != 'Z' } else { c == 'A' || c == 'C' || c == 'G' || c == 'T' };
    let n = r.len();
    let mut matrix = vec![vec![0f64; n]; n];
    let mut sites = vec![vec![0usize; n]; n];
    for i in 0..n { for j in (i + 1)..n {
        let (mut cmp, mut diff) = (0usize, 0usize);
        for c in 0..len {
            let (Some(&x), Some(&y)) = (r[i].get(c), r[j].get(c)) else { continue };
            if ok(x) && ok(y) { cmp += 1; if x != y { diff += 1 } }
        }
        if cmp == 0 { return Err(format!("Sequences {} and {} have no column in common where both have a letter, so no distance can be worked out.", i + 1, j + 1)) }
        let p = diff as f64 / cmp as f64;
        let mut d = p;
        if opts.jc {
            let b = if opts.protein { 1.0 } else { 3.0 / 4.0 };
            let arg = 1.0 - p / b;
            if !(arg > 0.0) {
                return Err(format!("Sequences {} and {} differ at {}% of the columns, too much for the Jukes-Cantor correction. Use the plain proportion (p) instead.", i + 1, j + 1, jsnum::to_string(jsnum::round(p * 1000.0) / 10.0)));
            }
            d = -b * arg.ln();
        }
        matrix[i][j] = d; matrix[j][i] = d; sites[i][j] = cmp; sites[j][i] = cmp;
    } }
    Ok(Distances { matrix, sites, notes: vec![] })
}

/// Builds a tree from a distance matrix by neighbour-joining (Saitou and Nei 1987).
pub fn neighbour_joining(matrix: &[Vec<f64>], names: &[String]) -> Result<Tree, String> {
    let n0 = matrix.len();
    if n0 < 2 { return Err("A tree needs at least two sequences.".into()) }
    if n0 > MAX_TIPS { return Err(format!("Trees are limited to {} sequences.", MAX_TIPS)) }
    if names.len() != n0 || matrix.iter().any(|r| r.len() != n0) { return Err("The distance matrix and the names do not match.".into()) }
    for i in 0..n0 { for j in 0..n0 {
        if !matrix[i][j].is_finite() || matrix[i][j] < 0.0 || (matrix[i][j] - matrix[j][i]).abs() > 1e-9 {
            return Err("The distance matrix must be symmetric with finite, non-negative distances.".into());
        }
    } }
    let mut clamped = 0usize;
    let mut len = |x: f64| -> f64 { if x < 0.0 { clamped += 1; 0.0 } else { x } };
    let mut nodes: Vec<Tree> = names.iter().map(|n| Tree::leaf(n, 0.0)).collect();
    let mut d: Vec<Vec<f64>> = matrix.to_vec();
    if n0 == 2 {
        nodes[0].length = d[0][1] / 2.0;
        nodes[1].length = d[0][1] / 2.0;
        return Ok(Tree { name: String::new(), length: 0.0, children: Some(nodes), notes: Some(vec![]) });
    }
    while nodes.len() > 3 {
        let n = nodes.len();
        let r: Vec<f64> = d.iter().map(|row| row.iter().fold(0.0, |s, x| s + x)).collect();
        let (mut bi, mut bj, mut best) = (0usize, 1usize, f64::INFINITY);
        for i in 0..n { for j in (i + 1)..n {
            let q = (n as f64 - 2.0) * d[i][j] - r[i] - r[j];
            if q < best - 1e-12 { best = q; bi = i; bj = j }
        } }
        let dij = d[bi][bj];
        let li = len(dij / 2.0 + (r[bi] - r[bj]) / (2.0 * (n as f64 - 2.0)));
        let lj = len(dij - (dij / 2.0 + (r[bi] - r[bj]) / (2.0 * (n as f64 - 2.0))));
        nodes[bi].length = li;
        nodes[bj].length = lj;
        let keep: Vec<usize> = (0..n).filter(|&k| k != bi && k != bj).collect();
        let nd: Vec<f64> = keep.iter().map(|&k| (d[bi][k] + d[bj][k] - dij) / 2.0).collect();
        let mut new_d: Vec<Vec<f64>> = keep.iter().map(|&a| keep.iter().map(|&b| d[a][b]).collect()).collect();
        for k in 0..keep.len() { new_d[k].push(nd[k]) }
        let mut last = nd.clone(); last.push(0.0);
        new_d.push(last);
        let mut slots: Vec<Option<Tree>> = nodes.into_iter().map(Some).collect();
        let (ni, nj) = (slots[bi].take().unwrap(), slots[bj].take().unwrap());
        let u = Tree { name: String::new(), length: 0.0, children: Some(vec![ni, nj]), notes: None };
        nodes = keep.iter().map(|&k| slots[k].take().unwrap()).collect();
        nodes.push(u);
        d = new_d;
    }
    // three left: each is joined to the centre
    let (d01, d02, d12) = (d[0][1], d[0][2], d[1][2]);
    nodes[0].length = len((d01 + d02 - d12) / 2.0);
    nodes[1].length = len((d01 + d12 - d02) / 2.0);
    nodes[2].length = len((d02 + d12 - d01) / 2.0);
    let notes = if clamped > 0 {
        vec![format!("{} branch length{} came out below zero and {} set to zero.", clamped, if clamped == 1 { "" } else { "s" }, if clamped == 1 { "was" } else { "were" })]
    } else { vec![] };
    Ok(Tree { name: String::new(), length: 0.0, children: Some(nodes), notes: Some(notes) })
}

/// The tips of a tree, in order.
pub fn leaves(t: &Tree) -> Vec<&Tree> {
    fn go<'a>(t: &'a Tree, out: &mut Vec<&'a Tree>) {
        if t.is_leaf() { out.push(t) } else { for c in t.children.as_ref().unwrap() { go(c, out) } }
    }
    let mut out = Vec::new();
    go(t, &mut out);
    out
}

// ── Newick ──


/// Names with spaces or ( ) , : ; [ ] ' are written in single quotes with '' for a quote.
fn needs_quote(s: &str) -> bool { s.chars().any(|c| js_space(c) || "(),:;[]'".contains(c)) }
fn quote(s: &str) -> String { if needs_quote(s) { format!("'{}'", s.replace('\'', "''")) } else { s.to_string() } }

/// Newick text of a tree, with `digits` decimals on the branch lengths (default 6).
pub fn newick(tree: &Tree, digits: Option<usize>) -> String {
    let dp = digits.unwrap_or(6);
    let num = |x: f64| -> String { jsnum::to_string(jsnum::to_fixed(x, dp).parse::<f64>().unwrap_or(f64::NAN)) };
    fn w(t: &Tree, top: bool, num: &dyn Fn(f64) -> String) -> String {
        let mut s = String::new();
        if !t.is_leaf() { s.push('('); s.push_str(&t.children.as_ref().unwrap().iter().map(|c| w(c, false, num)).collect::<Vec<_>>().join(",")); s.push(')') }
        if !t.name.is_empty() { s.push_str(&quote(&t.name)) }
        if !top { s.push(':'); s.push_str(&num(or0(t.length))) }
        s
    }
    format!("{};", w(tree, true, &num))
}

/// JavaScript's `Number(text)` for text made only of digits, `e`, `E`, `+`, `-` and `.`.
fn js_number(s: &str) -> f64 {
    if s.is_empty() { return 0.0 }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

/// Reads Newick text into a tree.
pub fn parse_newick(text: &str) -> Result<Tree, String> {
    let trimmed: String = {
        let t = text.trim_matches(js_space);
        t.to_string()
    };
    let s: Vec<u16> = trimmed.encode_utf16().collect();
    if s.len() > 1_000_000 { return Err("The Newick text is too long.".into()) }
    struct P<'a> { s: &'a [u16], i: usize, depth: usize, count: usize }
    impl<'a> P<'a> {
        fn err<T>(&self, m: &str) -> Result<T, String> { Err(format!("Newick text: {} (at character {}).", m, self.i + 1)) }
        fn at(&self, k: usize) -> Option<u16> { self.s.get(k).copied() }
        fn name(&mut self) -> Result<String, String> {
            if self.at(self.i) == Some(b'\'' as u16) {
                self.i += 1;
                let mut o: Vec<u16> = Vec::new();
                loop {
                    if self.i >= self.s.len() { return self.err("a quoted name is not closed") }
                    if self.s[self.i] == b'\'' as u16 {
                        if self.at(self.i + 1) == Some(b'\'' as u16) { o.push(b'\'' as u16); self.i += 2; continue }
                        self.i += 1;
                        break;
                    }
                    o.push(self.s[self.i]);
                    self.i += 1;
                }
                return Ok(String::from_utf16_lossy(&o));
            }
            let a = self.i;
            while self.i < self.s.len() && !matches!(self.s[self.i], 0x28 | 0x29 | 0x2c | 0x3a | 0x3b | 0x5b | 0x5d) { self.i += 1 }
            let raw = String::from_utf16_lossy(&self.s[a..self.i]);
            Ok(raw.trim_matches(js_space).replace('_', " "))
        }
        fn node(&mut self) -> Result<Tree, String> {
            self.count += 1;
            if self.count > 100_000 { return self.err("too many nodes") }
            let mut t = Tree { name: String::new(), length: 0.0, children: None, notes: None };
            if self.at(self.i) == Some(b'(' as u16) {
                self.depth += 1;
                if self.depth > 2000 { return self.err("nested too deeply") }
                self.i += 1;
                let mut kids = Vec::new();
                loop {
                    kids.push(self.node()?);
                    if self.at(self.i) == Some(b',' as u16) { self.i += 1; continue }
                    if self.at(self.i) == Some(b')' as u16) { self.i += 1; break }
                    return self.err("expected , or )");
                }
                t.children = Some(kids);
                self.depth -= 1;
            }
            t.name = self.name()?;
            if self.at(self.i) == Some(b':' as u16) {
                self.i += 1;
                let a = self.i;
                while self.i < self.s.len() && matches!(self.s[self.i], 0x30..=0x39 | 0x65 | 0x45 | 0x2b | 0x2e | 0x2d) { self.i += 1 }
                let v = js_number(&String::from_utf16_lossy(&self.s[a..self.i]));
                if !v.is_finite() { return self.err("a branch length is not a number") }
                t.length = v;
            }
            Ok(t)
        }
    }
    let mut p = P { s: &s, i: 0, depth: 0, count: 0 };
    let t = p.node()?;
    if p.at(p.i) != Some(b';' as u16) { return p.err("the text must end with ;") }
    Ok(t)
}

// ── distances along the tree, and the middle of it ──

/// Tip-to-tip distances along a tree.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PathDistances { pub names: Vec<String>, pub matrix: Vec<Vec<f64>> }

/// The distance between every two tips, following the branches.
pub fn path_distances(tree: &Tree) -> PathDistances {
    // every node gets a number in walking order; `chain[id]` is the lengths and numbers from the root to it
    struct Flat { len: Vec<f64>, chain: Vec<Vec<usize>>, tips: Vec<usize>, names: Vec<String> }
    fn walk(t: &Tree, chain: &[usize], f: &mut Flat) {
        let id = f.len.len();
        f.len.push(or0(t.length));
        let mut c = chain.to_vec(); c.push(id);
        f.chain.push(c.clone());
        if t.is_leaf() { f.tips.push(id); f.names.push(t.name.clone()) } else { for k in t.children.as_ref().unwrap() { walk(k, &c, f) } }
    }
    let mut f = Flat { len: vec![], chain: vec![], tips: vec![], names: vec![] };
    walk(tree, &[], &mut f);
    let n = f.tips.len();
    let mut matrix = vec![vec![0f64; n]; n];
    for a in 0..n { for b in (a + 1)..n {
        let (pa, pb) = (&f.chain[f.tips[a]], &f.chain[f.tips[b]]);
        let mut k = 0;
        while k < pa.len() && k < pb.len() && pa[k] == pb[k] { k += 1 }
        let mut d = 0.0;
        for x in k..pa.len() { d += f.len[pa[x]] }
        for x in k..pb.len() { d += f.len[pb[x]] }
        matrix[a][b] = d; matrix[b][a] = d;
    } }
    PathDistances { names: f.names, matrix }
}

/// Re-roots an unrooted tree at the middle of the longest tip-to-tip path.
pub fn midpoint_root(tree: &Tree) -> Tree {
    struct G<'a> { nodes: Vec<&'a Tree>, adj: Vec<Vec<(usize, f64)>> }
    fn walk<'a>(t: &'a Tree, parent: Option<usize>, g: &mut G<'a>) {
        let id = g.nodes.len();
        g.nodes.push(t);
        g.adj.push(Vec::new());
        if let Some(p) = parent { let w = or0(t.length); g.adj[p].push((id, w)); g.adj[id].push((p, w)); }
        if !t.is_leaf() { for c in t.children.as_ref().unwrap() { walk(c, Some(id), g) } }
    }
    let mut g = G { nodes: vec![], adj: vec![] };
    walk(tree, None, &mut g);
    let n = g.nodes.len();
    let far = |s: usize| -> (usize, Vec<f64>, Vec<i64>) {
        let mut d = vec![-1f64; n];
        let mut prev = vec![-1i64; n];
        d[s] = 0.0;
        let mut st = vec![s];
        while let Some(u) = st.pop() {
            for &(to, w) in &g.adj[u] { if d[to] < 0.0 { d[to] = d[u] + w; prev[to] = u as i64; st.push(to) } }
        }
        let mut m = s;
        for k in 0..n { if d[k] > d[m] { m = k } }
        (m, d, prev)
    };
    let tips: Vec<usize> = (0..n).filter(|&k| g.nodes[k].is_leaf()).collect();
    if tips.len() < 2 { return tree.clone() }
    let a = far(tips[0]).0;
    let (b, fd, fprev) = far(a);
    let total = fd[b];
    let mut path = vec![b];
    while *path.last().unwrap() != a { path.push(fprev[*path.last().unwrap()] as usize) }
    path.reverse();
    let w_of = |u: usize, v: usize| -> f64 { g.adj[u].iter().find(|x| x.0 == v).map_or(0.0, |x| or0(x.1)) };
    let (mut acc, mut at, mut off) = (0.0f64, 0usize, 0.0f64);
    for k in 0..path.len() - 1 {
        let w = w_of(path[k], path[k + 1]);
        if acc + w >= total / 2.0 - 1e-12 { at = k; off = total / 2.0 - acc; break }
        acc += w;
    }
    let u = path[at];
    let v = if at + 1 < path.len() { path[at + 1] } else { path[at] };
    let wuv = w_of(u, v);
    if u == v { return tree.clone() }
    fn build(g: &G, id: usize, from: usize, len: f64) -> Tree {
        let kids: Vec<Tree> = g.adj[id].iter().filter(|x| x.0 != from).map(|x| build(g, x.0, id, x.1)).collect();
        Tree { name: g.nodes[id].name.clone(), length: len, children: if kids.is_empty() { None } else { Some(kids) }, notes: None }
    }
    let left = build(&g, u, v, off);
    let right = build(&g, v, u, wuv - off);
    let rooted = Tree { name: String::new(), length: 0.0, children: Some(vec![left, right]), notes: None };
    // an interior node left with a single child (a root that had only two) is merged into that child
    fn tidy(mut t: Tree) -> Tree {
        if t.is_leaf() { return t }
        let kids: Vec<Tree> = t.children.take().unwrap().into_iter().map(tidy).collect();
        if kids.len() == 1 {
            let mut c = kids.into_iter().next().unwrap();
            c.length = or0(t.length) + or0(c.length);
            return c;
        }
        t.children = Some(kids);
        t
    }
    tidy(rooted)
}

// ── a drawing ──

/// Options of the tree drawing.
#[derive(Clone, Debug)]
pub struct SceneOpts { pub width: f64, pub row_height: f64, pub size: f64, pub margin: f64, pub title: String, pub root: bool }

impl Default for SceneOpts {
    fn default() -> Self { SceneOpts { width: 640.0, row_height: 20.0, size: 12.0, margin: 16.0, title: "Neighbour-joining tree".into(), root: true } }
}

/// A rectangular tree as a figure for the scene module: tips down the left-to-right order, branch lengths along x.
pub fn tree_scene(tree: &Tree, o: &SceneOpts) -> Value {
    let rooted;
    let t: &Tree = if o.root { rooted = midpoint_root(tree); &rooted } else { tree };
    let tips = leaves(t);
    let max_label = tips.iter().map(|x| text_width(&x.name, o.size, "sans", false)).fold(f64::NEG_INFINITY, f64::max);
    fn max_depth(n: &Tree, acc: f64) -> f64 {
        let mut m = acc;
        if !n.is_leaf() { for c in n.children.as_ref().unwrap() { let v = max_depth(c, acc + or0(c.length)); if v > m { m = v } } }
        m
    }
    let md = max_depth(t, 0.0);
    let plot_w = (o.width - 2.0 * o.margin - max_label - 12.0).max(60.0);
    let sx = if md > 0.0 { plot_w / md } else { 0.0 };
    let height = o.margin * 2.0 + tips.len() as f64 * o.row_height + 24.0;
    let mut items: Vec<Value> = Vec::new();
    let mut row = 0usize;
    let ink = "#222222";
    fn place(n: &Tree, acc: f64, o: &SceneOpts, sx: f64, ink: &str, row: &mut usize, items: &mut Vec<Value>) -> (f64, f64) {
        let x = o.margin + acc * sx;
        if n.is_leaf() {
            let y = o.margin + *row as f64 * o.row_height + o.row_height / 2.0;
            *row += 1;
            items.push(json!({ "t": "text", "x": x + 6.0, "y": y + o.size / 3.0, "s": n.name, "size": o.size, "anchor": "start", "fill": ink, "font": "sans" }));
            return (x, y);
        }
        let kids_t = n.children.as_ref().unwrap();
        let kids: Vec<(f64, f64)> = kids_t.iter().map(|c| place(c, acc + or0(c.length), o, sx, ink, row, items)).collect();
        let ys: Vec<f64> = kids.iter().map(|k| k.1).collect();
        let (lo, hi) = (ys.iter().cloned().fold(f64::INFINITY, f64::min), ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        let y = (lo + hi) / 2.0;
        items.push(json!({ "t": "line", "x1": x, "y1": lo, "x2": x, "y2": hi, "stroke": ink, "sw": 1.2 }));
        for (k, c) in kids_t.iter().enumerate() {
            let label = if c.name.is_empty() { "branch" } else { &c.name };
            let title = format!("{}: {}", label, jsnum::to_string(jsnum::round(or0(c.length) * 1e6) / 1e6));
            items.push(json!({ "t": "line", "x1": x, "y1": kids[k].1, "x2": kids[k].0, "y2": kids[k].1, "stroke": ink, "sw": 1.2, "title": title }));
        }
        (x, y)
    }
    place(t, 0.0, o, sx, ink, &mut row, &mut items);
    // scale bar: a round length near a fifth of the plot
    let target = { let v = md / 5.0; if v == 0.0 || v.is_nan() { 1.0 } else { v } };
    let mag = 10f64.powf(target.log10().floor());
    let mut bar = mag;
    for m in [1.0, 2.0, 5.0, 10.0] { let v = m * mag; if (v - target).abs() < (bar - target).abs() { bar = v } }
    let by = height - o.margin;
    items.push(json!({ "t": "line", "x1": o.margin, "y1": by, "x2": o.margin + bar * sx, "y2": by, "stroke": ink, "sw": 1.5 }));
    let two = format!("{:.1e}", bar).parse::<f64>().unwrap_or(bar); // toPrecision(2)
    items.push(json!({ "t": "text", "x": o.margin + bar * sx + 6.0, "y": by + o.size / 3.0, "s": format!("{} substitutions per site", jsnum::to_string(two)), "size": o.size - 1.0, "anchor": "start", "fill": ink, "font": "sans" }));
    json!({
        "width": o.width, "height": height, "title": o.title,
        "description": format!("A tree of {} sequences, drawn from the middle of its longest path. Branch lengths are to scale.", tips.len()),
        "items": items
    })
}
