//! Sample state for the screenshot harness (`--view workspace`) and for trying the shell by hand.
use crate::{state::{hsl, AppCtx, Bench}, view::ViewKind};
use clonebio_core::formats::{make_doc, DocParts};

/// A state like `docs/screenshots/workspace.png`: one bench with `example-plasmid` open, a second bench.
pub fn workspace() -> AppCtx {
    let mut a = AppCtx::default();
    a.benches[0].name = "Example: cut and run a gel".into();
    a.benches[0].color = hsl(172.0, 55.0, 52.0);
    // the reference screenshot shows the blue bench (second dot) selected, with the example open on it
    a.benches.push(Bench { id: 2, name: "Example: cut and run a gel".into(), color: hsl(225.0, 62.0, 62.0) });
    a.benches[0].name = "Bench 1".into();
    a.active_bench = 2;
    let seq: String = "ATGGCGGTAACTCTCAACAATCAGAGACTCGTGAAAGAGA".repeat(67);
    let doc = make_doc(DocParts { name: Some("example-plasmid".into()), seq: Some(seq[..2657].to_string()), circular: true, ..Default::default() });
    a.open_doc(doc);
    a.status = "GC 51.6% · * Top 50 sites shown; go to the Sequence view for all".into();
    a
}

/// Nothing open: the welcome page.
pub fn welcome() -> AppCtx { AppCtx::default() }

/// Several tabs of different kinds, one pinned, one dirty.
pub fn busy() -> AppCtx {
    let mut a = workspace();
    a.open_tool(ViewKind::Gel);
    a.open_tool(ViewKind::Cells);
    a.open_tool(ViewKind::Align);
    if let Some(t) = a.tabs.get_mut(3) { t.pinned = true; }
    if let Some(t) = a.tabs.get_mut(1) { t.dirty = true; }
    a
}

/// The gel tool open next to the example plasmid, digested with EcoRI and HindIII (the scene of `docs/screenshots/gel.png`).
pub fn gel() -> AppCtx { gel_tweak(None) }
/// The gel scene with a tweak (`gel-typed`, `gel-custom`, `gel-empty`).
pub fn gel_tweak(t: Option<&'static str>) -> AppCtx {
    let mut a = workspace();
    // the real example plasmid (it has EcoRI and HindIII sites), in place of the stand-in the workspace scene opens
    let mut docs = clonebio_core::formats::parse_genbank(clonebio_core::examples::PLASMID_GB);
    let mut doc = docs.remove(0);
    doc.name = "example-plasmid".into();
    a.tabs.clear();
    a.open_doc(doc);
    let mut v = crate::views::gel::GelView::new();
    v.initial_enzymes = Some("EcoRI HindIII".into());
    v.scene_tweak = t;
    a.open_with_view(ViewKind::Gel, Box::new(v));
    a
}

/// The example plasmid on the workbench with the dock open on a tab: `docs/screenshots/digest.png` (EcoRI + HindIII on the Digest tab).
pub fn workbench() -> AppCtx {
    let mut a = AppCtx::default();
    a.benches[0].name = "Example: cut and run a gel".into();
    a.register_view(ViewKind::Sequence, |doc| {
        let mut v = crate::views::workbench::WorkbenchView::new(doc);
        v.show_tab(crate::views::workbench::Tab::Digest);
        v.model.digest.enzymes = vec!["EcoRI".into(), "HindIII".into()];
        Box::new(v)
    });
    let doc = clonebio_core::formats::parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0);
    a.open_doc(doc);
    a
}

/// The workbench open on another dock tab (`--view cuts|features|history|closed`).
pub fn workbench_tab(name: &str) -> AppCtx {
    use crate::views::workbench::{Tab, WorkbenchView};
    let mut a = AppCtx::default();
    a.benches[0].name = "Example: cut and run a gel".into();
    match name {
        "cuts" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Cuts); Box::new(v) }),
        "features" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Features); v.detect_features(); let r = v.model.select_feature(1); let _ = r; Box::new(v) }),
        "history" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.toggle_topology(); v.toggle_topology(); v.show_tab(Tab::History); Box::new(v) }),
        "history-snapgene" => { a.register_view(ViewKind::Sequence, |_| { let mut v = WorkbenchView::new(clonebio_core::snapgene::read(&clonebio_core::snapgene::hand_made_history_file()).ok()); v.show_tab(Tab::History); v.demo_pick_sg(1); Box::new(v) }) }
        "crispr" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Crispr); v.dock_h = Some(560.0); v.crispr.demo_pick = Some(2); Box::new(v) }),
        "crispr-cas13" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Crispr); v.dock_want = Some(0.9); v.crispr.mode = crate::views::crispr::Mode::Cas13; v.crispr.demo_go = true; Box::new(v) }),
        "crispr-prime" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Crispr); v.dock_want = Some(0.9); v.crispr.mode = crate::views::crispr::Mode::Prime; v.crispr.demo_go = true; Box::new(v) }),
        "crispr-ice" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Crispr); v.dock_want = Some(0.9); v.crispr.mode = crate::views::crispr::Mode::Ice; v.crispr.demo_go = true; Box::new(v) }),
        "crispr-amplicon" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.show_tab(Tab::Crispr); v.dock_want = Some(0.9); v.crispr.mode = crate::views::crispr::Mode::Amplicon; v.crispr.demo_go = true; Box::new(v) }),
        "display" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.display_open = true; Box::new(v) }),
        "find" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.find(); v.model.find.query = "GAATTC".into(); v.model.run_find(true); Box::new(v) }),
        "seqonly" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.set_layout(2); Box::new(v) }),
        "linear" => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.toggle_topology(); Box::new(v) }),
        _ => a.register_view(ViewKind::Sequence, |d| { let mut v = WorkbenchView::new(d); v.model.select_feature(2); Box::new(v) }),
    }
    a.open_doc(clonebio_core::formats::parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0));
    a
}

/// The Gel Image Editor open on a synthetic gel photograph with lanes and bands found (`--view gelimage`).
pub fn gelimage() -> AppCtx { gelimage_tab(0) }

/// The same, with the left panel on tab `tab` (0 Image, 1 Lanes and bands, 2 Markup).
pub fn gelimage_tab(tab: usize) -> AppCtx {
    let mut a = AppCtx::default();
    let mut v = crate::views::gelimage::demo_plain();
    v.tab = tab;
    a.open_view(ViewKind::GelImage, Box::new(v));
    a
}

/// More Gel Image Editor states: `gelimage-empty` (no picture), `gelimage-profile` (lane profile open), `gelimage-zoom` (1:1).
pub fn gelimage_state(name: &str) -> AppCtx {
    let mut a = AppCtx::default();
    let mut v = if name == "gelimage-empty" { crate::views::gelimage::GelImageView::new() } else if name == "gelimage-image" { let mut v = crate::views::gelimage::GelImageView::new(); v.m.set_image(crate::views::gelimage::synth::demo_gel(), "gel-photo", Some(b"synthetic gel")); v } else { crate::views::gelimage::demo_plain() };
    if name == "gelimage-lanes-tab" { v.tab = 1; }
    if name == "gelimage-profile" { v.tab = 1; v.profile_open = true; }
    if name == "gelimage-zoom" { v.tab = 1; v.zoom = 1.0; v.fitted = false; v.pan = (-214.0, -24.0); v.vp = eframe::egui::Rect::from_min_size(eframe::egui::pos2(608.0, 146.0), eframe::egui::vec2(672.0, 672.0)); } // 1:1 and centred; a non-empty `vp` keeps the first frame from fitting
    a.open_view(ViewKind::GelImage, Box::new(v));
    a
}

/// Pick a state by the name used on the command line.
pub fn by_name(name: &str) -> Option<AppCtx> {
    if let Some(c) = crate::views::tools::demo::scene(name) { return Some(c); }
    if let Some(c) = crate::views::design::demo::scene(name) { return Some(c); }
    if let Some(c) = crate::sidebar_sel::demo::by_name(name) { return Some(c); }
    Some(match name { "workspace" => workspace(), "welcome" => welcome(), "busy" => busy(), "gel" => gel(), "gel-typed" => gel_tweak(Some("typed")), "gel-custom" => gel_tweak(Some("custom")), "gel-empty" => gel_tweak(Some("empty")), "digest" => workbench(), "cuts" | "crispr" | "crispr-cas13" | "crispr-prime" | "crispr-ice" | "crispr-amplicon" | "features" | "history" | "history-snapgene" | "closed" | "display" | "find" | "seqonly" | "linear" => workbench_tab(name), "cells" => crate::views::cells::demo_state(true), "cells-empty" => crate::views::cells::demo_state(false), "cells-chamber" => crate::views::cells::demo_chamber(), "gelimage" => gelimage(), "gelimage-lanes" => gelimage_tab(1), "gelimage-markup" => gelimage_tab(2), "gelimage-empty" | "gelimage-image" | "gelimage-profile" | "gelimage-zoom" => gelimage_state(name), n if n.starts_with("structure") => return crate::views::structure::demo(n),
 n if n.starts_with("assay-") => return crate::views::tools::assay::demo(n), n if n.starts_with("seq-") => return crate::views::seqview::demo::scene(n), other => return crate::views::align::demo::by_name(other) })
}
