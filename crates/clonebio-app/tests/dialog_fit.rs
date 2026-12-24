//! A fit-to-content dialog window is as tall as what is in it (bug: "Rename bench" came up ~400px tall whatever it held).
//!
//! The dialog windows themselves are real OS viewports, which a headless `Context` cannot make, so these drive the one thing that was
//! wrong: the measurement `widgets::run_native` takes of a dialog's body inside a `CentralPanel`, frame by frame.
use clonebio_app::widgets::{self, Btn, TextInput};
use eframe::egui::{self, vec2, RawInput, Sense};

/// A `CentralPanel` of `win` logical pixels, as a dialog window's would be; returns what `measure_body` made of `body` and what the
/// panel's own Ui claimed, which is what the broken code used.
fn measure(win: egui::Vec2, cap: f32, body: impl FnOnce(&mut egui::Ui)) -> (f32, f32) {
    let ctx = egui::Context::default();
    clonebio_app::theme::install_fonts(&ctx);
    let (mut fit, mut panel) = (0.0, 0.0);
    let mut body = Some(body);
    let mut raw = RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), win));
    // two passes: fonts and galley caches settle after the first
    for _ in 0..2 {
        let mut b = body.take();
        let _ = ctx.run(raw.clone(), |c| {
            egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(22)).show(c, |ui| {
                if let Some(f) = b.take() { fit = widgets::measure_body(ui, cap, |ui, _| f(ui)).1; }
                panel = ui.min_rect().height();
            });
        });
        if b.is_none() { body = None }
    }
    (fit, panel)
}

fn rename_body(ui: &mut egui::Ui) {
    let mut text = String::from("Bench 2");
    TextInput::new(&mut text).width(ui.available_width()).show(ui);
    widgets::dialog_buttons(ui, |ui| { let _ = Btn::new("Rename").primary().show(ui); let _ = Btn::new("Cancel").show(ui); });
}

#[test]
fn a_one_field_dialog_is_measured_at_its_own_height_not_the_window_s() {
    let (fit, panel) = measure(vec2(404.0, 400.0), 700.0, rename_body);
    assert!((60.0..130.0).contains(&fit), "a field and a button row is about 90px, not {fit}");
    assert!(panel > 300.0, "the panel's own min_rect fills the window ({panel}): that is why it must not be used to measure");
}

#[test]
fn the_same_body_measures_the_same_in_a_tall_window_and_a_short_one() {
    let (tall, _) = measure(vec2(404.0, 900.0), 700.0, rename_body);
    let (short, _) = measure(vec2(404.0, 160.0), 700.0, rename_body);
    assert!((tall - short).abs() < 1.0, "the window it is measured in must not change the answer ({tall} vs {short})");
}

#[test]
fn a_body_taller_than_the_cap_stops_at_the_cap_so_the_window_does_too() {
    let big = |ui: &mut egui::Ui| { for _ in 0..60 { ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover()); } };
    let (fit, _) = measure(vec2(404.0, 400.0), 300.0, big);
    assert!((fit - 300.0).abs() < 1.0, "1800px of rows must be held to the 300px cap, got {fit}");
}

#[test]
fn a_body_that_grows_is_measured_again_in_a_window_that_is_still_small() {
    // the window has already shrunk to one row; a second row appearing must still be measured in full, or the dialog could never grow
    let two = |ui: &mut egui::Ui| { for _ in 0..2 { ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover()); } };
    let (fit, _) = measure(vec2(404.0, 40.0 + 44.0), 700.0, two);
    assert!(fit > 75.0, "both rows must be counted even though only one fits in the window, got {fit}");
}
