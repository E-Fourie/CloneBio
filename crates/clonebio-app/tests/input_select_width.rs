//! A text input and a select asked for the same width share one border box (the app's CSS: `input, select { box-sizing: border-box }`).
//! The input used to be 1px short on its right edge (its frame's stroke was set after `begin`, so the frame was painted 1px up and left of
//! the cursor); pinned here at scale 1 and 2, light and dark, for a single-line input, a mono one with other padding, and a select.
use clonebio_app::{theme, widgets::{dropdown_w, TextInput}};
use eframe::egui::{self, Rect, RawInput};

fn rects(scale: f32, dark: bool, w: f32) -> (Rect, Rect, Rect) {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let mut out = None;
    for _ in 0..3 {
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(600.0, 300.0)));
        raw.viewports.get_mut(&raw.viewport_id).unwrap().native_pixels_per_point = Some(scale);
        let _ = ctx.run(raw, |c| {
            theme::apply(c, dark);
            egui::CentralPanel::default().show(c, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 10.0);
                let mut s = String::from("abc"); let mut m = String::from("ACGT"); let mut sel = 0usize;
                // each control in a scope of its own: the scope's rect is what the control took from the layout, and `from` is where it was
                // asked to start (a control that paints outside its cursor, as the input did, shows up as a left edge before `from`)
                let one = |ui: &mut egui::Ui, f: &mut dyn FnMut(&mut egui::Ui)| { let from = ui.cursor().min; let r = ui.scope(|ui| f(ui)).response.rect; (from, r) };
                let (fa, a) = one(ui, &mut |ui| { TextInput::new(&mut s).width(w).show(ui); });
                let (fb, b) = one(ui, &mut |ui| { TextInput::new(&mut m).width(w).mono().pad(10, 7).show(ui); });
                let (fd, d) = one(ui, &mut |ui| { dropdown_w(ui, "sel", &mut sel, &["One", "Two"], Some(w)); });
                assert_eq!((a.min.x, b.min.x, d.min.x), (fa.x, fb.x, fd.x), "a control starts where the cursor was");
                out = Some((a, b, d));
            });
        });
    }
    out.unwrap()
}

#[test]
fn input_and_select_of_equal_width_have_equal_outer_widths_and_left_edges() {
    for scale in [1.0, 2.0] { for dark in [false, true] { for w in [120.0, 220.0, 333.0] {
        let (a, b, d) = rects(scale, dark, w);
        assert_eq!(a.width(), w, "text input width, scale {scale} dark {dark} w {w}");
        assert_eq!(b.width(), w, "mono input width, scale {scale} dark {dark} w {w}");
        assert_eq!(d.width(), w, "select width, scale {scale} dark {dark} w {w}");
        assert_eq!((a.min.x, a.max.x), (d.min.x, d.max.x), "same left and right edge, scale {scale} dark {dark} w {w}");
        assert_eq!((b.min.x, b.max.x), (d.min.x, d.max.x));
    } } }
}
