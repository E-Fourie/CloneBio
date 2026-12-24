//! Screenshot scenes for the tools views (`--view primers|primers-pcr|primers-design|protein|transfer|blast|cloning|cloning-golden|cloning-library`).
use super::{blast::BlastPane, cloning::CloningView, primers::{PrimersPane, Sub}, protein::ProteinPane, transfer::TransferPane, Pane, PaneView};
use crate::{state::{AppCtx, Tab}, view::{View, ViewKind}};
use clonebio_core::{examples, formats::{self, Doc}};

pub fn example_doc() -> Doc { formats::parse_genbank(examples::PLASMID_GB).into_iter().next().expect("the example plasmid parses") }

fn push(ctx: &mut AppCtx, kind: ViewKind, view: Box<dyn View>) {
    let id = ctx.next_id; ctx.next_id += 1;
    let (title, meta, icon, dirty) = (view.title(), view.meta(), view.icon(), view.dirty());
    ctx.tabs.push(Tab { id, bench: ctx.active_bench, pinned: false, kind, view: Some(view), title, meta, icon, dirty });
    ctx.active = Some(id);
}
fn pane<P: Pane + 'static>(p: P, sel: Option<(usize, usize)>, primers: bool) -> AppCtx {
    let mut ctx = AppCtx::default();
    super::super::register_all(&mut ctx);
    let mut d = example_doc();
    if primers {
        let seq = d.seq.clone();
        let fw = seq[1020..1042].to_uppercase();
        let rv = clonebio_core::dna::reverse_complement(&seq[1380..1402]).to_uppercase();
        for (name, s, from, to, strand) in [("synF", format!("GGTCTC{fw}"), 1020i64, 1042i64, 1i64), ("synR", rv, 1380, 1402, -1)] {
            if let Ok(f) = serde_json::from_value(clonebio_core::primerlist::primer_feature(name, &s, &clonebio_core::primerlist::Site { from, to, strand })) { d.features.push(f); }
        }
    }
    let mut v = PaneView::new(p, d);
    v.sel = sel;
    push(&mut ctx, ViewKind::Sequence, Box::new(v));
    ctx
}

/// A bench document as JSON (numbers come out as floats like `1.0`): whole numbers back to integers, then a `Doc`.
fn bench_doc(v: &serde_json::Value) -> Doc {
    fn fix(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Number(n) if n.is_f64() => { let f = n.as_f64().unwrap(); if f.fract() == 0.0 && f.abs() < 9e15 { *v = serde_json::Value::from(f as i64); } }
            serde_json::Value::Array(a) => a.iter_mut().for_each(fix),
            serde_json::Value::Object(o) => o.values_mut().for_each(fix),
            _ => {}
        }
    }
    let mut v = v.clone(); fix(&mut v);
    serde_json::from_value(v).expect("bench document")
}
static WB_SCENE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn scene(name: &str) -> Option<AppCtx> {
    Some(match name {
        "primers" => {
            let mut p = PrimersPane::default();
            let _ = &mut p;
            pane(p, None, true)
        }
        "primers-pcr" => { let mut p = PrimersPane::default(); p.sub = Sub::Pcr; pane(p, None, true) }
        "primers-design" => { let mut p = PrimersPane::default(); p.sub = Sub::Design; pane(p, Some((1100, 1157)), true) }
        "protein" => pane(ProteinPane::default(), Some((149, 1000)), false),
        "transfer" => pane(TransferPane::default(), None, false),
        "blast" => pane(BlastPane::default(), Some((0, 120)), false),
        n if n.starts_with("wb-") => {
            use crate::views::workbench::{Tab, WorkbenchView};
            *WB_SCENE.lock().unwrap() = n.to_string();
            let mut ctx = AppCtx::default();
            let two = n.starts_with("wb-transfer");
            ctx.benches[0].name = if two { "Example: carry annotations across" } else { "Example: cut and run a gel" }.into();
            ctx.register_view(ViewKind::Sequence, |d| {
                let n = WB_SCENE.lock().unwrap().clone();
                let mut v = WorkbenchView::new(d);
                let n = n.as_str();
                let tab = match n {
                    s if s.starts_with("wb-primers") => Tab::Primers, "wb-blast" | "wb-blast-results" | "wb-blast-results-open" => Tab::Blast,
                    "wb-features" | "wb-transfer-open" | "wb-transfer-compared" => Tab::Features, _ => Tab::Protein,
                };
                v.primers.sub = match n { "wb-primers-pcr" | "wb-primers-pcr-primers" => Sub::Pcr, "wb-primers-design" | "wb-primers-design-sel" | "wb-primers-design-result" => Sub::Design, "wb-primers-mut" | "wb-primers-mut-sel" => Sub::Mut, _ => Sub::List };
                v.show_tab(tab);
                if n != "wb-primers-short" { v.dock_h = Some(600.0); }
                match n {
                    "wb-primers-design-sel" | "wb-primers-mut-sel" => { v.demo_design(false, false); v.primers.sub = if n == "wb-primers-mut-sel" { Sub::Mut } else { Sub::Design }; }
                    "wb-primers-design-result" => v.demo_design(true, false),
                    "wb-primers-list" | "wb-primers-pcr-primers" => { v.demo_design(true, true); v.primers.sub = if n == "wb-primers-list" { Sub::List } else { Sub::Pcr }; }
                    "wb-protein-sel" => v.demo_select_type("CDS"),
                    "wb-blast-results" | "wb-blast-results-open" => {
                        let f: serde_json::Value = serde_json::from_str(include_str!("../../../../../scripts/fixtures/blast-fake-hits.json")).unwrap();
                        let hits = f["hits"].as_array().cloned().unwrap_or_default();
                        let o = clonebio_net::blast::Outcome { rid: "FAKE0001".into(), query: clonebio_net::blast::Clean { program: "blastn".into(), database: "core_nt".into(), seq: v.model.doc.seq.clone(), megablast: true, hits: 3.0 },
                            none: false, results: Some(clonebio_net::blast::Results { query_length: f["queryLength"].clone(), hits, program: f["program"].clone(), database: f["database"].clone() }) };
                        let q = v.model.doc.seq.len();
                        v.blast.set_outcome(o, q);
                        if n == "wb-blast-results-open" { v.blast.open_hits.insert(0); }
                    }
                    "wb-transfer-open" => v.tr_open_demo(),
                    "wb-transfer-compared" => v.demo_compare = true,
                    _ => {}
                }
                Box::new(v)
            });
            if two {
                let b = clonebio_core::onboarding::benches();
                let items = &b.iter().find(|x| x.id == "transfer").unwrap().items;
                for it in items { ctx.open_doc(bench_doc(&it.doc)); }
            } else { ctx.open_doc(example_doc()); }
            ctx
        }
        n if n.starts_with("cloning") => {
            // cloning[-method][-form|-result-a|-result-b|-result-c]: the two documents of the "carry annotations" example, as in the real captures
            let mut ctx = AppCtx::default();
            super::super::register_all(&mut ctx);
            ctx.benches[0].name = "Example: carry annotations across".into();
            let b = clonebio_core::onboarding::benches();
            for it in &b.iter().find(|x| x.id == "transfer").unwrap().items { ctx.open_doc(bench_doc(&it.doc)); }
            let mut c = CloningView::default();
            let parts: Vec<&str> = n.split('-').collect();
            if parts.get(1) == Some(&"gateway") {
                // a donor vector (attP1, stuffer, attP2) and an attB amplicon, so BP has something to react
                use clonebio_core::{formats::{make_doc, DocParts}, gateway};
                let site = |name: &str| gateway::references().into_iter().find(|r| r.name == name).map(|r| r.seq).unwrap_or_default();
                let rc = |s: &str| s.chars().rev().map(|c| match c { 'A' => 'T', 'T' => 'A', 'C' => 'G', 'G' => 'C', o => o }).collect::<String>();
                let stuffer = "ATGCAGTTTAAGGTTTACACCTATAAAAGAGAGAGCCGTTATCGTCTGTTTGTGGATGTACAGAGTGATATTATTGACACGCCCGGGCGACGGATGGTGATCCCCCTGGCCAGTGCACGTCTGCTGTCAGATAAAGTCTCCCGTGAACTTTACCCGGTGGTGCATATCGGGGATGAAAGCTGGCGCATGATGACCACCGATATGGCCAGTGTG";
                let bb1 = "GATCGATCGGCTAGCTAGCTAGGATCCGATCGATTAGCCGATCGATCGGGATC".repeat(3);
                let bb2 = "TTGACCGATGCATCGATCGGATCGATGCTAGCTAGCCGGATAGCGCGATATCG".repeat(3);
                let donor = make_doc(DocParts { name: Some("pDONR-demo".into()), seq: Some(format!("{bb1}{}{stuffer}{}{bb2}", site("attP1"), rc(&site("attP2")))), circular: true, ..Default::default() });
                let amp = make_doc(DocParts { name: Some("attB-GFP-demo".into()), seq: Some(format!("GGGG{}ATGGCTAGCGGATCCTAA{}CCCC", site("attB1"), rc(&site("attB2")))), ..Default::default() });
                ctx.open_doc(donor); ctx.open_doc(amp);
            }
            if let Some(m) = parts.get(1) { if !matches!(*m, "form" | "result") { c.method = m.to_string(); } }
            if n.contains("-enz-") { c.v_enz = "EcoRI".into(); c.inserts[0].enz = "EcoRI".into(); c.demo_run = Some("1".into()); c.demo_scroll = Some(match n.chars().last() { Some('a') => 700.0, Some('b') => 1100.0, Some('c') => 1500.0, _ => 1900.0 }); }
            let tail = &n[n.find("-form").or_else(|| n.find("-result")).unwrap_or(n.len())..];
            match tail {
                "-form" => c.demo_scroll = Some(400.0),
                "-result-a" | "-result-b" | "-result-c" => {
                    c.demo_run = Some(if c.method == "overlap" { "assemble".into() } else { "1".into() });
                    c.demo_scroll = Some(match tail { "-result-a" => 400.0, "-result-b" => 900.0, _ => 1400.0 });
                }
                _ => {}
            }
            push(&mut ctx, ViewKind::Cloning, Box::new(c));
            ctx
        }
        _ => return None,
    })
}
