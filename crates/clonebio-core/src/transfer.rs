//! Annotation transfer: aligns a sequence that has annotations to a sequence that has none, or fewer, and carries each
//! annotation across, saying for every one whether it arrived whole, arrived with changes, arrived cut short, or did not arrive
//! at all. Port of `main:app/js/core/transfer.js`.
//!
//! Nothing is added to a document here; the caller decides which of the carried annotations to keep.
//!
//! The alignment itself is the `align` module (not ported yet), so [`transfer`] takes it as a closure: given the two sequences,
//! the mode and the molecule, it gives the two gapped rows, the identity, the number of aligned columns and the score.
//!
//!   - `orientation`: "forward" or "reverse" (the target, or its reverse complement, lined up better; on "reverse" the strands are flipped).
//!   - `weak`: the sequences are too different for the result to mean much.
//!   - per annotation `status`: "identical" (every base lines up with the same base), "mutated" (every base is there but some
//!     differ or have bases added or removed inside), "truncated" (bases are missing at one or both ends; `missing5` and
//!     `missing3` count them, in the annotation's own reading direction), "lost" (nothing, or less than `min_coverage`, of it lines up).

use crate::align;
use serde::Serialize;
use serde_json::Value;

use crate::dna;
use crate::edit::{Document, Feature, Location};
use crate::rows;

const MAX_SUBS: usize = 25;

/// Options (defaults: identity 0.8, gap share 0.2, coverage 0.1, mode "overlap").
#[derive(Debug, Clone)]
pub struct TransferOpts { pub min_identity: f64, pub max_gap_share: f64, pub min_coverage: f64, pub mode: String }

impl Default for TransferOpts {
    fn default() -> Self { TransferOpts { min_identity: 0.8, max_gap_share: 0.2, min_coverage: 0.1, mode: "overlap".into() } }
}

/// A pairwise alignment as far as transfer needs it: the two gapped rows (`-` is a gap), the identity over aligned columns,
/// how many columns have a base in both rows, and the score.
#[derive(Debug, Clone, PartialEq)]
pub struct Alignment { pub a: String, pub b: String, pub identity: f64, pub aligned: f64, pub score: f64 }

/// `align::pairwise` for the mode ("global", "local" or "overlap") and the molecule ("DNA" or "protein").
fn pairwise(a: &str, b: &str, mode: &str, molecule: &str) -> Result<Alignment, String> {
    let mode = match mode { "global" => align::Mode::Global, "local" => align::Mode::Local, _ => align::Mode::Overlap };
    let molecule = if molecule == "protein" { align::Molecule::Protein } else { align::Molecule::Dna };
    let r = align::pairwise(a, b, &align::Options { mode, molecule, ..Default::default() })?;
    Ok(Alignment { a: r.a, b: r.b, identity: r.identity, aligned: r.aligned as f64, score: r.score })
}

/// A base that differs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Substitution {
    #[serde(rename = "sourcePos")] pub source_pos: i64,
    #[serde(rename = "targetPos")] pub target_pos: i64,
    pub from: String,
    pub to: String,
}

/// One annotation carried (or not) to the target.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Carried {
    pub source: Feature,
    pub status: String,
    pub coverage: f64,
    pub identity: f64,
    pub mismatches: i64,
    pub substitutions: Vec<Substitution>,
    #[serde(rename = "insertedBases")] pub inserted_bases: i64,
    #[serde(rename = "deletedBases")] pub deleted_bases: i64,
    pub missing5: i64,
    pub missing3: i64,
    /// The annotation as it would be in the target, with a note saying where it came from.
    pub target: Option<Feature>,
    pub notes: Vec<String>,
    /// Coding annotations only: `{ frameOk, codons, internalStops, startKept, aaDifferences }` (absent for a place between bases, null otherwise).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protein: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Counts { pub identical: usize, pub mutated: usize, pub truncated: usize, pub lost: usize }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TransferResult {
    pub orientation: String,
    pub identity: f64,
    pub aligned: f64,
    pub score: f64,
    pub weak: bool,
    pub features: Vec<Carried>,
    pub counts: Counts,
}

/// For every base of the source: the index of the base it lines up with in the target (or -1), from the two gapped rows.
pub fn columns(a: &str, b: &str) -> Vec<i64> {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut map = Vec::new();
    let mut ti = 0i64;
    for k in 0..a.len() {
        if a[k] != b'-' { map.push(if b.get(k).is_some_and(|&c| c != b'-') { ti } else { -1 }) }
        if b.get(k).is_some_and(|&c| c != b'-') { ti += 1 }
    }
    map
}

fn comp_char(c: u8) -> char { if b"ACGTRYSWKMBDHVN".contains(&c) { dna::complement_base(c) as char } else { c as char } }

fn plural(n: i64) -> &'static str { if n == 1 { "" } else { "s" } }

/// Carries the annotations of `source` to `target`. Errors when one is protein and the other is not, or either has no letters.
pub fn transfer(source: &Document, target: &Document, opts: Option<&TransferOpts>) -> Result<TransferResult, String> {
    let default = TransferOpts::default();
    let o = opts.unwrap_or(&default);
    let protein = source.is_protein();
    if target.is_protein() != protein { return Err("Annotations can only be carried between two nucleic acid sequences or two protein sequences.".into()) }
    let (s_seq, t_seq) = (source.seq.to_uppercase(), target.seq.to_uppercase());
    if s_seq.is_empty() || t_seq.is_empty() { return Err("Both sequences need at least one letter.".into()) }
    let (m, n) = (t_seq.len() as i64, s_seq.len() as i64);
    let molecule = if protein { "protein" } else { "DNA" };
    let mut aln = pairwise(&s_seq, &t_seq, &o.mode, molecule)?;
    let mut reverse = false;
    if !protein {
        let r = pairwise(&s_seq, &dna::reverse_complement(&t_seq), &o.mode, molecule)?;
        if r.score > aln.score { aln = r; reverse = true }
    }
    let map = columns(&aln.a, &aln.b);
    // the target's letters in the orientation they were aligned in
    let t_aligned: Vec<u8> = if reverse { dna::reverse_complement(&t_seq).into_bytes() } else { t_seq.clone().into_bytes() };
    let to_target = |i: i64| if reverse { m - 1 - i } else { i };       // an index in the aligned orientation -> the target's own index
    // gap columns between the first and the last column that pair two bases: ends that hang free are not counted
    let (ab, bb) = (aln.a.as_bytes(), aln.b.as_bytes());
    let (mut first_col, mut last_col) = (-1i64, -1i64);
    for k in 0..ab.len() { if ab[k] != b'-' && bb.get(k).is_some_and(|&c| c != b'-') { if first_col < 0 { first_col = k as i64 } last_col = k as i64 } }
    let mut inner_gaps = 0.0;
    let mut k = first_col;
    while k >= 0 && k <= last_col { if ab[k as usize] == b'-' || bb.get(k as usize) == Some(&b'-') { inner_gaps += 1.0 } k += 1 }
    let mut result = TransferResult {
        orientation: if reverse { "reverse" } else { "forward" }.into(), identity: aln.identity, aligned: aln.aligned, score: aln.score,
        weak: aln.identity < o.min_identity || inner_gaps > o.max_gap_share * 1f64.max(aln.aligned), features: vec![], counts: Counts { identical: 0, mutated: 0, truncated: 0, lost: 0 },
    };
    let sb = s_seq.as_bytes();
    for f in source.features.iter().filter(|f| f.type_.as_deref() != Some("source") && !f.locations.is_empty()) {
        // every base of the annotation, part by part (a part that runs over the origin is two pieces)
        let mut parts: Vec<(i64, i64)> = Vec::new();
        for l in &f.locations {
            if l.site == Some(true) || l.from == l.to { continue }
            if l.from > l.to { parts.push((l.from, n)); parts.push((0, l.to)) } else { parts.push((l.from, l.to)) }
        }
        let total: i64 = parts.iter().map(|p| p.1 - p.0).sum();
        let mut notes: Vec<String> = Vec::new();
        if total == 0 {
            result.features.push(Carried { source: f.clone(), status: "lost".into(), coverage: 0.0, identity: 0.0, mismatches: 0, substitutions: vec![], inserted_bases: 0, deleted_bases: 0, missing5: 0, missing3: 0, target: None, notes: vec!["It marks a place between bases, which cannot be carried across.".into()], protein: None });
            result.counts.lost += 1;
            continue;
        }
        // gather the aligned bases in sequence order
        let idx: Vec<i64> = parts.iter().flat_map(|p| p.0..p.1).collect();
        let mapped: Vec<i64> = idx.iter().map(|&i| map.get(i.max(0) as usize).copied().filter(|_| i >= 0).unwrap_or(-1)).collect();
        let covered = mapped.iter().filter(|&&x| x >= 0).count() as i64;
        let mut matches = 0i64;
        let mut subs: Vec<Substitution> = Vec::new();
        let (mut inserted, mut deleted) = (0i64, 0i64);
        let (mut prev_t, mut prev_s, mut first_ok, mut last_ok) = (-1i64, -1i64, -1i64, -1i64);
        for (k, &i) in idx.iter().enumerate() {
            let t = mapped[k];
            if t < 0 { continue }
            let (sc, tc) = (sb.get(i as usize).copied(), t_aligned.get(t as usize).copied());
            if sc.is_some() && sc == tc { matches += 1 } else if subs.len() < MAX_SUBS {
                subs.push(Substitution {
                    source_pos: i + 1, target_pos: to_target(t) + 1,
                    from: sc.map_or("undefined".to_string(), |c| (c as char).to_string()),
                    to: tc.map_or("undefined".to_string(), |c| if reverse { comp_char(c).to_string() } else { (c as char).to_string() }),
                });
            }
            if first_ok < 0 { first_ok = k as i64 }
            last_ok = k as i64;
            if prev_t >= 0 {
                if t - prev_t > 1 { inserted += t - prev_t - 1 }
                if k as i64 - prev_s > 1 { deleted += k as i64 - prev_s - 1 }
            }
            prev_t = t;
            prev_s = k as i64;
        }
        let mismatches = covered - matches;
        let coverage = covered as f64 / total as f64;
        // bases missing at the two ends, counted along the annotation's own direction (a reverse-strand annotation starts at its high end)
        let lead = if first_ok < 0 { total } else { first_ok };
        let trail = if first_ok < 0 { 0 } else { total - 1 - last_ok };
        let reading = f.strand.is_some_and(|s| s < 0);
        let (missing5, missing3) = if reading { (trail, lead) } else { (lead, trail) };
        let status = if coverage < o.min_coverage || covered == 0 { "lost" } else if lead > 0 || trail > 0 { "truncated" } else if mismatches > 0 || inserted > 0 || deleted > 0 { "mutated" } else { "identical" };
        let mut entry = Carried {
            source: f.clone(), status: status.into(), coverage, identity: if covered > 0 { matches as f64 / covered as f64 } else { 0.0 }, mismatches, substitutions: subs,
            inserted_bases: inserted, deleted_bases: deleted, missing5, missing3, target: None, notes: vec![], protein: Some(Value::Null),
        };
        if status == "lost" {
            notes.push(if covered == 0 { "Nothing of it lines up with the other sequence.".to_string() } else { format!("Only {}% of it lines up, too little to carry across.", (coverage * 100.0 + 0.5).floor()) });
            entry.notes = notes;
        } else {
            if missing5 > 0 { notes.push(format!("{missing5} base{} missing at its 5\u{2032} end.", plural(missing5))) }
            if missing3 > 0 { notes.push(format!("{missing3} base{} missing at its 3\u{2032} end.", plural(missing3))) }
            if mismatches > 0 { notes.push(format!("{mismatches} base{} differ{}.", plural(mismatches), if mismatches == 1 { "s" } else { "" })) }
            if deleted > 0 { notes.push(format!("{deleted} base{} removed inside it.", plural(deleted))) }
            if inserted > 0 { notes.push(format!("{inserted} base{} added inside it.", plural(inserted))) }
            // where it sits in the target: each part spans the first to the last of its bases that line up
            let mut locs: Vec<Location> = Vec::new();
            let mut k0 = 0usize;
            let f_strand = f.strand.unwrap_or(0);
            for p in &parts {
                let len = (p.1 - p.0) as usize;
                let ts: Vec<i64> = mapped[k0..k0 + len].iter().copied().filter(|&x| x >= 0).collect();
                k0 += len;
                if ts.is_empty() { continue }
                let (lo, hi) = (*ts.iter().min().unwrap(), *ts.iter().max().unwrap() + 1);
                let strand = if reverse { -f_strand } else { f_strand };
                locs.push(if reverse { Location::new(m - hi, m - lo, strand) } else { Location::new(lo, hi, strand) });
            }
            if reverse { locs.sort_by_key(|l| l.from) }
            let mut q = f.qualifiers.clone();
            if status != "identical" { q.shift_remove("translation"); }
            let words = match status { "identical" => "carried across unchanged", "mutated" => "carried across with changes", _ => "carried across but cut short" };
            let mut note = match q.get("note") { Some(Value::Array(a)) => a.clone(), _ => vec![] };
            note.push(Value::String(format!("Carried from {} by alignment: {words}{}.", source.name.as_deref().unwrap_or("undefined"), if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(" ")) })));
            q.insert("note".into(), Value::Array(note));
            let tf = Feature {
                id: Some(Value::from(0)), type_: f.type_.clone(), name: f.name.clone(), strand: Some(if reverse { -f_strand } else { f_strand }),
                locations: locs.clone(), qualifiers: q, color: f.color.clone(), ..Default::default()
            };
            if f.type_.as_deref() == Some("CDS") && !protein {
                let cods = rows::codons_of(&t_seq, &tf);
                let src_cods = rows::codons_of(&s_seq, f);
                let src_stops: std::collections::HashSet<usize> = src_cods.iter().enumerate().filter(|(i, c)| c.aa == "*" && i + 1 < src_cods.len()).map(|(i, _)| i + 1).collect();
                let stops: Vec<usize> = cods.iter().enumerate().filter(|(i, c)| c.aa == "*" && i + 1 < cods.len() && !src_stops.contains(&(i + 1))).map(|(i, _)| i + 1).collect();
                let aa_diff = (0..cods.len().min(src_cods.len())).filter(|&i| cods[i].aa != src_cods[i].aa).count() as i64;
                let frame_ok = locs.iter().map(|p| p.to - p.from).sum::<i64>() % 3 == total % 3;
                let start_kept = src_cods.is_empty() || cods.is_empty() || src_cods[0].aa != "M" || cods[0].aa == "M";
                entry.protein = Some(serde_json::json!({ "frameOk": frame_ok, "codons": cods.len(), "internalStops": stops, "startKept": start_kept, "aaDifferences": aa_diff }));
                if !frame_ok { notes.push("Its length changed by a number of bases that is not a multiple of 3, so the reading frame is broken.".into()) }
                if let Some(s) = stops.first() { notes.push(format!("The protein now stops early, at codon {s}.")) }
                if !start_kept { notes.push("It no longer starts with a start codon.".into()) }
                if status == "mutated" && stops.is_empty() && frame_ok && aa_diff > 0 { notes.push(format!("{aa_diff} amino acid{} differ{}.", plural(aa_diff), if aa_diff == 1 { "s" } else { "" })) }
                else if status == "mutated" && stops.is_empty() && frame_ok && aa_diff == 0 { notes.push("The protein is unchanged.".into()) }
            }
            entry.target = Some(tf);
            entry.notes = notes;
        }
        *match status { "identical" => &mut result.counts.identical, "mutated" => &mut result.counts.mutated, "truncated" => &mut result.counts.truncated, _ => &mut result.counts.lost } += 1;
        result.features.push(entry);
    }
    Ok(result)
}

/// The target annotations of a result, for the picked indexes (all that arrived, when `picks` is not given).
pub fn features_to_add(result: &TransferResult, picks: Option<&[usize]>) -> Vec<Feature> {
    result.features.iter().enumerate().filter(|(i, _)| picks.is_none_or(|p| p.contains(i))).filter_map(|(_, e)| e.target.clone()).collect()
}
