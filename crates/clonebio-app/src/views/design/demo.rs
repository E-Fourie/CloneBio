//! Screenshot scenes of the design group (`--view design-domesticate|design-codonopt|design-synth|design-golden|design-lint|design-selftest`).
use crate::{state::AppCtx, view::ViewKind};
use crate::views::tools::{cloning::{CloningView, GgPartS}};
use clonebio_core::formats::{self, Doc};

#[derive(serde::Deserialize)]
struct Oracle { domesticate: Dom }
#[derive(serde::Deserialize)]
struct Dom { pad: String, cds: String }

/// A made-up construct: a 150-codon gene with two BsaI sites planted in it (the self-test's planted-defect sequence), with its CDS annotated.
pub fn planted_doc() -> Doc {
    let o: Oracle = serde_json::from_str(include_str!("../../../../clonebio-core/data/selftest-oracle.json")).unwrap();
    let seq = format!("{}{}{}", o.domesticate.pad, o.domesticate.cds, o.domesticate.pad);
    let mut d = formats::make_doc(formats::DocParts { name: Some("planted-gene".into()), seq: Some(seq), circular: false, ..Default::default() });
    let (a, b) = (o.domesticate.pad.len() as i64, (o.domesticate.pad.len() + o.domesticate.cds.len()) as i64);
    d.features.push(formats::Feature::new("CDS", "gene", 1, vec![clonebio_core::location::Part::new(a, b, 1)], formats::Quals::new()));
    d
}

fn wizard(method: &str, f: impl FnOnce(&mut CloningView)) -> AppCtx {
    let mut ctx = AppCtx::default();
    super::super::register_all(&mut ctx);
    ctx.open_doc(planted_doc());
    let mut c = CloningView::default();
    c.method = method.into();
    f(&mut c);
    ctx.open_view(ViewKind::Cloning, Box::new(c));
    ctx
}

pub fn scene(name: &str) -> Option<AppCtx> {
    Some(match name {
        "design-domesticate" => wizard("domesticate", |c| { c.design.enzymes = "BsaI".into(); c.demo_run = Some("run".into()); c.demo_scroll = Some(700.0); }),
        "design-codonopt" => wizard("codonopt", |c| { c.design.typed = "MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQAPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVVHSLAKWKRQTLGQHDFSAGEGLYTHMKALRPDEDRLSPLHSVYVDQWDWERVMGDGERQFSTLKSTVEAIWAGIKATEAAVSEEFGLAPFLPDQIHFVHSQELLSRYPDLDAKGRERAIAKDLGAVFLVGIGGKLSDGHRHDVRAPDYDDWSTPSELGHAGLNGDILVWNPVLEDAFELSSMGIRVDADTLKHQLALTGDEDRLELEWHQALLRGEMPQTIGGGIGQSRLTMLLLQLPHIGQVQAGVWPAAVRESVAGLL".into(); c.design.homo = "6".into(); c.demo_run = Some("run".into()); c.demo_scroll = Some(800.0); }),
        "design-synth" => wizard("synth", |c| { c.design.syn_enzymes = "BsaI".into(); c.demo_run = Some("run".into()); c.demo_scroll = Some(700.0); }),
        "design-golden" => wizard("golden", |c| {
            c.gg_parts = vec![GgPartS::default(); 5];
            c.design.preset = "moclo-l0-cytosolic".into();
            let set = ["GGAG", "TACT", "AATG", "GCTT", "CGCT"];
            for k in 0..4 { c.gg_parts[k + 1].left = set[k].into(); c.gg_parts[k + 1].right = set[k + 1].into(); }
            c.demo_scroll = Some(1300.0);
        }),
        "design-lint" => {
            let mut ctx = AppCtx::default();
            ctx.benches[0].name = "Example: planted sites".into();
            ctx.register_view(ViewKind::Sequence, |d| { let mut v = crate::views::workbench::WorkbenchView::new(d); v.model.selection = Some((20, 62)); Box::new(v) });
            ctx.open_doc(planted_doc());
            ctx
        }
        "design-selftest" => {
            let mut ctx = crate::demo::workspace();
            ctx.glue.modal = Some(crate::glue::Modal::SelfTest(Default::default()));
            ctx
        }
        _ => return None,
    })
}
