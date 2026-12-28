//! The menu table, the Mac menu bar's rules, the right-click menus' actions and the headless frame with a dialog open.
use clonebio_app::{demo, glue::{ctxmenus::{self, Act}, menu::{self, Entry}, Cmd, Modal}, view::ViewKind, AppCtx};
use eframe::egui;

fn items(es: &[Entry], out: &mut Vec<(&'static str, Cmd)>) { for e in es { match e { Entry::Item(l, c, ..) => out.push((l, c.clone())), Entry::Sub(_, s) => items(s, out), _ => {} } } }
fn all() -> Vec<(&'static str, Vec<(&'static str, Cmd)>)> { menu::menus().into_iter().map(|(n, es)| { let mut v = vec![]; items(&es, &mut v); (n, v) }).collect() }

#[test]
fn the_menu_has_every_electron_menu() {
    let names: Vec<&str> = all().iter().map(|m| m.0).collect();
    for want in ["File", "Edit", "Sequence", "Tools", "View", "Window", "Help"] { assert!(names.contains(&want), "{names:?}"); }
    let edit = &all().into_iter().find(|m| m.0 == "Edit").unwrap().1;
    for want in ["Undo", "Redo", "Cut", "Copy", "Paste", "Select All"] { assert!(edit.iter().any(|i| i.0 == want), "Edit lacks {want}"); }
    if cfg!(target_os = "macos") {
        let app = &all()[0];
        assert_eq!(app.0, "CloneBio");
        for want in ["About CloneBio", "Settings…", "Quit CloneBio"] { assert!(app.1.iter().any(|i| i.0 == want)); }
    }
}

#[test]
fn items_are_enabled_from_the_state() {
    let mut app = demo::welcome();
    let f = menu::facts(&mut app);
    assert!(!menu::enabled(&Cmd::Save, &f, false), "nothing to save on the welcome page");
    assert!(menu::enabled(&Cmd::CloseTab, &f, false), "Close is always on: with nothing open it hides or closes the window"); assert!(!menu::enabled(&Cmd::NextTab, &f, false));
    assert!(menu::enabled(&Cmd::New, &f, false) && menu::enabled(&Cmd::Open, &f, false) && menu::enabled(&Cmd::Settings, &f, false));
    let mut app = demo::workspace();
    let f = menu::facts(&mut app);
    assert!(menu::enabled(&Cmd::Save, &f, false) && menu::enabled(&Cmd::CloseTab, &f, false));
    assert!(!menu::enabled(&Cmd::Undo, &f, false), "nothing to undo yet");
    assert!(menu::enabled(&Cmd::Undo, &f, true), "a text box has its own undo");
}

#[test]
fn editing_commands_reach_the_view_with_the_keyboard_as_events() {
    let ctx = egui::Context::default();
    ctx.begin_pass(egui::RawInput::default());
    assert!(menu::inject(&ctx, &Cmd::Copy, String::new));
    assert!(menu::inject(&ctx, &Cmd::Paste, || "ACGT".into()));
    let ev = ctx.input(|i| i.events.clone());
    assert!(ev.iter().any(|e| matches!(e, egui::Event::Copy)));
    assert!(ev.iter().any(|e| matches!(e, egui::Event::Paste(t) if t == "ACGT")));
    assert!(!menu::inject(&ctx, &Cmd::Save, String::new), "only editing commands are injected");
    let _ = ctx.end_pass();
}

#[cfg(target_os = "macos")]
#[test]
fn every_shortcut_of_the_table_has_a_mac_accelerator() {
    for (_, es) in menu::menus() { let mut v = vec![]; fn walk(es: &[Entry], v: &mut Vec<menu::Accel>) { for e in es { match e { Entry::Item(_, _, Some(a), _) => v.push(*a), Entry::Sub(_, s) => walk(s, v), _ => {} } } } walk(&es, &mut v);
        for a in v { assert!(clonebio_app::macmenu::accel_text(&a).is_some(), "{a:?}"); } }
}

#[test]
fn deleting_a_bench_moves_its_tabs_to_the_first_one() {
    let mut app = demo::workspace();
    app.benches.truncate(1); let first = app.benches[0].id; app.active_bench = first;
    app.new_bench();
    let second = app.active_bench;
    app.open(ViewKind::Gel, None);
    assert_ne!(first, second);
    ctxmenus::run(&mut app, vec![Act::DeleteBench(second)]);
    assert_eq!(app.benches.len(), 1);
    assert_eq!(app.active_bench, first);
    assert!(app.tabs.iter().all(|t| t.bench == first), "the gel moved to the first bench");
    ctxmenus::run(&mut app, vec![Act::DeleteBench(first)]);
    assert_eq!(app.benches.len(), 1, "the last bench stays");
}

#[test]
fn rename_colour_pin_and_move() {
    let mut app = demo::workspace();
    let b = app.active_bench;
    app.new_bench(); app.switch_bench(b);
    let other = app.benches.iter().find(|x| x.id != b).unwrap().id;
    let t = app.tabs[0].id;
    ctxmenus::run(&mut app, vec![Act::TogglePin(t)]);
    assert!(app.tabs[0].pinned);
    ctxmenus::run(&mut app, vec![Act::MoveTabs(vec![t], other)]);
    assert_eq!(app.tabs[0].bench, other);
    ctxmenus::run(&mut app, vec![Act::RenameBench(b)]);
    assert!(matches!(app.glue.modal, Some(Modal::Bench { id, .. }) if id == b));
    // the old colour action opens the same dialog
    app.glue.modal = None;
    ctxmenus::run(&mut app, vec![Act::ColourBench(b)]);
    assert!(matches!(app.glue.modal, Some(Modal::Bench { id, .. }) if id == b));
    // saving applies name and colour together
    let c = egui::Color32::from_rgb(1, 2, 3);
    ctxmenus::apply_bench(&mut app, b, "  Cloning  ", c);
    let bn = app.benches.iter().find(|x| x.id == b).unwrap();
    assert_eq!((bn.name.as_str(), bn.color), ("Cloning", c));
    ctxmenus::apply_bench(&mut app, b, "  ", c);
    assert_eq!(app.benches.iter().find(|x| x.id == b).unwrap().name, "Cloning", "an empty name keeps the old one");
}

#[test]
fn close_others_keeps_the_unsaved_ones_unless_asked() {
    let mut app = demo::workspace();
    app.open(ViewKind::Gel, None); app.open(ViewKind::Cells, None);
    let keep = app.tabs[0].id;
    let others: Vec<_> = app.tabs.iter().map(|t| t.id).filter(|i| *i != keep).collect();
    ctxmenus::run(&mut app, vec![Act::CloseMany(others, false)]);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs[0].id, keep);
}

/// A frame with each small dialog open must draw without panicking, and Esc closes it.
#[test]
fn dialogs_draw_and_escape_closes() {
    for modal in [Modal::Shortcuts, Modal::Help { topic: 0, query: String::new() }, Modal::Bench { id: 1, text: "Bench".into(), color: egui::Color32::RED }] {
        let ctx = egui::Context::default();
        clonebio_app::theme::install_fonts(&ctx);
        clonebio_app::theme::apply(&ctx, false);
        let mut app: AppCtx = demo::workspace();
        app.glue.modal = Some(modal);
        let run = |ctx: &egui::Context, app: &mut AppCtx, esc: bool| {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 850.0)));
            if esc { input.events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }); }
            let _ = ctx.run(input, |ctx| { clonebio_app::glue::frame(ctx, app); });
        };
        run(&ctx, &mut app, false);
        assert!(app.glue.modal.is_some());
        run(&ctx, &mut app, true);
        run(&ctx, &mut app, false);
        assert!(app.glue.modal.is_none(), "Esc closes the dialog");
    }
}

/// Dialogs and Settings are drawn on the app's own surface, not the cream card colour (light), and on `--panel` in dark.
#[test]
fn dialog_surface_is_not_off_white() {
    use clonebio_app::{theme, widgets::{dialog_fill, nav_fill}};
    let (l, d) = (theme::light(), theme::dark());
    assert_eq!(dialog_fill(l), l.bg);
    assert_eq!(l.bg, egui::Color32::WHITE);
    assert_eq!(dialog_fill(d), d.panel);
    assert_ne!(nav_fill(l), dialog_fill(l));
}
