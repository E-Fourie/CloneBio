//! Whole-plasmid check from reads: "does this run match my plasmid?", in the style of a whole-plasmid sequencing report.
//!
//! Every read is aligned to the circular reference (either strand, over the origin) with `contig::place`; the aligned bases are
//! piled up per reference position; the consensus is the majority at each position; the consensus is then compared with the
//! reference. Reported: substitutions, deletions and insertions (called when at least `min_fraction` of the reads covering the
//! position agree), positions where a sizeable minority disagrees (a mixed population, flagged but not called), coverage and its
//! gaps, how many reads cross the origin, and a verdict in words.
//!
//! The verdict is a statement about the reads given, not a guarantee: homopolymer-length errors, which long-read chemistries make
//! often, are voted away only when the depth is enough. Nothing here is a variant caller for diploid or pooled samples.

use crate::contig::{self, ReadIn};
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct CheckOpts {
    /// The reference is a circle (default true).
    pub circular: bool,
    /// A read matching the reference worse than this, counted as matching bases over the read's whole length, is set aside (default 0.75, loose on purpose: raw long reads).
    pub min_identity: f64,
    /// A read aligned over fewer bases than this is set aside (default 100).
    pub min_aligned: f64,
    /// A read must have at least this share of its bases aligned (default 0.6); random sequence can align locally, a real read aligns along its length.
    pub min_read_fraction: f64,
    /// Fewest reads covering a position for the consensus to be called there (default 5).
    pub min_depth: usize,
    /// Share of the reads at a position that must agree for a difference to be called (default 0.6).
    pub min_fraction: f64,
    /// A disagreeing minority at least this share (and at least 3 reads) is reported as mixed (default 0.25).
    pub mixed_fraction: f64,
    /// Bases below this Phred score do not vote (default 0: all vote).
    pub min_q: f64,
    /// The most reads aligned; the rest are ignored, longest first kept (default 300).
    pub max_reads: usize,
}
impl Default for CheckOpts {
    fn default() -> Self {
        CheckOpts { circular: true, min_identity: 0.75, min_aligned: 100.0, min_read_fraction: 0.6, min_depth: 5, min_fraction: 0.6, mixed_fraction: 0.25, min_q: 0.0, max_reads: 300 }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Variant {
    /// "substitution", "deletion" or "insertion".
    #[serde(rename = "type")]
    pub kind: String,
    /// 1-based position of the first affected reference base (for an insertion: the base it follows).
    pub pos: usize,
    #[serde(rename = "ref")]
    pub ref_: String,
    pub alt: String,
    /// Reads covering the position, and how many of them show this difference.
    pub depth: usize,
    pub support: usize,
    pub fraction: f64,
    /// "called" (the consensus differs from the reference) or "mixed" (a minority only; the consensus keeps the reference).
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Gap { pub from: usize, pub to: usize }

#[derive(Clone, Debug, Serialize)]
pub struct ReadCounts {
    pub total: usize,
    pub aligned: usize,
    pub unplaced: usize,
    pub forward: usize,
    pub reverse: usize,
    /// Reads left out because of `max_reads`.
    pub skipped: usize,
    #[serde(rename = "meanIdentity")]
    pub mean_identity: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Coverage {
    pub mean: f64,
    pub min: usize,
    pub max: usize,
    /// Share of positions with at least `min_depth` reads.
    #[serde(rename = "fractionCalled")]
    pub fraction_called: f64,
    /// 1-based inclusive ranges below `min_depth` (a range over the origin has from > to).
    pub gaps: Vec<Gap>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Origin {
    /// Reads whose alignment runs over the end/start of the reference sequence.
    #[serde(rename = "spanningReads")]
    pub spanning_reads: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckReport {
    /// match | differences | incomplete | no_match | no_reads
    pub verdict: String,
    pub headline: String,
    pub text: String,
    #[serde(rename = "referenceLength")]
    pub reference_length: usize,
    pub circular: bool,
    pub reads: ReadCounts,
    pub coverage: Coverage,
    pub origin: Origin,
    pub variants: Vec<Variant>,
    /// The consensus: the reference with the called differences applied; positions without enough depth keep the reference letter.
    pub consensus: String,
    #[serde(rename = "consensusLength")]
    pub consensus_length: usize,
    /// Per reference position (0-based) number of reads covering it.
    pub depth: Vec<usize>,
}

fn rc_char(c: char) -> char { match c { 'A' => 'T', 'T' => 'A', 'C' => 'G', 'G' => 'C', o => o } }

fn group(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(',') } out.push(c) }
    out
}

pub fn check(reference: &str, reads: &[ReadIn], opts: &CheckOpts) -> CheckReport {
    let refv: Vec<char> = reference.to_uppercase().chars().map(|c| if "ACGT".contains(c) { c } else { 'N' }).collect();
    let n = refv.len();
    let ref_s: String = refv.iter().collect();
    let total = reads.len();
    let mut order: Vec<usize> = (0..total).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(reads[i].bases.as_deref().map_or(0, str::len)));
    let skipped = total.saturating_sub(opts.max_reads);
    order.truncate(opts.max_reads);
    let mut counts = vec![[0u32; 5]; n]; // A C G T deletion
    let mut ins: Vec<std::collections::HashMap<String, u32>> = (0..n).map(|_| Default::default()).collect();
    let (mut aligned, mut fwd, mut rev, mut idsum, mut spanning) = (0usize, 0usize, 0usize, 0.0f64, 0usize);
    if n > 0 {
        for &ri in &order {
            let r = &reads[ri];
            let bases: Vec<char> = r.bases.as_deref().unwrap_or("").to_uppercase().chars().map(|c| if "ACGT".contains(c) { c } else { 'N' }).collect();
            if (bases.len() as f64) < opts.min_aligned { continue }
            let mut q = r.quality.clone();
            q.resize(bases.len(), 40.0);
            let Some(p) = contig::place(&ref_s, &bases, &q, opts.circular) else { continue };
            if (p.aligned as f64) < opts.min_aligned || (p.matches as f64) < opts.min_identity * bases.len() as f64 || (p.aligned as f64) < opts.min_read_fraction * bases.len() as f64 { continue }
            aligned += 1;
            idsum += p.matches as f64 / bases.len() as f64;
            if p.reversed { rev += 1 } else { fwd += 1 }
            let mut wraps = false;
            let mut prev: i64 = -1;
            for i in 0..p.bases.len() {
                let rp = p.map[i];
                if rp < 0 { continue }
                if prev >= 0 && rp < prev && prev - rp > (n as i64) / 2 { wraps = true }
                prev = rp;
                if p.bases[i] == 'N' || p.quality[i] < opts.min_q { continue }
                let k = match p.bases[i] { 'A' => 0, 'C' => 1, 'G' => 2, _ => 3 };
                counts[rp as usize][k] += 1;
            }
            if wraps { spanning += 1 }
            for &d in &p.deletions { counts[d as usize][4] += 1 }
            // insertions: runs of read bases that sit after the same reference position
            let mut i = 0;
            while i < p.insertions.len() {
                let (ri0, after) = p.insertions[i];
                let mut s = String::new();
                s.push(p.bases[ri0]);
                let mut j = i + 1;
                while j < p.insertions.len() && p.insertions[j].1 == after && p.insertions[j].0 == p.insertions[j - 1].0 + 1 { s.push(p.bases[p.insertions[j].0]); j += 1 }
                if after >= 0 && (after as usize) < n && !s.contains('N') { *ins[after as usize].entry(s).or_insert(0) += 1 }
                i = j;
            }
        }
    }
    let depth: Vec<usize> = counts.iter().map(|c| c.iter().sum::<u32>() as usize).collect();
    let letters = ['A', 'C', 'G', 'T'];
    let mut variants: Vec<Variant> = Vec::new();
    let mut consensus = String::new();
    let mut i = 0;
    while i < n {
        let d = depth[i];
        let c = counts[i];
        let reference_letter = refv[i];
        if d < opts.min_depth {
            consensus.push(reference_letter);
            i += 1;
            continue;
        }
        // best call among the four bases and a deletion
        let (mut best, mut best_n) = (0usize, 0u32);
        for k in 0..5 { if c[k] > best_n { best = k; best_n = c[k] } }
        let frac = best_n as f64 / d as f64;
        let ref_k = letters.iter().position(|&x| x == reference_letter);
        if best == 4 && frac >= opts.min_fraction {
            // a run of deleted positions is one deletion
            let start = i;
            let mut j = i;
            while j < n && depth[j] >= opts.min_depth && (0..4).all(|k| counts[j][4] > counts[j][k]) && counts[j][4] as f64 / depth[j] as f64 >= opts.min_fraction { j += 1 }
            let sup = (start..j).map(|x| counts[x][4]).min().unwrap_or(0) as usize;
            let dep = (start..j).map(|x| depth[x]).min().unwrap_or(d);
            variants.push(Variant { kind: "deletion".into(), pos: start + 1, ref_: refv[start..j].iter().collect(), alt: String::new(), depth: dep, support: sup, fraction: sup as f64 / dep.max(1) as f64, status: "called".into() });
            i = j.max(i + 1);
            // insertion after a deleted stretch is not looked for
            continue;
        }
        if best < 4 && Some(best) != ref_k && frac >= opts.min_fraction {
            variants.push(Variant { kind: "substitution".into(), pos: i + 1, ref_: reference_letter.to_string(), alt: letters[best].to_string(), depth: d, support: best_n as usize, fraction: frac, status: "called".into() });
            consensus.push(letters[best]);
        } else {
            consensus.push(reference_letter);
            // a minority worth a look
            let mut minor: Option<(usize, u32)> = None;
            for k in 0..5 { if Some(k) != ref_k && !(best != 4 && k == best && Some(best) == ref_k) && k != 4 && c[k] > minor.map_or(0, |m| m.1) { minor = Some((k, c[k])) } }
            if let Some((k, cnt)) = minor { if cnt >= 3 && cnt as f64 / d as f64 >= opts.mixed_fraction {
                variants.push(Variant { kind: "substitution".into(), pos: i + 1, ref_: reference_letter.to_string(), alt: letters[k].to_string(), depth: d, support: cnt as usize, fraction: cnt as f64 / d as f64, status: "mixed".into() });
            } }
        }
        // an insertion after this base
        if let Some((s, &cnt)) = ins[i].iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))) {
            let f = cnt as f64 / d as f64;
            if cnt >= 3 && f >= opts.mixed_fraction {
                let called = f >= opts.min_fraction;
                variants.push(Variant { kind: "insertion".into(), pos: i + 1, ref_: String::new(), alt: s.clone(), depth: d, support: cnt as usize, fraction: f, status: if called { "called" } else { "mixed" }.into() });
                if called { consensus.push_str(s) }
            }
        }
        i += 1;
    }
    variants.sort_by_key(|a| a.pos);
    // coverage
    let called: Vec<bool> = depth.iter().map(|&d| d >= opts.min_depth).collect();
    let low: Vec<bool> = called.iter().map(|x| !x).collect();
    let gaps: Vec<Gap> = contig::ranges_of(&low, true, opts.circular).iter().map(|r| Gap { from: r.from as usize + 1, to: if r.to == 0 { n } else { r.to as usize } }).collect();
    let coverage = Coverage {
        mean: if n > 0 { depth.iter().sum::<usize>() as f64 / n as f64 } else { 0.0 },
        min: depth.iter().copied().min().unwrap_or(0),
        max: depth.iter().copied().max().unwrap_or(0),
        fraction_called: if n > 0 { called.iter().filter(|x| **x).count() as f64 / n as f64 } else { 0.0 },
        gaps,
    };
    let called_v: Vec<&Variant> = variants.iter().filter(|v| v.status == "called").collect();
    let mixed_v = variants.len() - called_v.len();
    let (verdict, headline) = if n == 0 || total == 0 {
        ("no_reads", "No reads or no reference to compare.".to_string())
    } else if aligned == 0 || (aligned as f64) < 0.5 * (total - skipped).max(1) as f64 {
        ("no_match", format!("Only {} of {} reads align to the reference: the run does not look like this plasmid.", aligned, total - skipped))
    } else if !called_v.is_empty() {
        ("differences", format!("The consensus differs from the reference at {} site(s).", called_v.len()))
    } else if coverage.fraction_called < 1.0 {
        ("incomplete", format!("No differences found, but {:.1}% of the plasmid has fewer than {} reads, so it is not fully checked.", 100.0 * (1.0 - coverage.fraction_called), opts.min_depth))
    } else {
        ("match", "The reads give a consensus identical to the reference over its whole length.".to_string())
    };
    let mut text = String::new();
    text.push_str(&format!("{}\n", headline));
    text.push_str(&format!("Reference: {} bp, {}. Reads: {} given, {} aligned ({} forward, {} reverse), mean read identity {:.1}%.\n", group(n), if opts.circular { "circular" } else { "linear" }, total, aligned, fwd, rev, if aligned > 0 { 100.0 * idsum / aligned as f64 } else { 0.0 }));
    text.push_str(&format!("Depth: mean {:.0}x, minimum {}x, maximum {}x; {:.1}% of positions have at least {} reads.\n", coverage.mean, coverage.min, coverage.max, 100.0 * coverage.fraction_called, opts.min_depth));
    if opts.circular { text.push_str(&format!("{} read(s) run across the origin, which checks the join of the circle.\n", spanning)) }
    for g in &coverage.gaps { text.push_str(&format!("Low coverage: {}-{}.\n", g.from, g.to)) }
    for v in &variants {
        let what = match v.kind.as_str() {
            "substitution" => format!("{}{}>{}", v.ref_, v.pos, v.alt),
            "deletion" => format!("deletion of {} base(s) {} at {}", v.ref_.len(), v.ref_, v.pos),
            _ => format!("insertion of {} after {}", v.alt, v.pos),
        };
        text.push_str(&format!("{}: {} ({} of {} reads, {:.0}%){}\n", if v.status == "called" { "Difference" } else { "Mixed" }, what, v.support, v.depth, 100.0 * v.fraction, if v.status == "mixed" { "; a minority only, not applied to the consensus" } else { "" }));
    }
    if mixed_v > 0 && called_v.is_empty() { text.push_str("Mixed sites can mean a mixed population or a sequencing error pattern; check the reads there.\n") }
    let consensus_length = consensus.chars().count();
    let _ = rc_char; // kept for callers that extend this module
    CheckReport {
        verdict: verdict.into(), headline, text, reference_length: n, circular: opts.circular,
        reads: ReadCounts { total, aligned, unplaced: total - skipped - aligned, forward: fwd, reverse: rev, skipped, mean_identity: if aligned > 0 { idsum / aligned as f64 } else { 0.0 } },
        coverage, origin: Origin { spanning_reads: spanning }, variants, consensus, consensus_length, depth,
    }
}

/// The reads of FASTQ text as `ReadIn` (Phred+33), and the count of lines that could not be read (the first problem stops the read).
pub fn reads_from_fastq(text: &str, max_reads: usize) -> Result<Vec<ReadIn>, String> {
    let mut out = Vec::new();
    for r in crate::readers::fastq_records(text, crate::readers::ReadOpts { max_records: max_reads, ..Default::default() }) {
        let r = r.map_err(|e| e.message)?;
        let quality = r.qual.bytes().map(|b| b.saturating_sub(33) as f64).collect();
        out.push(ReadIn { name: Some(r.name), bases: Some(r.seq), quality });
    }
    Ok(out)
}
