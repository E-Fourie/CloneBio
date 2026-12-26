//! Verification helper: reads one oligo per line on stdin and prints JSON lines with the library's hairpin, self-dimer
//! and 3'-end values, for comparison against primer3 (see docs/rust-rewrite/VERIFICATION.md).
use clonebio_core::{assay, fold};
use std::io::BufRead;
fn main() {
    let cond = assay::conditions(&serde_json::Value::Null, 3.0, 400.0);
    for l in std::io::stdin().lock().lines() {
        let s = l.unwrap();
        let s = s.trim();
        if s.is_empty() { continue }
        let o = assay::describe(s, 0, s.len(), 1, &cond);
        let h = fold::hairpin(s);
        println!("{}", serde_json::json!({"seq": s, "tm": o.tm, "gc": o.gc, "hairpinDg": o.hairpin_dg, "hairpinStem": h.stem, "selfDimerDg": o.self_dimer_dg, "threePrimeDg": o.three_prime_dg}));
    }
}
