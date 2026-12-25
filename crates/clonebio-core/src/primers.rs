//! Primer maths: melting temperature, quality checks, and estimates of hairpin and dimer stability (from the fold in
//! `fold.rs`). Port of `main:app/js/core/primers.js`.
//!
//! Melting temperature is computed in `thermo` (the only place that evaluates it); `tm` here is a number-only
//! wrapper. Hairpin and dimer free energies are estimates from a nearest-neighbour fold, for ranking and flagging;
//! they are not a full thermodynamic fold.

use crate::fold;
use crate::thermo::{self, js_is_space, js_num_str, js_round, js_to_fixed, TmOpts, TmResult};
use serde::Serialize;
use serde_json::{json, Value};

/// The old four-field conditions with defaults filled in (the stored shape); the model itself reads schema 2.
pub fn conditions(c: &Value) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("mono".into(), json!(thermo::DEFAULT_MONO));
    m.insert("mg".into(), json!(thermo::DEFAULT_MG));
    m.insert("dntp".into(), json!(thermo::DEFAULT_DNTP));
    m.insert("conc".into(), json!(thermo::DEFAULT_CONC));
    if let Some(o) = c.as_object() { for (k, v) in o { m.insert(k.clone(), v.clone()); } }
    Value::Object(m)
}

/// Melting temperature in degrees C of `seq` paired with its perfect complement: a number (NaN if it cannot be
/// calculated). The full result is `thermo::tm`.
pub fn tm(seq: &str, cond: &Value) -> f64 { thermo::tm(seq, cond, &TmOpts::default()).tm }

/// Percentage of G and C among the A, C, G, T of `seq`.
pub fn gc_percent(seq: &str) -> f64 {
    let s = thermo::clean(seq);
    if s.is_empty() { 0.0 } else { (100.0 * s.bytes().filter(|b| *b == b'G' || *b == b'C').count() as f64) / s.len() as f64 }
}

/// Longest run of one base, as a count of bases.
pub fn longest_run(s: &str) -> usize {
    let u: Vec<u16> = s.encode_utf16().collect();
    let (mut best, mut run) = (0, 0);
    for i in 0..u.len() {
        run = if i > 0 && u[i] == u[i - 1] { run + 1 } else { 1 };
        best = best.max(run);
    }
    best
}

/// Longest run of a two-base repeat (such as ATATAT), as a count of bases.
pub fn longest_dinuc_repeat(s: &str) -> usize {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut best = 0;
    let mut i = 0;
    while i + 3 < u.len() {
        if u[i] != u[i + 1] {
            let mut k = 2;
            while i + k < u.len() && u[i + k] == u[i + (k % 2)] { k += 1 }
            best = best.max(k);
        }
        i += 1;
    }
    best
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DimerEstimate {
    pub dg: f64,
    pub length: usize,
    #[serde(rename = "endsAt3")]
    pub ends_at3: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HairpinEstimate {
    pub dg: f64,
    pub stem: usize,
    #[serde(rename = "loop")]
    pub loop_len: usize,
}

/// Estimated delta G (kcal/mol) of the most stable way two oligos can pair. More negative means stickier.
pub fn dimer_estimate(a: &str, b: &str) -> DimerEstimate {
    let r = fold::dimer(a, b);
    DimerEstimate { dg: r.dg, length: r.length, ends_at3: r.ends_at3 }
}
/// Estimated delta G (kcal/mol) of the best hairpin.
pub fn hairpin_estimate(seq: &str) -> HairpinEstimate {
    let r = fold::hairpin(seq);
    HairpinEstimate { dg: r.dg, stem: r.stem, loop_len: r.loop_len }
}

/// Everything worth knowing about one primer, with plain-language warnings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Description {
    pub seq: String,
    pub length: usize,
    pub tm: f64,
    #[serde(rename = "tmInfo")]
    pub tm_info: TmResult,
    pub gc: f64,
    pub clamp: usize,
    #[serde(rename = "selfDimer")]
    pub self_dimer: DimerEstimate,
    pub hairpin: HairpinEstimate,
    #[serde(rename = "threePrime")]
    pub three_prime: f64,
    pub warnings: Vec<String>,
}

/// Everything worth knowing about one primer. The sequence given is taken to be the part that pairs with the
/// template, so its Tm is the "binding" Tm.
pub fn describe(seq: &str, cond: &Value) -> Description {
    let s = thermo::clean(seq);
    let mut warnings: Vec<String> = Vec::new();
    let tm_info = thermo::tm(seq, cond, &TmOpts::role("binding"));
    let t = tm_info.tm;
    let gc = gc_percent(&s);
    let last5 = &s[s.len().saturating_sub(5)..];
    let clamp = last5.bytes().filter(|b| *b == b'G' || *b == b'C').count();
    let self_d = dimer_estimate(&s, &s);
    let hp = hairpin_estimate(&s);
    let three_prime = fold::three_prime_stability(&s, None);
    let compact: usize = seq.to_uppercase().chars().filter(|c| !js_is_space(*c)).map(|c| c.len_utf16()).sum();
    if s.len() != compact { warnings.push("Letters other than A, C, G and T were left out of the checks below, and no melting temperature is given.".into()) }
    if s.len() < 15 { warnings.push("Short: under 15 bases may bind many places.".into()) }
    if gc < 35.0 || gc > 65.0 { warnings.push(format!("GC content {}% is outside 35–65%.", js_to_fixed(gc, 0))) }
    if clamp == 0 { warnings.push("The last 5 bases have no G or C, so the 3′ end may bind weakly.".into()) }
    if clamp == 5 { warnings.push("The last 5 bases are all G/C; a very strong 3′ end can mis-prime.".into()) }
    if longest_run(&s) >= 5 { warnings.push(format!("A run of {} of the same base.", longest_run(&s))) }
    if longest_dinuc_repeat(&s) >= 8 { warnings.push("A repeat of two bases (such as ATATATAT).".into()) }
    if self_d.ends_at3 && self_d.dg <= -6.0 {
        warnings.push(format!("The 3′ end can pair with another copy of this primer (self-dimer, about {} kcal/mol).", js_to_fixed(self_d.dg, 1)));
    } else if self_d.dg <= -9.0 {
        warnings.push(format!("Can pair with itself (self-dimer, about {} kcal/mol).", js_to_fixed(self_d.dg, 1)));
    }
    if hp.dg <= -3.0 { warnings.push(format!("Can fold back on itself (hairpin, about {} kcal/mol).", js_to_fixed(hp.dg, 1))) }
    if three_prime < -9.0 { warnings.push(format!("The last 5 bases are very stable (about {} kcal/mol); a 3′ end this sticky can mis-prime.", js_to_fixed(three_prime, 1))) }
    Description { length: s.len(), seq: s, tm: t, tm_info, gc, clamp, self_dimer: self_d, hairpin: hp, three_prime, warnings }
}

/// Length, GC content and melting temperature of any piece of DNA, and which method gave it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DnaFacts {
    pub length: usize,
    pub gc: f64,
    pub tm: f64,
    pub method: String,
    /// Short wording for a status bar.
    pub label: String,
    /// The sentence for a tooltip or footer.
    pub note: String,
    /// True above 60 bases (nearest-neighbour) and for the long-DNA formula.
    pub rough: bool,
    pub info: Option<TmResult>,
}

/// Length, GC content and melting temperature of any piece of DNA. Short pieces (8 to 120 bases of A, C, G and T)
/// use the nearest-neighbour method like primers, marked rough above 60 bases; longer ones use the GC-content
/// formula for long duplexes, also a rough guide.
pub fn dna_facts(text: &str, cond: &Value) -> DnaFacts {
    let s: String = text.to_uppercase().chars().filter(|c| c.is_ascii_uppercase()).collect();
    let acgt: String = s.chars().filter(|c| matches!(c, 'A' | 'C' | 'G' | 'T')).collect();
    let gc = if acgt.is_empty() { f64::NAN } else { (acgt.chars().filter(|c| *c == 'G' || *c == 'C').count() as f64 / acgt.len() as f64) * 100.0 };
    let (mut t, mut method, mut label, mut note, mut rough, mut info) = (f64::NAN, String::new(), String::new(), String::new(), false, None);
    if acgt.len() >= 8 && acgt.len() == s.len() && acgt.len() <= 120 {
        let i = thermo::tm(&acgt, cond, &TmOpts::role("full"));
        t = i.tm;
        method = "nearest-neighbour".into();
        label = "nearest-neighbour".into();
        note = thermo::describe_conditions(cond, Some(&i), None).tooltip;
        if acgt.len() > 60 {
            rough = true;
            label = "nearest-neighbour (rough above 60 bases)".into();
            note.push_str(" The nearest-neighbour method was tested on pieces up to 60 bases; for this length treat the number as a rough guide.");
        }
        info = Some(i);
    } else if acgt.len() > 120 {
        t = thermo::long_dna_tm(gc, acgt.len() as f64, cond);
        method = "GC formula for long DNA".into();
        label = "long-DNA formula (rough)".into();
        rough = true;
        note = format!(
            "Tm from the long-DNA formula 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length with a sodium equivalent of {} mM. A rough guide only; it does not agree exactly with the nearest-neighbour value used for shorter pieces.",
            js_num_str(js_round(thermo::effective_monovalent(cond) * 10.0) / 10.0)
        );
    }
    DnaFacts { length: s.len(), gc, tm: t, method, label, note, rough, info }
}

/// The Wallace rule: Tm = 2 (A + T) + 4 (G + C) degrees C, a rough figure for a short oligonucleotide (Wallace et
/// al. 1979). It ignores salt and strand concentration and is meant for oligonucleotides of about 14 bases or
/// fewer, so it is offered as a quick estimate, never as the Tm shown for a primer. Ambiguity codes are not counted.
pub fn wallace(seq: &str) -> f64 {
    let (mut at, mut gc) = (0.0, 0.0);
    for c in seq.to_uppercase().chars() { if c == 'A' || c == 'T' { at += 1.0 } else if c == 'G' || c == 'C' { gc += 1.0 } }
    2.0 * at + 4.0 * gc
}
