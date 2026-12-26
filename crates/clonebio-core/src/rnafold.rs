//! RNA minimum-free-energy folding with the Turner 2004 nearest-neighbour model (Zuker's algorithm), a dot-bracket
//! picture, the MFE, a per-loop energy breakdown, and an evaluator for a structure you give.
//!
//! The model is the full Turner 2004 set (stacks, hairpin, bulge and interior loops with their mismatch and special
//! 1x1, 2x1 and 2x2 tables, multiloops, terminal AU/GU penalties, special tri/tetra/hexa loops, dangles on both sides of
//! every helix end) at 37 C. The numbers are read from `data/rna_turner2004.par`, the parameter file distributed with
//! the Vienna RNA Package (Lorenz et al. 2011), which transcribes the published Turner 2004 tables (Mathews et al. 2004,
//! PNAS 101:7287; NNDB, rna.urmc.rochester.edu/NNDB). Nothing here is typed from memory. The arrangement of the energy
//! terms follows RNAfold's default (`-d2`: dangles/mismatches on every helix end, lonely pairs allowed, no G-quadruplex,
//! no modified bases), so for the same sequence the MFE should equal RNAfold's; `tests/fixtures/rnafold_crosscheck.json`
//! holds RNAfold 2.7.0 results the tests compare with.
//!
//! Limits, stated plainly: it predicts the single lowest-energy structure with no pseudoknots; the free energy is for
//! 37 C only; it does not make base-pair probabilities (partition function); a prediction is a model, and for long
//! RNAs it is right about as often as it is wrong at the level of single pairs.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

const PAR: &str = include_str!("../data/rna_turner2004.par");
/// Longest sequence folded (the cost grows with the cube of the length).
pub const MAX_LEN: usize = 1200;
const MAX_LOOP: usize = 30;
const MIN_HAIRPIN: usize = 3;
const INF: i32 = 100_000_000;
const LXC: f64 = 107.856;
const MAX_NINIO: i32 = 300;

/// Parameters, in 10 cal/mol (dcal) like the file. Pair types: 1 CG, 2 GC, 3 GU, 4 UG, 5 AU, 6 UA, 7 NN (0 = cannot pair).
struct Params {
    stack: Vec<i32>, mm_h: Vec<i32>, mm_i: Vec<i32>, mm_1n: Vec<i32>, mm_23: Vec<i32>, mm_m: Vec<i32>, mm_e: Vec<i32>,
    d5: Vec<i32>, d3: Vec<i32>, int11: Vec<i32>, int21: Vec<i32>, int22: Vec<i32>,
    hairpin: Vec<i32>, bulge: Vec<i32>, interior: Vec<i32>,
    ml_base: i32, ml_closing: i32, ml_intern: i32, ninio: i32, terminal_au: i32,
    tri: Vec<(String, i32)>, tetra: Vec<(String, i32)>, hexa: Vec<(String, i32)>,
}

fn parse_params() -> Params {
    let mut secs: Vec<(String, String)> = vec![];
    for chunk in PAR.split("\n# ").skip(1) {
        let (name, body) = chunk.split_once('\n').unwrap_or((chunk, ""));
        secs.push((name.trim().to_string(), body.to_string()));
    }
    let strip = |s: &str| -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(a) = rest.find("/*") {
            out.push_str(&rest[..a]);
            match rest[a..].find("*/") { Some(b) => rest = &rest[a + b + 2..], None => { rest = ""; } }
        }
        out.push_str(rest);
        out
    };
    let nums = |name: &str, want: usize| -> Vec<i32> {
        let (_, body) = secs.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("parameter section {name} missing"));
        let v: Vec<i32> = strip(body).split_whitespace().map(|t| if t == "INF" { INF / 10 } else { t.parse::<i32>().unwrap_or_else(|_| panic!("bad number {t} in {name}")) }).collect();
        assert_eq!(v.len(), want, "parameter section {name}");
        v
    };
    let loops = |name: &str, len: usize| -> Vec<(String, i32)> {
        let (_, body) = secs.iter().find(|(n, _)| n == name).unwrap();
        strip(body).lines().filter_map(|l| {
            let mut t = l.split_whitespace();
            let s = t.next()?;
            let e = t.next()?.parse::<i32>().ok()?;
            if s.len() == len { Some((s.to_string(), e)) } else { None }
        }).collect()
    };
    let ml = nums("ML_params", 6);
    let ninio = nums("NINIO", 3);
    let misc = nums("Misc", 4);
    Params {
        stack: nums("stack", 49), mm_h: nums("mismatch_hairpin", 175), mm_i: nums("mismatch_interior", 175), mm_1n: nums("mismatch_interior_1n", 175),
        mm_23: nums("mismatch_interior_23", 175), mm_m: nums("mismatch_multi", 175), mm_e: nums("mismatch_exterior", 175),
        d5: nums("dangle5", 35), d3: nums("dangle3", 35), int11: nums("int11", 1225), int21: nums("int21", 6125), int22: nums("int22", 9216),
        hairpin: nums("hairpin", 31), bulge: nums("bulge", 31), interior: nums("interior", 31),
        ml_base: ml[0], ml_closing: ml[2], ml_intern: ml[4], ninio: ninio[0], terminal_au: misc[2],
        tri: loops("Triloops", 5), tetra: loops("Tetraloops", 6), hexa: loops("Hexaloops", 8),
    }
}
fn params() -> &'static Params { static P: OnceLock<Params> = OnceLock::new(); P.get_or_init(parse_params) }

/// Base codes: 1 A, 2 C, 3 G, 4 U (0 = none).
fn code(b: u8) -> u8 { match b { b'A' => 1, b'C' => 2, b'G' => 3, b'U' => 4, _ => 0 } }
fn ptype(a: u8, b: u8) -> usize {
    match (a, b) { (2, 3) => 1, (3, 2) => 2, (3, 4) => 3, (4, 3) => 4, (1, 4) => 5, (4, 1) => 6, _ => 0 }
}
const RTYPE: [usize; 8] = [0, 2, 1, 4, 3, 6, 5, 7];

impl Params {
    fn st(&self, t: usize, t2: usize) -> i32 { self.stack[(t - 1) * 7 + (t2 - 1)] }
    fn mm(tab: &[i32], t: usize, a: u8, b: u8) -> i32 { tab[(t - 1) * 25 + a as usize * 5 + b as usize] }
    fn extrap(tab: &[i32], n: usize) -> i32 { if n <= MAX_LOOP { tab[n] } else { tab[MAX_LOOP] + (LXC * (n as f64 / 30.0).ln()) as i32 } }

    fn hairpin(&self, s: &[u8], seq: &[u8], i: usize, j: usize) -> i32 {
        let size = j - i - 1;
        let t = ptype(s[i], s[j]);
        let mut e = Self::extrap(&self.hairpin, size);
        if size < 3 { return e }
        let word = std::str::from_utf8(&seq[i..=j]).unwrap_or("");
        let table = match size { 3 => Some(&self.tri), 4 => Some(&self.tetra), 6 => Some(&self.hexa), _ => None };
        if let Some(tab) = table { if let Some((_, en)) = tab.iter().find(|(w, _)| w == word) { return *en } }
        if size == 3 { if t > 2 { e += self.terminal_au } } else { e += Self::mm(&self.mm_h, t, s[i + 1], s[j - 1]) }
        e
    }

    /// Energy of the loop closed by (i,j) with one inner pair (p,q): a stack, a bulge or an interior loop.
    fn int_loop(&self, s: &[u8], i: usize, j: usize, p: usize, q: usize) -> i32 {
        let (n1, n2) = (p - i - 1, j - q - 1);
        let t = ptype(s[i], s[j]);
        let t2 = RTYPE[ptype(s[p], s[q])];
        let (si1, sj1, sp1, sq1) = (s[i + 1], s[j - 1], s[p - 1], s[q + 1]);
        let (ns, nl) = if n1 > n2 { (n2, n1) } else { (n1, n2) };
        if nl == 0 { return self.st(t, t2) }
        if ns == 0 {
            if nl == 1 { return self.bulge[1] + self.st(t, t2) }
            let mut e = Self::extrap(&self.bulge, nl);
            if t > 2 { e += self.terminal_au }
            if t2 > 2 { e += self.terminal_au }
            return e;
        }
        let ni = ((nl - ns) as i32 * self.ninio).min(MAX_NINIO);
        if ns == 1 {
            if nl == 1 { return self.int11[((t - 1) * 7 + (t2 - 1)) * 25 + si1 as usize * 5 + sj1 as usize] }
            if nl == 2 {
                let at = |t: usize, t2: usize, a: u8, b: u8, c: u8| self.int21[((((t - 1) * 7 + (t2 - 1)) * 5 + a as usize) * 5 + b as usize) * 5 + c as usize];
                return if n1 == 1 { at(t, t2, si1, sq1, sj1) } else { at(t2, t, sq1, si1, sp1) };
            }
            return Self::extrap(&self.interior, nl + 1) + ni + Self::mm(&self.mm_1n, t, si1, sj1) + Self::mm(&self.mm_1n, t2, sq1, sp1);
        }
        if ns == 2 {
            if nl == 2 {
                let k = |a: u8| a as usize - 1;
                return self.int22[((((((t - 1) * 6 + (t2 - 1)) * 4 + k(si1)) * 4 + k(sp1)) * 4 + k(sq1)) * 4) + k(sj1)];
            }
            if nl == 3 { return self.interior[5] + ni + Self::mm(&self.mm_23, t, si1, sj1) + Self::mm(&self.mm_23, t2, sq1, sp1) }
        }
        Self::extrap(&self.interior, ns + nl) + ni + Self::mm(&self.mm_i, t, si1, sj1) + Self::mm(&self.mm_i, t2, sq1, sp1)
    }

    fn dangles(&self, t: usize, five: Option<u8>, three: Option<u8>, mm: &[i32]) -> i32 {
        let mut e = match (five, three) {
            (Some(a), Some(b)) => Self::mm(mm, t, a, b),
            (Some(a), None) => self.d5[(t - 1) * 5 + a as usize],
            (None, Some(b)) => self.d3[(t - 1) * 5 + b as usize],
            _ => 0,
        };
        if t > 2 { e += self.terminal_au }
        e
    }
    /// A helix end in the exterior loop: pair (i,j), neighbours i-1 and j+1 when they exist.
    fn ext_stem(&self, s: &[u8], i: usize, j: usize) -> i32 {
        let t = ptype(s[i], s[j]);
        self.dangles(t, if i > 0 { Some(s[i - 1]) } else { None }, s.get(j + 1).copied(), &self.mm_e)
    }
    /// A helix end in a multiloop (a branch).
    fn ml_stem(&self, s: &[u8], i: usize, j: usize) -> i32 {
        let t = ptype(s[i], s[j]);
        self.dangles(t, if i > 0 { Some(s[i - 1]) } else { None }, s.get(j + 1).copied(), &self.mm_m) + self.ml_intern
    }
    /// The closing pair of a multiloop, seen from inside.
    fn ml_close(&self, s: &[u8], i: usize, j: usize) -> i32 {
        let t = RTYPE[ptype(s[i], s[j])];
        self.ml_closing + self.dangles(t, Some(s[j - 1]), Some(s[i + 1]), &self.mm_m) + self.ml_intern
    }
}

/// One loop of the structure and its free energy.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LoopTerm {
    /// "exterior", "hairpin", "stack", "bulge", "interior", "multiloop".
    pub kind: String,
    /// The closing pair, 1-based (0 for the exterior loop).
    pub i: usize,
    pub j: usize,
    pub kcal: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoldResult {
    pub sequence: String,
    #[serde(rename = "dotBracket")]
    pub dot_bracket: String,
    /// Free energy of the structure, kcal/mol at 37 C.
    #[serde(rename = "mfeKcalMol")]
    pub mfe_kcal_mol: f64,
    /// Base pairs, 1-based, i < j.
    pub pairs: Vec<[usize; 2]>,
    #[serde(rename = "pairedFraction")]
    pub paired_fraction: f64,
    #[serde(rename = "longestStem")]
    pub longest_stem: usize,
    pub loops: Vec<LoopTerm>,
    pub model: String,
}

pub const MODEL: &str = "Turner 2004 nearest-neighbour model, 37 C, dangles on both sides (RNAfold -d2 arrangement), no pseudoknots";

/// Upper-case, T read as U; anything but A, C, G, U (or T) is an error. FASTA header lines, spaces and digits are skipped.
pub fn clean_rna(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    for l in raw.lines() {
        if l.trim_start().starts_with('>') { continue }
        for c in l.chars() {
            if c.is_whitespace() || c.is_ascii_digit() { continue }
            match c.to_ascii_uppercase() {
                'T' | 'U' => out.push('U'),
                x @ ('A' | 'C' | 'G') => out.push(x),
                other => return Err(format!("\"{other}\" is not an RNA base; only A, C, G, U (or T) can be folded.")),
            }
        }
    }
    Ok(out)
}

fn encode(seq: &str) -> Vec<u8> { seq.bytes().map(code).collect() }

/// The lowest-free-energy structure of an RNA (or DNA written with T, read as U).
pub fn fold_rna(raw: &str) -> Result<FoldResult, String> {
    let seq = clean_rna(raw)?;
    let n = seq.len();
    if n == 0 { return Err("Give a sequence to fold.".into()) }
    if n > MAX_LEN { return Err(format!("{n} bases is more than the {MAX_LEN} this folds (the time grows with the cube of the length).")) }
    let pt = mfe_pairs(&seq);
    structure_result(&seq, &pt)
}

fn mfe_pairs(seq: &str) -> Vec<usize> {
    let p = params();
    let s = encode(seq);
    let n = s.len();
    let sb = seq.as_bytes();
    let none = usize::MAX;
    let mut pt = vec![none; n];
    if n < MIN_HAIRPIN + 2 { return pt }
    let ix = |i: usize, j: usize| i * n + j;
    let mut c = vec![INF; n * n];
    let mut fm = vec![INF; n * n];
    let minb = 2 + MIN_HAIRPIN; // smallest span of a branch is a pair around 3 bases: 5 bases
    for len in (MIN_HAIRPIN + 1)..n {
        for i in 0..n - len {
            let j = i + len;
            let t = ptype(s[i], s[j]);
            if t != 0 {
                let mut e = p.hairpin(&s, sb, i, j);
                let pmax = (i + 1 + MAX_LOOP).min(j.saturating_sub(minb));
                for pp in i + 1..=pmax {
                    let n1 = pp - i - 1;
                    let qmin = (j - 1).saturating_sub(MAX_LOOP - n1).max(pp + MIN_HAIRPIN + 1);
                    for q in (qmin..j).rev() {
                        let cv = c[ix(pp, q)];
                        if cv >= INF { continue }
                        let v = cv + p.int_loop(&s, i, j, pp, q);
                        if v < e { e = v }
                    }
                }
                // multiloop: closing pair + two or more branches
                let (lo, hi) = (i + minb, (j + 1).saturating_sub(1 + minb + 1)); // u: last base of the left part
                if j > minb && lo <= hi {
                    let close = p.ml_close(&s, i, j);
                    let mut best = INF;
                    for u in lo..=hi {
                        let (a, b) = (fm[ix(i + 1, u)], fm[ix(u + 1, j - 1)]);
                        if a < INF && b < INF && a + b < best { best = a + b }
                    }
                    if best < INF && best + close < e { e = best + close }
                }
                c[ix(i, j)] = e;
            }
            // fm[i][j]: one or more branches inside i..=j, unpaired bases free (ML_BASE = 0)
            let mut v = INF;
            if c[ix(i, j)] < INF { v = c[ix(i, j)] + p.ml_stem(&s, i, j) }
            if i + 1 < j { let a = fm[ix(i + 1, j)]; if a < INF && a + p.ml_base < v { v = a + p.ml_base } }
            if j > i + 1 { let b = fm[ix(i, j - 1)]; if b < INF && b + p.ml_base < v { v = b + p.ml_base } }
            for u in i + minb..=j.saturating_sub(minb) {
                let (l, r) = (fm[ix(i, u - 1)], fm[ix(u, j)]);
                if l < INF && r < INF && l + r < v { v = l + r }
            }
            fm[ix(i, j)] = v.min(INF);
        }
    }
    // exterior loop
    let mut f = vec![0i32; n + 1];
    for j in 0..n {
        let mut best = f[j];
        for i in 0..j {
            let cv = c[ix(i, j)];
            if cv >= INF { continue }
            let v = f[i] + cv + p.ext_stem(&s, i, j);
            if v < best { best = v }
        }
        f[j + 1] = best;
    }
    // traceback
    enum Job { C(usize, usize), Fm(usize, usize), Ext(usize) }
    let mut stack = vec![Job::Ext(n)];
    while let Some(job) = stack.pop() {
        match job {
            Job::Ext(len) => {
                if len == 0 { continue }
                let j = len - 1;
                if f[len] == f[j] { stack.push(Job::Ext(j)); continue }
                for i in 0..j {
                    let cv = c[ix(i, j)];
                    if cv >= INF { continue }
                    if f[i] + cv + p.ext_stem(&s, i, j) == f[len] { stack.push(Job::Ext(i)); stack.push(Job::C(i, j)); break }
                }
            }
            Job::C(i, j) => {
                pt[i] = j; pt[j] = i;
                let target = c[ix(i, j)];
                if p.hairpin(&s, sb, i, j) == target { continue }
                let pmax = (i + 1 + MAX_LOOP).min(j.saturating_sub(minb));
                let mut done = false;
                'outer: for pp in i + 1..=pmax {
                    let n1 = pp - i - 1;
                    let qmin = (j - 1).saturating_sub(MAX_LOOP - n1).max(pp + MIN_HAIRPIN + 1);
                    for q in (qmin..j).rev() {
                        let cv = c[ix(pp, q)];
                        if cv >= INF { continue }
                        if cv + p.int_loop(&s, i, j, pp, q) == target { stack.push(Job::C(pp, q)); done = true; break 'outer }
                    }
                }
                if done { continue }
                let close = p.ml_close(&s, i, j);
                let (lo, hi) = (i + minb, j.saturating_sub(1 + minb));
                for u in lo..=hi {
                    let (a, b) = (fm[ix(i + 1, u)], fm[ix(u + 1, j - 1)]);
                    if a < INF && b < INF && a + b + close == target { stack.push(Job::Fm(i + 1, u)); stack.push(Job::Fm(u + 1, j - 1)); break }
                }
            }
            Job::Fm(i, j) => {
                let target = fm[ix(i, j)];
                if c[ix(i, j)] < INF && c[ix(i, j)] + p.ml_stem(&s, i, j) == target { stack.push(Job::C(i, j)); continue }
                if i + 1 < j && fm[ix(i + 1, j)] < INF && fm[ix(i + 1, j)] + p.ml_base == target { stack.push(Job::Fm(i + 1, j)); continue }
                if j > i + 1 && fm[ix(i, j - 1)] < INF && fm[ix(i, j - 1)] + p.ml_base == target { stack.push(Job::Fm(i, j - 1)); continue }
                for u in i + minb..=j.saturating_sub(minb) {
                    let (l, r) = (fm[ix(i, u - 1)], fm[ix(u, j)]);
                    if l < INF && r < INF && l + r == target { stack.push(Job::Fm(i, u - 1)); stack.push(Job::Fm(u, j)); break }
                }
            }
        }
    }
    pt
}

fn structure_result(seq: &str, pt: &[usize]) -> Result<FoldResult, String> {
    let none = usize::MAX;
    let n = pt.len();
    let (total, loops) = eval_loops(seq, pt)?;
    let mut db = String::with_capacity(n);
    let mut pairs = vec![];
    for (i, &j) in pt.iter().enumerate() {
        if j == none { db.push('.') } else if j > i { db.push('('); pairs.push([i + 1, j + 1]) } else { db.push(')') }
    }
    // longest run of directly stacked pairs
    let (mut longest, mut run) = (0, 0);
    let mut prev: Option<[usize; 2]> = None;
    for pr in &pairs {
        run = match prev { Some(q) if pr[0] == q[0] + 1 && pr[1] + 1 == q[1] => run + 1, _ => 1 };
        longest = longest.max(run);
        prev = Some(*pr);
    }
    Ok(FoldResult {
        sequence: seq.to_string(), dot_bracket: db, mfe_kcal_mol: total as f64 / 100.0,
        paired_fraction: if n == 0 { 0.0 } else { 2.0 * pairs.len() as f64 / n as f64 }, longest_stem: longest, pairs, loops, model: MODEL.into(),
    })
}

/// Free energy of a structure written in dot-bracket, for the sequence.
pub fn eval_rna(raw: &str, dot_bracket: &str) -> Result<FoldResult, String> {
    let seq = clean_rna(raw)?;
    let db: Vec<char> = dot_bracket.chars().filter(|c| !c.is_whitespace()).collect();
    if db.len() != seq.len() { return Err(format!("The structure has {} symbols but the sequence has {} bases.", db.len(), seq.len())) }
    let none = usize::MAX;
    let mut pt = vec![none; seq.len()];
    let mut open: Vec<usize> = vec![];
    for (i, c) in db.iter().enumerate() {
        match c {
            '(' => open.push(i),
            ')' => { let j = open.pop().ok_or_else(|| format!("Unmatched \")\" at position {}.", i + 1))?; pt[i] = j; pt[j] = i }
            '.' => {}
            o => return Err(format!("\"{o}\" is not allowed in a structure; use ( ) and . only.")),
        }
    }
    if let Some(i) = open.pop() { return Err(format!("Unmatched \"(\" at position {}.", i + 1)) }
    structure_result(&seq, &pt)
}

/// Total energy (dcal) and the loop list of a pair table. Errors on a pair that cannot form.
fn eval_loops(seq: &str, pt: &[usize]) -> Result<(i32, Vec<LoopTerm>), String> {
    let p = params();
    let s = encode(seq);
    let sb = seq.as_bytes();
    let n = s.len();
    let none = usize::MAX;
    let mut loops = vec![];
    let mut total = 0;
    let mut ext = 0;
    let mut work: Vec<(usize, usize)> = vec![];
    let mut k = 0;
    while k < n {
        if pt[k] != none && pt[k] > k {
            let j = pt[k];
            check(&s, k, j)?;
            ext += p.ext_stem(&s, k, j);
            work.push((k, j));
            k = j + 1;
        } else { k += 1 }
    }
    loops.push(LoopTerm { kind: "exterior".into(), i: 0, j: 0, kcal: ext as f64 / 100.0 });
    total += ext;
    while let Some((i, j)) = work.pop() {
        let mut inner = vec![];
        let mut k = i + 1;
        while k < j { if pt[k] != none && pt[k] > k { inner.push((k, pt[k])); k = pt[k] + 1 } else { k += 1 } }
        for &(a, b) in &inner { check(&s, a, b)?; }
        let (kind, e) = match inner.len() {
            0 => {
                if j - i - 1 < MIN_HAIRPIN { return Err(format!("The hairpin closed by {}-{} has fewer than 3 bases.", i + 1, j + 1)) }
                ("hairpin", p.hairpin(&s, sb, i, j))
            }
            1 => {
                let (a, b) = inner[0];
                let kind = if a == i + 1 && b + 1 == j { "stack" } else if a == i + 1 || b + 1 == j { "bulge" } else { "interior" };
                (kind, p.int_loop(&s, i, j, a, b))
            }
            _ => {
                let mut e = p.ml_close(&s, i, j);
                for &(a, b) in &inner { e += p.ml_stem(&s, a, b) }
                let unpaired = (j - i - 1) - inner.iter().map(|&(a, b)| b - a + 1).sum::<usize>();
                e += p.ml_base * unpaired as i32;
                ("multiloop", e)
            }
        };
        loops.push(LoopTerm { kind: kind.into(), i: i + 1, j: j + 1, kcal: e as f64 / 100.0 });
        total += e;
        work.extend(inner);
    }
    loops.sort_by_key(|l| (l.i, l.j));
    Ok((total, loops))
}

fn check(s: &[u8], i: usize, j: usize) -> Result<(), String> {
    if ptype(s[i], s[j]) == 0 { return Err(format!("Bases {} and {} cannot pair (only A-U, G-C and G-U).", i + 1, j + 1)) }
    Ok(())
}

// ───────────────────────────────────────────────────────────── a request/response for other callers (MCP, CLI)

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FoldRequest {
    pub sequence: String,
    /// When given, the energy of this structure is reported instead of the MFE.
    pub structure: Option<String>,
}

pub fn run_request(req: &FoldRequest) -> Result<FoldResult, String> {
    match &req.structure { Some(s) if !s.trim().is_empty() => eval_rna(&req.sequence, s), _ => fold_rna(&req.sequence) }
}
