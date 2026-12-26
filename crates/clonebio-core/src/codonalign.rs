//! Codon-aware alignment of coding sequences. Port of `main:app/js/core/codonalign.js`.
//!
//! The coding sequences are translated (any genetic code of `gencode`), the translations are aligned as proteins with a progressive
//! alignment (BLOSUM62 scores), and each column is then written back as the codon that gave it, so every gap in the DNA alignment is
//! a whole number of codons and no codon is ever split. A sequence whose length is not a multiple of 3 loses its last bases (said in
//! `notes`); one final stop codon is dropped unless `keep_stops` is set (a stop elsewhere stays and is noted).
//!
//! The protein alignment itself is `align::progressive` (BLOSUM62, affine gaps, UPGMA guide tree; a star alignment for very long sequences).

use crate::align;
use crate::gencode;
use serde::{Deserialize, Serialize};

// ── codon alignment ──

/// Each amino-acid column becomes its codon, each gap becomes three.
pub fn thread(protein_rows: &[String], coding: &[String]) -> Result<Vec<String>, String> {
    protein_rows.iter().enumerate().map(|(r, row)| {
        let mut out = String::new();
        let mut k = 0;
        for ch in row.chars() {
            if ch == '-' { out.push_str("---") } else {
                let c = &coding[r];
                let (a, b) = ((k * 3).min(c.len()), (k * 3 + 3).min(c.len()));
                out.push_str(&c[a..b]);
                k += 1;
            }
        }
        if k * 3 != coding[r].len() { return Err("The protein row and its coding sequence do not match.".to_string()) }
        Ok(out)
    }).collect()
}

/// Options of [`codon_align`]: the genetic code table (1), whether to keep final stop codons, and the gap costs (10 and 0.5).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CodonAlignOpts {
    pub table: Option<i64>,
    pub keep_stops: bool,
    pub gap_open: Option<f64>,
    pub gap_extend: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CodonAlignment {
    /// The coding sequences aligned, gaps in whole codons.
    pub rows: Vec<String>,
    /// The aligned translations.
    #[serde(rename = "proteinRows")]
    pub protein_rows: Vec<String>,
    /// Alignment length in codons.
    pub codons: usize,
    pub notes: Vec<String>,
    pub table: i64,
}

/// Aligns coding sequences codon by codon (at least two).
pub fn codon_align(seqs: &[String], opts: &CodonAlignOpts) -> Result<CodonAlignment, String> {
    let table = opts.table.unwrap_or(1);
    if seqs.len() < 2 { return Err("Choose at least two coding sequences.".into()) }
    gencode::get(table)?;
    let mut notes = Vec::new();
    let mut coding: Vec<String> = Vec::new();
    for (i, s) in seqs.iter().enumerate() {
        let mut d: String = s.to_uppercase().replace('U', "T").chars().filter(|c| c.is_ascii_uppercase()).collect();
        if d.is_empty() { return Err(format!("Sequence {} is empty.", i + 1)) }
        if !d.len().is_multiple_of(3) {
            let r = d.len() % 3;
            notes.push(format!("Sequence {} is {} bases, not a whole number of codons; its last {} base{} left out.", i + 1, d.len(), r, if r == 1 { " was" } else { "s were" }));
            d.truncate(d.len() - r);
        }
        if !opts.keep_stops && d.len() >= 3 && gencode::is_stop(&d[d.len() - 3..], table)? { d.truncate(d.len() - 3) }
        if d.is_empty() { return Err(format!("Sequence {} is only a stop codon.", i + 1)) }
        coding.push(d);
    }
    let prot: Vec<String> = coding.iter().map(|d| gencode::translate(d, &gencode::TranslateOpts { table, ..Default::default() })).collect::<Result<_, _>>()?;
    for (i, p) in prot.iter().enumerate() {
        if p[..p.len().saturating_sub(1)].contains('*') { notes.push(format!("Sequence {} has a stop codon inside it.", i + 1)) }
    }
    let (open, ext) = (opts.gap_open.unwrap_or(10.0), opts.gap_extend.unwrap_or(0.5));
    let aligned = align::progressive(&prot, &align::Options { molecule: align::Molecule::Protein, gap_open: open, gap_extend: ext, ..Default::default() })?;
    let star = aligned.star == Some(true);
    let protein_rows = aligned.rows;
    let rows = thread(&protein_rows, &coding)?;
    if star { notes.push("The sequences are long, so a star alignment around the most central one was used.".into()) }
    Ok(CodonAlignment { rows, codons: protein_rows[0].len(), protein_rows, notes, table })
}
