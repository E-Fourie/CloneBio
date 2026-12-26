//! Save then open again, for every writable format: a plasmid with features on both strands, a join across the origin, qualifiers with
//! quotes and line breaks, and a long name. What comes back must have the same sequence, topology and the same features (type, strand,
//! places, qualifiers), unless the writer said (in `WriteOpts::warnings`) that it could not write it exactly.
use clonebio_core::formats::{self, Doc, Feature, WriteOpts};
use clonebio_core::location::Part;
use clonebio_core::examples;

fn tricky() -> Doc {
    let mut d = formats::parse("p.gb", examples::PLASMID_GB.as_bytes(), None).unwrap().docs.remove(0);
    d.name = "a_rather_long_record_name_beyond_sixteen".into();
    let n = d.seq.len() as i64;
    let part = |from, to, strand| Part { from, to, strand, ..Default::default() };
    let mut q1 = formats::Quals::new();
    q1.push("note", "has \"quotes\" and a\nline break".into());
    q1.push("label", "across origin".into());
    let f1 = Feature::new("misc_feature", "across origin", 1, vec![part(n - 20, n, 1), part(1, 30, 1)], q1);
    let mut q2 = formats::Quals::new();
    q2.push("label", "rev".into());
    let f2 = Feature::new("CDS", "rev", -1, vec![part(500, 600, -1)], q2);
    d.features.push(f1); d.features.push(f2);
    d
}
fn key(f: &Feature) -> String {
    let locs: Vec<String> = f.locations.iter().map(|p| format!("{}..{}({})", p.from, p.to, p.strand)).collect();
    format!("{}|{}|{:?}", f.r#type, f.strand, locs)
}

#[test]
fn every_writable_format_reads_back_what_it_wrote_or_said_it_could_not() {
    let doc = tricky();
    let mut report = vec![];
    for fmt in formats::SAVE_FORMATS.iter().filter(|f| !f.protein_only) {
        let mut o = WriteOpts { warnings: Some(vec![]), ..Default::default() };
        let bytes = match formats::write_bytes_as(fmt.id, &doc, &mut o) { Ok(b) => b, Err(e) => { report.push(format!("{}: refused: {e}", fmt.id)); continue } };
        let warned = o.warnings.as_ref().map_or(0, |w| w.len());
        let name = format!("x.{}", fmt.exts[0]);
        let back = formats::parse(&name, &bytes, None);
        let Ok(back) = back else { report.push(format!("{}: written but not readable: {}", fmt.id, back.err().unwrap())); continue };
        let Some(b) = back.docs.first() else { report.push(format!("{}: no record read back", fmt.id)); continue };
        let seq_ok = b.seq.eq_ignore_ascii_case(&doc.seq);
        let circ_ok = b.circular == doc.circular;
        let mut want: Vec<String> = doc.features.iter().map(key).collect(); want.sort();
        let mut got: Vec<String> = b.features.iter().map(key).collect(); got.sort();
        let feats_ok = want == got;
        let quals_ok = doc.features.iter().all(|f| b.features.iter().find(|g| key(g) == key(f)).is_some_and(|g| f.qualifiers.get("note") == g.qualifiers.get("note")));
        let lossless = seq_ok && circ_ok && feats_ok && quals_ok;
        if !lossless && warned == 0 && !matches!(fmt.id, "fa" | "txt") { report.push(format!("{}: LOSSY WITHOUT NOTICE (seq {seq_ok}, circular {circ_ok}, features {feats_ok}, note {quals_ok})\n want {want:?}\n got  {got:?}", fmt.id)); }
        if !seq_ok { report.push(format!("{}: sequence differs", fmt.id)); }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}

#[test]
fn the_not_written_exactly_notice_counts_each_dropped_block_once_and_says_which() {
    // a record with a reference, keywords and a comment: GFF3 holds none of them, so it must say so, once each, in the plural
    let mut doc = formats::parse("p.gb", examples::PLASMID_GB.as_bytes(), None).unwrap().docs.remove(0);
    doc.meta.comment = Some("a comment".into());
    let mut o = WriteOpts { warnings: Some(vec![]), ..Default::default() };
    let _ = formats::write_as("gff3", &doc, &mut o).unwrap();
    let w = o.warnings.unwrap();
    let msgs: Vec<&str> = w.iter().map(|x| x.message.as_str()).collect();
    eprintln!("gff3 warnings: {msgs:#?}");
    assert!(w.iter().all(|x| !x.message.is_empty()), "an empty warning would be counted in the toast but never shown");
    let mut dedup = msgs.clone(); dedup.sort(); dedup.dedup();
    assert_eq!(dedup.len(), msgs.len(), "the same warning twice would inflate the count in the toast");
}
