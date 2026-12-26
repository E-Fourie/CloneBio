//! The genome-editing design panes (Cas13, Prime editing, Sanger ICE, Amplicon NGS) draw without panicking, empty and with results.
use clonebio_app::views::{crispr::{CrisprPane, Mode}, tools::{demo::example_doc, LocalHost, Pane}};
use eframe::egui::{self, RawInput};

fn frames(pane: &mut CrisprPane, host: &mut LocalHost, n: usize) {
    let ctx = egui::Context::default();
    clonebio_app::theme::install_fonts(&ctx);
    let mut raw = RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 700.0)));
    for _ in 0..n { let _ = ctx.run(raw.clone(), |c| { egui::CentralPanel::default().show(c, |ui| pane.ui(ui, host)); }); }
}

#[test]
fn every_mode_draws_and_designs_run() {
    let mut doc = example_doc();
    let (mut sel, mut log, mut sizes, mut opened) = (Some((1200usize, 1201usize)), vec![], vec![], vec![]);
    for mode in Mode::ALL {
        let mut pane = CrisprPane::default();
        pane.mode = mode;
        let mut host = LocalHost { ctx: None, doc: &mut doc, sel: &mut sel, others: &[], log: &mut log, sizes: &mut sizes, opened: &mut opened };
        frames(&mut pane, &mut host, 2);
        pane.demo_run(&host);
        frames(&mut pane, &mut host, 2);
    }
}
