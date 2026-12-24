//! Robustness: every file reader is fed truncated, bit-flipped, spliced and random input from a fixed seed. Nothing may panic, hang or take
//! a long time; whether the input is accepted or refused does not matter. Seeds are the shipped fixtures plus what the writers produce.
use clonebio_core::{abif, alignfmt, archive, examples, formats, geneious, rdfxml, sbol2, sbol3, seqfiles, snapgene, structure, tracefiles};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { let mut x = self.0; x ^= x << 13; x ^= x >> 7; x ^= x << 17; self.0 = x; x }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
}

fn walk(dir: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() { walk(&p, out) } else if let Ok(b) = std::fs::read(&p) {
            if b.len() <= 400_000 && !p.to_string_lossy().contains("parity-") { out.push((p.file_name().unwrap().to_string_lossy().into_owned(), b)) }
        }
    }
}

fn seeds() -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"), &mut v);
    v.retain(|(n, _)| !n.ends_with(".json") && !n.ends_with(".md") && !n.ends_with(".jsonl.gz"));
    let doc = formats::parse("p.gb", examples::PLASMID_GB.as_bytes(), None).unwrap().docs.remove(0);
    for id in ["gbk", "embl", "ddbj", "gff3", "fa", "txt", "dna", "rna"] {
        let mut o = formats::WriteOpts::default();
        if let Ok(b) = formats::write_bytes_as(id, &doc, &mut o) { v.push((format!("plasmid.{id}"), b)) }
    }
    v.push(("plasmid.gb".into(), examples::PLASMID_GB.as_bytes().to_vec()));
    if let Ok(s) = sbol2::write(std::slice::from_ref(&doc), "https://example.org/x") { v.push(("p.sbol2.xml".into(), s.into_bytes())) }
    if let Ok(s) = sbol3::write(std::slice::from_ref(&doc), "https://example.org/x") { v.push(("p.sbol3.xml".into(), s.into_bytes())) }
    v.push(("a.bed".into(), b"chr1\t10\t200\tname\t0\t+\nchr1\t5\t6\n".to_vec()));
    v.push(("a.gtf".into(), b"chr1\tsrc\tgene\t1\t100\t.\t+\t.\tgene_id \"a\"; x \"y\";\n".to_vec()));
    v.push(("a.vcf".into(), b"##fileformat=VCFv4.2\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\nchr1\t5\t.\tA\tG\t.\t.\t.\n".to_vec()));
    v.push(("a.fastq".into(), b"@r1\nACGTACGT\n+\nIIIIIIII\n@r2\nAC\n+\nII\n".to_vec()));
    v.push(("a.pdb".into(), b"ATOM      1  N   MET A   1      27.340  24.430   2.614  1.00  9.67           N\nEND\n".to_vec()));
    v
}

fn mutate(rng: &mut Rng, src: &[u8]) -> Vec<u8> {
    let mut b = src.to_vec();
    match rng.below(7) {
        0 => b.truncate(rng.below(b.len() + 1)),
        1 => for _ in 0..1 + rng.below(8) { if !b.is_empty() { let i = rng.below(b.len()); b[i] ^= 1 << rng.below(8) } },
        2 => for _ in 0..1 + rng.below(8) { if !b.is_empty() { let i = rng.below(b.len()); b[i] = rng.next() as u8 } },
        3 => { if b.len() > 2 { let a = rng.below(b.len()); let n = rng.below(b.len() - a); b.drain(a..a + n); } }
        4 => { if b.len() > 2 { let a = rng.below(b.len()); let n = rng.below((b.len() - a).min(200)); let s: Vec<u8> = b[a..a + n].to_vec(); let at = rng.below(b.len()); for (k, x) in s.into_iter().enumerate() { b.insert(at + k, x) } } }
        5 => { let n = rng.below(300); b = (0..n).map(|_| rng.next() as u8).collect() }
        _ => { // set a 4-byte window to an extreme value (lengths, counts, offsets)
            if b.len() > 4 { let i = rng.below(b.len() - 3); let w = [[0xff; 4], [0x7f, 0xff, 0xff, 0xff], [0, 0, 0, 0], [0x80, 0, 0, 0], [0xff, 0xff, 0xff, 0xfe]][rng.below(5)]; b[i..i + 4].copy_from_slice(&w) }
        }
    }
    b
}

fn run_all(name: &str, b: &[u8]) {
    let text = String::from_utf8_lossy(b).into_owned();
    let _ = formats::parse(name, b, None);
    let _ = formats::parse(name, b, Some("protein"));
    let _ = formats::reparse_as(name, b, "DNA");
    let _ = formats::parse_genbank(&text); let _ = formats::parse_embl(&text); let _ = formats::parse_gff3(&text);
    let _ = formats::parse_fasta(&text, None); let _ = formats::parse_plain(&text, "x", None); let _ = formats::read_legacy_dna(b);
    let _ = snapgene::read(b); let _ = snapgene::history(b); let _ = snapgene::library_entries(b); let _ = snapgene::cookie(b);
    let _ = abif::parse(b); let _ = tracefiles::parse_any(b); let _ = tracefiles::parse_scf(b); let _ = tracefiles::parse_ztr(b); let _ = tracefiles::decode_layers(b);
    let _ = alignfmt::read(&text, "clustal"); let _ = alignfmt::read(&text, "stockholm"); let _ = alignfmt::read(&text, "phylip"); let _ = alignfmt::sniff(&text);
    let _ = geneious::read(b); let _ = geneious::read_xml(&text, "x");
    let _ = sbol2::read(&text); let _ = sbol3::read(&text); let _ = rdfxml::parse(&text);
    let _ = structure::parse(&text); let _ = structure::cif::parse(&text); let _ = structure::pdb::parse(&text);
    let _ = seqfiles::read_gcg(&text); let _ = seqfiles::read_fastq(&text); let _ = seqfiles::read_sequence_table(&text); let _ = seqfiles::read_features_csv(&text, 100);
    let o = clonebio_core::readers::ReadOpts::default();
    let _ = clonebio_core::readers::parse_bed(&text, o); let _ = clonebio_core::readers::parse_gtf(&text, o); let _ = clonebio_core::readers::parse_vcf(&text, o);
    let _ = clonebio_core::readers::parse_fastq(&text, o); let _ = clonebio_core::readers::fastq_summary(&text, o);
    let _ = archive::gunzip(b); let _ = archive::read_zip(b);
    let _ = clonebio_core::records::scan(&text);
    let _ = clonebio_core::protein_import::parse_record(&text, &clonebio_core::protein_import::RecordCtx { accession: None, retrieved: None, via: None, file_name: None });
}

#[test]
fn readers_survive_mangled_input() {
    let seeds = seeds();
    assert!(seeds.len() > 30, "only {} seeds", seeds.len());
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let rounds: usize = std::env::var("FUZZ_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(12);
    let mut bad: Vec<String> = Vec::new();
    let mut slow = 0;
    for (name, src) in &seeds {
        // the unmangled file first, then mangled copies
        for round in 0..=rounds {
            let b = if round == 0 { src.clone() } else { mutate(&mut rng, src) };
            let t = Instant::now();
            let r = catch_unwind(AssertUnwindSafe(|| run_all(name, &b)));
            if r.is_err() { let p = std::env::temp_dir().join(format!("fuzz-fail-{}-{round}", name)); let _ = std::fs::write(&p, &b); bad.push(format!("{name} round {round}: panic (input saved to {})", p.display())) }
            if t.elapsed() > Duration::from_secs(10) { slow += 1; bad.push(format!("{name} round {round}: took {:?}", t.elapsed())) }
        }
    }
    assert!(bad.is_empty() && slow == 0, "{} problems:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn cif_tokens_with_multibyte_text_do_not_panic() {
    // "data_" slicing used to split a multi-byte character (found by the fuzzer)
    for t in ["loop_\n_a.b\nééé x\n", "data_é\n_a.b é\n", "éééé", "data\u{e9}\u{e9}\u{e9}"] { let _ = structure::cif::parse(t); let _ = structure::parse(t); }
}

#[test]
fn multibyte_text_in_fixed_columns_and_units_does_not_panic() {
    // found by the fuzzer: PDB columns and the EMBL `ID` line unit were sliced at byte offsets inside a multi-byte letter
    let pdb = "ATOM      1  N   MET A   1      27.340  24.430   2.614  1.00  9.67           N\nATOM  é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é é\n";
    let _ = structure::pdb::parse(pdb);
    // every record type, a two-byte letter at every position of a line of every length
    for rec in ["ATOM  ", "HETATM", "HELIX ", "SHEET ", "CONECT", "MODEL ", "SEQRES", "TER   ", "HEADER", "TITLE ", "REMARK", "DBREF "] {
        for pad in 6..90 { for tail in 0..8 { let l = format!("{rec}{}\u{1F600}{}\n", "1".repeat(pad - 6), "x".repeat(tail)); let _ = structure::pdb::parse(&l); let _ = structure::parse(&l); } }
    }
    for l in ["HELIX    1   1 é", "ATOM  ééééé", "ééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé"] { let _ = structure::pdb::parse(l); }
    for t in ["ID   X; SV 1; linear; DNA; STD; SYN; 12 é.\nSQ   Sequence 12 BP;\n     acgt\n//\n", "ID   X; SV 1; 380 \u{e9}\u{e9}.\n//\n", "ID   X; 12 b\u{e9}\n//\n"] { let _ = formats::parse_embl(t); let _ = formats::parse("a.embl", t.as_bytes(), None); }
}
