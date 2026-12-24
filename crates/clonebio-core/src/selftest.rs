//! The in-app self-test: runs checks of the program's own scientific code against answers that were made elsewhere, and reports each.
//!
//! Where the answers come from (every check names its oracle):
//! * Primer3 melting temperatures (`test/fixtures/primer3-tm.json`, the reference oligos of the Tm parity suite),
//! * Biopython translations, reverse complements, Codon Adaptation Index (`data/selftest-oracle.json`, made by
//!   `scripts/oracles/gen-design-fixtures.py`),
//! * identities that must hold for any input (a digest's pieces add up to the sequence, silent domestication and the codon optimiser
//!   never change a protein), worked on the built-in example plasmid and on planted-defect sequences.
//!
//! The big parity fixtures (3.8 MB of JavaScript-versus-Rust pins) are not carried inside the program; they run with `cargo test`.
//! This is the part small enough to ship and quick enough (milliseconds) to run on demand.

use crate::{codon, codonopt, digest, dna, domesticate, enzymes, examples, fidelity, formats, gencode, thermo};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct Check { pub name: String, pub oracle: String, pub ok: bool, pub detail: String }

#[derive(Debug, Clone, Serialize)]
pub struct Outcome { pub checks: Vec<Check>, pub passed: usize, pub failed: usize, pub micros: u128 }

#[derive(Deserialize)]
struct Oracle { translations: Vec<Tr>, cai: CaiSet, domesticate: Dom, proteins: Vec<String> }
#[derive(Deserialize)] struct Tr { dna: String, protein: String, revcomp: String }
#[derive(Deserialize)] struct CaiSet { host: String, tests: Vec<CaiT> }
#[derive(Deserialize)] struct CaiT { seq: String, cai: f64 }
#[derive(Deserialize)] struct Dom { pad: String, cds: String, protein: String, enzyme: String, sites: usize }

fn check(name: &str, oracle: &str, r: Result<String, String>) -> Check {
    match r {
        Ok(d) => Check { name: name.into(), oracle: oracle.into(), ok: true, detail: d },
        Err(d) => Check { name: name.into(), oracle: oracle.into(), ok: false, detail: d },
    }
}

fn std_translate(s: &str) -> Result<String, String> { gencode::translate(s, &gencode::TranslateOpts { table: 1, frame: 0, to_stop: false }) }

/// Runs every check.
pub fn run() -> Outcome {
    let t0 = std::time::Instant::now();
    let o: Oracle = serde_json::from_str(include_str!("../data/selftest-oracle.json")).expect("selftest-oracle.json is valid");
    let mut c: Vec<Check> = Vec::new();

    c.push(check("Melting temperature of reference oligos", "Primer3", (|| {
        let v: Vec<Value> = serde_json::from_str(include_str!("../../../test/fixtures/primer3-tm.json")).map_err(|e| e.to_string())?;
        let mut worst = 0f64;
        for x in &v {
            // Primer3 uses the von Ahsen salt correction, so the oracle is compared with that model (as the JS test does)
            let mut cond = x["cond"].clone();
            if let Some(m) = cond.as_object_mut() { m.insert("saltModel".into(), "sl98-vonahsen".into()); }
            let t = thermo::tm(x["seq"].as_str().unwrap_or(""), &cond, &thermo::TmOpts::default()).tm;
            worst = worst.max((t - x["tm"].as_f64().unwrap_or(f64::NAN)).abs());
        }
        if worst < 0.01 { Ok(format!("{} oligos, worst difference {:.4} C", v.len(), worst)) } else { Err(format!("worst difference {worst:.4} C (limit 0.01)")) }
    })()));

    c.push(check("Translation, standard code", "Biopython Seq.translate", (|| {
        for t in &o.translations {
            let whole = &t.dna[..t.dna.len() / 3 * 3];
            let mine = std_translate(whole)?;
            if mine != t.protein { return Err(format!("{} gave {mine}, expected {}", t.dna, t.protein)) }
            if dna::translate(whole, 0) != t.protein { return Err(format!("dna::translate differs on {}", t.dna)) }
        }
        Ok(format!("{} sequences including all 64 codons", o.translations.len()))
    })()));
    c.push(check("Reverse complement", "Biopython Seq.reverse_complement", (|| {
        for t in &o.translations {
            if dna::reverse_complement(&t.dna) != t.revcomp { return Err(t.dna.clone()) }
            if dna::reverse_complement(&t.revcomp) != t.dna.to_uppercase() { return Err("not its own inverse".into()) }
        }
        Ok(format!("{} sequences", o.translations.len()))
    })()));
    c.push(check("Codon Adaptation Index", "Biopython CodonAdaptationIndex", (|| {
        for t in &o.cai.tests {
            let m = codon::cai(&t.seq, &o.cai.host)?.cai;
            if (m - t.cai).abs() > 1e-9 { return Err(format!("{m} vs {}", t.cai)) }
        }
        Ok(format!("{} genes, host {}", o.cai.tests.len(), o.cai.host))
    })()));

    c.push(check("Digest pieces add up to the plasmid", "identity", (|| {
        let doc = formats::parse_genbank(examples::PLASMID_GB).into_iter().next().ok_or("no example plasmid")?;
        let names = vec!["EcoRI".to_string(), "HindIII".to_string()];
        let d = digest::digest(&doc.seq, doc.circular, &names, digest::DigestOpts::default());
        let total: i64 = d.fragments.iter().map(|f| f.length).sum();
        if total == doc.seq.len() as i64 && d.fragments.len() >= 2 { Ok(format!("{} pieces, {} bp", d.fragments.len(), total)) }
        else { Err(format!("{total} bp in {} pieces, plasmid is {}", d.fragments.len(), doc.seq.len())) }
    })()));

    c.push(check("Overhang checks", "hand-worked: AATT is a palindrome; MoClo level 0 set", (|| {
        let bad = fidelity::set_fidelity(&["AATT".to_string(), "GGAG".to_string()], &fidelity::Opts::default());
        if bad.fidelity != 0.0 { return Err("a palindromic overhang was accepted".into()) }
        let set: Vec<String> = ["GGAG", "TACT", "AATG", "AGGT", "GCTT", "CGCT"].iter().map(|s| s.to_string()).collect();
        let f = fidelity::set_fidelity(&set, &fidelity::Opts { data: None, enzyme: Some("BsaI") }).fidelity;
        if f > 0.5 && f <= 1.0 { Ok(format!("MoClo level 0 set scores {f:.3}")) } else { Err(format!("score {f}")) }
    })()));

    c.push(check("Silent domestication keeps the protein", "Biopython translation of the original", (|| {
        let d = &o.domesticate;
        let seq = format!("{}{}{}", d.pad, d.cds, d.pad);
        let region = domesticate::CdsRegion::new("orf", d.pad.len() as i64, (d.pad.len() + d.cds.len()) as i64, 1);
        let r = domesticate::domesticate(&seq, &domesticate::Options { enzymes: vec![d.enzyme.clone()], host: Some("e_coli".into()), circular: false, regions: vec![region], edit_noncoding: false });
        let e = enzymes::by_name(&d.enzyme).ok_or("no enzyme")?;
        if r.before.len() != d.sites { return Err(format!("found {} planted sites, expected {}", r.before.len(), d.sites)) }
        if !enzymes::find_sites(&r.seq, false, e).is_empty() { return Err("a site is left".into()) }
        if r.regions[0].protein_after != d.protein { return Err("the protein changed".into()) }
        Ok(format!("{} sites removed with {} base changes", d.sites, r.bases_changed))
    })()));
    c.push(check("Codon optimiser keeps the protein", "protein identity", (|| {
        for (i, p) in o.proteins.iter().enumerate() {
            let mut op = codonopt::Options::new(["e_coli", "human", "yeast"][i % 3]);
            op.avoid_enzymes = vec!["BsaI".into()];
            let r = codonopt::optimise_protein(p, &op)?;
            if !r.protein_identical || std_translate(&r.dna)? != format!("{p}*") { return Err(format!("protein {i} changed")) }
        }
        Ok(format!("{} proteins, three hosts", o.proteins.len()))
    })()));

    let micros = t0.elapsed().as_micros();
    let passed = c.iter().filter(|x| x.ok).count();
    Outcome { failed: c.len() - passed, passed, checks: c, micros }
}
