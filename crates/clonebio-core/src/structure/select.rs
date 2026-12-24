//! An atom selection language.
//!
//! ```text
//! chain A and resi 10-50 and name CA        polymer and not solvent         within 5 of organic      byres (resn HEM around 4)
//! helix or sheet                            resn ALA+GLY and not backbone   b > 40 and elem C       sele and not name H*
//! ```
//!
//! Atom properties: `name resn resi chain elem alt id index b q ss` (short forms `n. r. i. c. e.`), each with `+`-separated values
//! (`name CA+CB`, `resi 10-20+25`, wildcards `*` `?`); `b` and `q` take a comparison (`b > 20`, `q = 1`).
//! Keywords: `all none polymer protein nucleic organic inorganic solvent water metals hydrogen backbone sidechain helix sheet loop hetatm`.
//! Operators: `not` (`!`), `and` (`&`), `or` (`|`), parentheses, `within N of X`, `X within N of Y`, `X around N`, `X expand N`, `byres X`, `bychain X`,
//! `neighbor X`. A bare name that is not a keyword is looked up as a named selection (`sele`, `lig`) or object.
use super::geom::*;
use super::model::*;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Cmp { Lt, Le, Gt, Ge, Eq, Ne }

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    All, None,
    Not(Box<Expr>), And(Box<Expr>, Box<Expr>), Or(Box<Expr>, Box<Expr>),
    Name(Vec<String>), Resn(Vec<String>), Chain(Vec<String>), Elem(Vec<String>), Alt(Vec<String>),
    Resi(Vec<(i32, char, i32, char)>), Id(Vec<(i64, i64)>), Index(Vec<(i64, i64)>),
    Bfac(Cmp, f64), Occ(Cmp, f64),
    Polymer, Protein, Nucleic, Organic, Inorganic, Solvent, Metals, Hydrogen, Backbone, Sidechain, Helix, Sheet, Loop, Hetatm,
    Within(f64, Box<Expr>), Around(Box<Expr>, f64), Expand(Box<Expr>, f64),
    Byres(Box<Expr>), Bychain(Box<Expr>), Neighbor(Box<Expr>),
    Named(String),
}

// ───────────────────────── lexer and parser

#[derive(Clone, Debug, PartialEq)]
enum Tok { LP, RP, Not, And, Or, Cmp(Cmp), Word(String) }

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() { i += 1; continue }
        match ch {
            '(' => { out.push(Tok::LP); i += 1 }
            ')' => { out.push(Tok::RP); i += 1 }
            '!' if c.get(i + 1) != Some(&'=') => { out.push(Tok::Not); i += 1 }
            '&' => { out.push(Tok::And); i += 1 }
            '|' => { out.push(Tok::Or); i += 1 }
            '<' | '>' | '=' | '!' => {
                let two = c.get(i + 1) == Some(&'=');
                let t = match (ch, two) { ('<', true) => Cmp::Le, ('<', false) => Cmp::Lt, ('>', true) => Cmp::Ge, ('>', false) => Cmp::Gt, ('=', _) => Cmp::Eq, ('!', _) => Cmp::Ne, _ => unreachable!() };
                i += if two || (ch == '=' && c.get(i + 1) == Some(&'=')) { 2 } else { 1 };
                out.push(Tok::Cmp(t));
            }
            _ => {
                let mut j = i;
                while j < c.len() && !c[j].is_whitespace() && !matches!(c[j], '(' | ')' | '&' | '|' | '<' | '>' | '=') { j += 1 }
                // a trailing ! belongs to nothing; a '!' inside a word is part of it only at the start
                let w: String = c[i..j].iter().collect();
                if w.is_empty() { return Err(format!("Unexpected '{ch}' in the selection.")) }
                out.push(Tok::Word(w));
                i = j;
            }
        }
    }
    Ok(out)
}

struct P { t: Vec<Tok>, i: usize }

fn lower(w: &str) -> String { w.to_ascii_lowercase() }

impl P {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i) }
    fn peek_word(&self) -> Option<String> { match self.peek() { Some(Tok::Word(w)) => Some(lower(w)), _ => None } }
    fn next(&mut self) -> Option<Tok> { let t = self.t.get(self.i).cloned(); self.i += 1; t }
    fn or(&mut self) -> Result<Expr, String> {
        let mut l = self.and()?;
        loop {
            if matches!(self.peek(), Some(Tok::Or)) || self.peek_word().as_deref() == Some("or") { self.i += 1; let r = self.and()?; l = Expr::Or(Box::new(l), Box::new(r)); } else { return Ok(l) }
        }
    }
    fn and(&mut self) -> Result<Expr, String> {
        let mut l = self.not()?;
        loop {
            if matches!(self.peek(), Some(Tok::And)) || self.peek_word().as_deref() == Some("and") { self.i += 1; let r = self.not()?; l = Expr::And(Box::new(l), Box::new(r)); }
            else { return Ok(l) }
        }
    }
    fn not(&mut self) -> Result<Expr, String> {
        if matches!(self.peek(), Some(Tok::Not)) || self.peek_word().as_deref() == Some("not") { self.i += 1; let e = self.not()?; return Ok(Expr::Not(Box::new(e))) }
        self.postfix()
    }
    fn number(&mut self, what: &str) -> Result<f64, String> {
        match self.next() { Some(Tok::Word(w)) => w.parse().map_err(|_| format!("Expected a number after {what}, found '{w}'.")), _ => Err(format!("Expected a number after {what}.")) }
    }
    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        loop {
            match self.peek_word().as_deref() {
                Some("around") | Some("a.") => { self.i += 1; let r = self.number("around")?; e = Expr::Around(Box::new(e), r) }
                Some("expand") | Some("x.") => { self.i += 1; let r = self.number("expand")?; e = Expr::Expand(Box::new(e), r) }
                Some("within") | Some("w.") => {
                    self.i += 1;
                    let r = self.number("within")?;
                    if self.peek_word().as_deref() != Some("of") { return Err("Expected 'of' after 'within N'.".into()) }
                    self.i += 1;
                    let rhs = self.not()?;
                    e = Expr::And(Box::new(e), Box::new(Expr::Within(r, Box::new(rhs))));
                }
                _ => return Ok(e),
            }
        }
    }
    fn list(&mut self, what: &str) -> Result<Vec<String>, String> {
        match self.next() {
            Some(Tok::Word(w)) => Ok(w.split('+').filter(|x| !x.is_empty()).map(|x| x.trim_matches('"').to_string()).collect()),
            _ => Err(format!("Expected a value after '{what}'.")),
        }
    }
    fn cmp_value(&mut self, what: &str) -> Result<(Cmp, f64), String> {
        let op = match self.peek() { Some(Tok::Cmp(c)) => { let c = c.clone(); self.i += 1; c } _ => Cmp::Eq };
        let v = self.number(what)?;
        Ok((op, v))
    }
    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            None => Err("The selection ends where an expression was expected.".into()),
            Some(Tok::LP) => { let e = self.or()?; match self.next() { Some(Tok::RP) => Ok(e), _ => Err("Missing ')' in the selection.".into()) } }
            Some(Tok::Word(w)) if w.starts_with('/') => path_expr(&w),
            Some(Tok::Word(w)) => {
                let k = lower(&w);
                Ok(match k.as_str() {
                    "all" | "*" => Expr::All, "none" => Expr::None,
                    "polymer" | "poly" => Expr::Polymer,
                    "polymer.protein" | "protein" | "prot" => Expr::Protein,
                    "polymer.nucleic" | "nucleic" | "nuc" => Expr::Nucleic,
                    "organic" | "org." => Expr::Organic, "inorganic" | "inorg." => Expr::Inorganic,
                    "solvent" | "water" | "sol." | "hoh" => Expr::Solvent, "metals" | "metal" => Expr::Metals,
                    "hydrogen" | "hydro" | "h." | "hydrogens" => Expr::Hydrogen, "backbone" | "bb." | "bb" => Expr::Backbone, "sidechain" | "sc." | "sc" => Expr::Sidechain,
                    "helix" | "helices" => Expr::Helix, "sheet" | "strand" | "strands" => Expr::Sheet, "loop" | "coil" => Expr::Loop, "hetatm" | "het" => Expr::Hetatm,
                    "not" | "and" | "or" | "of" | "around" | "expand" => return Err(format!("'{w}' is in the wrong place in the selection.")),
                    "name" | "n." => Expr::Name(self.list("name")?),
                    "resn" | "resname" | "r." => Expr::Resn(self.list("resn")?.into_iter().map(|x| x.to_ascii_uppercase()).collect()),
                    "chain" | "c." => Expr::Chain(self.list("chain")?),
                    "elem" | "element" | "e." => Expr::Elem(self.list("elem")?.into_iter().map(|x| x.to_ascii_uppercase()).collect()),
                    "alt" => Expr::Alt(self.list("alt")?),
                    "resi" | "resid" | "i." => {
                        let l = self.list("resi")?;
                        let mut v = vec![];
                        for p in l { v.push(parse_resi_range(&p)?) }
                        Expr::Resi(v)
                    }
                    "id" | "index" | "idx." => {
                        let l = self.list(&k)?;
                        let mut v = vec![];
                        for p in l {
                            let (a, b) = match p.split_once(['-', ':']) { Some((a, b)) if !a.is_empty() => (a, b), _ => (p.as_str(), p.as_str()) };
                            v.push((a.parse::<i64>().map_err(|_| format!("'{p}' is not a number range."))?, b.parse::<i64>().map_err(|_| format!("'{p}' is not a number range."))?));
                        }
                        if k == "id" { Expr::Id(v) } else { Expr::Index(v) }
                    }
                    "b" => { let (c, v) = self.cmp_value("b")?; Expr::Bfac(c, v) }
                    "q" => { let (c, v) = self.cmp_value("q")?; Expr::Occ(c, v) }
                    "ss" => {
                        let l = self.list("ss")?;
                        let mut e: Option<Expr> = None;
                        for x in l { let one = match x.to_ascii_lowercase().as_str() { "h" => Expr::Helix, "s" => Expr::Sheet, "l" | "" => Expr::Loop, o => return Err(format!("ss '{o}' is not H, S or L.")) }; e = Some(match e { Some(p) => Expr::Or(Box::new(p), Box::new(one)), None => one }) }
                        e.unwrap_or(Expr::None)
                    }
                    "byres" | "br." => Expr::Byres(Box::new(self.not()?)),
                    "bychain" | "bc." => Expr::Bychain(Box::new(self.not()?)),
                    "neighbor" | "nbr." | "bound_to" | "bto." => Expr::Neighbor(Box::new(self.not()?)),
                    "within" | "w." => {
                        let r = self.number("within")?;
                        if self.peek_word().as_deref() != Some("of") { return Err("Expected 'of' after 'within N'.".into()) }
                        self.i += 1;
                        Expr::Within(r, Box::new(self.not()?))
                    }
                    _ => Expr::Named(w),
                })
            }
            Some(t) => Err(format!("Unexpected {t:?} in the selection.")),
        }
    }
}

/// The path form: `/object/segi/chain/resi/name`, also `/object/chain/resi/name` and `/chain/resi/name`; empty or `*` segments match anything,
/// a residue segment may be `resn`resi`.
fn path_expr(w: &str) -> Result<Expr, String> {
    let segs: Vec<&str> = w[1..].split('/').collect();
    let (obj, chain, resi, name) = match segs.len() {
        5 => (segs[0], segs[2], segs[3], segs[4]),
        4 => (segs[0], segs[1], segs[2], segs[3]),
        3 => ("", segs[0], segs[1], segs[2]),
        _ => return Err(format!("'{w}' is not a path like /object//A/10/CA.")),
    };
    let mut parts: Vec<Expr> = vec![];
    let any = |s: &str| s.is_empty() || s == "*";
    if !any(obj) { parts.push(Expr::Named(obj.to_string())) }
    if !any(chain) { parts.push(Expr::Chain(chain.split('+').map(|x| x.to_string()).collect())) }
    if !any(resi) {
        let (resn, num) = match resi.split_once('`') { Some((a, b)) => (Some(a), b), None => (None, resi) };
        if let Some(r) = resn { if !any(r) { parts.push(Expr::Resn(r.split('+').map(|x| x.to_ascii_uppercase()).collect())) } }
        if !any(num) { let mut v = vec![]; for p in num.split('+') { v.push(parse_resi_range(p)?) } parts.push(Expr::Resi(v)) }
    }
    if !any(name) { parts.push(Expr::Name(name.split('+').map(|x| x.to_string()).collect())) }
    let mut it = parts.into_iter();
    let first = it.next().unwrap_or(Expr::All);
    Ok(it.fold(first, |a, b| Expr::And(Box::new(a), Box::new(b))))
}

fn parse_resi_range(p: &str) -> Result<(i32, char, i32, char), String> {
    let bad = || format!("'{p}' is not a residue number or range.");
    // split a range at '-' or ':' that is not the first character
    let split = p.char_indices().skip(1).find(|(i, c)| (*c == '-' || *c == ':') && p.is_char_boundary(*i)).map(|(i, _)| i);
    let (a, b) = match split { Some(i) => (&p[..i], &p[i + 1..]), None => (p, p) };
    let one = |t: &str| -> Result<(i32, char), String> {
        let t = t.trim();
        let (num, ic) = match t.chars().last() { Some(c) if c.is_ascii_alphabetic() => (&t[..t.len() - 1], c), _ => (t, ' ') };
        Ok((num.parse::<i32>().map_err(|_| bad())?, ic))
    };
    let (x, xi) = one(a)?;
    let (y, yi) = one(b)?;
    Ok((x, xi, y, yi))
}

/// Parses a selection expression.
pub fn parse(text: &str) -> Result<Expr, String> {
    let t = lex(text)?;
    if t.is_empty() { return Err("The selection is empty.".into()) }
    let mut p = P { t, i: 0 };
    let e = p.or()?;
    if p.i < p.t.len() { return Err(format!("Unexpected {:?} after the end of the selection.", p.t[p.i])) }
    Ok(e)
}

// ───────────────────────── evaluation

/// What a selection is evaluated against: one model's atoms, their residues and secondary structure, optional bonds, and named selections.
pub struct SelCtx<'a> {
    pub atoms: &'a [Atom],
    pub residues: Vec<Residue>,
    res_of: Vec<u32>,
    /// 'H' 'E' 'C' per residue.
    pub ss: Vec<char>,
    pub bonds: &'a [(u32, u32)],
    pub named: HashMap<String, Vec<bool>>,
}

impl<'a> SelCtx<'a> {
    pub fn new(atoms: &'a [Atom], ss: Vec<char>, bonds: &'a [(u32, u32)]) -> SelCtx<'a> {
        let residues = residues(atoms);
        let mut res_of = vec![0u32; atoms.len()];
        for (i, r) in residues.iter().enumerate() { for a in r.start..r.end { res_of[a] = i as u32 } }
        let ss = if ss.len() == residues.len() { ss } else { vec!['C'; residues.len()] };
        SelCtx { atoms, residues, res_of, ss, bonds, named: HashMap::new() }
    }
    pub fn is_polymer_res(&self, r: usize) -> bool { let rr = &self.residues[r]; !rr.hetero || is_amino(&rr.name) || is_nucleotide(&rr.name) }
}

fn wild(pat: &str, s: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pat.to_ascii_uppercase().chars().collect(), s.to_ascii_uppercase().chars().collect());
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => (0..=t.len()).any(|k| go(&p[1..], &t[k..])),
            Some('?') => !t.is_empty() && go(&p[1..], &t[1..]),
            Some(c) => t.first() == Some(c) && go(&p[1..], &t[1..]),
        }
    }
    go(&p, &t)
}
fn cmp(op: &Cmp, a: f64, b: f64) -> bool { match op { Cmp::Lt => a < b, Cmp::Le => a <= b, Cmp::Gt => a > b, Cmp::Ge => a >= b, Cmp::Eq => (a - b).abs() < 1e-9, Cmp::Ne => (a - b).abs() >= 1e-9 } }

const PROT_BB: [&str; 5] = ["N", "CA", "C", "O", "OXT"];
const NUC_BB: [&str; 11] = ["P", "OP1", "OP2", "O1P", "O2P", "O5'", "C5'", "C4'", "O4'", "C3'", "O3'"];

fn near(ctx: &SelCtx, src: &[bool], r: f64) -> Vec<bool> {
    // atoms with any source atom within r
    let n = ctx.atoms.len();
    let cell = r.max(0.5);
    let key = |p: V3| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
    for i in 0..n { if src[i] { grid.entry(key(ctx.atoms[i].pos)).or_default().push(i as u32) } }
    let r2 = r * r;
    (0..n).map(|i| {
        let p = ctx.atoms[i].pos;
        let (cx, cy, cz) = key(p);
        for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Some(l) = grid.get(&(cx + dx, cy + dy, cz + dz)) { if l.iter().any(|&j| dist2(p, ctx.atoms[j as usize].pos) <= r2) { return true } }
        } } }
        false
    }).collect()
}

pub fn eval(e: &Expr, c: &SelCtx) -> Result<Vec<bool>, String> {
    let n = c.atoms.len();
    let by_atom = |f: &dyn Fn(&Atom) -> bool| -> Vec<bool> { c.atoms.iter().map(f).collect() };
    let by_res = |f: &dyn Fn(usize) -> bool| -> Vec<bool> { (0..n).map(|i| f(c.res_of[i] as usize)).collect() };
    Ok(match e {
        Expr::All => vec![true; n],
        Expr::None => vec![false; n],
        Expr::Not(x) => eval(x, c)?.into_iter().map(|b| !b).collect(),
        Expr::And(a, b) => { let (x, y) = (eval(a, c)?, eval(b, c)?); x.iter().zip(&y).map(|(p, q)| *p && *q).collect() }
        Expr::Or(a, b) => { let (x, y) = (eval(a, c)?, eval(b, c)?); x.iter().zip(&y).map(|(p, q)| *p || *q).collect() }
        Expr::Name(l) => by_atom(&|a| l.iter().any(|p| wild(p, &a.name))),
        Expr::Resn(l) => by_atom(&|a| l.iter().any(|p| wild(p, &a.res_name))),
        Expr::Chain(l) => by_atom(&|a| l.iter().any(|p| wild(p, &a.chain) || (a.chain.is_empty() && p == "''"))),
        Expr::Elem(l) => by_atom(&|a| l.iter().any(|p| wild(p, &a.element))),
        Expr::Alt(l) => by_atom(&|a| l.iter().any(|p| if a.alt == ' ' { p == "''" || p.is_empty() } else { p.starts_with(a.alt) })),
        Expr::Resi(l) => by_atom(&|a| l.iter().any(|(x, xi, y, yi)| {
            if x == y && *xi != ' ' { a.res_seq == *x && a.icode == *xi } else { (a.res_seq, a.icode) >= (*x, *xi) && (a.res_seq, a.icode) <= (*y, if *yi == ' ' { '~' } else { *yi }) }
        })),
        Expr::Id(l) => by_atom(&|a| l.iter().any(|(x, y)| (a.serial as i64) >= *x && (a.serial as i64) <= *y)),
        Expr::Index(l) => (0..n).map(|i| l.iter().any(|(x, y)| (i as i64 + 1) >= *x && (i as i64 + 1) <= *y)).collect(),
        Expr::Bfac(op, v) => by_atom(&|a| cmp(op, a.bfac as f64, *v)),
        Expr::Occ(op, v) => by_atom(&|a| cmp(op, a.occ as f64, *v)),
        Expr::Polymer => by_res(&|r| c.is_polymer_res(r)),
        Expr::Protein => by_res(&|r| is_amino(&c.residues[r].name) && c.is_polymer_res(r)),
        Expr::Nucleic => by_res(&|r| is_nucleotide(&c.residues[r].name)),
        Expr::Solvent => by_res(&|r| is_water(&c.residues[r].name)),
        Expr::Metals => by_atom(&|a| a.hetero && is_metal(&a.element)),
        Expr::Organic => by_res(&|r| { let rr = &c.residues[r]; !c.is_polymer_res(r) && !is_water(&rr.name) && c.atoms[rr.start..rr.end].iter().any(|a| a.element == "C") }),
        Expr::Inorganic => by_res(&|r| { let rr = &c.residues[r]; !c.is_polymer_res(r) && !is_water(&rr.name) && !c.atoms[rr.start..rr.end].iter().any(|a| a.element == "C") }),
        Expr::Hydrogen => by_atom(&|a| a.element == "H" || a.element == "D"),
        Expr::Hetatm => by_atom(&|a| a.hetero),
        Expr::Backbone => (0..n).map(|i| { let r = c.res_of[i] as usize; let a = &c.atoms[i]; (is_amino(&c.residues[r].name) && PROT_BB.contains(&a.name.as_str())) || (is_nucleotide(&c.residues[r].name) && NUC_BB.contains(&a.name.as_str())) }).collect(),
        Expr::Sidechain => (0..n).map(|i| { let r = c.res_of[i] as usize; let a = &c.atoms[i]; let pol = is_amino(&c.residues[r].name) || is_nucleotide(&c.residues[r].name); pol && !PROT_BB.contains(&a.name.as_str()) && !NUC_BB.contains(&a.name.as_str()) && a.element != "H" }).collect(),
        Expr::Helix => by_res(&|r| c.ss[r] == 'H'),
        Expr::Sheet => by_res(&|r| c.ss[r] == 'E'),
        Expr::Loop => by_res(&|r| c.ss[r] == 'C' && c.is_polymer_res(r) && !is_water(&c.residues[r].name)),
        Expr::Within(r, x) => { let s = eval(x, c)?; near(c, &s, *r) }
        Expr::Around(x, r) => { let s = eval(x, c)?; near(c, &s, *r).into_iter().zip(s).map(|(a, b)| a && !b).collect() }
        Expr::Expand(x, r) => { let s = eval(x, c)?; near(c, &s, *r) }
        Expr::Byres(x) => {
            let s = eval(x, c)?;
            let mut hit = vec![false; c.residues.len()];
            for i in 0..n { if s[i] { hit[c.res_of[i] as usize] = true } }
            by_res(&|r| hit[r])
        }
        Expr::Bychain(x) => {
            let s = eval(x, c)?;
            let chains: Vec<&str> = (0..n).filter(|&i| s[i]).map(|i| c.atoms[i].chain.as_str()).collect();
            by_atom(&|a| chains.contains(&a.chain.as_str()))
        }
        Expr::Neighbor(x) => {
            let s = eval(x, c)?;
            let mut out = vec![false; n];
            for &(a, b) in c.bonds { if s[a as usize] { out[b as usize] = true } if s[b as usize] { out[a as usize] = true } }
            out
        }
        Expr::Named(w) => match c.named.get(w).or_else(|| c.named.get(&w.to_ascii_lowercase())) {
            Some(m) if m.len() == n => m.clone(),
            Some(_) => return Err(format!("The selection '{w}' belongs to another object.")),
            None => return Err(format!("'{w}' is not a keyword, a property or the name of a selection.")),
        },
    })
}

/// Parse and evaluate in one step.
pub fn select(text: &str, c: &SelCtx) -> Result<Vec<bool>, String> { eval(&parse(text)?, c) }
