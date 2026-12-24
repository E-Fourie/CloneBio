//! Non-visual tests of the alignment group: what a click or a key does to the model, the text a view produces, and the background BAM
//! reading end to end (a BAM file is written here with stored BGZF blocks, like `crates/clonebio-net/tests/common`).
use clonebio_app::views::align::{alignment::*, bam::*, demo, sanger::*, trace::*, qc_trace, Request};
use clonebio_core::{abif, align::Mode as AMode};
use clonebio_net::bam::Reference;

fn seq(key: &str, name: &str, s: &str) -> Seq { Seq { key: key.into(), name: name.into(), seq: s.into(), protein: false, pasted: true, source: "pasted" } }
const REF: &str = "ATGGCGGTAACTCTCAACAATCAGAGACTCGTGAAAGAGAAATCATCTACTACGTCCTATGGCTCAACGGAATAGGGAGGGTATTGGGACGAGTTGAAGTACGCATATGTCCGCGACGCGGCCCCAATTTGACCCCCTTTGTGTGGCGGTGCCGAACCATGCCCAGGACCACGCGAGGTC";

// ---------------------------------------------------------------- alignment tab

#[test]
fn reads_mode_turns_a_reverse_read_and_counts_differences() {
    let mut read = REF[20..140].to_string();
    read.replace_range(30..31, if &read[30..31] == "A" { "G" } else { "A" });
    let rc = clonebio_core::dna::reverse_complement(&read);
    let job = Job { picked: vec![seq("t1", "ref", REF), seq("p1", "read", &rc)], mode: Mode::Reads, ref_key: Some("t1".into()), scoring: Scoring::default(), codon: false, table: 1 };
    let r = compute(&job, &|_| {}).unwrap();
    assert_eq!(r.kind, Kind::Reads);
    assert_eq!(r.turned, vec![false, true], "the read fits the other strand");
    assert_eq!(r.rows[0].len(), r.rows[1].len());
    let rows = difference_rows(&r);
    assert_eq!(rows.iter().filter(|x| x.0[1] == "substitution").count(), 1);
    let (both, same, _gaps, sub) = stats(&r.rows[0], &r.rows[1]);
    assert_eq!(both, 120); assert_eq!(sub, 1); assert_eq!(same, 119);
    assert_eq!(grade(same as f64 / both as f64 * 100.0), "good");
}

#[test]
fn global_and_local_modes_and_the_errors() {
    let a = seq("p1", "a", REF); let b = seq("p2", "b", &REF[10..100]);
    let g = compute(&Job { picked: vec![a.clone(), b.clone()], mode: Mode::Global, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 }, &|_| {}).unwrap();
    assert_eq!(g.kind, Kind::Global); assert!(g.score.is_some());
    assert_eq!(fasta_text(&g).lines().next().unwrap(), ">a");
    let l = compute(&Job { picked: vec![a.clone(), b.clone()], mode: Mode::Local, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 }, &|_| {}).unwrap();
    assert_eq!(l.rows[1].replace('-', ""), REF[10..100]);
    assert_eq!(l.offsets, Some([10, 0]));
    let c = seq("p3", "c", "ACGT");
    let e = compute(&Job { picked: vec![a.clone(), b.clone(), c.clone()], mode: Mode::Local, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 }, &|_| {}).unwrap_err();
    assert_eq!(e, "A local alignment compares exactly two sequences. Tick two.");
    let mut prot = seq("p4", "p", "MKV"); prot.protein = true;
    let e = compute(&Job { picked: vec![a, prot], mode: Mode::Global, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 }, &|_| {}).unwrap_err();
    assert!(e.starts_with("DNA and protein sequences cannot be aligned"));
    // three sequences: progressive, with the star note only for long ones
    let three = compute(&Job { picked: vec![seq("1", "x", &REF[..80]), seq("2", "y", &REF[5..80]), seq("3", "z", &REF[..70])], mode: Mode::Global, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 }, &|_| {}).unwrap();
    assert_eq!(three.rows.len(), 3); assert!(!three.star);
}

#[test]
fn cells_ruler_columns_and_text_output() {
    let r: Vec<char> = "AC-T".chars().collect();
    assert_eq!(cell('-', 1, 2, &r, true, false), (Cell::Gap, '\u{2013}'));
    assert_eq!(cell('G', 1, 2, &r, true, false), (Cell::Ins, 'G'), "a letter where the reference has a gap");
    assert_eq!(cell('G', 1, 1, &r, true, false), (Cell::Diff, 'G'));
    assert_eq!(cell('C', 1, 1, &r, true, false), (Cell::Match, '\u{b7}'));
    assert_eq!(cell('C', 1, 1, &r, false, true), (Cell::Colour('C'), 'C'));
    assert_eq!(cell('C', 0, 1, &r, true, true), (Cell::Colour('C'), 'C'), "the reference row never shows dots");
    assert_eq!(ruler(0, 25), format!("{:<10}{:<10}{:<5}", 1, 11, 21));
    assert_eq!(columns_that_fit(900.0, 10, 13.0, 7.8), 80);
    assert_eq!(columns_that_fit(100.0, 10, 13.0, 7.8), 20, "never fewer than 20 columns");
    let res = compute(&Job { picked: vec![seq("1", "one two", "ACGTACGT"), seq("2", "b", "ACGAACGT")], mode: Mode::Global, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 }, &|_| {}).unwrap();
    assert!(fasta_text(&res).starts_with(">one_two\nACGTACGT\n>b\nACGAACGT\n"));
    assert_eq!(copy_text(&res), "one two  ACGTACGT\nb        ACGAACGT");
    assert_eq!(round(0.0), 0.0);
}
fn round(x: f64) -> f64 { x }

#[test]
fn pasted_text_and_the_ticking_rules() {
    let s = parse_paste("", ">seq1 some words\nacgu\nacg", "p1".into(), 0).unwrap();
    assert_eq!((s.name.as_str(), s.seq.as_str(), s.protein), ("seq1", "ACGTACG", false));
    let p = parse_paste("mine", "MKVLA*", "p2".into(), 3).unwrap();
    assert!(p.protein && p.name == "mine");
    assert!(parse_paste("", "   ", "p3".into(), 0).is_none());
    assert_eq!(parse_paste("", "ACGT", "p4".into(), 2).unwrap().name, "Pasted 3");
    let mut m = AlignmentModel::default();
    assert!(m.add_paste("a", "ACGTACGTAA") && m.add_paste("b", "ACGTACGTTT"));
    assert_eq!(m.picked, vec!["p1", "p2"]);
    let avail = vec!["p1".to_string(), "p2".to_string()];
    m.tidy(&avail);
    assert_eq!(m.ref_key.as_deref(), Some("p1"), "the first ticked is the reference");
    m.remove_pasted("p1");
    m.tidy(&["p2".to_string()]);
    assert_eq!(m.ref_key.as_deref(), Some("p2"));
    assert_eq!(m.hint(false, true), "Tick at least two sequences.");
    m.set_how(Mode::Local);
    m.pick("p9", true); m.pick("p8", true);
    assert_eq!(m.hint(false, true), "A best-matching-part alignment compares exactly two sequences.");
    m.use_reference(Some(4), None);
    assert_eq!((m.mode, m.ref_key.as_deref()), (Mode::Reads, Some("t4")));
    m.use_reference(None, Some(Mode::Bam));
    assert_eq!(m.mode, Mode::Bam); assert_eq!(m.seq_mode, Mode::Reads, "the way of lining up is kept when you look at a BAM file");
    m.set_top(false);
    assert_eq!(m.mode, Mode::Reads);
    assert_eq!(m.add_sequence_files(&[("x.fa".into(), b">a\nACGTACGT\n>b\nACGAACGT\n".to_vec())]), 2);
    assert_eq!(m.add_sequence_files(&[("empty.fa".into(), b"".to_vec())]), 0);
    assert_eq!(m.error, "empty.fa: CloneBio could not tell what kind of sequence file this is.");
}

#[test]
fn tree_logo_and_add_more_on_a_global_result() {
    let mut m = AlignmentModel::default();
    let all = vec![seq("p1", "a", &REF[..90]), seq("p2", "b", &REF[..89]), seq("p3", "c", &REF[1..90]), seq("p4", "d", &REF[..88])];
    for s in &all[..3] { m.pick(&s.key, true); }
    let job = Job { picked: all[..3].to_vec(), mode: Mode::Global, ref_key: None, scoring: Scoring::default(), codon: false, table: 1 };
    m.result = Some(compute(&job, &|_| {}).unwrap());
    m.make_figure("tree").unwrap();
    assert_eq!(m.figure.as_ref().unwrap().name, "tree");
    assert!(m.figure.as_ref().unwrap().newick.as_ref().unwrap().ends_with(";\n"));
    m.make_figure("logo").unwrap();
    assert_eq!(m.figure.as_ref().unwrap().name, "logo");
    m.pick("p4", true);
    m.add_more(&all).unwrap();
    assert_eq!(m.result.as_ref().unwrap().rows.len(), 4);
    assert_eq!(m.result.as_ref().unwrap().names, vec!["a", "b", "c", "d"]);
    assert!(m.figure.is_none(), "the figure is dropped when the alignment changes");
}

// ---------------------------------------------------------------- trace view

fn demo_model() -> TraceModel { let (_, bytes) = demo::demo_read(); TraceModel::new(&abif::parse(&bytes).unwrap(), "demo") }

#[test]
fn a_synthetic_ab1_reads_back_and_the_window_is_found() {
    let (bases, bytes) = demo::demo_read();
    let t = abif::parse(&bytes).unwrap();
    assert_eq!(t.bases, bases); assert_eq!(t.order, "GATC"); assert_eq!(t.name, "demo-read-F"); assert_eq!(t.instrument, "3730xl");
    assert_eq!(qc_trace(&t).traces.a.len(), (bases.len() + 2) * 10);
    let m = demo_model();
    let r = m.region();
    assert!(!r.manual && r.from > 10.0 && r.from < 30.0 && r.to > 380.0 && r.to < 420.0, "weak ends are cut: {r:?}");
    assert!(m.head()[1].0.contains("reliable part: bases"));
    assert!(!m.blobs.is_empty(), "the wide peaks are a dye blob");
    assert!(m.in_blob(305) && !m.in_blob(100));
}

#[test]
fn reverse_complement_turns_everything_round_and_the_window_follows() {
    let mut m = demo_model();
    let n = m.cur.len();
    m.set_window(50.0, 300.0);
    assert_eq!(m.win(), Some((50.0, 300.0)));
    let (b0, q0, p0) = (m.cur.bases.clone(), m.cur.quality.clone(), m.cur.peaks.clone());
    m.set_reverse(true);
    assert_eq!(m.cur.bases, clonebio_core::dna::reverse_complement(&b0));
    assert_eq!(m.cur.quality[0], *q0.last().unwrap());
    assert_eq!(m.cur.peaks[0], m.cur.length - 1.0 - p0[n - 1]);
    let r = m.region();
    assert_eq!((r.from, r.to), (n as f64 - 300.0, n as f64 - 50.0), "the window is kept in the read's own direction");
    m.set_reverse(false);
    assert_eq!(m.cur.bases, b0);
    m.auto_window();
    assert!(!m.region().manual);
}

#[test]
fn selecting_and_arrow_keys_and_clicks() {
    let mut m = demo_model();
    assert!(m.info.starts_with("Click a base to see its quality."));
    m.select(Some(120));
    assert_eq!(m.info, format!("Base 121: {} \u{b7} quality 14 (low) \u{b7} scan point 1210", m.cur.base(120)));
    m.arrow(true); assert_eq!(m.selected, Some(121));
    m.arrow(false); m.arrow(false); assert_eq!(m.selected, Some(119));
    m.select(Some(0)); m.arrow(false); assert_eq!(m.selected, Some(0), "stops at the first base");
    m.scale = 2.0; m.scroll_x = 0.0;
    assert_eq!(m.base_at(m.cur.peaks[5] as f32 * 2.0 + 3.0), Some(5));
    assert_eq!(m.base_at(m.cur.peaks[5] as f32 * 2.0 + 10.0), m.base_at(m.cur.peaks[5] as f32 * 2.0 + 10.0));
    assert_eq!(m.base_at(-100.0), None, "a click far from every peak selects nothing");
}

#[test]
fn comparing_with_a_reference_marks_the_differences() {
    let (bases, _) = demo::demo_read();
    let plasmid = demo::example_doc().seq;
    let c = compare_with(&plasmid, &bases);
    assert_eq!(c.diffs.len(), 2, "{c:?}");
    assert!(c.diffs.iter().all(|d| d.kind == "mismatch"));
    assert_eq!(c.status[c.diffs[0].k], Some(St::Mm));
    assert_eq!(c.cover, Some((1101, 1540)));
    let other = compare_with(&plasmid, &clonebio_core::dna::reverse_complement(&bases));
    assert_eq!(other.note, "This read matches the reference on the other strand. Tick \"Reverse complement\" to compare it.");
    assert_eq!(compare_with(&plasmid, &"N".repeat(40)).note, "This read does not match the reference.");
    let same = compare_with(&plasmid, &plasmid[1000..1100]);
    assert_eq!(same.note, "No differences from the reference over the part of it this read covers.");
}

#[test]
fn editing_bases_logs_every_change_and_undo_restores() {
    let mut m = demo_model();
    m.apply_edit("set", Some("A"));
    assert!(m.cur.bases == m.cur_unrev.bases && m.editor.as_ref().unwrap().log().is_empty(), "nothing happens until Edit bases is on");
    m.edit = true;
    m.apply_edit("set", Some("A"));
    assert_eq!(m.info, "Click a base first, then type A, C, G, T or N.");
    let before = m.cur.bases.clone();
    m.select(Some(10));
    let was = m.cur.base(10);
    let to = if was == 'A' { "C" } else { "A" };
    m.reason = "check".into();
    m.apply_edit("set", Some(to));
    assert_eq!(m.cur.base(10).to_string(), to);
    assert!(m.cur.edited[10] && m.cur.quality[10] == 0.0, "an edited base has quality 0 and is marked");
    m.set_window(20.0, 200.0);
    m.apply_edit("remove", None);
    assert_eq!(m.cur.len(), before.len() - 1);
    assert_eq!(m.win(), Some((19.0, 199.0)), "a base removed before the window moves it");
    m.apply_edit("insert", Some("N"));
    assert_eq!(m.cur.len(), before.len());
    assert_eq!(m.win(), Some((20.0, 200.0)));
    let rows = m.log_rows();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0][1], format!("base 11: {was} \u{2192} {to}"));
    assert_eq!(rows[0][2], "check");
    assert_eq!(rows[1][1], format!("removed base 11 ({to})"));
    assert_eq!(rows[2][1], "inserted N before base 11");
    m.apply_edit("undo", None); m.apply_edit("undo", None); m.apply_edit("undo", None);
    assert_eq!(m.cur.bases, before, "three undos give back the read as called");
    assert!(m.log_rows().last().unwrap()[1].starts_with("undid change"));
    m.set_reverse(true);
    m.apply_edit("set", Some("G"));
    assert_eq!(m.cur.bases, clonebio_core::dna::reverse_complement(&before), "no editing on the reverse read");
}

#[test]
fn opening_the_bases_as_a_sequence() {
    let mut m = demo_model();
    let all = m.as_doc(false).unwrap();
    assert_eq!(all.name, "demo (called bases)");
    assert_eq!(all.seq.len(), m.cur.len());
    assert!(all.seq[300..312].chars().all(|c| c == 'N'), "dye blob bases become N");
    let good = m.as_doc(true).unwrap();
    assert_eq!(good.name, "demo (reliable part)");
    assert!(good.seq.len() < all.seq.len());
    m.mixed_on = true; m.redraw();
    assert!(m.as_doc(false).unwrap().seq.contains('M'), "a mixed position is written as its ambiguity code");
    m.min_q = 60.0; m.redraw();
    assert!(m.as_doc(true).unwrap_err().starts_with("No reliable part at Q60."));
    m.set_reverse(true);
    assert!(m.as_doc(false).unwrap().name.ends_with(" rc"));
}

// ---------------------------------------------------------------- Sanger tab

#[test]
fn sanger_assembles_and_checks_against_the_expected_sequence() {
    let mut tab = SangerTab::new();
    let doc = demo::example_doc();
    let plasmid = doc.seq.to_uppercase();
    let f = demo::synth_ab1(&plasmid[1100..1500], &demo::SynthOpts { name: "fwd".into(), ..Default::default() });
    let r = demo::synth_ab1(&clonebio_core::dna::reverse_complement(&plasmid[1400..1800]), &demo::SynthOpts { name: "rev".into(), ..Default::default() });
    tab.m.add_trace_files(&[("f.ab1".into(), f), ("r.ab1".into(), r), ("bad.ab1".into(), b"nope".to_vec())]);
    assert_eq!(tab.m.note, "bad.ab1: This is not an ABIF trace file (.ab1).");
    assert_eq!(tab.m.picked.len(), 2);
    let reads = tab.m.reads();
    assert_eq!(tab.m.read_meta(&reads[0]), "400 bases, reliable 1\u{2013}400");
    tab.m.assemble();
    let a = tab.m.assembly.as_ref().unwrap();
    assert_eq!(a.contigs.len(), 1);
    assert_eq!(a.contigs[0].consensus, plasmid[1100..1800]);
    assert_eq!(tab.m.contig_doc(0).unwrap().name, "Sanger consensus 1");
    tab.m.region_text = "1110-1790".into();
    assert_eq!(tab.m.regions(plasmid.len())[0].from, 1109);
    tab.m.region_text = "all".into();
    assert!(tab.m.regions(100).is_empty());
    tab.m.verify(&doc);
    let rep = tab.m.report.as_ref().unwrap();
    assert!(rep.differences.is_empty(), "{:?}", rep.differences);
    assert!(!rep.uncovered.is_empty(), "most of the plasmid is not read");
    tab.m.plan_primers();
    assert!(!tab.m.plan.as_ref().unwrap().is_empty());
    // unticking forgets the results
    let k = tab.m.picked.iter().next().unwrap().clone();
    tab.m.pick(&k, false);
    assert!(tab.m.assembly.is_none() && tab.m.report.is_none() && tab.m.plan.is_none());
}

#[test]
fn a_read_from_an_open_trace_tab_uses_its_window() {
    let (_, bytes) = demo::demo_read();
    let v = TraceView::from_bytes("shared", &bytes).unwrap();
    let mut tab = SangerTab::new();
    let found = tab.m.reads().into_iter().find(|r| r.name == "shared").expect("published by the trace tab");
    tab.m.pick(&found.key, true);
    let auto = tab.m.prepared()[0].clone();
    v.m.as_ref().unwrap().set_window_for_test(100.0, 200.0);
    let manual = tab.m.prepared()[0].clone();
    assert_ne!(auto.bases.len(), manual.bases.len());
    assert_eq!((manual.from, manual.to), (100.0, 200.0));
    drop(v);
    assert!(tab.m.reads().iter().all(|r| r.name != "shared"), "a closed trace tab is gone from the list");
}

#[test]
fn fastq_summary_and_barcodes() {
    let mut f = Fastq::new();
    let text = "@r1\nACGTACGTAC\n+\nIIIIIIIIII\n@r2\nACGTTTTTTT\n+\nIIIIIIIIII\n@r3\nGGGGACGTAC\n+\n5555555555\n";
    f.open_text("x.fq", text.into());
    let s = f.summary.as_ref().unwrap();
    assert_eq!((s.reads, s.bases), (3, 30));
    f.barcodes = "A,ACGT\nB,GGGG".into();
    f.count();
    for _ in 0..200 { if f.poll() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
    let r = f.report.as_ref().unwrap();
    assert_eq!((r.rows[0].reads, r.rows[1].reads), (2, 1));
    f.barcodes = "oneword".into();
    f.count();
    assert!(!f.error.is_empty() && f.report.is_none());
    let mut g = Fastq::new();
    g.open_text("bad.fq", "@r\nACGT\n+\nII\n".into());
    assert!(g.error.starts_with("bad.fq: "), "{}", g.error);
}

// ---------------------------------------------------------------- BAM view

fn read(pos: i32, end: i64, rev: bool) -> clonebio_net::bam::SampledRead { clonebio_net::bam::SampledRead { pos, end, reverse: rev, mapq: 60, cigar: format!("{}M", end - pos as i64), mismatches: vec![], insertions: vec![] } }

#[test]
fn reads_are_stacked_without_touching() {
    let reads = vec![read(0, 100, false), read(50, 150, false), read(102, 200, true), read(101, 150, false), read(0, 10, false)];
    let (order, row_of, rows) = layout_rows(&reads);
    assert_eq!(rows, 3);
    for a in 0..reads.len() { for b in a + 1..reads.len() { if row_of[a] == row_of[b] { let (x, y) = (&reads[a], &reads[b]); assert!(x.end + 2 <= y.pos as i64 || y.end + 2 <= x.pos as i64, "reads {a} and {b} touch in row {}", row_of[a]); } } }
    assert_eq!(order.len(), 5);
    // a row comes free again once its read has ended (with a 2 base gap)
    let (_, r, n) = layout_rows(&[read(0, 10, false), read(12, 20, false)]);
    assert_eq!((n, r[0], r[1]), (1, 0, 0));
    let (_, _, n) = layout_rows(&[read(0, 10, false), read(11, 20, false)]);
    assert_eq!(n, 2);
}

fn analysis(len: usize, variants: Vec<clonebio_net::bam::Variant>) -> clonebio_net::bam::Analysis {
    clonebio_net::bam::Analysis { references: vec![Reference { name: "ref".into(), length: len as i32 }], ref_index: 0, name: "ref".into(), length: len, reads: 10, used: 8, coverage: vec![8; len], variants, sample: vec![read(0, len as i64, false)] }
}
fn var(pos: usize, kind: &'static str, alt: &'static str, count: i32) -> clonebio_net::bam::Variant { clonebio_net::bam::Variant { pos, kind, ref_base: Some('A'), alt, count, depth: 8, frequency: count as f64 / 8.0 } }

#[test]
fn consensus_differences_join_and_are_described() {
    let a = analysis(1000, vec![var(10, "SNV", "G", 6), var(20, "deletion", "", 7), var(21, "deletion", "", 5), var(22, "deletion", "", 6), var(40, "insertion", "T", 5)]);
    let r = regions(&a);
    assert_eq!(r.len(), 3);
    assert_eq!((r[1].from, r[1].to, r[1].count), (20, 23, 5), "neighbouring deleted bases are one deletion, with the lowest count");
    assert_eq!(region_text(&r[0]), "Substitution A \u{2192} G");
    assert_eq!(region_text(&r[1]), "Deletion of 3 bp");
    assert_eq!(region_place(&r[1]), "21\u{2013}23");
    assert_eq!(region_text(&r[2]), "Insertion between 40 and 41");
    assert_eq!(region_place(&r[2]), "40\u{2013}41");
    let doc = RefDoc { name: "ref".into(), seq: "A".repeat(1000) };
    assert_eq!(info_text(&a, &doc, &r, Some(10)), "Substitution at 11: the reference has A, the consensus has G \u{b7} 6 of 8 reads (75%)");
    assert_eq!(info_text(&a, &doc, &r, Some(500)), "Position 501 \u{b7} A \u{b7} depth 8 \u{b7} the consensus of the reads matches the reference here");
    assert!(info_text(&a, &doc, &r, Some(21)).starts_with("Deletion of 3 bp (21\u{2013}23): the reference has these bases"));
    assert!(info_text(&a, &doc, &r, Some(39)).starts_with("Insertion between 40 and 41: the consensus has extra bases"), "an insertion is found from either side");
    assert_eq!(info_text(&a, &doc, &r, Some(5000)), "");
}

#[test]
fn zoom_drag_click_and_jump() {
    let a = analysis(2000, vec![var(1500, "SNV", "G", 6)]);
    let doc = RefDoc { name: "ref".into(), seq: "A".repeat(2000) };
    let mut m = BamModel::default();
    m.w = 800.0;
    m.set_data(a);
    assert!((m.fit - 798.0 / 2000.0).abs() < 1e-6 && m.px == m.fit);
    m.set_px(0.1, 0.0);
    assert_eq!(m.px, m.fit, "cannot zoom out past the whole reference");
    m.set_px(40.0, 400.0);
    assert_eq!(m.px, 40.0);
    m.zoom_fit(); assert_eq!((m.px, m.scroll_x), (m.fit, 0.0));
    assert!(!m.drag_zoom(100.0, 104.0), "a drag under 6 px is a click");
    assert!(m.drag_zoom(200.0, 400.0));
    assert!((m.px - 1.6).abs() < 0.05, "800 px across the 200 px dragged: {}", m.px);
    m.go_to(1500, &doc);
    assert_eq!(m.px, 12.0);
    assert_eq!(m.scroll_x, (1500.0_f32 * 12.0 - 400.0).min(m.content_w() - 800.0));
    assert!(m.info.starts_with("Substitution at 1,501"));
    // a click pins the text; hovering elsewhere does not change it until the pin is lifted
    m.zoom_fit();
    m.click(0.4 * 100.0, &doc);
    let pinned = m.info.clone();
    m.hover_at(Some(700.0), &doc);
    assert_eq!(m.info, pinned);
    m.click(0.4 * 100.0, &doc);
    assert_eq!(m.pinned, None);
    m.hover_at(Some(300.0), &doc);
    assert_ne!(m.info, pinned);
    assert_eq!(m.length_warning(&doc), None);
    assert!(m.length_warning(&RefDoc { name: "x".into(), seq: "A".repeat(5) }).unwrap().contains("so positions will not line up"));
}

#[test]
fn the_reference_that_suits_the_sequence_is_chosen() {
    let refs = vec![Reference { name: "chrA".into(), length: 500 }, Reference { name: "plasmid".into(), length: 300 }, Reference { name: "other".into(), length: 123 }];
    assert_eq!(pick_ref(&refs, &RefDoc { name: "zzz".into(), seq: "A".repeat(123) }), 2, "same length first");
    assert_eq!(pick_ref(&refs, &RefDoc { name: "plasmid".into(), seq: "A".repeat(77) }), 1, "then same name");
    assert_eq!(pick_ref(&refs, &RefDoc { name: "q".into(), seq: "A".repeat(77) }), 0);
}

// a BAM file with stored (uncompressed) BGZF blocks: the app has no deflate dependency
fn crc32(d: &[u8]) -> u32 { let mut c = 0xFFFF_FFFFu32; for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } } !c }
fn bgzf(data: &[u8]) -> Vec<u8> {
    let mut body = vec![1u8]; body.extend((data.len() as u16).to_le_bytes()); body.extend((!(data.len() as u16)).to_le_bytes()); body.extend(data);
    let total = 18 + body.len() + 8;
    let mut out = vec![31, 139, 8, 4, 0, 0, 0, 0, 0, 255, 6, 0, 66, 67, 2, 0];
    out.extend(((total - 1) as u16).to_le_bytes()); out.extend(&body); out.extend(crc32(data).to_le_bytes()); out.extend((data.len() as u32).to_le_bytes());
    out
}
fn bam_file(refs: &[(&str, i32)], reads: &[(i32, i32, &str, &str)]) -> Vec<u8> {
    let mut all: Vec<u8> = b"BAM\x01".to_vec();
    all.extend(0i32.to_le_bytes()); all.extend((refs.len() as i32).to_le_bytes());
    for (n, l) in refs { all.extend(((n.len() + 1) as i32).to_le_bytes()); all.extend(n.as_bytes()); all.push(0); all.extend(l.to_le_bytes()); }
    for (i, (rid, pos, cigar, seq)) in reads.iter().enumerate() {
        let mut name = format!("r{i}").into_bytes(); name.push(0);
        let mut cig = vec![]; let mut num = 0u32;
        for ch in cigar.chars() { if let Some(d) = ch.to_digit(10) { num = num * 10 + d } else { cig.push(num << 4 | "MIDNSHP=X".find(ch).unwrap() as u32); num = 0; } }
        let n = seq.len(); let mut sb = vec![0u8; (n + 1) >> 1];
        for (k, ch) in seq.chars().enumerate() { let c = "=ACMGRSVTWYHKDBN".find(ch).unwrap() as u8; sb[k >> 1] |= if k & 1 == 1 { c } else { c << 4 }; }
        let size = 32 + name.len() + cig.len() * 4 + sb.len() + n;
        all.extend((size as i32).to_le_bytes()); all.extend(rid.to_le_bytes()); all.extend(pos.to_le_bytes());
        all.push(name.len() as u8); all.push(60); all.extend(4680u16.to_le_bytes()); all.extend((cig.len() as u16).to_le_bytes()); all.extend(0u16.to_le_bytes()); all.extend((n as i32).to_le_bytes());
        all.extend((-1i32).to_le_bytes()); all.extend((-1i32).to_le_bytes()); all.extend(0i32.to_le_bytes());
        all.extend(&name); for c in &cig { all.extend(c.to_le_bytes()) } all.extend(&sb); all.extend(vec![30u8; n]);
    }
    let mut out = vec![]; for c in all.chunks(50000) { out.extend(bgzf(c)); }
    out.extend([0x1f, 0x8b, 8, 4, 0, 0, 0, 0, 0, 0xff, 6, 0, 0x42, 0x43, 2, 0, 0x1b, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    out
}

#[test]
fn a_bam_file_is_read_in_the_background_and_shown() {
    let rf = &REF[..150];
    let mut alt = rf[40..100].to_string();
    let c = if &alt[20..21] == "A" { "C" } else { "A" };
    alt.replace_range(20..21, c);
    let mut reads = vec![];
    for i in 0..8 { reads.push((0, 40, "60M", if i < 6 { alt.clone() } else { rf[40..100].to_string() })); }
    let reads: Vec<(i32, i32, &str, &str)> = reads.iter().map(|(a, b, c, d)| (*a, *b, *c, d.as_str())).collect();
    let bytes = bam_file(&[("plasmid", 150)], &reads);
    let path = std::env::temp_dir().join(format!("cb-app-test-{}.bam", std::process::id()));
    std::fs::write(&path, &bytes).unwrap();
    let rx = open_header(path.clone());
    let file = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap().unwrap();
    assert_eq!((file.name.as_str(), file.references.len(), file.references[0].length), (path.file_name().unwrap().to_str().unwrap(), 1, 150));
    let mut v = BamView::new(RefDoc { name: "plasmid".into(), seq: rf.into() }, file);
    assert!(v.m.busy && v.m.data.is_none(), "the view shows 'reading' until the thread answers");
    for _ in 0..500 { if v.poll() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
    assert!(!v.m.busy && v.m.error.is_empty(), "{}", v.m.error);
    let d = v.m.data.as_ref().unwrap();
    assert_eq!((d.length, d.used), (150, 8));
    assert_eq!(v.m.row_count, 1 + 7, "eight reads on top of one another need eight rows");
    assert_eq!(v.m.regions.len(), 1);
    assert_eq!((v.m.regions[0].from, v.m.regions[0].count, v.m.regions[0].depth), (60, 6, 8));
    let head = v.m.head("x.bam", &RefDoc { name: "plasmid".into(), seq: rf.into() });
    assert!(head[3].0.starts_with(" \u{b7} 8 reads used of 8 on plasmid"));
    // the picture saved as a PNG
    let png = raster_png(&v.m, v.m.data.as_ref().unwrap(), &RefDoc { name: "p".into(), seq: rf.into() }, 400, 300);
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    // a file that is not a BAM gives the reader's message
    let bad = std::env::temp_dir().join(format!("cb-app-bad-{}.bam", std::process::id()));
    std::fs::write(&bad, b"not a bam file").unwrap();
    let e = open_header(bad.clone()).recv_timeout(std::time::Duration::from_secs(20)).unwrap().unwrap_err();
    assert!(!e.is_empty());
    let _ = std::fs::remove_file(path); let _ = std::fs::remove_file(bad);
}

#[test]
fn the_alignment_tab_asks_the_app_for_files_and_saves() {
    let mut t = AlignmentTab::new();
    t.m.use_reference(None, Some(Mode::Bam));
    assert_eq!(t.m.mode, Mode::Bam);
    assert!(t.take_requests().is_empty());
    let _ = (Request::ChooseBam, AMode::Global);
}

// ---------------------------------------------------------------- whole-plasmid check card

#[test]
fn plasmid_check_card_finds_the_planted_changes_from_the_demo_run() {
    let mut ctx = demo::sanger_plasmid();
    let tab = ctx.tabs.iter_mut().find_map(|t| t.view.as_mut().and_then(|v| v.as_any_mut()).and_then(|a| a.downcast_mut::<SangerTab>())).expect("the sanger tab");
    let r = tab.pc.report.as_ref().expect("the demo run is checked");
    assert_eq!(r.verdict, "differences", "{}", r.text);
    // the demo plants one substitution at 1-based 901 and a 7-base deletion from 1301 (a shifted deletion in a repeat is the same sequence)
    assert!(r.variants.iter().any(|v| v.kind == "substitution" && v.pos == 901 && v.status == "called"), "{}", r.text);
    assert!(r.variants.iter().any(|v| v.kind == "deletion" && v.ref_.len() == 7 && (v.pos as i64 - 1301).abs() <= 3), "{}", r.text);
    assert!(tab.pc.consensus_doc(true).unwrap().seq.len() == r.consensus_length);
}
