//! Amino acid letter codes: one-letter to three-letter and back, for copying a protein (or a translation) in either form.
//! Port of `main:app/js/core/aacodes.js`.
//!
//! ```text
//! to_three("MAG*", "")      -> "MetAlaGlyTer"      to_three("MAG", "-") -> "Met-Ala-Gly"
//! to_one("MetAlaGlyTer")    -> "MAG*"
//! translate("ATGGCT", 0)    -> "MA"                (the reading frame is 0, 1 or 2; a stop is '*')
//! ```
//!
//! Besides the 20 standard residues: B Asx, Z Glx, J Xle, U Sec, O Pyl, X Xaa and the stop * Ter. Anything else is Xaa.
//! Spaces, digits and dashes in the input are ignored.

use crate::dna;
use crate::protein::js;

/// One-letter code and three-letter name of each residue the program knows.
pub const THREE: &[(char, &str)] = &[
    ('A', "Ala"), ('R', "Arg"), ('N', "Asn"), ('D', "Asp"), ('C', "Cys"), ('Q', "Gln"), ('E', "Glu"), ('G', "Gly"), ('H', "His"), ('I', "Ile"),
    ('L', "Leu"), ('K', "Lys"), ('M', "Met"), ('F', "Phe"), ('P', "Pro"), ('S', "Ser"), ('T', "Thr"), ('W', "Trp"), ('Y', "Tyr"), ('V', "Val"),
    ('B', "Asx"), ('Z', "Glx"), ('J', "Xle"), ('U', "Sec"), ('O', "Pyl"), ('X', "Xaa"), ('*', "Ter"),
];

/// One-letter text as three-letter names, joined with `sep`. Letters that are not known are Xaa.
pub fn to_three(seq: &str, sep: &str) -> String {
    let up = seq.to_uppercase();
    let parts: Vec<&str> = js::strip_space_digit_dash(&up).chars().map(|c| THREE.iter().find(|(k, _)| *k == c).map(|(_, v)| *v).unwrap_or("Xaa")).collect();
    parts.join(sep)
}

/// Three-letter names back to letters. Unknown names become X. Returns "" for text that is not made of three-letter names.
pub fn to_one(text: &str) -> String {
    let t = js::strip_space_digit_dash(text);
    let u: Vec<u16> = t.encode_utf16().collect();
    if !u.len().is_multiple_of(3) { return String::new() }
    let mut out = String::new();
    for ch in u.chunks(3) {
        let name = String::from_utf16_lossy(ch).to_uppercase();
        out.push(THREE.iter().find(|(_, v)| v.to_uppercase() == name).map(|(k, _)| *k).unwrap_or('X'));
    }
    out
}

/// Translates DNA or RNA (any case) from `frame` with the standard code.
pub fn translate(seq: &str, frame: usize) -> String {
    let up = seq.to_uppercase().replace('U', "T");
    // JavaScript counts UTF-16 units; anything outside ASCII is not a base, so each unit stands as an unknown letter
    let ascii: String = up.encode_utf16().map(|u| if u < 128 { u as u8 as char } else { '?' }).collect();
    dna::translate(&ascii, frame)
}
