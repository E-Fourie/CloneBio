//! The link between a structure and a sequence open in CloneBio: the sequence of each chain, and a residue <-> sequence-position map
//! found with CloneBio's own aligner (`crate::align`, a semi-global protein alignment so a construct with tags still maps).
use super::model::*;
use crate::align::{self, Mode, Molecule, Options};

#[derive(Clone, Debug, PartialEq)]
pub struct ChainSeq {
    pub chain: String,
    /// One-letter sequence of the residues that have coordinates (X for an unknown one).
    pub seq: String,
    /// Index into `residues(atoms)` of each letter.
    pub residues: Vec<usize>,
    /// `protein`, `DNA` or `RNA`.
    pub molecule: &'static str,
}

fn nuc_letter(n: &str) -> char {
    match n.trim().to_ascii_uppercase().as_str() { "A" | "DA" => 'A', "C" | "DC" => 'C', "G" | "DG" => 'G', "T" | "DT" => 'T', "U" | "DU" => 'U', _ => 'N' }
}

/// One sequence per chain made of polymer residues (amino acids with a CA, nucleotides with a phosphate or C4').
pub fn chain_sequences(atoms: &[Atom]) -> Vec<ChainSeq> {
    let res = residues(atoms);
    let mut out: Vec<ChainSeq> = vec![];
    for (ri, r) in res.iter().enumerate() {
        let (letter, mol) = if is_amino(&r.name) && atoms[r.start..r.end].iter().any(|a| a.name == "CA") { (one_letter(&r.name).unwrap_or('X'), "protein") }
            else if is_nucleotide(&r.name) { (nuc_letter(&r.name), if r.name.starts_with('D') || r.name == "T" { "DNA" } else { "RNA" }) } else { continue };
        match out.iter_mut().find(|c| c.chain == r.chain && (c.molecule == mol || (c.molecule != "protein" && mol != "protein"))) {
            Some(c) => { c.seq.push(letter); c.residues.push(ri); if mol == "DNA" { c.molecule = "DNA" } }
            None => out.push(ChainSeq { chain: r.chain.clone(), seq: letter.to_string(), residues: vec![ri], molecule: mol }),
        }
    }
    out
}

/// The SEQRES / entity sequence of a chain in one-letter code, when the file has it (includes residues without coordinates).
pub fn declared_sequence(s: &Structure, chain: &str) -> Option<String> {
    if let Some((_, names)) = s.seqres.iter().find(|(c, _)| c == chain) {
        let st: String = names.iter().map(|n| if is_nucleotide(n) { nuc_letter(n) } else { one_letter(n).unwrap_or('X') }).collect();
        if !st.is_empty() { return Some(st) }
    }
    s.entities.iter().find(|e| e.chains.iter().any(|c| c == chain)).map(|e| e.seq.clone()).filter(|x| !x.is_empty())
}

/// How a chain lines up with a sequence.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    pub chain: String,
    /// (index into `residues(atoms)`, 0-based position in the target sequence) for every aligned pair.
    pub pairs: Vec<(usize, usize)>,
    pub identity: f64,
    pub aligned: usize,
    pub score: f64,
}

impl Mapping {
    pub fn position_of_residue(&self, res: usize) -> Option<usize> { self.pairs.iter().find(|p| p.0 == res).map(|p| p.1) }
    pub fn residue_at_position(&self, pos: usize) -> Option<usize> { self.pairs.iter().find(|p| p.1 == pos).map(|p| p.0) }
}

/// Aligns a chain's sequence to `target` (protein or DNA letters, whichever the chain is) and returns the residue pairs.
pub fn map_to_sequence(cs: &ChainSeq, target: &str) -> Result<Mapping, String> {
    let protein = cs.molecule == "protein";
    let opts = if protein { Options { mode: Mode::Overlap, molecule: Molecule::Protein, gap_open: 10.0, gap_extend: 0.5, ..Options::default() } }
        else { Options { mode: Mode::Overlap, molecule: Molecule::Dna, ..Options::default() } };
    let t = target.to_ascii_uppercase();
    let a_seq = if cs.molecule == "RNA" { cs.seq.replace('U', "T") } else { cs.seq.clone() };
    let r = align::pairwise(&a_seq, &t, &opts)?;
    let (mut ia, mut ib) = (r.a_from, r.b_from);
    let mut pairs = vec![];
    for (x, y) in r.a.chars().zip(r.b.chars()) {
        if x != '-' && y != '-' && ia < cs.residues.len() { pairs.push((cs.residues[ia], ib)) }
        if x != '-' { ia += 1 }
        if y != '-' { ib += 1 }
    }
    Ok(Mapping { chain: cs.chain.clone(), aligned: r.aligned, identity: r.identity, score: r.score, pairs })
}
