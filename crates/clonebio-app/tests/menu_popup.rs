//! Right-click menus: `.ctx-menu`'s 220px is a minimum, not the width. A menu holding "Mutagenesis primers for selection…" and a
//! "⌘ T" hint beside it used to write one over the other and out of the box; it has to make room for them instead.
use clonebio_app::{theme, widgets};
use eframe::egui::{self, pos2, vec2, Event, Modifiers, Rect, RawInput, Sense};
use eframe::egui::containers::Popup;

/// Put one right-click menu on screen, open it, and give back its rect.
fn menu_rect(screen: egui::Vec2, items: &[(&str, &str)]) -> Rect {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    let mut rect = Rect::NOTHING;
    for pass in 0..6 {
        let mut raw = RawInput::default();
        raw.time = Some(pass as f64 * 0.016);
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), screen));
        let at = pos2(40.0, 40.0);
        raw.events.push(Event::PointerMoved(at));
        if pass == 1 { raw.events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE }); }
        if pass == 2 { raw.events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE }); }
        let _ = ctx.run(raw, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                let (_, r) = ui.allocate_exact_size(vec2(200.0, 120.0), Sense::click());
                widgets::ctx_menu(&r, |ui| { for (label, hint) in items { let _ = widgets::ctx_item(ui, label, hint, true); } });
            });
        });
        let ids = ctx.memory(|m| m.layer_ids().collect::<Vec<_>>());
        for l in ids {
            if !Popup::is_id_open(&ctx, l.id) { continue }
            if let Some(r) = ctx.memory(|m| m.area_rect(l.id)) { if r.width() > 40.0 { rect = r } }
        }
    }
    assert!(rect.is_finite(), "the menu never opened");
    rect
}

#[test]
fn a_short_menu_keeps_the_220px_minimum() {
    let r = menu_rect(vec2(1280.0, 850.0), &[("Close", ""), ("Rename…", ""), ("Save", "⌘ ⌥ S")]);
    assert!((r.width() - 220.0).abs() < 3.0, "short items do not shrink it below `.ctx-menu`'s min-width: {}", r.width());
}

#[test]
fn a_long_item_and_its_shortcut_both_get_room() {
    let short = menu_rect(vec2(1280.0, 850.0), &[("Copy", "⌘ C")]);
    let long = menu_rect(vec2(1280.0, 850.0), &[("Copy", "⌘ C"), ("Mutagenesis primers for selection…", ""), ("New annotation from selection…", "⌘ T")]);
    assert!(long.width() > short.width() + 20.0, "the menu has to grow past 220 for these: {} vs {}", long.width(), short.width());
    assert!(long.width() < 500.0, "but only as far as the items need: {}", long.width());
}

#[test]
fn a_menu_too_wide_for_the_window_is_held_inside_it() {
    let screen = vec2(380.0, 600.0);
    let r = menu_rect(screen, &[("Mutagenesis primers for selection on the bottom strand…", "⌘ ⌥ ⇧ M")]);
    assert!(r.width() <= screen.x - 24.0 + 2.0, "kept 12px clear of each edge: {r:?}");
    assert!(r.min.x >= -1.0 && r.max.x <= screen.x + 1.0, "and inside the window: {r:?}");
}
