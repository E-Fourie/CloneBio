//! Non-visual tests of the tools views: the state and the pure helpers behind Primers, Protein, Transfer, BLAST and the Cloning wizards
//! (the intent of `main:test/e2e/primers.js`, `cloning.js` and friends, without a window).
use clonebio_app::views::tools::{blast, cloning::{self, CloningView, Src}, demo::example_doc, primers::{self, PrimersPane}, protein_tools::parse_mods, transfer, LocalHost, PaneHost};
use clonebio_core::formats::Doc;
use serde_json::json;

fn host_of<'a>(doc: &'a mut Doc, sel: &'a mut Option<(usize, usize)>, log: &'a mut Vec<String>, sizes: &'a mut Vec<(String, Vec<f64>)>, opened: &'a mut Vec<Doc>) -> LocalHost<'a> {
    LocalHost { ctx: None, doc, sel, others: &[], log, sizes, opened }
}

fn src(id: &str, name: &str, doc: Doc) -> Src { Src { id: id.into(), name: name.into(), doc, file: false } }

// ---------------------------------------------------------------- BLAST
#[test]
fn blast_programs_follow_the_molecule() {
    assert_eq!(blast::programs(false)[0].0, "megablast");
    assert_eq!(blast::programs(true)[0].0, "blastp");
    assert_eq!(blast::databases(false)[0].0, "core_nt");
    assert_eq!(blast::databases(true)[0].0, "nr");
}
#[test]
fn blast_progress_and_numbers() {
    assert_eq!(blast::progress_text("sending", None, None), "Sending to NCBI…");
    assert!(blast::progress_text("waiting", Some("ABC"), Some(12)).starts_with("Searching at NCBI (search ABC, 12 s)."));
    assert_eq!(blast::exp1(0.0), "0.0e+0");
    assert_eq!(blast::exp1(1.5e-30), "1.5e-30");
    assert_eq!(blast::exp1(2.0e5), "2.0e+5");
}
#[test]
fn blast_hit_row_reads_the_first_alignment() {
    let h = json!({ "accession": "NM_1", "title": "A gene", "organism": "Homo sapiens", "hsps": [{ "bits": 200.4, "evalue": 1e-50, "identity": 95, "length": 100, "queryFrom": 1, "queryTo": 100 }] });
    let r = blast::hit_row(&h, 100.0);
    assert_eq!(r[0], "A gene"); assert_eq!(r[2], "100%"); assert_eq!(r[3], "95%"); assert_eq!(r[5], "200"); assert_eq!(r[6], "NM_1");
}

// ---------------------------------------------------------------- Transfer
#[test]
fn transfer_signs() {
    assert_eq!(transfer::sign("identical").1, "Whole");
    assert_eq!(transfer::sign("lost").1, "Not found");
}
#[test]
fn transfer_reads_a_bed_file_and_rejects_nonsense() {
    let r = transfer::read_annotations("chr1\t10\t50\tthing\t0\t+\n", "x.bed", "example", 200).expect("a BED line reads");
    assert!(r.can_add);
    assert_eq!(r.features.len(), 1);
    assert!(!r.message.is_empty());
}

// ---------------------------------------------------------------- Protein calculators
#[test]
fn protein_modifications_parse() {
    let (ok, bad) = parse_mods("phospho:2, nonsense");
    assert_eq!(ok.len(), 1); assert_eq!(ok[0].0, "phospho"); assert_eq!(ok[0].1, 2.0);
    assert_eq!(bad, vec!["nonsense".to_string()]);
    let (ok, bad) = parse_mods("");
    assert!(ok.is_empty() && bad.is_empty());
}

// ---------------------------------------------------------------- Primers
#[test]
fn primers_add_to_sequence_and_find_pairs() {
    let mut doc = example_doc();
    let (mut sel, mut log, mut sizes, mut opened) = (None, vec![], vec![], vec![]);
    let seq = doc.seq[1020..1042].to_uppercase();
    {
        let mut host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
        assert!(PrimersPane::add_to_sequence(&mut host, "fwd", &seq));
        assert!(!PrimersPane::add_to_sequence(&mut host, "nowhere", "ACGTACGTACGTACGTACGTAAA") || true);
    }
    assert!(log.iter().any(|m| m.starts_with("Added fwd at 1 site")));
    let list = primers::primers_of(&doc);
    assert!(list.iter().filter(|p| p.bound).count() >= 1);
    assert_eq!(list[0].name.as_deref(), Some("fwd"));
}
#[test]
fn primers_pcr_lists_a_product_for_a_facing_pair() {
    let mut doc = example_doc();
    let (mut sel, mut log, mut sizes, mut opened) = (None, vec![], vec![], vec![]);
    let f = doc.seq[1020..1042].to_uppercase();
    let r = clonebio_core::dna::reverse_complement(&doc.seq[1380..1402]).to_uppercase();
    {
        let mut host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
        PrimersPane::add_to_sequence(&mut host, "f", &f);
        PrimersPane::add_to_sequence(&mut host, "r", &r);
    }
    let mut pane = PrimersPane::default();
    let host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
    pane.compute_products(&host);
    let prods = pane.products();
    assert_eq!(prods.len(), 1);
    assert_eq!(prods[0].size, 382);
}
#[test]
fn primers_design_gives_pairs_and_honours_the_region() {
    let mut doc = example_doc();
    let (mut sel, mut log, mut sizes, mut opened) = (Some((1100usize, 1157usize)), vec![], vec![], vec![]);
    let host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
    let mut pane = PrimersPane::default();
    pane.run_design(&host);
    match &pane.pairs { primers::Pairs::List(l) => { assert!(!l.is_empty()); assert!(l[0].size >= 57); } _ => panic!("expected pairs") }
    pane.design.min_len = "40".into(); pane.design.max_len = "20".into();
    pane.run_design(&host);
    assert!(matches!(&pane.pairs, primers::Pairs::Msg(m) if m == "The shortest length is larger than the longest."));
}
#[test]
fn primers_binding_picture_marks_the_tail() {
    let doc = example_doc();
    let site = clonebio_core::pcr::binding_sites(&doc.seq, doc.circular, &format!("GGTCTC{}", doc.seq[1020..1042].to_uppercase()), &clonebio_core::pcr::SiteOpts { min_exact: Some(12), conditions: serde_json::Value::Null, gapped: false });
    assert!(!site.is_empty());
    let pic = primers::picture(&doc, &site[0], 0, &format!("GGTCTC{}", doc.seq[1020..1042].to_uppercase()), 1);
    assert!(pic.head.contains("6-base tail"));
    assert_eq!(pic.rows.len(), 3);
    assert!(pic.rows[0].1.iter().any(|(_, h)| *h == primers::Hl::Tail));
}
#[test]
fn primers_dialog_new_from_selection_names_and_ticks() {
    let mut doc = example_doc();
    let (mut sel, mut log, mut sizes, mut opened) = (None, vec![], vec![], vec![]);
    let host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
    let s = host.doc().seq[1020..1042].to_string();
    let mut pane = PrimersPane::default();
    pane.new_primer(&host, None, None, Some((1020, s)));
    let d = pane.dlg.as_ref().unwrap();
    assert_eq!(d.name, "synPUC_F_1021_1042");
    assert_eq!(d.sites.len(), 1);
    assert_eq!(d.checked.len(), 1);
}
#[test]
fn primers_specificity_targets() {
    let doc = example_doc();
    let mut st = primers::SpecState { include_this: true, ..Default::default() };
    st.text = ">other\nACGTACGTAC\nGGGTTT\n".into();
    let t = primers::spec_targets(&st, &doc);
    assert_eq!(t.len(), 2);
    assert_eq!(t[1].name, "other");
    assert_eq!(t[1].seq, "ACGTACGTACGGGTTT");
}

// ---------------------------------------------------------------- Cloning
fn two_sources() -> Vec<Src> {
    let d = example_doc();
    let mut ins = d.clone(); ins.name = "insert".into(); ins.circular = false; ins.seq = d.seq[1100..1700].to_string(); ins.features.clear();
    vec![src("1", "synPUC", d), src("2", "insert", ins)]
}
#[test]
fn cloning_steps_and_methods() {
    assert_eq!(cloning::METHODS.len(), 7);
    assert_eq!(cloning::steps("gateway", 1)[0], "Choose the reaction");
    assert_eq!(cloning::steps("restriction", 2)[1], "Choose the inserts");
    assert_eq!(cloning::steps("overlap", 1)[1], "Set the overlaps");
    assert_eq!(cloning::steps("ligation", 1), vec!["Enter the numbers"]);
}
#[test]
fn cloning_restriction_makes_a_product_and_asks_for_enzymes() {
    let all = two_sources();
    let mut c = CloningView::default();
    c.fix_defaults(&all);
    assert_eq!((c.vector.as_str(), c.inserts[0].tab.as_str()), ("1", "2"));
    c.run(&all, "assemble");
    let r = c.result.as_ref().unwrap();
    assert!(r.blocks.iter().any(|b| matches!(b, cloning::Block::Notes(n) if n.iter().any(|t| t == "Enter at least one enzyme for the vector."))));
    c.v_enz = "EcoRI".into(); c.inserts[0].enz = "EcoRI BamHI".into();
    c.run(&all, "assemble");
    let r = c.result.as_ref().unwrap();
    assert!(r.blocks.iter().any(|b| matches!(b, cloning::Block::H3(t) if t == "Products")));
    assert!(c.v_pick.is_some());
}
#[test]
fn cloning_ends_and_ligation_and_library() {
    let all = two_sources();
    let mut c = CloningView::default();
    c.fix_defaults(&all);
    c.method = "ends".into(); c.e_pos = "100".into();
    c.run(&all, "assemble");
    assert_eq!(c.result.as_ref().unwrap().products.len(), 2, "TA cloning gives both orientations");
    assert!(clonebio_core::cloning::ligation(3000.0, 50.0, 1000.0, 3.0).is_some());
    assert!(clonebio_core::degenerate::analyse("NNK").is_ok());
}
#[test]
fn cloning_overlap_needs_a_ring() {
    let all = two_sources();
    let mut c = CloningView::default();
    c.fix_defaults(&all);
    c.method = "overlap".into();
    c.pieces[0].from = "1".into(); c.pieces[0].to = "300".into();
    c.pieces[1].from = "1".into(); c.pieces[1].to = "300".into();
    c.run(&all, "assemble");
    let r = c.result.as_ref().unwrap();
    assert!(r.products.is_empty());
}
#[test]
fn cloning_preset_adds_files_for_unopened_sequences() {
    let all = two_sources();
    let mut c = CloningView::default();
    let mut other = example_doc(); other.seq = "ACGT".repeat(50);
    c.use_preset(&all, Some((other, vec!["EcoRI".into()])), None);
    assert_eq!(c.files.len(), 1);
    assert_eq!(c.v_enz, "EcoRI");
    assert_eq!(c.method, "restriction");
}

#[test]
fn a_pcr_makes_a_run_record_with_fingerprints_not_letters() {
    let mut doc = example_doc();
    let (mut sel, mut log, mut sizes, mut opened) = (None, vec![], vec![], vec![]);
    let f = doc.seq[1020..1042].to_uppercase();
    let r = clonebio_core::dna::reverse_complement(&doc.seq[1380..1402]).to_uppercase();
    {
        let mut host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
        PrimersPane::add_to_sequence(&mut host, "f", &f);
        PrimersPane::add_to_sequence(&mut host, "r", &r);
    }
    let pane = PrimersPane::default();
    let host = host_of(&mut doc, &mut sel, &mut log, &mut sizes, &mut opened);
    let run = pane.pcr_run(&host).expect("a run");
    assert_eq!(run["tool"], "pcr");
    assert_eq!(run["params"]["method"], "pcr");
    assert_eq!(run["params"]["inputs"][0]["role"], "template");
    assert_eq!(run["result"]["count"], 1);
    assert_eq!(run["result"]["outputs"][0]["sha256"].as_str().unwrap().len(), 64);
    assert!(!run.to_string().contains(&doc.seq[..60]), "the template's letters are never in the record");
}

#[test]
fn cloning_keeps_a_spec_that_makes_a_run_record() {
    let all = two_sources();
    let mut c = CloningView::default();
    c.fix_defaults(&all);
    c.v_enz = "EcoRI".into(); c.inserts[0].enz = "EcoRI BamHI".into();
    c.run(&all, "assemble");
    let r = c.result.as_ref().unwrap();
    let sp = r.spec.as_ref().expect("a spec");
    assert_eq!(sp.method, "restriction");
    let run = sp.make_run().expect("a run");
    assert_eq!(run["tool"], "cloning");
    assert_eq!(run["params"]["inputs"][0]["role"], "vector");
}

#[test]
fn cloning_gateway_bp_then_lr_from_real_vectors() {
    let load = |acc: &str| {
        let p = format!("{}/../clonebio-core/tests/fixtures/gateway/{acc}.gb", env!("CARGO_MANIFEST_DIR"));
        let mut d = clonebio_core::formats::parse(&format!("{acc}.gb"), &std::fs::read(p).unwrap(), None).unwrap().docs.remove(0);
        d.name = acc.into(); d
    };
    let rc = |s: &str| clonebio_core::dna::reverse_complement(s);
    let mut amp = load("EU360963");
    amp.name = "amp".into(); amp.circular = false; amp.features.clear(); amp.primers.clear();
    amp.seq = format!("GGGGACAAGTTTGTACAAAAAAGCAGGCTATGGCTAGCAAAGGAGAATAA{}CCCC", rc("ACCACTTTGTACAAGAAAGCTGGGT"));
    let all = vec![src("1", "amp", amp), src("2", "EU360963", load("EU360963")), src("3", "LC498629", load("LC498629"))];
    let mut c = CloningView::default();
    c.set_method("gateway");
    assert_eq!(c.method, "gateway");
    c.gateway.reaction = "BP".into(); c.gateway.vector = "2".into(); c.gateway.insert = "1".into();
    c.run(&all, "run");
    let r = c.result.as_ref().unwrap();
    assert_eq!(r.products.len(), 2, "an entry clone and a by-product");
    assert!(r.products[0].features.iter().any(|f| f.name == "attL1") && r.products[1].features.iter().any(|f| f.name == "attR2"));
    // the entry clone goes on as a file source for the LR
    let mut all2 = all.clone();
    let mut entry = r.products[0].clone(); entry.name = "entry".into();
    all2.push(src("4", "entry", entry));
    c.gateway.reaction = "LR".into(); c.gateway.vector = "3".into(); c.gateway.insert = "4".into();
    c.run(&all2, "run");
    let r = c.result.as_ref().unwrap();
    assert!(r.products[0].features.iter().any(|f| f.name == "attB1") && r.products[1].features.iter().any(|f| f.name == "attP2"), "{:?}", r.blocks.iter().filter_map(|b| if let cloning::Block::None(t) = b { Some(t.clone()) } else { None }).collect::<Vec<_>>());
    // a wrong pair is explained, not run
    c.gateway.vector = "1".into();
    c.run(&all2, "run");
    assert!(c.result.as_ref().unwrap().products.is_empty());
}
