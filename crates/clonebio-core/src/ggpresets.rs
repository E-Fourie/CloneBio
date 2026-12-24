//! Golden Gate overhang-set presets of published modular standards (`data/gg-presets.json`, each overhang read from its paper) and
//! the ligase fidelity heatmap of a set. The fidelity numbers come from `fidelity.rs` (Pryor et al. 2020 counts); the presets only
//! name the sets. See the data file for sources and for the standards that could not be read (GoldenBraid, YTK).

use crate::fidelity::{self, Opts, SetFidelity};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
pub struct Preset {
    pub id: String, pub standard: String, pub label: String, pub enzyme: String,
    #[serde(default)] pub parts: Vec<String>,
    #[serde(default)] pub junctions: Vec<String>,
    #[serde(default)] pub chain: Vec<String>,
    #[serde(default)] pub closing: Option<String>,
    #[serde(default, rename = "threeBase")] pub three_base: bool,
    pub note: String, pub source: String, pub read: String,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Gap { pub standard: String, pub reason: String }
#[derive(Deserialize)]
struct File { presets: Vec<Preset>, gaps: Vec<Gap> }

fn file() -> &'static File {
    static F: OnceLock<File> = OnceLock::new();
    F.get_or_init(|| serde_json::from_str(include_str!("../data/gg-presets.json")).expect("gg-presets.json is valid"))
}
pub fn presets() -> &'static [Preset] { &file().presets }
pub fn gaps() -> &'static [Gap] { &file().gaps }
pub fn preset(id: &str) -> Option<&'static Preset> { presets().iter().find(|p| p.id == id) }

impl Preset {
    /// The overhangs of an assembly of `parts` parts in this preset (parts is ignored by fixed sets). None when the preset cannot take that many.
    pub fn overhangs(&self, parts: usize) -> Option<Vec<String>> {
        if self.chain.is_empty() { return Some(self.junctions.clone()) }
        if parts == 0 || parts > self.chain.len() - 1 { return None }
        let mut v: Vec<String> = self.chain[..=parts].to_vec();
        if let Some(c) = &self.closing { v.push(c.clone()) }
        Some(v)
    }
}

/// The fidelity of a preset's set with the table of its enzyme (None for three-base sets, which the data do not cover).
pub fn fidelity_of(p: &Preset, parts: usize) -> Option<SetFidelity> {
    if p.three_base { return None }
    let set = p.overhangs(parts)?;
    Some(fidelity::set_fidelity(&set, &Opts { data: None, enzyme: Some(&p.enzyme) }))
}

/// The ligase fidelity heatmap of a set: rows and columns are the overhangs and their reverse complements, a cell is the share of the
/// row overhang's ligation signal that goes to the column overhang (the measured counts of `fidelity::affinity`). The cognate pairs
/// (an overhang with its own reverse complement) are marked; every other cell is cross-talk.
#[derive(Debug, Clone, Serialize)]
pub struct Heatmap {
    pub labels: Vec<String>,
    pub share: Vec<Vec<f64>>,
    pub cognate: Vec<(usize, usize)>,
    /// Cross-talk cells whose share is at or above 1 - fidelity::LIMIT_MEDIUM (10%), by themselves enough to push a junction under 90%.
    pub high: Vec<(usize, usize)>,
    pub fidelity: SetFidelity,
}

pub fn heatmap(set: &[String], opts: &Opts) -> Heatmap {
    let f = fidelity::set_fidelity(set, opts);
    let list: Vec<String> = set.iter().map(|s| s.to_uppercase()).collect();
    let rc = |s: &String| crate::dna::reverse_complement(s);
    let mut labels: Vec<String> = Vec::new();
    for x in list.iter().cloned().chain(list.iter().map(&rc)) { if !labels.contains(&x) { labels.push(x) } }
    // the table the fidelity used
    let table = match opts.data { Some(d) => Some(d), None => opts.enzyme.and_then(fidelity::for_enzyme) };
    let n = labels.len();
    let mut share = vec![vec![0.0; n]; n];
    for i in 0..n {
        let row: Vec<f64> = labels.iter().map(|y| fidelity::affinity(&labels[i], y, table)).collect();
        let tot: f64 = row.iter().sum();
        for j in 0..n { share[i][j] = if tot > 0.0 { row[j] / tot } else { 0.0 } }
    }
    let mut cognate = Vec::new();
    let mut high = Vec::new();
    for i in 0..n { for j in 0..n {
        if labels[j] == rc(&labels[i]) { cognate.push((i, j)) } else if share[i][j] >= 1.0 - fidelity::LIMIT_MEDIUM { high.push((i, j)) }
    } }
    Heatmap { labels, share, cognate, high, fidelity: f }
}
