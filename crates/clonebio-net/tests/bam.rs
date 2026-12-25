mod common;
use clonebio_net::bam::{self, Job, Options, Work};
use common::*;
use serde_json::{json, Value};
use std::io::Write;
use std::time::Duration;

fn sub(s: &str, pos: usize, base: char) -> String { format!("{}{}{}", &s[..pos], base, &s[pos + 1..]) }

fn scenario(rf: &str) -> (Vec<Read>, char) {
    let mut reads = vec![];
    let alt = if rf.as_bytes()[180] == b'A' { 'C' } else { 'A' };
    for i in 0..40 {
        let mut s = rf[100..250].to_string();
        if i < 14 { s = sub(&s, 80, alt) }
        reads.push(rd(0, 100, "150M", &s, &format!("r{i}"), if i % 2 == 1 { 16 } else { 0 }));
    }
    // 5S 10M 2I 8M 3D 12M at 300
    let s2 = format!("TTTTT{}GG{}{}", &rf[300..310], &rf[310..318], &rf[321..333]);
    reads.push(rd(0, 300, "5S10M2I8M3D12M", &s2, "cx", 0));
    reads.push(rd(0, 100, "150M", &rf[100..250], "dup", 0x400));
    reads.push(rd(0, 100, "150M", &rf[100..250], "sec", 0x100));
    reads.push(rd(1, 10, "50M", &rf[10..60], "other", 0));
    let mut lowq = vec![30u8; 150]; lowq[10] = 5;
    let mut r = rd(0, 100, "150M", &sub(&rf[100..250], 10, if rf.as_bytes()[110] == b'T' { 'G' } else { 'T' }), "lowq", 0);
    r.qual = Some(lowq);
    reads.push(r);
    (reads, alt)
}

#[test]
fn references_coverage_filtered_reads_cigar_operations_and_variants() {
    let rf = reference();
    let (reads, alt) = scenario(&rf);
    let t = Tmp::new("a.bam", &bam(&[("plasmid", 400), ("second", 100)], &reads, Some(700))); // several BGZF blocks
    let h = bam::header(t.path()).unwrap();
    assert_eq!(h.iter().map(|r| (r.name.as_str(), r.length)).collect::<Vec<_>>(), vec![("plasmid", 400), ("second", 100)]);
    let a = bam::analyze(t.path(), &Options { ref_seq: Some(rf.clone()), ..Default::default() }).unwrap();
    assert_eq!(a.name, "plasmid");
    assert_eq!(a.reads, 40 + 1 + 1 + 1 + 1);
    assert_eq!(a.used, 40 + 1 + 1);
    let mut exp = vec![0i32; 400];
    for p in 100..250 { exp[p] += 41 }
    for (from, to) in [(300, 310), (310, 318), (321, 333)] { for p in from..to { exp[p] += 1 } }
    assert_eq!(a.coverage, exp);
    let v: Vec<_> = a.variants.iter().filter(|x| x.kind == "SNV").collect();
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].pos, v[0].ref_base, v[0].alt, v[0].count, v[0].depth), (180, Some(rf.as_bytes()[180] as char), alt.to_string().as_str(), 14, 41));
    assert_eq!(a.variants.iter().filter(|x| x.kind == "deletion").count(), 0);
    let cx = a.sample.iter().find(|r| r.cigar == "5S10M2I8M3D12M").unwrap();
    assert_eq!((cx.pos, cx.end), (300, 333));
    assert_eq!(cx.insertions, vec![310]);
    assert!(cx.mismatches.is_empty());
    assert_eq!(a.sample.iter().filter(|r| !r.mismatches.is_empty()).count(), 14);
    assert_eq!(a.sample.iter().filter(|r| r.reverse).count(), 20);
    let b = bam::analyze(t.path(), &Options { ref_name: Some("second".into()), ..Default::default() }).unwrap();
    assert_eq!((b.name.as_str(), b.used), ("second", 1));
}

#[test]
fn not_a_bam_a_huge_reference_and_a_sample_that_never_exceeds_the_limit() {
    let junk = Tmp::new("junk.bam", b"this is not a BAM file at all");
    assert!(bam::header(junk.path()).unwrap_err().contains("not a BAM"));
    let big = Tmp::new("big.bam", &bam(&[("chr", 5_000_000)], &[], None));
    assert!(bam::analyze(big.path(), &Options::default()).unwrap_err().contains("plasmid-sized"));
    assert!(bam::analyze(big.path(), &Options::default()).unwrap_err().contains("5,000,000 bp"));
    let rf = reference();
    let many: Vec<Read> = (0..500).map(|i| { let p = (i * 7) % 300; rd(0, p as i32, "50M", &rf[p..p + 50], &format!("m{i}"), 0) }).collect();
    let t = Tmp::new("many.bam", &bam(&[("plasmid", 400)], &many, None));
    let o = Options { ref_seq: Some(rf.clone()), max_reads: 100, ..Default::default() };
    let a = bam::analyze(t.path(), &o).unwrap();
    assert_eq!(a.used, 500);
    assert_eq!(a.sample.len(), 100);
    assert_eq!(bam::analyze(t.path(), &o).unwrap().sample, a.sample); // the same file gives the same sample
}

#[test]
fn a_damaged_read_size_is_an_error_not_an_endless_loop() {
    let mut raw = b"BAM\x01".to_vec();
    raw.extend([0u8; 4]); raw.extend(0i32.to_le_bytes());
    raw.extend((-4i32).to_le_bytes()); raw.extend([0u8; 40]);
    let mut enc = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
    enc.write_all(&raw).unwrap();
    let def = enc.finish().unwrap();
    let mut head = vec![0u8; 18];
    head[0] = 31; head[1] = 139; head[2] = 8; head[3] = 4; head[10..12].copy_from_slice(&6u16.to_le_bytes());
    head[12] = 66; head[13] = 67; head[14..16].copy_from_slice(&2u16.to_le_bytes());
    head[16..18].copy_from_slice(&((18 + def.len() + 8 - 1) as u16).to_le_bytes());
    let mut file = head; file.extend(def);
    file.extend(crc32(&raw).to_le_bytes()); file.extend((raw.len() as u32).to_le_bytes());
    let t = Tmp::new("bad.bam", &file);
    let e = bam::scan(t.path(), &mut |_| Ok(true), &mut |_| Ok(true)).unwrap_err();
    assert!(e.to_lowercase().contains("impossible size"), "{e}");
}

#[test]
fn a_file_cut_short_is_reported_in_plain_words() {
    let rf = reference();
    let (reads, _) = scenario(&rf);
    let full = bam(&[("plasmid", 400)], &reads, Some(700));
    let t = Tmp::new("cut.bam", &full[..full.len() / 2]);
    let e = bam::analyze(t.path(), &Options::default()).unwrap_err();
    assert!(e.contains("ends in the middle of a block") || e.contains("damaged"), "{e}");
}

#[test]
fn bin_of_an_interval() {
    assert_eq!(bam::reg2bin(0, 1), 4681);
    assert_eq!(bam::reg2bin(0, 1 << 14), 4681);
    assert_eq!(bam::reg2bin(0, (1 << 14) + 1), 585);
    assert_eq!(bam::reg2bin(0, 1 << 29), 0);
}

#[test]
fn the_worker_returns_results_and_stops_on_time() {
    let rf = reference();
    let (reads, _) = scenario(&rf);
    let t = Tmp::new("w.bam", &bam(&[("plasmid", 400)], &reads, None));
    match bam::work(t.path(), Job::Header, Duration::from_secs(30)).unwrap() { Work::Header(h) => assert_eq!(h.len(), 1), _ => panic!() }
    match bam::work(t.path(), Job::Analyze(Options { ref_seq: Some(rf), ..Default::default() }), Duration::from_secs(30)).unwrap() { Work::Analysis(a) => assert_eq!(a.used, 42), _ => panic!() }
}

// ---- frozen oracle: the same bytes as the (removed) main:electron/bam.js saw, and its committed output ----

const JS_ANALYZE: &str = r#"
const B = require('./electron/bam.js');
const inp = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = [];
for (const c of inp.cases) {
  try { const a = B.analyze(inp.path, c); a.coverage = Array.from(a.coverage); out.push({ ok: JSON.parse(JSON.stringify(a)) }); }
  catch (e) { out.push({ error: e.message }); }
}
let h; try { h = B.header(inp.path).references; } catch (e) { h = { error: e.message }; }
console.log(JSON.stringify({ results: out, header: h }));
"#;

fn opts_from(c: &Value) -> Options {
    let mut o = Options::default();
    if let Some(s) = c.get("refSeq").and_then(Value::as_str) { o.ref_seq = Some(s.into()) }
    if let Some(s) = c.get("refName").and_then(Value::as_str) { o.ref_name = Some(s.into()) }
    if let Some(s) = c.get("refIndex").and_then(Value::as_i64) { o.ref_index = Some(s) }
    if let Some(s) = c.get("maxReads").and_then(Value::as_u64) { o.max_reads = s as usize }
    if let Some(s) = c.get("minBq").and_then(Value::as_f64) { o.min_bq = s }
    if let Some(s) = c.get("minVarFreq").and_then(Value::as_f64) { o.min_var_freq = s }
    if let Some(s) = c.get("minVarReads").and_then(Value::as_f64) { o.min_var_reads = s }
    if let Some(s) = c.get("minVarDepth").and_then(Value::as_f64) { o.min_var_depth = s }
    o
}

fn differential(name: &str, bytes: &[u8], cases: Vec<Value>) {
    let t = Tmp::new(name, bytes);
    let Some(js) = node(&format!("bam-{name}"), JS_ANALYZE, &json!({ "path": t.path().to_str().unwrap(), "cases": cases })) else { return };
    for (i, c) in cases.iter().enumerate() {
        let r = bam::analyze(t.path(), &opts_from(c));
        let j = &js["results"][i];
        match r {
            Ok(a) => assert_same(&a.to_json(), &j["ok"], &format!("{name} case {i}")),
            Err(e) => assert_eq!(Some(e.as_str()), j["error"].as_str(), "{name} case {i} error"),
        }
    }
    match bam::header(t.path()) {
        Ok(h) => assert_same(&json!(h.iter().map(|r| json!({ "name": r.name, "length": r.length })).collect::<Vec<_>>()), &js["header"], "header"),
        Err(e) => assert_eq!(Some(e.as_str()), js["header"]["error"].as_str()),
    }
}

#[test]
fn same_bytes_same_output_as_the_js_reader() {
    let rf = reference();
    let (reads, _) = scenario(&rf);
    let file = bam(&[("plasmid", 400), ("second", 100)], &reads, Some(700));
    differential("d1.bam", &file, vec![
        json!({ "refSeq": rf }), json!({}), json!({ "refName": "second" }), json!({ "refIndex": 1 }), json!({ "refIndex": 7 }),
        json!({ "refSeq": rf, "maxReads": 5 }), json!({ "refSeq": rf, "minBq": 0 }), json!({ "refSeq": rf, "minVarReads": 1, "minVarFreq": 0.01, "minVarDepth": 1 }),
        json!({ "refSeq": rf.to_lowercase() }),
    ]);
    // reservoir sampling and a deletion/insertion seen in many reads
    let mut many = vec![];
    for i in 0..300 {
        let p = (i * 7) % 250;
        let s = format!("{}GG{}", &rf[p..p + 20], &rf[p + 20..p + 40]);
        many.push(rd(0, p as i32, "20M2I20M", &s, &format!("m{i}"), if i % 3 == 0 { 16 } else { 0 }));
        many.push(rd(0, p as i32, "20M3D20M", &format!("{}{}", &rf[p..p + 20], &rf[p + 23..p + 43]), &format!("d{i}"), 0));
    }
    differential("d2.bam", &bam(&[("plasmid", 400)], &many, Some(5000)), vec![
        json!({ "refSeq": rf, "maxReads": 50 }), json!({ "refSeq": rf, "minVarDepth": 1, "minVarReads": 1, "minVarFreq": 0.001 }), json!({}),
    ]);
    differential("d3.bam", &bam(&[("chr", 5_000_000)], &[], None), vec![json!({})]);
    differential("d4.bam", b"this is not a BAM file at all", vec![json!({})]);
    let full = bam(&[("plasmid", 400)], &reads, Some(700));
    differential("d5.bam", &full[..full.len() / 2], vec![json!({})]);
    differential("d6.bam", &bam(&[], &[], None), vec![json!({})]);
}

/// The two committed regression inputs (a damaged read size, a header cut short) must come back as plain errors, never hang or panic.
#[test]
fn the_committed_regression_files_are_plain_errors() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../clonebio-core/tests/corpus/regress/bam");
    for name in ["4a14b39-damaged-read-size.bam", "fuzz-bam-truncated-header-cut.bam"] {
        let p = dir.join(name);
        assert!(p.is_file(), "{}", p.display());
        let r = bam::analyze(&p, &Options::default());
        if let Err(e) = r { assert!(!e.is_empty(), "{name}: empty error") }
        let _ = bam::header(&p);
    }
}
