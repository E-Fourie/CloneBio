//! The map and sequence panes in the workbench stage: edits made in the panes land in the workbench's model and history.
use clonebio_app::views::seqview::editor::{Plan, PlanKind, Range};
use clonebio_app::views::seqview::stage::Bridge;
use clonebio_app::views::seqview::{EditAction, PaneEvent};
use clonebio_app::views::workbench::model::Model;
use clonebio_app::{AppCtx, ViewKind};
use clonebio_core::formats::parse_genbank;
use eframe::egui;

fn example() -> clonebio_core::formats::Doc { parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0) }

#[test]
fn selecting_in_a_pane_selects_in_the_model() {
    let mut m = Model::new(example(), false);
    let mut b = Bridge::new();
    b.sync(&mut m);
    b.handle(PaneEvent::Select(Some(Range { from: 10, to: 20 })), &egui::Context::default(), &mut m);
    assert_eq!(m.selection, Some((10, 20)));
    // a feature click selects the feature in the model, as the Features tab does
    let id = m.doc.features.iter().find_map(|f| f.id.as_ref().and_then(|v| v.as_i64())).unwrap();
    b.handle(PaneEvent::Feature { id, range: Range { from: 0, to: 1 }, shift: false }, &egui::Context::default(), &mut m);
    assert_eq!(m.info.feature, Some(id));
}

#[test]
fn an_edit_in_the_stage_is_one_history_step_and_undo_restores() {
    let mut m = Model::new(example(), false);
    let n = m.doc.seq.len();
    let mut b = Bridge::new();
    b.sync(&mut m);
    let rev0 = m.rev;
    b.apply(&Plan { kind: PlanKind::Insert, from: 5, to: 5, text: "GAATTC".into(), typed: false, dir: 0, features: vec![] }, &mut m);
    assert_eq!(m.doc.seq.len(), n + 6);
    assert_eq!(&m.doc.seq[5..11], "GAATTC");
    assert!(m.rev > rev0 && m.dirty());
    assert_eq!(m.history.last().unwrap().label, "Inserted 6 bp");
    assert_eq!(m.selection, Some((11, 11)));
    // the editor follows the model after the edit and after undo
    b.sync(&mut m);
    assert_eq!(b.ed.n() as usize, n + 6);
    assert!(m.undo());
    b.sync(&mut m);
    assert_eq!(b.ed.n() as usize, n);
    assert_eq!(m.doc.seq.len(), n);
}

#[test]
fn typing_opens_the_check_window_and_a_bad_letter_is_refused() {
    let mut m = Model::new(example(), false);
    let mut b = Bridge::new();
    b.sync(&mut m);
    let c = egui::Context::default();
    b.handle(PaneEvent::Select(Some(Range { from: 3, to: 3 })), &c, &mut m);
    b.handle(PaneEvent::Edit(EditAction::Insert("A".into())), &c, &mut m);
    assert!(b.edit_dialog.is_some());
    b.edit_dialog = None;
    b.handle(PaneEvent::Edit(EditAction::Insert("J".into())), &c, &mut m);
    assert!(b.edit_dialog.is_none());
    assert!(m.notice.as_ref().unwrap().0.starts_with("Not inserted: J"));
}

#[test]
fn a_workbench_tab_draws_map_and_sequence_without_panicking() {
    let mut app = AppCtx::default();
    app.open_doc(example());
    let ctx = egui::Context::default();
    clonebio_app::theme::install_fonts(&ctx);
    let mut shell = clonebio_app::shell::Shell::default();
    for _ in 0..3 {
        let _ = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 850.0))), ..Default::default() }, |c| shell.ui(c, &mut app));
    }
    assert_eq!(app.active_tab().unwrap().kind, ViewKind::Sequence);
}
