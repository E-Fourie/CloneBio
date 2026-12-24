//! Small helpers shared by the editing-design tools (Cas13, prime editing, ICE, amplicon analysis).

/// Upper-case, U to T, everything that is not A, C, G, T dropped.
pub fn clean_dna(s: &str) -> String { s.to_uppercase().chars().map(|c| if c == 'U' { 'T' } else { c }).filter(|c| matches!(c, 'A' | 'C' | 'G' | 'T')).collect() }
pub fn rc(s: &str) -> String { s.bytes().rev().map(|b| match b { b'A' => 'T', b'T' => 'A', b'C' => 'G', b'G' => 'C', _ => 'N' }).collect() }
pub fn to_rna(s: &str) -> String { s.replace('T', "U") }
pub fn gc_fraction(s: &str) -> f64 { if s.is_empty() { 0.0 } else { s.bytes().filter(|b| matches!(b, b'G' | b'C')).count() as f64 / s.len() as f64 } }
/// Does the IUPAC `pat` match `s` (same length)?
pub fn iupac_match(pat: &str, s: &str) -> bool {
    pat.len() == s.len() && pat.bytes().zip(s.bytes()).all(|(p, b)| {
        let m: &[u8] = match p.to_ascii_uppercase() { b'A' => b"A", b'C' => b"C", b'G' => b"G", b'T' | b'U' => b"T", b'R' => b"AG", b'Y' => b"CT", b'S' => b"CG", b'W' => b"AT", b'K' => b"GT", b'M' => b"AC", b'B' => b"CGT", b'D' => b"AGT", b'H' => b"ACT", b'V' => b"ACG", b'N' => b"ACGT", _ => b"" };
        m.contains(&b)
    })
}
/// IUPAC pattern reversed and complemented (so a PAM can be searched on the other strand).
pub fn rc_iupac(p: &str) -> String {
    p.bytes().rev().map(|b| match b.to_ascii_uppercase() { b'A' => 'T', b'T' | b'U' => 'A', b'C' => 'G', b'G' => 'C', b'R' => 'Y', b'Y' => 'R', b'K' => 'M', b'M' => 'K', b'B' => 'V', b'V' => 'B', b'D' => 'H', b'H' => 'D', x => x as char }).collect()
}
/// Rounds to `d` places; a result of zero is always +0.0 (an empty float sum is -0.0, which would print as "-0.0").
pub fn round(x: f64, d: i32) -> f64 { let k = 10f64.powi(d); let v = (x * k).round() / k; if v == 0.0 { 0.0 } else { v } }
