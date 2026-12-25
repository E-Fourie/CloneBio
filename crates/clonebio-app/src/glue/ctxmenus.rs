//! The right-click menus of the sidebar (`tabMenu`, `spaceMenu`, the folder pane's `onContext` in `main:app/js/app.js`) and what they do.
//! A menu only queues an [`Act`]; [`run`] carries it out with the frame's other commands, so no menu holds a borrow of the app.
use super::{close_tab, Cmd, Modal};
use crate::{state::{hsl, AppCtx, TabId}, theme::{self, pal}, views::workbench::Request as WbRequest, widgets::{self, ctx_item, ctx_sep, Btn, Dialog, TextInput}};
use eframe::egui::{self, vec2, Color32, Context, Sense, Ui};

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    CloseMany(Vec<TabId>, bool), MoveTabs(Vec<TabId>, u64), TogglePin(TabId), RenameTab(TabId), Save(TabId, bool),
    RenameBench(u64), ColourBench(u64), AddFolder(u64), DeleteBench(u64), OpenFile(std::path::PathBuf, bool),
    /// Pin or unpin several tabs (the picked menu), and drop the pick.
    SetPinned(Vec<TabId>, bool), ClearSel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RenameOf { Tab(TabId) }

/// `BENCH_COLOURS` of app.js: sixteen colours then eight greys, light to dark.
pub const BENCH_COLOURS: [(f32, f32, f32); 24] = [
    (0.0, 62.0, 60.0), (20.0, 70.0, 57.0), (40.0, 78.0, 54.0), (60.0, 62.0, 50.0), (85.0, 45.0, 52.0), (120.0, 36.0, 52.0), (150.0, 42.0, 48.0), (172.0, 55.0, 52.0),
    (190.0, 60.0, 50.0), (205.0, 66.0, 56.0), (225.0, 62.0, 62.0), (245.0, 58.0, 66.0), (265.0, 52.0, 66.0), (290.0, 46.0, 62.0), (310.0, 52.0, 62.0), (330.0, 62.0, 62.0),
    (0.0, 0.0, 100.0), (0.0, 0.0, 86.0), (0.0, 0.0, 66.0), (215.0, 12.0, 52.0), (30.0, 12.0, 44.0), (0.0, 0.0, 32.0), (215.0, 14.0, 20.0), (0.0, 0.0, 6.0),
];

/// The menu of a sidebar row or pinned tile (`tabMenu`).
pub fn tab_menu(ui: &mut Ui, app: &AppCtx, id: TabId, acts: &mut Vec<Act>) {
    let Some(i) = app.tabs.iter().position(|t| t.id == id) else { return };
    let t = &app.tabs[i];
    let all: Vec<TabId> = app.tabs.iter().map(|t| t.id).collect();
    if ctx_item(ui, "Close", "", true) { acts.push(Act::CloseMany(vec![id], true)); }
    if ctx_item(ui, "Close Other Tabs", "", all.len() > 1) { acts.push(Act::CloseMany(all.iter().copied().filter(|x| *x != id).collect(), false)); }
    if ctx_item(ui, "Close Tabs to the Right", "", i + 1 < all.len()) { acts.push(Act::CloseMany(all[i + 1..].to_vec(), false)); }
    let saved: Vec<TabId> = app.tabs.iter().filter(|t| !t.dirty).map(|t| t.id).collect();
    if ctx_item(ui, "Close Saved Tabs", "", !saved.is_empty()) { acts.push(Act::CloseMany(saved, false)); }
    ctx_sep(ui);
    if ctx_item(ui, "Close All Tabs", "", true) { acts.push(Act::CloseMany(all.clone(), true)); }
    if app.benches.len() > 1 {
        ctx_sep(ui);
        for b in app.benches.iter().filter(|b| t.bench != b.id) { if ctx_item(ui, &format!("Move to {}", b.name), "", true) { acts.push(Act::MoveTabs(vec![id], b.id)); } }
    }
    ctx_sep(ui);
    if ctx_item(ui, if t.pinned { "Unpin" } else { "Pin to the top" }, "", true) { acts.push(Act::TogglePin(id)); }
    if t.kind == crate::view::ViewKind::Sequence {
        ctx_sep(ui);
        if ctx_item(ui, "Rename…", "", true) { acts.push(Act::RenameTab(id)); }
        if ctx_item(ui, "Save", &format!("{} S", crate::palette::MOD), true) { acts.push(Act::Save(id, false)); }
        if ctx_item(ui, "Save As…", &format!("{} ⇧ S", crate::palette::MOD), true) { acts.push(Act::Save(id, true)); }
    }
}

/// The menu of a pick of several tabs (`pickMenu`): close them, move them to a bench, pin them, clear the pick.
pub fn pick_menu(ui: &mut Ui, app: &AppCtx, acts: &mut Vec<Act>) {
    let all: Vec<TabId> = app.tabs.iter().map(|t| t.id).collect();
    let list = app.sel.list(&all);
    let n = list.len();
    if ctx_item(ui, &format!("Close {n} tabs"), "", true) { acts.push(Act::ClearSel); acts.push(Act::CloseMany(list.clone(), true)); }
    let bench_of = |id: TabId| app.tabs.iter().find(|t| t.id == id).map(|t| t.bench);
    let targets: Vec<_> = app.benches.iter().filter(|b| !list.iter().all(|id| bench_of(*id) == Some(b.id))).collect();
    if app.benches.len() > 1 && !targets.is_empty() {
        ctx_sep(ui);
        for b in targets { if ctx_item(ui, &format!("Move to {}", b.name), "", true) { acts.push(Act::MoveTabs(list.clone(), b.id)); } }
    }
    ctx_sep(ui);
    let all_pinned = list.iter().all(|id| app.tabs.iter().any(|t| t.id == *id && t.pinned));
    if ctx_item(ui, &if all_pinned { format!("Unpin {n} tabs") } else { format!("Pin {n} tabs to the top") }, "", true) { acts.push(Act::SetPinned(list, !all_pinned)); }
    ctx_sep(ui);
    if ctx_item(ui, "Clear selection", "Esc", true) { acts.push(Act::ClearSel); }
}

/// The menu of a bench dot (`spaceMenu`).
pub fn bench_menu(ui: &mut Ui, app: &AppCtx, id: u64, acts: &mut Vec<Act>) {
    if ctx_item(ui, "Rename or recolour…", "", true) { acts.push(Act::RenameBench(id)); }
    if ctx_item(ui, "Add a folder…", "", true) { acts.push(Act::AddFolder(id)); }
    ctx_sep(ui);
    if ctx_item(ui, "Delete bench", "", app.benches.len() > 1) { acts.push(Act::DeleteBench(id)); }
}

/// The menu of a file in the folder pane.
pub fn file_menu(ui: &mut Ui, path: &std::path::Path, acts: &mut Vec<Act>) {
    if ctx_item(ui, "Open", "", true) { acts.push(Act::OpenFile(path.to_path_buf(), false)); }
    if ctx_item(ui, "Open and add to gel", "", true) { acts.push(Act::OpenFile(path.to_path_buf(), true)); }
}

/// Take a bench out: its tabs go to the first bench that is left (`deleteSpace`).
pub fn delete_bench(app: &mut AppCtx, id: u64) {
    if app.benches.len() < 2 { return }
    let rest: Vec<u64> = app.benches.iter().map(|b| b.id).filter(|b| *b != id).collect();
    for t in app.tabs.iter_mut() { if t.bench == id { t.bench = rest[0]; } }
    app.benches.retain(|b| b.id != id);
    app.glue.bench_folders.remove(&id);
    if app.active_bench == id { app.switch_bench(rest[0]); let first = app.tabs_here().next().map(|t| t.id); app.active = first; }
}

/// The x of the folder pane: close the bench the folder was opened on. Its tabs are closed with the usual unsaved-changes questions
/// (Cancel on any of them keeps everything), the bench's folders are let go, and the bench next to it is shown; the last bench is
/// replaced by a fresh empty one.
pub fn close_folder_bench(app: &mut AppCtx) -> bool {
    let id = app.active_bench;
    let tabs: Vec<u64> = app.tabs.iter().filter(|t| t.bench == id).map(|t| t.id).collect();
    for t in tabs { if !super::close_tab(app, t) { return false } }
    if let Some(n) = app.glue.native.clone() {
        let mine = app.glue.bench_folders.remove(&id).unwrap_or_default();
        for (root, _) in mine { if !app.glue.bench_folders.values().any(|l| l.iter().any(|(r, _)| *r == root)) { n.roots.remove_folder(&root); } }
    }
    let at = app.benches.iter().position(|b| b.id == id).unwrap_or(0);
    if app.benches.len() < 2 {
        app.new_bench();
        app.benches.retain(|b| b.id != id);
        if let Some(b) = app.benches.first_mut() { b.name = "Bench 1".into(); }
    } else {
        let next = if at > 0 { app.benches[at - 1].id } else { app.benches[1].id };
        app.switch_bench(next);
        app.benches.retain(|b| b.id != id);
    }
    let cur = app.active;
    if !app.tabs_here().any(|t| Some(t.id) == cur) { let first = app.tabs_here().next().map(|t| t.id); app.active = first; }
    true
}

pub fn run(app: &mut AppCtx, acts: Vec<Act>) {
    for a in acts {
        match a {
            Act::CloseMany(list, ask) => { for id in list { if !app.tabs.iter().any(|t| t.id == id) { continue } if !ask && app.tabs.iter().any(|t| t.id == id && t.dirty) { continue } if !close_tab(app, id) { break } } }
            Act::ClearSel => app.sel.clear(),
            Act::SetPinned(list, on) => { for t in app.tabs.iter_mut().filter(|t| list.contains(&t.id)) { t.pinned = on; } app.sel.clear(); }
            Act::MoveTabs(list, b) => { app.sel.clear(); for t in app.tabs.iter_mut().filter(|t| list.contains(&t.id)) { t.bench = b; } let first = app.tabs_here().next().map(|t| t.id); if !app.tabs_here().any(|t| Some(t.id) == app.active) { app.active = first; } }
            Act::TogglePin(id) => { if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) { t.pinned = !t.pinned; } }
            Act::RenameTab(id) => { let text = app.tabs.iter().find(|t| t.id == id).map(|t| t.title.clone()).unwrap_or_default(); app.glue.modal = Some(Modal::Rename { of: RenameOf::Tab(id), text }); }
            Act::Save(id, ask) => { app.active = Some(id); super::run(app, if ask { Cmd::SaveAs } else { Cmd::Save }); }
            // Renaming and recolouring are one dialog; both old actions open it.
            Act::RenameBench(id) | Act::ColourBench(id) => open_bench_dialog(app, id),
            Act::AddFolder(id) => { app.switch_bench(id); super::open_folder_dialog(app); }
            Act::DeleteBench(id) => delete_bench(app, id),
            Act::OpenFile(p, gel) => {
                super::open_paths(app, &[p]);
                if gel {
                    let name = app.active_tab().map(|t| t.title.clone()).unwrap_or_default();
                    if super::with_workbench(app, |w| w.requests.push(WbRequest::SendToGel { doc_name: name, enzymes: vec![], partial: false, singles: false })).is_none() { app.toast("Only DNA sequences can go on the gel."); }
                }
            }
        }
    }
}

/// Open the one bench dialog (name and colour) for bench `id`.
pub fn open_bench_dialog(app: &mut AppCtx, id: u64) {
    if let Some(b) = app.benches.iter().find(|b| b.id == id) { app.glue.modal = Some(Modal::Bench { id, text: b.name.clone(), color: b.color }); }
}

/// Apply a bench's name and colour from its dialog. An empty name keeps the old one.
pub fn apply_bench(app: &mut AppCtx, id: u64, name: &str, color: Color32) {
    let name = name.trim();
    if let Some(b) = app.benches.iter_mut().find(|b| b.id == id) { if !name.is_empty() { b.name = name.chars().take(28).collect(); } b.color = color; }
}

/// Apply a name typed in the rename box. A tab's name is the sequence's own, so it is saved with the file.
fn rename(app: &mut AppCtx, of: &RenameOf, name: &str) {
    let name = name.trim();
    if name.is_empty() { return }
    match of {
        RenameOf::Tab(id) => { super::with_workbench_of(app, *id, |w| w.rename(name)); }
    }
}

/// The two small dialogs: the name box and the colour swatches. `true` keeps the dialog open.
pub fn dialog(ctx: &Context, app: &mut AppCtx, modal: &mut Modal) -> bool {
    let p = pal(ctx);
    let mut open = true;
    match modal {
        Modal::Rename { of, text } => {
            let (mut ok, mut cancel) = (false, false);
            let title = "Rename";
            Dialog::new("dlg-rename", title).width(360.0).show(ctx, &mut open, |ui| {
                let r = TextInput::new(text).width(ui.available_width()).show(ui);
                if !r.has_focus() && !ui.memory(|m| m.has_focus(r.id)) && !ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("rename-focused")).unwrap_or(false)) { r.request_focus(); ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("rename-focused"), true)); }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
                widgets::dialog_buttons(ui, |ui| { if Btn::new("Rename").primary().show(ui).clicked() { ok = true; } if Btn::new("Cancel").show(ui).clicked() { cancel = true; } });
            });
            if ok { rename(app, &of.clone(), &text.clone()); }
            if ok || cancel || !open { ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("rename-focused"))); return false }
            true
        }
        Modal::Bench { id, text, color } => {
            let (mut ok, mut cancel) = (false, false);
            Dialog::new("dlg-bench", "Bench").width(320.0).show(ctx, &mut open, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let r = TextInput::new(text).width(ui.available_width()).show(ui);
                if !r.has_focus() && !ui.memory(|m| m.has_focus(r.id)) && !ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("bench-focused")).unwrap_or(false)) { r.request_focus(); ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("bench-focused"), true)); }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, (h, s, l)) in BENCH_COLOURS.iter().enumerate() {
                        let c = hsl(*h, *s, *l);
                        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        ui.painter().circle_filled(r.center(), 11.0, c);
                        ui.painter().circle_stroke(r.center(), 11.0, egui::Stroke::new(1.0_f32, Color32::from_black_alpha(46)));
                        if *color == c { ui.painter().circle_stroke(r.center(), 14.0, egui::Stroke::new(2.0_f32, p.ink)); }
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Colour {}", i + 1)));
                        if resp.clicked() { *color = c; }
                    }
                });
                widgets::dialog_buttons(ui, |ui| { if Btn::new("Save").primary().show(ui).clicked() { ok = true; } if Btn::new("Cancel").show(ui).clicked() { cancel = true; } });
            });
            if ok { apply_bench(app, *id, &text.clone(), *color); }
            if ok || cancel || !open { ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("bench-focused"))); return false }
            true
        }
        _ => true,
    }
}
#[allow(dead_code)]
fn _t() { let _ = theme::px::ICON_BTN; }
