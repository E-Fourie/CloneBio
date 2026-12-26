//! Feature locations: reading and writing the INSDC feature-table location syntax, and keeping the model they map to valid.
//! Port of `main:app/js/core/location.js`.
//!
//! A feature's locations are its parts in READING ORDER: the order of the INSDC text once the outer complement( ) is undone.
//! `join(a,b)` is `[a,b]`; `complement(join(a,b))` is `[b,a]`, both minus strand; `join(a,complement(b))` is `[a,b]` with strands + and -.
//! NO CODE MAY SORT A FEATURE'S PARTS BY POSITION OR MERGE THEM; that destroys what the file said. Code that needs the bases in
//! position order sorts a copy.
//!
//! A part has positions as in `dna.rs` (0-based, half open; `from > to` is one part over the origin on a circular record).
//! The text scanner is hand written and linear, and works on UTF-16 units exactly as the JS does.

use crate::coords;
use serde::{Deserialize, Serialize};

pub const LIMIT_TEXT: usize = 256 * 1024;
pub const LIMIT_DEPTH: usize = 16;
pub const LIMIT_PARTS: usize = 10000;

/// One part of a location.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub from: i64,
    pub to: i64,
    #[serde(default)]
    pub strand: i64,
    /// `true` when `from == to`: a position between two bases, written `n^n+1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<bool>,
    /// The text had `<` before the lower number (top-strand sense, never swapped).
    #[serde(rename = "openFrom", default, skip_serializing_if = "Option::is_none")]
    pub open_from: Option<bool>,
    /// The text had `>` before the upper number.
    #[serde(rename = "openTo", default, skip_serializing_if = "Option::is_none")]
    pub open_to: Option<bool>,
    /// The start is one of the bases `from..=from_max` (0-based): `(5.9)..20` is from 4, fromMax 8.
    #[serde(rename = "fromMax", default, skip_serializing_if = "Option::is_none")]
    pub from_max: Option<i64>,
    /// The end is one of the positions `to_min..=to`: `1..(5.9)` is to 9, toMin 5.
    #[serde(rename = "toMin", default, skip_serializing_if = "Option::is_none")]
    pub to_min: Option<i64>,
    /// One base somewhere in `from..to`: `5.9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<bool>,
}

impl Part {
    pub fn new(from: i64, to: i64, strand: i64) -> Part { Part { from, to, strand, ..Part::default() } }
}

/// A note about something that could not be read or written as it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warn {
    pub code: String,
    pub message: String,
}

/// What `parse_insdc` gives back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parsed {
    #[serde(rename = "locOp")]
    pub loc_op: String,
    pub parts: Vec<Part>,
    pub remote: Option<String>,
    pub warnings: Vec<Warn>,
}

struct Fail { code: &'static str, message: String }
fn fail(code: &'static str, message: impl Into<String>) -> Fail { Fail { code, message: message.into() } }

fn is_digit(c: u16) -> bool { (48..=57).contains(&c) }
fn is_letter(c: u16) -> bool { (65..=90).contains(&c) || (97..=122).contains(&c) || c == 95 }
fn s16(u: &[u16]) -> String { String::from_utf16_lossy(u) }
fn u16s(t: &str) -> Vec<u16> { t.encode_utf16().collect() }

struct P { lt: bool, gt: bool, n: i64, hi: Option<i64> }

struct Scanner {
    s: Vec<u16>,
    i: usize,
    n: Option<i64>,
    circular: bool,
    warnings: Vec<Warn>,
    saw_order: bool,
    saw_join: bool,
    remote: bool,
    count: usize,
    capped: bool,
}

impl Scanner {
    fn at(&self, i: usize) -> u16 { self.s.get(i).copied().unwrap_or(0xFFFF) }
    fn warn(&mut self, code: &str, message: String) { self.warnings.push(Warn { code: code.into(), message }) }
    fn starts_with(&self, w: &str) -> bool {
        let u = u16s(w);
        self.s.len() >= self.i + u.len() && self.s[self.i..self.i + u.len()] == u[..]
    }

    fn num(&mut self) -> Result<i64, Fail> {
        let start = self.i;
        while self.i < self.s.len() && is_digit(self.s[self.i]) { self.i += 1 }
        if self.i == start { return Err(fail("LOC_DROPPED", format!("A number was expected at position {} of the location.", start + 1))) }
        if self.i - start > 12 { return Err(fail("LOC_RANGE", "A number in the location has too many digits.")) }
        Ok(s16(&self.s[start..self.i]).parse::<i64>().unwrap_or(0))
    }

    /// One position: n, <n, >n or (a.b)
    fn pos(&mut self) -> Result<P, Fail> {
        let mut p = P { lt: false, gt: false, n: 0, hi: None };
        if self.at(self.i) == b'<' as u16 { p.lt = true; self.i += 1 } else if self.at(self.i) == b'>' as u16 { p.gt = true; self.i += 1 }
        if self.at(self.i) == b'(' as u16 {
            self.i += 1;
            p.n = self.num()?;
            if self.at(self.i) != b'.' as u16 { return Err(fail("LOC_DROPPED", "A position range (a.b) was expected.")) }
            self.i += 1;
            let hi = self.num()?;
            p.hi = Some(hi);
            if self.at(self.i) != b')' as u16 { return Err(fail("LOC_DROPPED", "A closing bracket was expected.")) }
            self.i += 1;
            if hi < p.n { return Err(fail("LOC_RANGE", "The two numbers of a position range run backwards.")) }
        } else { p.n = self.num()? }
        Ok(p)
    }

    /// The placed part for a range element (RangeError text on `Err`).
    fn place(&self, a: &P, b: &Option<P>, kind: u8, bn: i64, strand: i64) -> Result<Part, String> {
        let n = self.n;
        let mut part;
        match kind {
            1 => {
                // site
                let bb = b.as_ref().unwrap();
                if a.hi.is_some() || bb.hi.is_some() { return Err("A site cannot use uncertain positions.".into()) }
                let r = coords::site_from_caret(a.n, bb.n, n, self.circular)?;
                part = Part { from: r.from, to: r.to, strand, site: Some(true), ..Part::default() };
            }
            2 => {
                // pick
                if a.hi.is_some() { return Err("A single-base choice a.b needs plain numbers.".into()) }
                if bn <= a.n { return Err("A single-base choice a.b runs from a lower to a higher number.".into()) }
                let r = coords::from_one_based(a.n, bn)?;
                part = Part { from: r.from, to: r.to, strand, pick: Some(true), ..Part::default() };
            }
            _ => {
                let start_min = a.n;
                let end_max = match b { Some(b) => b.hi.unwrap_or(b.n), None => a.hi.unwrap_or(a.n) };
                let r = if end_max >= start_min { coords::from_one_based(start_min, end_max)? }
                    else if self.circular || n.is_none() {
                        if start_min < 1 || end_max < 1 { return Err("Positions start at 1.".into()) }
                        coords::Range { from: start_min - 1, to: end_max }
                    } else { return Err(format!("The range {start_min}..{end_max} runs backwards on a linear record.")) };
                part = Part { from: r.from, to: r.to, strand, ..Part::default() };
                if let (Some(h), Some(_)) = (a.hi, b) { part.from_max = Some(h - 1) }
                if let Some(bb) = b { if bb.hi.is_some() { part.to_min = Some(bb.n) } }
                if b.is_none() && a.hi.is_some() { return Err("A bracketed position needs a range.".into()) }
            }
        }
        if let Some(n) = n {
            if part.from > n || part.to > n { return Err(format!("The position {} is past the end of the record ({} bases).", part.from.max(part.to), n)) }
        }
        if a.lt || b.as_ref().is_some_and(|b| b.lt) { part.open_from = Some(true) }
        if a.gt || b.as_ref().is_some_and(|b| b.gt) { part.open_to = Some(true) }
        Ok(part)
    }

    /// One range element, as local parts (0 or 1). A range that cannot be placed is reported and makes the feature remote.
    fn range(&mut self, strand: i64, foreign: bool) -> Result<Vec<Part>, Fail> {
        let a = self.pos()?;
        let mut b: Option<P> = None;
        let mut kind = 0u8; // 0 one or range, 1 site, 2 pick
        let mut bn = 0;
        if self.at(self.i) == b'.' as u16 && self.at(self.i + 1) == b'.' as u16 { self.i += 2; b = Some(self.pos()?) }
        else if self.at(self.i) == b'^' as u16 { self.i += 1; b = Some(self.pos()?); kind = 1 }
        else if self.at(self.i) == b'.' as u16 && is_digit(self.at(self.i + 1)) { self.i += 1; bn = self.num()?; b = Some(P { lt: false, gt: false, n: bn, hi: None }); kind = 2 }
        if foreign { return Ok(vec![]) }
        match self.place(&a, &b, kind, bn, strand) {
            Ok(part) => {
                self.count += 1;
                if self.count > LIMIT_PARTS {
                    if !self.capped {
                        self.capped = true;
                        self.warn("LOC_RANGE", format!("A feature with more than {LIMIT_PARTS} parts was cut to its first {LIMIT_PARTS}."));
                        self.remote = true;
                    }
                    return Ok(vec![]);
                }
                Ok(vec![part])
            }
            Err(m) => { self.warn("LOC_RANGE", m); self.remote = true; Ok(vec![]) }
        }
    }

    fn expect_close(&mut self) -> Result<(), Fail> {
        if self.at(self.i) != b')' as u16 { return Err(fail("LOC_DROPPED", "A closing bracket was expected.")) }
        self.i += 1;
        Ok(())
    }

    fn elem(&mut self, strand: i64, depth: usize) -> Result<Vec<Part>, Fail> {
        let c = self.at(self.i);
        if is_letter(c) {
            let op = if self.starts_with("complement(") { Some("complement") } else if self.starts_with("join(") { Some("join") }
                else if self.starts_with("order(") { Some("order") } else if self.starts_with("gap(") { Some("gap") } else { None };
            if let Some(op) = op {
                if depth >= LIMIT_DEPTH { return Err(fail("LOC_RANGE", format!("Locations nested deeper than {LIMIT_DEPTH} levels are not read."))) }
                self.i += op.len() + 1;
                if op == "complement" {
                    let mut inner = self.elem(-strand, depth + 1)?;
                    self.expect_close()?;
                    inner.reverse();
                    return Ok(inner);
                }
                if op == "gap" {
                    while self.i < self.s.len() && self.s[self.i] != b')' as u16 { self.i += 1 }
                    self.expect_close()?;
                    self.remote = true;
                    if !self.warnings.iter().any(|w| w.code == "LOC_REMOTE") { self.warn("LOC_REMOTE", "A gap in the location is kept as written and not drawn.".into()) }
                    return Ok(vec![]);
                }
                if op == "order" { self.saw_order = true } else { self.saw_join = true }
                let mut out = Vec::new();
                loop {
                    let items = self.elem(strand, depth + 1)?;
                    out.extend(items);
                    if self.at(self.i) == b',' as u16 { self.i += 1; continue }
                    break;
                }
                self.expect_close()?;
                return Ok(out);
            }
            // another record: ACCESSION.version:range
            let start = self.i;
            while self.i < self.s.len() && (is_letter(self.s[self.i]) || is_digit(self.s[self.i]) || self.s[self.i] == b'.' as u16) { self.i += 1 }
            if self.at(self.i) != b':' as u16 || self.i == start {
                let end = self.i.min(start + 20);
                return Err(fail("LOC_DROPPED", format!("An unknown word \"{}\" in the location.", s16(&self.s[start..end]))));
            }
            self.i += 1;
            self.range(strand, true)?;
            self.remote = true;
            if !self.warnings.iter().any(|w| w.code == "LOC_REMOTE") { self.warn("LOC_REMOTE", "A part on another record is kept as written and not drawn.".into()) }
            return Ok(vec![]);
        }
        self.range(strand, false)
    }
}

/// Location text to `{ locOp, parts, remote, warnings }`. `n` and `circular` let the reader check ranges against the record.
/// Never fails: text it cannot place gives no parts, `remote` set to the text and a warning.
pub fn parse_insdc(text: &str, n: Option<i64>, circular: bool) -> Parsed {
    let src = u16s(text);
    if src.len() > LIMIT_TEXT {
        return Parsed {
            loc_op: "join".into(), parts: vec![], remote: Some(s16(&src[..LIMIT_TEXT])),
            warnings: vec![Warn { code: "LOC_RANGE".into(), message: format!("A location longer than {LIMIT_TEXT} characters was not read.") }],
        };
    }
    // JS `s.replace(/\s+/g, '')`
    let s: Vec<u16> = src.iter().copied().filter(|&c| !char::from_u32(c as u32).is_some_and(crate::readers::is_js_ws)).collect();
    let mut sc = Scanner { s, i: 0, n, circular, warnings: vec![], saw_order: false, saw_join: false, remote: false, count: 0, capped: false };
    let len = sc.s.len();
    let res = sc.elem(1, 0).and_then(|parts| {
        if sc.i != len {
            let end = (sc.i + 20).min(len);
            return Err(fail("LOC_DROPPED", format!("Unexpected text \"{}\" in the location.", s16(&sc.s[sc.i..end]))));
        }
        Ok(parts)
    });
    match res {
        Err(e) => {
            sc.warnings.push(Warn { code: e.code.into(), message: e.message });
            Parsed { loc_op: "join".into(), parts: vec![], remote: Some(s16(&sc.s)), warnings: sc.warnings }
        }
        Ok(parts) => {
            if sc.saw_order && sc.saw_join { sc.warn("LOC_OP_MIXED", "The location mixes join and order; it is kept as order.".into()) }
            Parsed {
                loc_op: if sc.saw_order { "order".into() } else { "join".into() }, parts,
                remote: if sc.remote { Some(s16(&sc.s)) } else { None }, warnings: sc.warnings,
            }
        }
    }
}

pub fn is_site(p: &Part) -> bool { p.site == Some(true) || p.from == p.to }
fn minus(p: &Part) -> bool { p.strand < 0 }

/// A feature's parts as physical pieces in reading order: a part over the origin becomes its two pieces (for a minus part the
/// piece at the start of the sequence comes first). Flags go with the end they belong to.
pub fn physical_parts(locations: &[Part], n: i64) -> Vec<Part> {
    let mut out = Vec::new();
    for p in locations {
        if p.from > p.to {
            let mut hi = p.clone();
            hi.to = n;
            hi.open_to = None;
            hi.to_min = None;
            let mut lo = p.clone();
            lo.from = 0;
            lo.open_from = None;
            lo.from_max = None;
            if minus(p) { out.push(lo); out.push(hi) } else { out.push(hi); out.push(lo) }
        } else { out.push(p.clone()) }
    }
    out
}

fn range_text(p: &Part, n: i64, circular: bool, warnings: &mut Option<&mut Vec<Warn>>) -> String {
    if is_site(p) {
        if let Some(c) = coords::site_to_caret(p.from, n, circular) { return format!("{}^{}", c.a, c.b) }
        if let Some(w) = warnings.as_mut() {
            w.push(Warn { code: "LOC_SITE_UNWRITABLE".into(), message: "A position between bases at the very start or end of a linear record cannot be written as n^n+1; it was written as one base.".into() });
        }
        return (if p.from <= 0 { 1 } else { p.from.max(1) }).to_string();
    }
    if p.pick == Some(true) { return format!("{}.{}", p.from + 1, p.to) }
    let fuzzy = p.from_max.is_some() || p.to_min.is_some();
    let lo = format!("{}{}", if p.open_from == Some(true) { "<" } else { "" },
        match p.from_max { Some(m) => format!("({}.{})", p.from + 1, m + 1), None => (p.from + 1).to_string() });
    let hi = format!("{}{}", if p.open_to == Some(true) { ">" } else { "" },
        match p.to_min { Some(m) => format!("({}.{})", m, p.to), None => p.to.to_string() });
    if !fuzzy && p.to == p.from + 1 {
        if p.open_from == Some(true) && p.open_to == Some(true) { return format!("{lo}..{hi}") }
        return if p.open_to == Some(true) { hi } else { lo };
    }
    format!("{lo}..{hi}")
}

/// Feature (its `locOp`, `locations` and `remote`) to location text, for a record of `n` bases. `warnings`, when given, collects what
/// had to be written differently.
pub fn format_insdc(locations: &[Part], loc_op: Option<&str>, remote: Option<&str>, n: i64, circular: bool, mut warnings: Option<&mut Vec<Warn>>) -> String {
    if let Some(r) = remote { if !r.is_empty() { return r.to_string() } }
    let phys = physical_parts(locations, n);
    if phys.is_empty() { return String::new() }
    let op = if loc_op == Some("order") { "order" } else { "join" };
    let mut text = |p: &Part| range_text(p, n, circular, &mut warnings);
    if phys.iter().all(minus) {
        let inner: Vec<String> = phys.iter().rev().map(&mut text).collect();
        let body = if inner.len() > 1 { format!("{op}({})", inner.join(",")) } else { inner[0].clone() };
        return format!("complement({body})");
    }
    let each: Vec<String> = phys.iter().map(|p| if minus(p) { format!("complement({})", text(p)) } else { text(p) }).collect();
    if each.len() > 1 { format!("{op}({})", each.join(",")) } else { each[0].clone() }
}

/// What is wrong with a feature's locations, as a list of messages (empty when valid). `n` is the record length.
/// `feature_strand` is the feature's own strand. (A part whose strand is missing cannot be told from 0 here.)
pub fn validate(locations: &[Part], remote: bool, feature_strand: Option<i64>, n: i64, circular: bool) -> Vec<String> {
    let mut bad = Vec::new();
    if locations.is_empty() && !remote { bad.push("The feature has no location.".to_string()) }
    if locations.len() > LIMIT_PARTS { bad.push(format!("More than {LIMIT_PARTS} parts.")) }
    for (k, p) in locations.iter().take(LIMIT_PARTS).enumerate() {
        let at = format!("Part {}: ", k + 1);
        if p.from < 0 || p.to < 0 || p.from > n || p.to > n { bad.push(format!("{at}outside the sequence (0 to {n}).")) }
        if p.from > p.to && !circular { bad.push(format!("{at}runs over the origin on a linear record.")) }
        if p.from == n && p.to == 0 && n > 0 { bad.push(format!("{at}the whole circle must be written 0 to {n}.")) }
        if p.site == Some(true) && p.from != p.to { bad.push(format!("{at}marked as a site but has length.")) }
        if p.site != Some(true) && p.from == p.to { bad.push(format!("{at}a part with no length must be marked as a site.")) }
        if ![-1, 0, 1].contains(&p.strand) { bad.push(format!("{at}strand must be 1, -1 or 0.")) }
        if let Some(m) = p.from_max { if !(m >= p.from && m < n) { bad.push(format!("{at}fromMax is outside the sequence.")) } }
        if let Some(m) = p.to_min { if !(m <= p.to && m >= 0) { bad.push(format!("{at}toMin is outside the sequence.")) } }
    }
    if feature_strand == Some(0) && locations.iter().any(|p| p.strand != 0) { bad.push("A feature with no direction has parts with one.".into()) }
    bad
}

/// The same part, mirrored in a sequence of `total` bases (a reverse-complement copy).
pub fn flip_part(p: &Part, total: i64) -> Part {
    let mut q = p.clone();
    q.from = total - p.to;
    q.to = total - p.from;
    q.strand = if p.strand != 0 { -p.strand } else { 0 };
    q.open_from = None;
    q.open_to = None;
    q.from_max = None;
    q.to_min = None;
    if p.open_to == Some(true) { q.open_from = Some(true) }
    if p.open_from == Some(true) { q.open_to = Some(true) }
    if let Some(m) = p.to_min { q.from_max = Some(total - m) }
    if let Some(m) = p.from_max { q.to_min = Some(total - m) }
    q
}
/// The same part, moved `d` bases along.
pub fn shift_part(p: &Part, d: i64) -> Part {
    let mut q = p.clone();
    q.from = p.from + d;
    q.to = p.to + d;
    if let Some(m) = p.from_max { q.from_max = Some(m + d) }
    if let Some(m) = p.to_min { q.to_min = Some(m + d) }
    q
}
/// Keeps bases `[lo, hi)` of a part that does not run over the origin and puts them at `new_from`. A side that is cut becomes a
/// partial end (`openFrom` or `openTo`) and loses its uncertain-position hint; a side that is kept keeps its flag and hint, moved along.
pub fn cut_part(ph: &Part, lo: i64, hi: i64, new_from: i64) -> Part {
    let mut q = ph.clone();
    q.from = new_from;
    q.to = new_from + hi - lo;
    let delta = new_from - lo;
    if lo > ph.from { q.open_from = Some(true); q.from_max = None } else if let Some(m) = q.from_max { q.from_max = Some(m + delta) }
    if hi < ph.to { q.open_to = Some(true); q.to_min = None } else if let Some(m) = q.to_min { q.to_min = Some(m + delta) }
    if lo > ph.from || hi < ph.to { q.pick = None }
    q
}
/// Removes the uncertain-position hints (`fromMax`, `toMin`, `pick`).
pub fn drop_hints(p: &mut Part) -> &mut Part { p.from_max = None; p.to_min = None; p.pick = None; p }
