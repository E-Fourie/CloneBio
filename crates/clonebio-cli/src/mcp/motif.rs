//! `construct_search_motif`: search a record for an IUPAC nucleotide motif (with mismatches), a regular expression (a small, bounded
//! engine written here: no dependency, a step budget, so a hostile pattern cannot hang the server) or a protein motif (a regular
//! expression or a PROSITE-style pattern, on a protein record or on the six-frame translation of a DNA record).
//! The PROSITE pattern syntax is the published one (https://prosite.expasy.org/prosuser.html); no pattern data is included.
use super::registry::{Ctx, ToolDef};
use super::sandbox::err;
use super::tools::*;
use clonebio_core::{aacodes, dna, find};
use serde_json::{json, Value};

// ───────────────────────────── a small regular-expression engine ─────────────────────────────
#[derive(Clone, Debug)]
enum Inst { Byte(u8), Any, Class(Box<[bool; 256]>), Split(usize, usize), Jmp(usize), Bol, Eol, Match }

#[derive(Debug, Clone)]
enum Node { Empty, Byte(u8), Any, Class(Box<[bool; 256]>), Cat(Vec<Node>), Alt(Vec<Node>), Rep(Box<Node>, usize, Option<usize>, bool), Bol, Eol }

const MAX_PROG: usize = 20_000;
const MAX_REPEAT: usize = 500;

struct Parser<'a> { s: &'a [u8], i: usize }
impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> { self.s.get(self.i).copied() }
    fn alt(&mut self) -> Result<Node, String> {
        let mut alts = vec![self.cat()?];
        while self.peek() == Some(b'|') { self.i += 1; alts.push(self.cat()?) }
        Ok(if alts.len() == 1 { alts.pop().unwrap() } else { Node::Alt(alts) })
    }
    fn cat(&mut self) -> Result<Node, String> {
        let mut v = vec![];
        while let Some(c) = self.peek() { if c == b'|' || c == b')' { break } v.push(self.rep()?) }
        Ok(if v.is_empty() { Node::Empty } else if v.len() == 1 { v.pop().unwrap() } else { Node::Cat(v) })
    }
    fn num(&mut self) -> Option<usize> {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) { self.i += 1 }
        if st == self.i { None } else { std::str::from_utf8(&self.s[st..self.i]).ok()?.parse().ok() }
    }
    fn rep(&mut self) -> Result<Node, String> {
        let mut a = self.atom()?;
        loop {
            let (lo, hi) = match self.peek() {
                Some(b'*') => { self.i += 1; (0, None) }
                Some(b'+') => { self.i += 1; (1, None) }
                Some(b'?') => { self.i += 1; (0, Some(1)) }
                Some(b'{') => {
                    let save = self.i;
                    self.i += 1;
                    let Some(lo) = self.num() else { self.i = save; return Err("A { must start a repeat such as {3} or {2,5}.".into()) };
                    let hi = if self.peek() == Some(b',') { self.i += 1; if self.peek() == Some(b'}') { None } else { Some(self.num().ok_or("Bad repeat count.")?) } } else { Some(lo) };
                    if self.peek() != Some(b'}') { return Err("A repeat must end with }.".into()) }
                    self.i += 1;
                    if lo > MAX_REPEAT || hi.is_some_and(|h| h > MAX_REPEAT || h < lo) { return Err(format!("Repeat counts must be at most {MAX_REPEAT} and min <= max.")) }
                    (lo, hi)
                }
                _ => return Ok(a),
            };
            let lazy = if self.peek() == Some(b'?') { self.i += 1; true } else { false };
            a = Node::Rep(Box::new(a), lo, hi, lazy);
        }
    }
    fn atom(&mut self) -> Result<Node, String> {
        let c = self.peek().ok_or("The pattern ended where a letter was expected.")?;
        self.i += 1;
        match c {
            b'(' => {
                if self.s[self.i..].starts_with(b"?:") { self.i += 2 } else if self.peek() == Some(b'?') { return Err("Only plain and (?:...) groups are supported (no look-around or named groups).".into()) }
                let n = self.alt()?;
                if self.peek() != Some(b')') { return Err("A group is missing its closing parenthesis.".into()) }
                self.i += 1;
                Ok(n)
            }
            b')' => Err("Unmatched closing parenthesis.".into()),
            b'.' => Ok(Node::Any),
            b'^' => Ok(Node::Bol),
            b'$' => Ok(Node::Eol),
            b'[' => {
                let neg = if self.peek() == Some(b'^') { self.i += 1; true } else { false };
                let mut set = [false; 256];
                let mut first = true;
                loop {
                    let c = self.peek().ok_or("A [ class is missing its ].")?;
                    self.i += 1;
                    if c == b']' && !first { break }
                    first = false;
                    let lo = if c == b'\\' { let e = self.peek().ok_or("A backslash ends the pattern.")?; self.i += 1; e } else { c };
                    if self.peek() == Some(b'-') && self.s.get(self.i + 1).is_some_and(|x| *x != b']') {
                        let hi = self.s[self.i + 1];
                        self.i += 2;
                        if hi < lo { return Err("A class range runs backwards.".into()) }
                        for x in lo..=hi { set[x as usize] = true }
                    } else { set[lo as usize] = true }
                }
                if neg { for b in set.iter_mut() { *b = !*b } }
                Ok(Node::Class(Box::new(set)))
            }
            b'\\' => { let e = self.peek().ok_or("A backslash ends the pattern.")?; self.i += 1; if e.is_ascii_alphanumeric() { Err(format!("\\{} is not supported; write the letters themselves (or a [class]).", e as char)) } else { Ok(Node::Byte(e)) } }
            b'*' | b'+' | b'?' | b'{' => Err(format!("Nothing to repeat before {}.", c as char)),
            _ => Ok(Node::Byte(c.to_ascii_uppercase())),
        }
    }
}

fn emit(n: &Node, p: &mut Vec<Inst>) -> Result<(), String> {
    if p.len() > MAX_PROG { return Err("The pattern is too large once its repeats are expanded.".into()) }
    match n {
        Node::Empty => {}
        Node::Byte(b) => p.push(Inst::Byte(*b)),
        Node::Any => p.push(Inst::Any),
        Node::Class(c) => p.push(Inst::Class(c.clone())),
        Node::Bol => p.push(Inst::Bol),
        Node::Eol => p.push(Inst::Eol),
        Node::Cat(v) => for x in v { emit(x, p)? },
        Node::Alt(v) => {
            let mut jumps = vec![];
            for (k, x) in v.iter().enumerate() {
                if k + 1 < v.len() {
                    let sp = p.len();
                    p.push(Inst::Split(sp + 1, 0));
                    emit(x, p)?;
                    jumps.push(p.len());
                    p.push(Inst::Jmp(0));
                    let next = p.len();
                    p[sp] = Inst::Split(sp + 1, next);
                } else { emit(x, p)? }
            }
            let end = p.len();
            for j in jumps { p[j] = Inst::Jmp(end) }
        }
        Node::Rep(x, lo, hi, lazy) => {
            for _ in 0..*lo { emit(x, p)? }
            match hi {
                None => {
                    let sp = p.len();
                    p.push(Inst::Split(0, 0));
                    emit(x, p)?;
                    p.push(Inst::Jmp(sp));
                    let end = p.len();
                    p[sp] = if *lazy { Inst::Split(end, sp + 1) } else { Inst::Split(sp + 1, end) };
                }
                Some(h) => {
                    let mut splits = vec![];
                    for _ in *lo..*h { splits.push(p.len()); p.push(Inst::Split(0, 0)); emit(x, p)?; }
                    let end = p.len();
                    for s in splits { p[s] = if *lazy { Inst::Split(end, s + 1) } else { Inst::Split(s + 1, end) } }
                }
            }
        }
    }
    Ok(())
}

pub struct Regex { prog: Vec<Inst> }
impl Regex {
    pub fn new(pattern: &str) -> Result<Regex, String> {
        if pattern.is_empty() || pattern.len() > 500 { return Err("The pattern must be 1 to 500 characters.".into()) }
        let mut ps = Parser { s: pattern.as_bytes(), i: 0 };
        let ast = ps.alt()?;
        if ps.i < ps.s.len() { return Err("Unmatched closing parenthesis.".into()) }
        let mut prog = vec![];
        emit(&ast, &mut prog)?;
        prog.push(Inst::Match);
        if prog.len() > MAX_PROG { return Err("The pattern is too large once its repeats are expanded.".into()) }
        Ok(Regex { prog })
    }
    /// The end of the first (highest-priority) match starting exactly at `at`, or None. `Err` when the step budget runs out.
    fn match_at(&self, text: &[u8], at: usize, budget: &mut u64) -> Result<Option<usize>, ()> {
        let mut stack: Vec<(usize, usize)> = vec![(0, at)];
        while let Some((mut pc, mut i)) = stack.pop() {
            loop {
                if *budget == 0 { return Err(()) }
                *budget -= 1;
                match &self.prog[pc] {
                    Inst::Match => return Ok(Some(i)),
                    Inst::Byte(b) => { if i < text.len() && text[i] == *b { pc += 1; i += 1 } else { break } }
                    Inst::Any => { if i < text.len() { pc += 1; i += 1 } else { break } }
                    Inst::Class(c) => { if i < text.len() && c[text[i] as usize] { pc += 1; i += 1 } else { break } }
                    Inst::Bol => { if i == 0 { pc += 1 } else { break } }
                    Inst::Eol => { if i == text.len() { pc += 1 } else { break } }
                    Inst::Jmp(t) => pc = *t,
                    Inst::Split(a, b) => { stack.push((*b, i)); pc = *a }
                }
            }
        }
        Ok(None)
    }
    /// Matches as (start, end), end exclusive, never empty. `overlaps`: report every start; otherwise continue after each match.
    pub fn find_all(&self, text: &[u8], overlaps: bool, budget: u64) -> Result<Vec<(usize, usize)>, String> {
        let (mut out, mut i, mut b) = (vec![], 0usize, budget);
        while i < text.len() {
            match self.match_at(text, i, &mut b) {
                Err(()) => return Err("The pattern took too many steps on this sequence (a backtracking pattern). Make it more specific.".into()),
                Ok(Some(e)) if e > i => { out.push((i, e)); i = if overlaps { i + 1 } else { e } }
                _ => i += 1,
            }
        }
        Ok(out)
    }
}

/// A PROSITE pattern (`[AC]-x-V-x(4)-{ED}.`, `<A-x-[ST](2)-x(0,2)-G>`) as a regular expression in the syntax above.
pub fn prosite_to_regex(p: &str) -> Result<String, String> {
    let p = p.trim().trim_end_matches('.').trim();
    if p.is_empty() { return Err("The pattern is empty.".into()) }
    let mut out = String::new();
    let items: Vec<&str> = p.split('-').collect();
    for (k, raw) in items.iter().enumerate() {
        let mut it = raw.trim().to_string();
        if it.is_empty() { return Err("An empty element (two dashes in a row).".into()) }
        // the repeat count ends the element: (n) or (n,m)
        let mut count = String::new();
        if let Some(open) = it.rfind('(') {
            if !it.ends_with(')') { return Err(format!("Element {it}: a repeat must end with ).")) }
            let inner = &it[open + 1..it.len() - 1];
            let (lo, hi) = match inner.split_once(',') { Some((a, b)) => (a, Some(b)), None => (inner, None) };
            if lo.is_empty() || !lo.bytes().all(|c| c.is_ascii_digit()) || hi.is_some_and(|h| h.is_empty() || !h.bytes().all(|c| c.is_ascii_digit())) { return Err(format!("Element {it}: the repeat must be (n) or (n,m).")) }
            count = match hi { Some(h) => format!("{{{lo},{h}}}"), None => format!("{{{lo}}}") };
            it.truncate(open);
        }
        let mut lead = String::new();
        let mut trail = String::new();
        if k == 0 && it.starts_with('<') { lead.push('^'); it.remove(0); }
        if k + 1 == items.len() && it.ends_with('>') && !it.starts_with('[') { trail.push('$'); it.pop(); }
        let body = if it == "x" { ".".to_string() }
            else if it.len() == 1 && it.as_bytes()[0].is_ascii_uppercase() { it.clone() }
            else if let Some(inner) = it.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let (mut letters, mut start_alt, mut end_alt) = (inner.to_string(), false, false);
                if letters.starts_with('<') { start_alt = true; letters.remove(0); }
                if letters.ends_with('>') { end_alt = true; letters.pop(); }
                if !letters.bytes().all(|c| c.is_ascii_uppercase()) { return Err(format!("Element {it}: a class holds amino-acid letters.")) }
                let cls = if letters.is_empty() { String::new() } else { format!("[{letters}]") };
                match (start_alt, end_alt, cls.is_empty()) {
                    (true, _, false) => format!("(?:^|{cls})"), (_, true, false) => format!("(?:{cls}|$)"), (true, _, true) => "^".into(), (_, true, true) => "$".into(),
                    _ => cls,
                }
            }
            else if let Some(inner) = it.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                if inner.is_empty() || !inner.bytes().all(|c| c.is_ascii_uppercase()) { return Err(format!("Element {it}: {{...}} holds the letters that must NOT occur.")) }
                format!("[^{inner}]")
            }
            else if it.is_empty() && (!lead.is_empty() || !trail.is_empty()) { String::new() }
            else { return Err(format!("Element \"{it}\" is not a PROSITE element (a letter, x, [ABC], {{ABC}}, with an optional (n) or (n,m)).")) };
        let grouped = if count.is_empty() { body } else if body.starts_with("(?:") { format!("{body}{count}") } else { format!("{body}{count}") };
        out.push_str(&lead); out.push_str(&grouped); out.push_str(&trail);
    }
    Ok(out)
}

// ───────────────────────────── the tool ─────────────────────────────
const BUDGET: u64 = 20_000_000;

fn schema() -> Value {
    schema_only(json!({"file": {"type": "string", "description": "A sequence file inside the allowed folder (DNA or protein)."}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string", "description": "DNA letters, instead of file."}, "circular": {"type": "boolean"}, "molecule": {"type": "string", "enum": ["dna", "protein"], "description": "For a file whose kind cannot be told."},
        "query": {"type": "string", "description": "The motif. iupac: nucleotide letters with ambiguity codes (N, R, Y ...) or protein letters (X = any). regex: a regular expression over the sequence letters. prosite: a PROSITE pattern such as [ST]-x-[RK]."},
        "mode": {"type": "string", "enum": ["iupac", "regex", "prosite", "protein_regex"], "description": "Default iupac. regex searches nucleotides (or the protein itself); prosite and protein_regex search a protein record, or the six-frame translation of a DNA record."},
        "strand": {"type": "string", "enum": ["both", "forward", "reverse"], "description": "For nucleotide and six-frame searches; default both."},
        "mismatches": {"type": "integer", "minimum": 0, "maximum": 5, "description": "iupac mode only: substitutions allowed."},
        "allow_overlaps": {"type": "boolean", "description": "regex/prosite: report overlapping matches (default true)."},
        "limit": {"type": "integer", "minimum": 1, "maximum": 1000, "description": "Most hits to return, default 200."}}), &["query"])
}

fn hit_json(start0: i64, end0: i64, strand: i64, text: &str, extra: Value) -> Value {
    let mut v = json!({"start": start0 + 1, "end": end0, "strand": strand, "match": text});
    if let (Some(m), Some(e)) = (v.as_object_mut(), extra.as_object()) { for (k, x) in e { m.insert(k.clone(), x.clone()); } }
    v
}

fn run(ctx: &Ctx, a: &Value) -> R {
    super::ext::strict(a, &schema())?;
    let l = load(ctx, a)?;
    let query = need_str(a, "query")?;
    let mode = s_arg(a, "mode").unwrap_or("iupac");
    let strand = s_arg(a, "strand").unwrap_or("both");
    if !["both", "forward", "reverse"].contains(&strand) { return Err(err("BAD_ARGUMENT", "strand is both, forward or reverse.")) }
    let limit = limit_arg(a, 200, 1000)?;
    let overlaps = a.get("allow_overlaps").and_then(Value::as_bool).unwrap_or(true);
    let protein = l.doc.molecule == "protein";
    let seq = l.doc.seq.to_uppercase();
    let n = seq.len() as i64;
    let mut hits: Vec<Value> = vec![];
    let mut notes: Vec<String> = vec![];
    let mut effective = query.to_string();
    match mode {
        "iupac" => {
            let d = as_document(&l)?;
            let q = find::clean_query(Some(if protein { "protein" } else { "DNA" }), query);
            if q.is_empty() { return Err(err("BAD_ARGUMENT", "The query has no letters this kind of sequence allows.")) }
            let o = find::FindOpts { both_strands: strand == "both" && !protein, mismatches: num_arg(a, "mismatches")?.unwrap_or(0.0).clamp(0.0, 5.0) };
            let mut hs = find::find_all(&d, &q, Some(o));
            if strand == "reverse" && !protein { hs = find::find_all(&d, &dna::reverse_complement(&q), Some(find::FindOpts { both_strands: false, mismatches: o.mismatches })).into_iter().map(|mut h| { h.strand = -1; h }).collect() }
            if strand == "forward" || protein { hs.retain(|h| h.strand >= 0) }
            for h in &hs {
                let wraps = h.from > h.to;
                let t: String = if !wraps { seq[h.from as usize..h.to as usize].to_string() } else { format!("{}{}", &seq[h.from as usize..], &seq[..h.to as usize]) };
                hits.push(hit_json(h.from, h.to, h.strand, &t, json!({"mismatches": h.mismatches, "wrapsOrigin": wraps})));
            }
            effective = q;
        }
        "regex" | "prosite" | "protein_regex" => {
            let pattern = if mode == "prosite" { let p = prosite_to_regex(query).map_err(|m| err("BAD_PATTERN", m))?; effective = p.clone(); p } else { query.to_string() };
            let re = Regex::new(&pattern).map_err(|m| err("BAD_PATTERN", m))?;
            let amino = mode != "regex" || protein;
            if !amino {
                // nucleotides: forward on the sequence, reverse on its reverse complement; a circle is read over its origin
                let wrap = if l.doc.circular { 200.min(seq.len()) } else { 0 };
                let passes: Vec<(i64, String)> = [(1i64, seq.clone()), (-1, dna::reverse_complement(&seq))].into_iter().filter(|(s, _)| strand == "both" || (strand == "forward") == (*s == 1)).collect();
                for (s, t) in passes {
                    let text = format!("{t}{}", &t[..wrap]);
                    for (b, e) in re.find_all(text.as_bytes(), overlaps, BUDGET).map_err(|m| err("PATTERN_TOO_COMPLEX", m))? {
                        if b >= t.len() { continue }
                        let (from, to) = if s == 1 { (b as i64, e as i64) } else { (n - e as i64, n - b as i64) };
                        let (from, to) = (from.rem_euclid(n.max(1)), if to > n { to - n } else { to });
                        hits.push(hit_json(from, to, s, &text[b..e], json!({"wrapsOrigin": e > t.len() || from > to})));
                    }
                }
                if l.doc.circular { notes.push("Matches that run across the origin are found when they are at most 200 bases long.".into()) }
            } else if protein {
                for (b, e) in re.find_all(seq.as_bytes(), overlaps, BUDGET).map_err(|m| err("PATTERN_TOO_COMPLEX", m))? { hits.push(hit_json(b as i64, e as i64, 0, &seq[b..e], json!({}))) }
            } else {
                for s in [1i64, -1] {
                    if strand != "both" && (strand == "forward") != (s == 1) { continue }
                    let t = if s == 1 { seq.clone() } else { dna::reverse_complement(&seq) };
                    for f in 0..3usize {
                        let aa = aacodes::translate(&t, f);
                        for (b, e) in re.find_all(aa.as_bytes(), overlaps, BUDGET).map_err(|m| err("PATTERN_TOO_COMPLEX", m))? {
                            let (r0, r1) = ((f + 3 * b) as i64, (f + 3 * e) as i64);
                            let (from, to) = if s == 1 { (r0, r1) } else { (n - r1, n - r0) };
                            hits.push(hit_json(from, to, s, &aa[b..e], json!({"frame": f + 1, "aminoAcids": e - b, "protein": &aa[b..e], "dna": &seq[from as usize..to as usize]})));
                        }
                    }
                }
                notes.push("Searched the six-frame translation (stop codons are *). Matches across the origin of a circle are not looked for.".into());
            }
            hits.sort_by_key(|h| (h["start"].as_i64().unwrap_or(0), -h["strand"].as_i64().unwrap_or(0)));
        }
        _ => return Err(err("BAD_ARGUMENT", "mode is iupac, regex, prosite or protein_regex.")),
    }
    let total = hits.len();
    hits.truncate(limit);
    Ok(json!({"record": l.doc.name, "length": n, "topology": if l.doc.circular { "circular" } else { "linear" }, "mode": mode, "query": query, "effectivePattern": effective, "hits": hits, "hitsTotal": total, "truncated": total > limit,
              "notes": notes, "warnings": l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>(),
              "note": "Positions are 1-based and inclusive; strand -1 hits are given in top-strand coordinates and `match` is read on that strand (the reverse complement). regex matches the letters exactly (use iupac mode for ambiguity codes)."}))
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "construct_search_motif", title: "Search a record for a motif or pattern", description: "Searches a DNA or protein record for an IUPAC motif (with up to 5 mismatches), a regular expression (letters, [classes], ., groups, |, * + ? {n,m}, ^ $; a bounded engine with a step limit), or a PROSITE-style protein pattern ([ST]-x-[RK], x(2,4), {P}, <, >), on both strands, across the origin of a circle (IUPAC mode and nucleotide regex), or in the six-frame translation of a DNA record. Hits are capped by `limit` with `truncated` and `hitsTotal`.",
        schema, writes: false, run },
];

#[cfg(test)]
mod tests {
    use super::*;
    fn all(p: &str, t: &str) -> Vec<(usize, usize)> { Regex::new(p).unwrap().find_all(t.as_bytes(), true, 1_000_000).unwrap() }
    #[test]
    fn regex_basics() {
        assert_eq!(all("GAATTC", "AAGAATTCGAATTC"), vec![(2, 8), (8, 14)]);
        assert_eq!(all("G[AT]ATTC", "GAATTCGTATTCGCATTC"), vec![(0, 6), (6, 12)]);
        assert_eq!(all("GA{2,3}T", "GAATGAAATGAAAAT"), vec![(0, 4), (4, 9)]);
        assert_eq!(all("(?:AT|GC)+", "ATGCATxGC"), vec![(0, 6), (2, 6), (4, 6), (7, 9)]);
        assert_eq!(all("^AT", "ATAT"), vec![(0, 2)]);
        assert_eq!(all("AT$", "ATAT"), vec![(2, 4)]);
        assert_eq!(all("A.C", "AGCATC"), vec![(0, 3), (3, 6)]);
        assert_eq!(all("[^AT]G", "AGCGTG"), vec![(2, 4)]);
        assert!(Regex::new("A(").is_err() && Regex::new("*A").is_err() && Regex::new("A{9999}").is_err() && Regex::new("(?=A)").is_err() && Regex::new("\\d").is_err());
        // non-overlapping mode continues after each match
        assert_eq!(Regex::new("AA").unwrap().find_all(b"AAAA", false, 1000).unwrap(), vec![(0, 2), (2, 4)]);
        assert_eq!(Regex::new("AA").unwrap().find_all(b"AAAA", true, 1000).unwrap().len(), 3);
    }
    #[test]
    fn a_hostile_pattern_runs_out_of_budget_instead_of_hanging() {
        let r = Regex::new("(A*)*B").unwrap();
        assert!(r.find_all("A".repeat(40).as_bytes(), true, 200_000).is_err());
        let r = Regex::new("(A|AA)+B").unwrap();
        assert!(r.find_all("A".repeat(60).as_bytes(), true, 200_000).is_err());
    }
    #[test]
    fn prosite_patterns() {
        assert_eq!(prosite_to_regex("[ST]-x-[RK].").unwrap(), "[ST].[RK]");
        assert_eq!(prosite_to_regex("C-x(2,4)-C-x(3)-{P}").unwrap(), "C.{2,4}C.{3}[^P]");
        assert_eq!(prosite_to_regex("<M-x-[GA>]").unwrap(), "^M.(?:[GA]|$)");
        assert_eq!(prosite_to_regex("G-x-G>").unwrap(), "G.G$");
        assert!(prosite_to_regex("G--G").is_err() && prosite_to_regex("g-x").is_err() && prosite_to_regex("x(a)").is_err());
        // N-glycosylation motif N-{P}-[ST]-{P}: found in MNASAG (N A S A)
        let re = Regex::new(&prosite_to_regex("N-{P}-[ST]-{P}").unwrap()).unwrap();
        assert_eq!(re.find_all(b"MNASAG", true, 10_000).unwrap(), vec![(1, 5)]);
        assert!(re.find_all(b"MNPSAG", true, 10_000).unwrap().is_empty());
    }
}
