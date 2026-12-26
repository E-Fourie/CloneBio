//! Clustal, Stockholm and PHYLIP files against what Biopython 1.89 reads from the same real files (tests/fixtures/alignments/SOURCES.md).
use clonebio_core::{alignfmt, formats, interchange};
use serde_json::Value;

fn dir() -> String { format!("{}/tests/fixtures/alignments", env!("CARGO_MANIFEST_DIR")) }
fn file(n: &str) -> String { std::fs::read_to_string(format!("{}/{n}", dir())).unwrap() }
fn expected() -> Value { serde_json::from_str(&file("biopython-expected.json")).unwrap() }
fn strs(v: &Value) -> Vec<String> { v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect() }

#[test]
fn every_real_file_reads_as_biopython_reads_it() {
    let ex = expected();
    let mut n = 0;
    for (name, e) in ex.as_object().unwrap() {
        let fmt = e["format"].as_str().unwrap().replace("-sequential", "");
        let a = alignfmt::read(&file(name), &fmt).unwrap_or_else(|m| panic!("{name}: {m}"));
        assert_eq!(a.names, strs(&e["names"]), "{name} names");
        assert_eq!(a.rows, strs(&e["rows"]), "{name} rows");
        // and through the front door, which works the format out from the content
        let p = formats::parse(name, file(name).as_bytes(), None).unwrap_or_else(|m| panic!("{name}: {m}"));
        assert_eq!(p.docs.len(), a.names.len(), "{name} documents");
        assert_eq!(p.format, fmt, "{name} format");
        for (d, row) in p.docs.iter().zip(&a.rows) {
            assert_eq!(d.other["aligned"].as_str().unwrap(), row);
            assert_eq!(d.seq.len(), row.chars().filter(|c| *c != '-').count(), "{name}: {} ungapped", d.name);
        }
        n += 1;
    }
    assert_eq!(n, 10);
}

#[test]
fn what_is_written_reads_back_the_same_in_every_format() {
    let ex = expected();
    for (name, e) in ex.as_object().unwrap() {
        let a = alignfmt::Alignment { names: strs(&e["names"]), rows: strs(&e["rows"]) };
        for (fmt, strict) in [("clustal", false), ("stockholm", false), ("phylip-relaxed", false), ("phylip", true)] {
            let text = match fmt {
                "clustal" => alignfmt::write_clustal(&a).unwrap(),
                "stockholm" => alignfmt::write_stockholm(&a).unwrap(),
                _ => alignfmt::write_phylip(&a, fmt == "phylip-relaxed").unwrap().0,
            };
            let back = alignfmt::read(&text, fmt).unwrap_or_else(|m| panic!("{name} as {fmt}: {m}"));
            assert_eq!(back.rows, a.rows, "{name} as {fmt}");
            // a name with a blank in it (`M. secundu`) is written with an underscore: no alignment format allows the blank
            let want: Vec<String> = a.names.iter().map(|n| n.replace(' ', "_")).collect();
            if !strict { assert_eq!(back.names, want, "{name} as {fmt} names") }
        }
    }
}

fn sample() -> alignfmt::Alignment {
    let a = alignfmt::read(&file("opuntia.aln"), "clustal").unwrap();
    alignfmt::Alignment { names: a.names[..3].to_vec(), rows: a.rows[..3].iter().map(|r| r.chars().take(130).collect()).collect() }
}

/// Our output, kept in the fixtures so that `scripts/fixtures/alignments/check_written.py` can load it with Biopython.
#[test]
fn our_files_are_the_ones_biopython_was_shown() {
    let a = sample();
    let outs = [
        ("written-by-clonebio.aln", alignfmt::write_clustal(&a).unwrap()),
        ("written-by-clonebio.sto", alignfmt::write_stockholm(&a).unwrap()),
        ("written-by-clonebio.phy", alignfmt::write_phylip(&a, false).unwrap().0),
        ("written-by-clonebio.phyr", alignfmt::write_phylip(&a, true).unwrap().0),
    ];
    for (n, t) in outs {
        if std::env::var("CLONEBIO_WRITE_FIXTURES").is_ok() { std::fs::write(format!("{}/{n}", dir()), &t).unwrap() }
        assert_eq!(file(n), t, "{n} (run with CLONEBIO_WRITE_FIXTURES=1 to renew it, then run check_written.py)");
    }
}

#[test]
fn strict_phylip_says_when_it_cut_a_name() {
    let (text, notes) = alignfmt::write_phylip(&sample(), false).unwrap();
    assert_eq!(notes.len(), 1);
    assert!(text.lines().nth(1).unwrap().starts_with("gi|6273285 "));
    // two names that are the same after the cut stay different
    let back = alignfmt::read_phylip(&text).unwrap();
    let mut u = back.names.clone(); u.sort(); u.dedup();
    assert_eq!(u.len(), 3);
}

#[test]
fn export_goes_through_documents() {
    let p = formats::parse("opuntia.aln", file("opuntia.aln").as_bytes(), None).unwrap();
    let out = interchange::export("stockholm", &p.docs, None).unwrap();
    let back = alignfmt::read_stockholm(&String::from_utf8(out.bytes()).unwrap()).unwrap();
    assert_eq!(back.rows, alignfmt::read_clustal(&file("opuntia.aln")).unwrap().rows);
    // sequences that are not aligned cannot be written as an alignment
    let fa = formats::parse("x.fa", b">a\nACGTACGT\n>b\nACGT\n", None).unwrap();
    assert!(interchange::export("clustal", &fa.docs, None).unwrap_err().contains("same length"));
}

#[test]
fn damaged_files_are_refused_not_guessed_at() {
    assert!(alignfmt::read_clustal("hello").is_err());
    assert!(alignfmt::read_clustal("CLUSTAL W\n\n").is_err());
    assert!(alignfmt::read_clustal("CLUSTAL W\n\na ACGT\nb AC\n").unwrap_err().contains("same length"));
    assert!(alignfmt::read_stockholm("# STOCKHOLM 1.0\n//\n").is_err());
    assert!(alignfmt::read_phylip(" 2 8\na ACGT\nb ACGT\n").is_err());
    assert!(alignfmt::read_phylip("x y\n").is_err());
    assert!(alignfmt::write_clustal(&alignfmt::Alignment::default()).is_err());
    // cut anywhere: never a panic
    for n in ["opuntia.aln", "simple.sth", "interlaced.phy", "sequential.phy"] {
        let t = file(n);
        for cut in (0..t.len()).step_by(37) { if t.is_char_boundary(cut) { let _ = alignfmt::read_clustal(&t[..cut]); let _ = alignfmt::read_stockholm(&t[..cut]); let _ = alignfmt::read_phylip(&t[..cut]); let _ = formats::parse(n, t[..cut].as_bytes(), None); } }
    }
}
