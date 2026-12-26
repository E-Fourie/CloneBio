//! Macromolecular structure: the pure half of the 3D viewer. File readers (PDB, mmCIF), secondary structure (DSSP),
//! bonds, geometry, solvent-accessible surface, an atom selection language, ribbon geometry, and the map between a
//! structure's residues and a sequence open in CloneBio. No drawing and no I/O here; the viewer is `clonebio-app/src/views/structure`.
//!
//! Every algorithm is written from its primary source (named in the module that holds it) and tested against an independent
//! oracle: the PDB's own header records, an analytic solution, a brute-force reference, or a known transform. The test files in
//! `tests/fixtures/structure` come from the RCSB PDB (CC0), see `tests/fixtures/structure/SOURCES.md`.

pub mod bonds;
pub mod cartoon;
pub mod cif;
pub mod dssp;
pub mod geom;
pub mod model;
pub mod pdb;
pub mod sasa;
pub mod select;
pub mod seqmap;
pub mod surface;

pub use model::{Atom, Residue, Structure};

/// The file formats the reader knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format { Pdb, Cif }

/// True for gzip magic bytes (the caller inflates; this crate has no decompressor).
pub fn is_gzip(bytes: &[u8]) -> bool { bytes.len() > 2 && bytes[0] == 0x1f && bytes[1] == 0x8b }

/// Works out PDB or mmCIF from the content. `None` when it is neither.
pub fn detect(text: &str) -> Option<Format> {
    let mut seen = 0;
    for line in text.lines().take(400) {
        let t = line.trim_start();
        if t.starts_with("data_") { return Some(Format::Cif) }
        if t.starts_with("loop_") || t.starts_with("_atom_site.") { return Some(Format::Cif) }
        for k in ["ATOM  ", "HETATM", "HEADER", "REMARK", "SEQRES", "MODEL ", "CRYST1", "TITLE ", "COMPND", "HELIX ", "SHEET ", "EXPDTA", "MASTER", "DBREF ", "SOURCE", "KEYWDS"] {
            if line.starts_with(k) { seen += 1; break }
        }
        if seen >= 2 { return Some(Format::Pdb) }
    }
    if seen >= 1 && text.lines().any(|l| l.starts_with("ATOM  ") || l.starts_with("HETATM")) { Some(Format::Pdb) } else { None }
}

/// Reads PDB or mmCIF text, whichever it is.
pub fn parse(text: &str) -> Result<Structure, String> {
    match detect(text) {
        Some(Format::Pdb) => pdb::parse(text),
        Some(Format::Cif) => cif::parse(text),
        None => Err("This is not a PDB or mmCIF structure file.".into()),
    }
}

/// True when a file name looks like a structure file (`.pdb .ent .cif .mmcif`, each optionally `.gz`).
pub fn is_structure_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    let l = l.strip_suffix(".gz").unwrap_or(&l);
    [".pdb", ".ent", ".cif", ".mmcif", ".pdbx"].iter().any(|e| l.ends_with(e))
}
