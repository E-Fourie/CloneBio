//! `kit::field_w` in a wrapping row must wrap to the next line rather than run out of the pane (found at a 1000px window, in the codon
//! optimiser's "Keep GC between" row).
use clonebio_app::{theme, views::tools::kit};
use eframe::egui::{self, pos2, vec2, CentralPanel, Context, RawInput, Rect};

#[test]
fn text_boxes_in_a_wrapping_row_stay_inside_the_pane() {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx, false);
    let mut texts = vec![String::new(); 8];
    let mut rights = vec![];
    for _ in 0..2 {
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 400.0)));
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                rights.clear();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                    for t in texts.iter_mut() { kit::field_w(ui, t, "x", 56.0); rights.push(ui.min_rect().right()); }
                });
                assert!(ui.min_rect().right() <= 300.0 + 0.5, "the row is wider than the pane: {}", ui.min_rect().right());
            });
        });
    }
    assert!(rights.iter().all(|r| *r <= 300.5), "{rights:?}");
    let _ = egui::Id::NULL;
}
