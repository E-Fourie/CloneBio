//! Where primers bind, what a PCR would make, and designing primers. Port of `main:app/js/core/pcr.js`.
//!
//! Conventions (positions as in `dna`, 0-based half-open on the top strand): a forward primer has the same sequence
//! as the top strand and extends to the right; a reverse primer has the same sequence as the bottom strand and
//! extends to the left. A binding site is `{ from, to, strand, matched, tail, perfect, tm }`: `strand` 1 for a
//! forward primer, -1 for a reverse primer; `from`/`to` the template bases the primer's 3' end pairs with, written
//! on the top strand; `matched` how many bases of the primer's 3' end pair exactly; `tail` the unpaired bases left
//! at its 5' end. A primer is paired starting from its 3' end, since that is the end the polymerase extends. Only
//! an exact run of at least `minExact` bases at the 3' end counts as a site unless the gapped search is asked for.
//!
//! Sequences are ASCII (the app cleans them on the way in), so positions are byte positions.

use crate::dna;
use crate::primers as pr;
use crate::thermo::{self, TmOpts, TmResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// `String(s).toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, '')`.
pub fn clean_primer(s: &str) -> String { s.to_uppercase().chars().filter(|c| "ACGTRYSWKMBDHVN".contains(*c)).collect() }

fn modn(a: i64, n: i64) -> i64 { ((a % n) + n) % n }

/// `a - b` as a sort comparator: NaN counts as a tie, as in JS.
pub(crate) fn cmp_f(a: f64, b: f64) -> Ordering {
    let d = a - b;
    if d < 0.0 { Ordering::Less } else if d > 0.0 { Ordering::Greater } else { Ordering::Equal }
}

/// `len` bases of the top strand starting at `from`, running over the origin when circular. `None` where JS gives
/// null (a linear read that leaves the sequence).
pub fn take(seq: &str, from: i64, len: i64, circular: bool) -> Option<String> {
    let s = seq.as_bytes();
    let n = s.len() as i64;
    if len > n && !circular {
        let start = if from < 0 { (n + from).max(0) } else { from }; // String.prototype.slice: a negative start counts from the end
        return Some(if start >= n { String::new() } else { seq[start as usize..].to_string() });
    }
    let mut out = String::new();
    for i in 0..len.max(0) {
        let p = from + i;
        if (p < 0 || p >= n)
            && !circular { return None }
        if n == 0 { out.push_str("undefined") } else { out.push(s[modn(p, n) as usize] as char) } // seq[NaN] is undefined in JS
    }
    Some(out)
}

// ── binding sites ────────────────────────────────────────────────────────────

/// A place a primer anneals. The gapped-search fields are present only for sites found that way.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BindingSite {
    pub from: usize,
    pub to: usize,
    pub strand: i32,
    pub matched: usize,
    pub tail: usize,
    pub perfect: bool,
    pub length: usize,
    pub tm: f64,
    #[serde(rename = "tmInfo")]
    pub tm_info: TmResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gapped: Option<bool>,
    #[serde(rename = "upperBound", skip_serializing_if = "Option::is_none")]
    pub upper_bound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edits: Option<usize>,
}

/// Options of `binding_sites`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SiteOpts {
    /// Bases at the 3' end that must pair exactly (default 12).
    pub min_exact: Option<usize>,
    pub conditions: Value,
    /// Also look for a site with a few single-base gaps or mismatches when there is no clean 3' run.
    pub gapped: bool,
}
impl SiteOpts { fn min_exact(&self) -> usize { self.min_exact.unwrap_or(12) } }

/// Every place `primer` (5' to 3') anneals on a sequence, for either strand.
pub fn binding_sites(seq: &str, circular: bool, primer_seq: &str, o: &SiteOpts) -> Vec<BindingSite> {
    let p = clean_primer(primer_seq);
    let pb = p.as_bytes();
    let l = pb.len();
    let s = seq.as_bytes();
    let n = s.len();
    let min_exact = o.min_exact();
    let mut sites: Vec<BindingSite> = Vec::new();
    if l < min_exact || n == 0 { return sites }
    let cap = l.min(n);
    let ni = n as i64;
    let make = |from: i64, to: i64, strand: i32, k: usize| -> BindingSite {
        let annealed = &p[l - k..];
        let tm_info = thermo::tm(annealed, &o.conditions, &TmOpts { role: Some("binding".into()), from: l - k, upper_bound: false });
        BindingSite { from: from as usize, to: to as usize, strand, matched: k, tail: l - k, perfect: k == l, length: l, tm: tm_info.tm, tm_info, gapped: None, upper_bound: None, edits: None }
    };
    // forward: the primer's last base sits on top[t3] and the run extends leftward
    for t3 in 0..n {
        let mut k = 0;
        while k < cap {
            let mut idx = t3 as i64 - k as i64;
            if idx < 0 {
                if !circular { break }
                idx += ni;
            }
            if !dna::matches_code(s[idx as usize], pb[l - 1 - k]) { break }
            k += 1;
        }
        if k >= min_exact {
            let to = modn(t3 as i64 + 1, ni);
            sites.push(make(modn(t3 as i64 - k as i64 + 1, ni), if to == 0 { ni } else { to }, 1, k));
        }
    }
    // reverse: the primer's last base pairs with top[s] and the run extends rightward
    for st in 0..n {
        let mut k = 0;
        while k < cap {
            let mut idx = st + k;
            if idx >= n {
                if !circular { break }
                idx -= n;
            }
            if !dna::matches_code(dna::complement_base(s[idx]), pb[l - 1 - k]) { break }
            k += 1;
        }
        if k >= min_exact {
            let to = modn((st + k) as i64, ni);
            sites.push(make(st as i64, if to == 0 { ni } else { to }, -1, k));
        }
    }
    // no clean 3' run: look for a site where the primer pairs with a few single-base gaps or mismatches (opt in with `gapped`)
    if sites.is_empty() && o.gapped && l >= min_exact { sites.extend(gapped_sites(seq, circular, &p, o)) }
    sites.sort_by(|a, b| a.from.cmp(&b.from).then(b.strand.cmp(&a.strand)));
    sites
}

/// Sites where a primer pairs with the template across insertions, deletions and mismatches. Seeds: 8-base words
/// from the primer's 3' half found in the template; each is extended by an alignment that keeps the primer's 3' end
/// pinned and lets the 5' end hang off. A site needs the last 5 bases paired (a gap or two just before them is
/// fine); at least `minExact` paired bases overall and 90% of the aligned part paired; at most 2 gaps, and at most 3
/// changes (mismatches and gaps together; 4 for a primer longer than 30 bases). If the 5' part of the primer is too
/// different to pass, the 3' part that does pass binds, and the rest is a tail.
fn gapped_sites(doc_seq: &str, circular: bool, p: &str, o: &SiteOpts) -> Vec<BindingSite> {
    let pb = p.as_bytes();
    let l = pb.len() as i64;
    let seq = doc_seq.to_uppercase();
    let n = seq.len() as i64;
    if n == 0 || n > 400000 { return vec![] }
    let min_exact = o.min_exact() as i64;
    let mut out: Vec<BindingSite> = Vec::new();
    let mut seen: HashSet<(i32, i64, i64)> = HashSet::new();
    const K: i64 = 8;
    const MATCH: i32 = 2;
    const MISS: i32 = -2;
    const GAP: i32 = -3;
    for strand in [1i32, -1] {
        // on a circle the read continues past the end by one primer's length (and a little more), so a site over the origin is found
        let base = if strand > 0 { seq.clone() } else { dna::reverse_complement(&seq) };
        let t_str = if circular { format!("{}{}", base, &base[..(n.min(l + 8)) as usize]) } else { base };
        let t = t_str.as_bytes();
        let nn = t.len() as i64;
        let mut index: HashMap<&[u8], Vec<i64>> = HashMap::new();
        let mut i = 0;
        while i + K <= nn { index.entry(&t[i as usize..(i + K) as usize]).or_default().push(i); i += 1 }
        let mut cands: Vec<i64> = Vec::new();
        let mut cset: HashSet<i64> = HashSet::new();
        let mut i = (l - 28).max(0);
        while i + K <= l {
            if let Some(hits) = index.get(&pb[i as usize..(i + K) as usize]) {
                if hits.len() <= 50 {
                    for q in hits { let c = q - i + l; if cset.insert(c) { cands.push(c) } } // where the primer's last base would sit (one past, in T)
                }
            }
            i += 1;
        }
        for end_guess in cands {
            // a site near the start is read a second time, whole, in the stretch added past the end; the cut-short first reading is left out
            if circular && end_guess - l - 8 < 0 && end_guess + n <= nn + 8 { continue }
            let w0 = (end_guess - l - 8).max(0);
            let w1 = nn.min(end_guess + 8);
            let w = w1 - w0;
            if w < min_exact { continue }
            let (lu, wu) = (l as usize, w as usize);
            let mut h: Vec<Vec<i32>> = vec![vec![0; wu + 1]];
            for ii in 1..=lu {
                let mut row = vec![0i32; wu + 1];
                for j in 1..=wu {
                    let eq = dna::matches_code(t[w0 as usize + j - 1], pb[ii - 1]);
                    let prev = &h[ii - 1];
                    row[j] = 0.max(prev[j - 1] + if eq { MATCH } else { MISS }).max(prev[j] + GAP).max(row[j - 1] + GAP);
                }
                h.push(row);
            }
            let (mut bj, mut bs) = (0usize, 0);
            let mut found = false;
            for j in 1..=wu {
                if dna::matches_code(t[w0 as usize + j - 1], pb[lu - 1]) && h[lu][j] > bs { bs = h[lu][j]; bj = j; found = true }
            }
            if !found { continue }
            // walk back from the primer's 3' end, noting each step: paired (m), mismatched (x), a base only in the primer (p) or only in the DNA (t)
            let (mut ii, mut j) = (lu, bj);
            let mut walk: Vec<u8> = Vec::new();
            while ii > 0 && j > 0 && h[ii][j] > 0 {
                let eq = dna::matches_code(t[w0 as usize + j - 1], pb[ii - 1]);
                if h[ii][j] == h[ii - 1][j - 1] + if eq { MATCH } else { MISS } { walk.push(if eq { b'm' } else { b'x' }); ii -= 1; j -= 1 }
                else if h[ii][j] == h[ii - 1][j] + GAP { walk.push(b'p'); ii -= 1 }
                else { walk.push(b't'); j -= 1 }
            }
            // Keep as much of the 3' part as passes the rules; whatever lies beyond it, however messy, is treated as a 5' tail. The kept part must
            // start with a pair, end with 5 exact pairs at the 3' end (so a gap or two just upstream of those is fine), and be tidy enough.
            let cap = if l > 30 { 4 } else { 3 };
            let (mut keep, mut matches, mut edits) = (0usize, 0i64, 0i64);
            let (mut m, mut e, mut g) = (0i64, 0i64, 0i64);
            for k in 1..=walk.len() {
                let c = walk[k - 1];
                if c == b'm' { m += 1 } else { e += 1; if c != b'x' { g += 1 } }
                if g > 2 || e > cap { break } // adding more only makes it worse
                if k >= 5 && c == b'm' && m >= min_exact && (m as f64) >= 0.9 * k as f64 && walk[..5].iter().all(|x| *x == b'm') { keep = k; matches = m; edits = e }
            }
            if keep == 0 { continue }
            let (mut used_p, mut used_t) = (0i64, 0i64);
            for k in 0..keep { if walk[k] != b't' { used_p += 1 } if walk[k] != b'p' { used_t += 1 } }
            let tail = l - used_p;
            let (start_t, end_t) = (bj as i64 - used_t, bj as i64);
            let (f0, t0) = (w0 + start_t, w0 + end_t); // the bound stretch in T, half-open
            // back to places on the top strand; a site over the origin has from > to
            let from = if strand > 0 { modn(f0, n) } else { modn(n - t0, n) };
            let to = if strand > 0 { modn(t0 - 1, n) + 1 } else { modn(n - f0 - 1, n) + 1 };
            if !seen.insert((strand, from, to)) { continue }
            let annealed = &p[tail as usize..];
            // the primer bases here are not all paired, so the Tm of a perfect duplex of them is only an upper bound
            let tm_info = thermo::tm(annealed, &o.conditions, &TmOpts { role: Some("binding".into()), from: tail as usize, upper_bound: true });
            out.push(BindingSite {
                from: from as usize, to: to as usize, strand, matched: matches as usize, tail: tail as usize, perfect: false, length: l as usize,
                tm: tm_info.tm, tm_info, gapped: Some(true), upper_bound: Some(true), edits: Some(edits as usize),
            });
        }
    }
    out
}

// ── PCR products ─────────────────────────────────────────────────────────────

/// A primer given to `pcr`: a name and its 5' to 3' letters.
#[derive(Debug, Clone, Deserialize)]
pub struct PrimerIn {
    #[serde(default)]
    pub name: Option<String>,
    pub seq: String,
}

/// One primer of a product: its name, the site it uses and its cleaned letters.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProductPrimer {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub site: BindingSite,
    pub seq: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Product {
    pub fwd: ProductPrimer,
    pub rev: ProductPrimer,
    pub size: usize,
    pub seq: String,
    pub from: usize,
    pub to: usize,
    #[serde(rename = "templateSpan")]
    pub template_span: usize,
    #[serde(rename = "tailF")]
    pub tail_f: String,
    #[serde(rename = "tailR")]
    pub tail_r: String,
    pub perfect: bool,
    pub id: usize,
}

/// Options of `pcr`: `min_exact` (default 12), `max_product` (default 20000), `conditions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PcrOpts {
    pub min_exact: Option<usize>,
    pub max_product: Option<f64>,
    pub conditions: Value,
}

/// Products of a PCR with `primers` on a template. Each product names the primers and their sites.
pub fn pcr(seq: &str, circular: bool, primers: &[PrimerIn], o: &PcrOpts) -> Vec<Product> {
    let n = seq.len() as i64;
    let max_product = o.max_product.unwrap_or(20000.0);
    struct P { name: Option<String>, seq: String, sites: Vec<BindingSite> }
    let site_opts = SiteOpts { min_exact: o.min_exact, conditions: o.conditions.clone(), gapped: false };
    let all: Vec<P> = primers.iter().map(|p| P { name: p.name.clone(), seq: clean_primer(&p.seq), sites: binding_sites(seq, circular, &p.seq, &site_opts) }).collect();
    let mut products: Vec<Product> = Vec::new();
    for f in &all { for fs in f.sites.iter().filter(|s| s.strand == 1) {
        for r in &all { for rs in r.sites.iter().filter(|s| s.strand == -1) {
            let (kf, kr) = (fs.matched as i64, rs.matched as i64);
            let mut rel = rs.from as i64 - fs.from as i64; // distance from the forward site's start to the reverse site's start
            if circular { rel = modn(rel, n) } else if rel < 0 { continue }
            if rel < kf { continue } // the two primers would overlap on the template
            if circular && rel + kr > n { continue } // the reverse site runs back past the forward site
            let gap = rel - kf;
            let Some(mid) = take(seq, fs.from as i64 + kf, gap, circular) else { continue };
            let tail_f = f.seq[..f.seq.len() - kf as usize].to_string();
            let tail_r = r.seq[..r.seq.len() - kr as usize].to_string();
            let size = f.seq.len() as i64 + gap + r.seq.len() as i64;
            if size as f64 > max_product { continue }
            let product = format!("{}{}{}", f.seq, mid, dna::reverse_complement(&r.seq));
            products.push(Product {
                fwd: ProductPrimer { name: f.name.clone(), site: fs.clone(), seq: f.seq.clone() },
                rev: ProductPrimer { name: r.name.clone(), site: rs.clone(), seq: r.seq.clone() },
                size: size as usize, seq: product, from: fs.from, to: rs.to, template_span: (kf + gap + kr) as usize,
                tail_f, tail_r, perfect: fs.perfect && rs.perfect, id: 0,
            });
        } }
    } }
    products.sort_by_key(|p| p.size);
    for (i, p) in products.iter_mut().enumerate() { p.id = i + 1 }
    products
}

// ── the product as a new sequence (location helpers, from location.js) ─────

// Parts here are plain JSON objects, as in the JS; the helpers are `location`'s, reached through these conversions.
fn i64_of(v: &Value, k: &str) -> Option<i64> { v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))) }
fn truthy(p: &Value, k: &str) -> bool {
    p.get(k).is_some_and(|v| match v { Value::Bool(b) => *b, Value::Null => false, Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Value::String(s) => !s.is_empty(), _ => true })
}
fn to_loc(p: &Value) -> crate::location::Part {
    crate::location::Part {
        from: i64_of(p, "from").unwrap_or(0), to: i64_of(p, "to").unwrap_or(0), strand: strand_of(p),
        site: if truthy(p, "site") { Some(true) } else { None }, open_from: if truthy(p, "openFrom") { Some(true) } else { None },
        open_to: if truthy(p, "openTo") { Some(true) } else { None }, from_max: i64_of(p, "fromMax"), to_min: i64_of(p, "toMin"),
        pick: if truthy(p, "pick") { Some(true) } else { None },
    }
}
/// Puts a `location` result back on a copy of the original part: a field changes only if the result differs from what the original read as.
fn from_loc(orig: &Value, r: &crate::location::Part) -> Value {
    let o = to_loc(orig);
    let mut m = orig.as_object().cloned().unwrap_or_default();
    let ints = [("from", o.from, Some(r.from)), ("to", o.to, Some(r.to))];
    for (k, was, now) in ints { if Some(was) != now { m.insert(k.into(), json!(now)); } }
    let opt_i = [("fromMax", o.from_max, r.from_max), ("toMin", o.to_min, r.to_min)];
    for (k, was, now) in opt_i { if was != now { match now { Some(v) => { m.insert(k.into(), json!(v)); } None => { m.remove(k); } } } }
    let opt_b = [("site", o.site, r.site), ("openFrom", o.open_from, r.open_from), ("openTo", o.open_to, r.open_to), ("pick", o.pick, r.pick)];
    for (k, was, now) in opt_b { if was != now { match now { Some(v) => { m.insert(k.into(), json!(v)); } None => { m.remove(k); } } } }
    Value::Object(m)
}
fn is_site(p: &Value) -> bool { crate::location::is_site(&to_loc(p)) }
fn strand_of(p: &Value) -> i64 { i64_of(p, "strand").unwrap_or(0) }
fn physical_parts(p: &Value, n: i64) -> Vec<Value> {
    crate::location::physical_parts(&[to_loc(p)], n).iter().map(|r| from_loc(p, r)).collect()
}
fn cut_part(ph: &Value, lo: i64, hi: i64, new_from: i64) -> Value { from_loc(ph, &crate::location::cut_part(&to_loc(ph), lo, hi, new_from)) }
fn with(p: &Value, set: &[(&str, Value)], del: &[&str]) -> Value {
    let mut m = p.as_object().cloned().unwrap_or_default();
    for (k, v) in set { m.insert((*k).into(), v.clone()); }
    for k in del { m.remove(*k); }
    Value::Object(m)
}

/// The product as a new sequence: template features inside the amplified span (clipped to it), plus the two
/// primers. `doc` is the template as a JSON document (`{ name, seq, features: [{ type, name, locations, qualifiers, ... }] }`);
/// the result is the new document as JSON. Errors where the JS throws (a feature without `qualifiers`).
pub fn product_doc(doc: &Value, product: &Product, name: Option<&str>) -> Result<Value, String> {
    let seq = doc.get("seq").and_then(|v| v.as_str()).unwrap_or("");
    let n = seq.len() as i64;
    let tail_f = product.tail_f.len() as i64;
    let span_start = product.from as i64;
    let rel = |p: i64| modn(p - span_start, n);
    let span = product.template_span as i64;
    let mut features: Vec<Value> = Vec::new();
    let empty = Vec::new();
    for f in doc.get("features").and_then(|v| v.as_array()).unwrap_or(&empty) {
        // the product's own two primers are added below, so the template's annotation of them is not repeated
        if f.get("type").and_then(|v| v.as_str()) == Some("primer_bind") {
            let fname = f.get("name").and_then(|v| v.as_str());
            if fname == product.fwd.name.as_deref() || fname == product.rev.name.as_deref() { continue }
        }
        let mut locs: Vec<Value> = Vec::new();
        let (mut covered, mut whole) = (0i64, 0i64);
        for part in f.get("locations").and_then(|v| v.as_array()).unwrap_or(&empty) {
            if is_site(part) {
                let r = rel(i64_of(part, "from").unwrap_or(0));
                if r <= span { locs.push(with(part, &[("from", json!(tail_f + r)), ("to", json!(tail_f + r)), ("site", json!(true))], &[])) }
                continue;
            }
            let (pf, pt) = (i64_of(part, "from").unwrap_or(0), i64_of(part, "to").unwrap_or(0));
            whole += if pf > pt { n - pf + pt } else { pt - pf };
            // the pieces of a part come in the order the feature reads them, each clipped to the amplified span
            for ph in physical_parts(part, n) {
                let (phf, pht) = (i64_of(&ph, "from").unwrap_or(0), i64_of(&ph, "to").unwrap_or(0));
                let len = pht - phf;
                let a = rel(phf);
                let mut hits: Vec<(i64, Value)> = Vec::new();
                // a feature can start before the span and run into it, so try its start one lap back as well
                for start in [a, a - n] {
                    let (s, e) = (start.max(0), span.min(start + len));
                    if e > s {
                        let lo = phf + (s - start);
                        hits.push((lo, cut_part(&ph, lo, lo + (e - s), tail_f + s)));
                        covered += e - s;
                    }
                }
                let minus = strand_of(part) < 0;
                hits.sort_by_key(|h| if minus { -h.0 } else { h.0 });
                for h in hits { locs.push(h.1) }
            }
        }
        if !locs.is_empty() {
            let Some(q) = f.get("qualifiers") else { return Err("\"undefined\" is not valid JSON".into()) };
            let mut qualifiers = q.clone();
            if covered < whole {
                if qualifiers.is_null() { return Err("Cannot read properties of null (reading 'note')".into()) }
                let mut notes: Vec<Value> = qualifiers.get("note").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                notes.push(json!("partial: the original feature continues beyond this piece"));
                if let Some(m) = qualifiers.as_object_mut() { m.insert("note".into(), Value::Array(notes)); }
            }
            let mut g = f.as_object().cloned().unwrap_or_default();
            g.remove("id");
            g.insert("locations".into(), Value::Array(locs));
            g.insert("qualifiers".into(), qualifiers);
            g.remove("remote");
            features.push(Value::Object(g));
        }
    }
    let size = product.seq.len();
    let prim = |p: &ProductPrimer, from: usize, to: usize, strand: i32| {
        let nm = p.name.as_deref().filter(|s| !s.is_empty()).unwrap_or("primer");
        json!({ "type": "primer_bind", "name": nm, "strand": strand, "locations": [{ "from": from, "to": to, "strand": strand }],
                "qualifiers": { "label": [nm], "note": [format!("primer {}", p.seq)] }, "color": "#7fc7e0" })
    };
    features.push(prim(&product.fwd, 0, product.fwd.seq.len(), 1));
    features.push(prim(&product.rev, size - product.rev.seq.len(), size, -1));
    let doc_name = doc.get("name").and_then(|v| v.as_str()).unwrap_or("undefined");
    let js = |o: &Option<String>| o.clone().unwrap_or_else(|| "undefined".into());
    Ok(json!({
        "name": name.map(|s| s.to_string()).unwrap_or_else(|| format!("{doc_name} PCR product")),
        "molecule": "DNA", "seq": product.seq, "circular": false, "features": features, "primers": [],
        "meta": { "definition": format!("PCR product of {} with {} and {}.", doc_name, js(&product.fwd.name), js(&product.rev.name)) }
    }))
}

// ── designing primers ────────────────────────────────────────────────────────

/// A penalty for one candidate binding sequence; lower is better. Notes explain the largest parts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Penalty {
    pub pen: f64,
    pub notes: Vec<String>,
    pub info: pr::Description,
}

/// What `primer_penalty` needs: the Tm aimed for and the conditions.
#[derive(Debug, Clone)]
pub struct PenaltyOpts<'a> {
    pub target_tm: f64,
    pub conditions: &'a Value,
}

/// A penalty for one candidate binding sequence; lower is better. `site_count` is how many places it binds.
pub fn primer_penalty(binding: &str, o: &PenaltyOpts, site_count: usize) -> Penalty {
    let d = pr::describe(binding, o.conditions);
    let mut notes: Vec<String> = Vec::new();
    let mut pen = (d.tm - o.target_tm).abs();
    let last = binding.as_bytes().last().copied();
    if d.gc < 40.0 { pen += (40.0 - d.gc) * 0.2 } else if d.gc > 60.0 { pen += (d.gc - 60.0) * 0.2 }
    if d.clamp == 0 { pen += 2.0; notes.push("weak 3′ end".into()) }
    else if d.clamp == 5 { pen += 1.5; notes.push("very strong 3′ end".into()) }
    else if d.clamp == 4 { pen += 0.4 }
    if last == Some(b'A') || last == Some(b'T') { pen += 0.5 }
    let run = pr::longest_run(binding);
    if run >= 4 { pen += (run as f64 - 3.0) * 1.5; notes.push(format!("run of {run}")) }
    if pr::longest_dinuc_repeat(binding) >= 6 { pen += 2.0 }
    if d.hairpin.dg < -2.5 { pen += (-d.hairpin.dg - 2.5) * 1.5; notes.push("hairpin".into()) }
    if d.self_dimer.dg < -7.0 { pen += -d.self_dimer.dg - 7.0 }
    if d.self_dimer.ends_at3 && d.self_dimer.dg < -5.0 { pen += 3.0; notes.push("self-dimer at 3′ end".into()) }
    if site_count > 1 { pen += 8.0 * (site_count as f64 - 1.0); notes.push(format!("binds {site_count} places")) }
    pen += 0.05 * binding.len() as f64;
    Penalty { pen, notes, info: d }
}

/// Options of `design_pair`: `target_tm` (60), `min_len` (18), `max_len` (30), `slide` (40: how far past the
/// region a primer may start), `max_tm_diff` (3), `top` (5), `fwd_tail` / `rev_tail` (extra 5' bases added to each
/// primer, not counted in Tm), `conditions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DesignPairOpts {
    pub target_tm: Option<f64>,
    pub min_len: Option<i64>,
    pub max_len: Option<i64>,
    pub slide: Option<i64>,
    pub max_tm_diff: Option<f64>,
    pub top: Option<usize>,
    pub fwd_tail: String,
    pub rev_tail: String,
    pub conditions: Value,
}

/// One candidate primer of `design_pair`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PairCandidate {
    pub binding: String,
    pub full: String,
    pub from: usize,
    pub to: usize,
    pub pen: f64,
    pub notes: Vec<String>,
    pub info: pr::Description,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrimerPair {
    pub fwd: PairCandidate,
    pub rev: PairCandidate,
    pub size: usize,
    #[serde(rename = "tmDiff")]
    pub tm_diff: f64,
    pub cross: pr::DimerEstimate,
    pub penalty: f64,
    pub notes: Vec<String>,
}

fn has_non_acgt(s: &str) -> bool { s.bytes().any(|b| !matches!(b, b'A' | b'C' | b'G' | b'T')) }

/// Candidate primer pairs to amplify `region` (`from`, `to`; no wrap) of a template.
pub fn design_pair(seq: &str, region: (i64, i64), opts: &DesignPairOpts) -> Result<Vec<PrimerPair>, String> {
    let target_tm = opts.target_tm.unwrap_or(60.0);
    let (min_len, max_len) = (opts.min_len.unwrap_or(18), opts.max_len.unwrap_or(30));
    let slide = opts.slide.unwrap_or(40);
    let max_tm_diff = opts.max_tm_diff.unwrap_or(3.0);
    let top_n = opts.top.unwrap_or(5);
    let n = seq.len() as i64;
    if !(region.0 >= 0 && region.1 <= n && region.1 - region.0 >= 1) { return Err("Choose a region inside the sequence first.".into()) }
    let fwd_tail = clean_primer(&opts.fwd_tail);
    let rev_tail = clean_primer(&opts.rev_tail);
    let po = PenaltyOpts { target_tm, conditions: &opts.conditions };
    let specificity = |primer: &str| binding_sites(seq, false, primer, &SiteOpts { min_exact: Some(primer.len().min(14)), ..Default::default() }).len();
    // Checking every place a primer binds is the slow part, so only the most promising candidates get it.
    let refine = |mut list: Vec<PairCandidate>| -> Vec<PairCandidate> {
        list.sort_by(|a, b| cmp_f(a.pen, b.pen));
        list.truncate(80);
        for c in list.iter_mut() {
            let sites = specificity(&c.binding);
            if sites > 1 { c.pen += 8.0 * (sites as f64 - 1.0); c.notes.push(format!("binds {sites} places")) }
        }
        list
    };
    let (mut fwd, mut rev): (Vec<PairCandidate>, Vec<PairCandidate>) = (vec![], vec![]);
    let mut s = (region.0 - slide).max(0);
    while s <= region.0 {
        let mut len = min_len;
        while len <= max_len && s + len <= n {
            let b = &seq[s as usize..(s + len) as usize];
            if !has_non_acgt(b) {
                let sc = primer_penalty(b, &po, 1);
                fwd.push(PairCandidate { binding: b.to_string(), full: format!("{fwd_tail}{b}"), from: s as usize, to: (s + len) as usize, pen: sc.pen, notes: sc.notes, info: sc.info });
            }
            len += 1;
        }
        s += 1;
    }
    let mut e = region.1;
    while e <= n.min(region.1 + slide) {
        let mut len = min_len;
        while len <= max_len && e - len >= 0 {
            let top = &seq[(e - len) as usize..e as usize];
            if !has_non_acgt(top) {
                let b = dna::reverse_complement(top);
                let sc = primer_penalty(&b, &po, 1);
                rev.push(PairCandidate { full: format!("{rev_tail}{b}"), binding: b, from: (e - len) as usize, to: e as usize, pen: sc.pen, notes: sc.notes, info: sc.info });
            }
            len += 1;
        }
        e += 1;
    }
    let best = |list: Vec<PairCandidate>| -> Vec<PairCandidate> {
        let mut l = refine(list);
        l.sort_by(|a, b| cmp_f(a.pen, b.pen));
        l.truncate(40);
        l
    };
    let (f_list, r_list) = (best(fwd), best(rev));
    let mut pairs: Vec<PrimerPair> = Vec::new();
    for f in &f_list { for r in &r_list {
        let diff = (f.info.tm - r.info.tm).abs();
        let mut pen = f.pen + r.pen + 1.5 * diff + if diff > max_tm_diff { 3.0 * (diff - max_tm_diff) } else { 0.0 };
        let mut notes: Vec<String> = f.notes.iter().map(|x| format!("forward: {x}")).collect();
        notes.extend(r.notes.iter().map(|x| format!("reverse: {x}")));
        let cross = pr::dimer_estimate(&f.full, &r.full);
        if cross.dg <= -8.0 { pen += -cross.dg - 7.0 }
        if cross.ends_at3 && cross.dg <= -5.0 { pen += 3.0; notes.push("the primers can pair at a 3′ end (primer-dimer risk)".into()) }
        pairs.push(PrimerPair {
            fwd: f.clone(), rev: r.clone(),
            size: (fwd_tail.len() as i64 + (r.to as i64 - f.from as i64) + rev_tail.len() as i64) as usize,
            tm_diff: diff, cross, penalty: pen, notes,
        });
    } }
    pairs.sort_by(|a, b| cmp_f(a.penalty, b.penalty));
    // keep pairs that differ from each other, so the list is not five copies of the same primer
    let mut out: Vec<PrimerPair> = Vec::new();
    let mut seen: HashSet<(usize, usize, usize, usize)> = HashSet::new();
    for p in pairs {
        let key = (p.fwd.from, p.fwd.to, p.rev.from, p.rev.to);
        if !seen.insert(key) { continue }
        out.push(p);
        if out.len() >= top_n { break }
    }
    Ok(out)
}

// ── mutagenesis primers ──────────────────────────────────────────────────────

/// The change `design_mutagenesis` makes: bases `[from, to)` become `replacement`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ChangeIn {
    pub from: i64,
    pub to: i64,
    pub replacement: String,
}

/// Options of `design_mutagenesis`: `mode` ("back-to-back" (default) or "overlap"), `target_tm` (60), `min_len`
/// (18), `max_len` (35), `conditions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MutOpts {
    pub mode: Option<String>,
    pub target_tm: Option<f64>,
    pub min_len: Option<i64>,
    pub max_len: Option<i64>,
    pub conditions: Value,
}

/// One primer of `design_mutagenesis`. Which optional fields are present depends on the mode.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MutPrimer {
    pub name: String,
    pub seq: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole: Option<String>,
    #[serde(rename = "tmLeft", skip_serializing_if = "Option::is_none")]
    pub tm_left: Option<f64>,
    #[serde(rename = "tmRight", skip_serializing_if = "Option::is_none")]
    pub tm_right: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annealed: Option<String>,
    pub length: usize,
    pub tm: f64,
    #[serde(rename = "tmPart")]
    pub tm_part: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MutDesign {
    pub primers: Vec<MutPrimer>,
    pub mode: String,
    pub warnings: Vec<String>,
    #[serde(rename = "replacementLength")]
    pub replacement_length: usize,
    pub delta: i64,
}

/// Primers to replace bases `[from, to)` with `replacement` (empty to delete, longer than the region to insert),
/// for a circular template. Mode "back-to-back" makes two primers that sit side by side and point away from the
/// change; mode "overlap" makes a pair that are complementary to each other and carry the change in the middle.
pub fn design_mutagenesis(seq: &str, circular: bool, change: &ChangeIn, opts: &MutOpts) -> Result<MutDesign, String> {
    let mode = opts.mode.clone().unwrap_or_else(|| "back-to-back".into());
    let target_tm = opts.target_tm.unwrap_or(60.0);
    let (min_len, max_len) = (opts.min_len.unwrap_or(18), opts.max_len.unwrap_or(35));
    let n = seq.len() as i64;
    let (from, to) = (change.from, change.to);
    let rep = clean_primer(&change.replacement);
    if !circular { return Err("Mutagenesis primers are designed for a circular plasmid.".into()) }
    if !(from >= 0 && to >= from && to <= n) { return Err("Choose the bases to change inside the sequence first.".into()) }
    let mut warnings: Vec<String> = Vec::new();
    let tm_of = |s: &str| thermo::tm(s, &opts.conditions, &TmOpts::default()).tm;
    // the shortest stretch (starting at `at`, going in `dir`) whose Tm reaches the target
    let grow = |at: i64, dir: i64| -> String {
        for len in min_len..=max_len {
            let s = if dir > 0 { take(seq, at, len, true) } else { take(seq, at - len, len, true) }.unwrap_or_default();
            if tm_of(&s) >= target_tm { return s }
        }
        if dir > 0 { take(seq, at, max_len, true) } else { take(seq, at - max_len, max_len, true) }.unwrap_or_default()
    };
    let primers: Vec<MutPrimer>;
    if mode == "overlap" {
        let (left, right) = (grow(from, -1), grow(to, 1));
        let fwd = format!("{left}{rep}{right}");
        // the two primers are complementary to each other, so the whole primer pairs perfectly with its partner: that is
        // the Tm given (role 'whole primer'); each flank's own Tm is given too, since the flanks are what pair with the template
        let (tm_left, tm_right) = (tm_of(&left), tm_of(&right));
        let whole_tm = tm_of(&fwd);
        let mk = |name: &str, seq: String, role: &str, tl: f64, tr: f64, l: String, r: String| MutPrimer {
            name: name.into(), length: seq.len(), seq, role: role.into(), whole: Some(fwd.clone()), tm_left: Some(tl), tm_right: Some(tr),
            left: Some(l), right: Some(r), annealed: None, tm: whole_tm, tm_part: "whole primer (paired with the other primer)".into(),
        };
        primers = vec![
            mk("mut-fwd", fwd.clone(), "forward, carries the change", tm_left, tm_right, left.clone(), right.clone()),
            mk("mut-rev", dna::reverse_complement(&fwd), "reverse, complementary to the forward primer", tm_right, tm_left, dna::reverse_complement(&right), dna::reverse_complement(&left)),
        ];
        if fwd.len() > 45 { warnings.push(format!("The primers are {} bases long; very long primers may need PAGE purification.", fwd.len())) }
    } else {
        let down = grow(to, 1); // anneals just after the change
        let up = grow(from, -1); // anneals just before it
        let mk = |name: &str, seq: String, role: String, annealed: String| MutPrimer {
            name: name.into(), length: seq.len(), tm: tm_of(&annealed), seq, role, whole: None, tm_left: None, tm_right: None, left: None, right: None,
            annealed: Some(annealed), tm_part: "pairing part".into(),
        };
        primers = vec![
            mk("mut-fwd", format!("{rep}{down}"), format!("forward: new bases first, then {} bases after the change", down.len()), down.clone()),
            mk("mut-rev", dna::reverse_complement(&up), format!("reverse: anneals just before the change, {} bases", up.len()), dna::reverse_complement(&up)),
        ];
        if (tm_of(&down) - tm_of(&up)).abs() > 3.0 { warnings.push("The two annealing regions differ by more than 3 °C.".into()) }
    }
    Ok(MutDesign { primers, mode, warnings, replacement_length: rep.len(), delta: rep.len() as i64 - (to - from) })
}
