//! A `View` for tabs of kind `Sequence`: the map, the sequence rows or both side by side, with the editing windows over them.
//! It owns an [`Editor`] (document, undo history, selection) and turns what the panes report into edits, the way `workbench.js` does for
//! `handleEdit`, `visitSite`, `editFeatureById`, `newAnnotation` and `insertBases`. The stage bar, dock tabs and side panels of the
//! full workbench are other views' work; the three-way switch below is the one control this view needs to show both panes.
use super::dialogs::{EditDialog, EditOutcome, FeatureDialog, FeatureOutcome, InsertDialog, InsertOutcome};
use super::editor::{insert_where, Editor, Plan, Range};
use super::map_view::MapPane;
use super::sequence_view::SequencePane;
use super::{EditAction, PaneEvent, Site};
use crate::{fmt_int, icons::Icon, theme::pal, widgets, AppCtx, View};
use clonebio_core::edit::{Feature, Location};
use clonebio_core::formats::Doc;
use eframe::egui::{self, pos2, vec2, Event, Key, Rect, Ui};

/// Scan a few enzymes the way the Cuts dock does, to give the panes sites to mark.
pub fn sites_for(ed: &Editor, names: &[&str]) -> Vec<Site> {
    let mut out = vec![];
    for name in names {
        let Some(e) = clonebio_core::enzymes::by_name(name) else { continue };
        let found = clonebio_core::enzymes::find_sites(&ed.doc.seq, ed.doc.is_circular(), e);
        let count = found.len();
        for s in found { out.push(Site { name: e.name.clone(), others: vec![], cut_top: s.cut_top, cut_bottom: s.cut_bottom, from: Some(s.from), to: s.to, count, unique: count == 1 }) }
    }
    out.sort_by_key(|s| s.cut_top);
    out
}

pub struct SeqWorkbench {
    pub ed: Editor,
    pub map: MapPane,
    pub seq: SequencePane,
    /// 0 Map, 1 Map and sequence, 2 Sequence.
    pub mode: usize,
    pub edit_dialog: Option<EditDialog>,
    pub feature_dialog: Option<(FeatureDialog, Option<i64>)>,
    pub insert_dialog: Option<InsertDialog>,
    /// The annotation that is selected, if the last click was on one (Delete then removes it, not bases).
    pub selected_feature: Option<i64>,
    last_site: Option<(i64, String)>,
    pub name: String,
    pub notes: Vec<String>,
}

impl SeqWorkbench {
    pub fn new(doc: Doc) -> Self {
        let ed = Editor::new(&doc);
        let mode = if ed.doc.is_protein() { 2 } else { 1 };
        SeqWorkbench { name: doc.name.clone(), ed, map: MapPane::default(), seq: SequencePane::default(), mode, edit_dialog: None, feature_dialog: None, insert_dialog: None, selected_feature: None, last_site: None, notes: vec![] }
    }
    pub fn set_sites(&mut self, sites: Vec<Site>) { self.map.set_sites(sites.clone()); self.seq.set_sites(sites); }

    /// "Insert bases…" (the command, and Cmd/Ctrl+Shift+I in the real app).
    pub fn insert_bases(&mut self) {
        self.insert_dialog = Some(InsertDialog::new(insert_where(&self.ed.doc, self.ed.sel), self.ed.doc.is_protein()));
    }
    /// "New annotation…": the selected stretch, or the whole sequence when nothing is selected.
    pub fn new_annotation(&mut self, ctx: &mut AppCtx) {
        let n = self.ed.n();
        if n == 0 { ctx.toast("There is no sequence to annotate yet."); return }
        let r = self.ed.sel.filter(|r| r.from != r.to).unwrap_or(Range { from: 0, to: n });
        let f = Feature { name: Some(String::new()), type_: Some("misc_feature".into()), strand: Some(1), color: Some(clonebio_core::formats::color_for_type("misc_feature").into()), locations: vec![Location::new(r.from, r.to, 1)], ..Default::default() };
        self.feature_dialog = Some((FeatureDialog::new(&f, n, self.ed.doc.is_circular(), true), None));
    }
    fn open_feature(&mut self, id: i64) {
        if let Some(f) = self.ed.feature(id) { self.feature_dialog = Some((FeatureDialog::new(f, self.ed.n(), self.ed.doc.is_circular(), false), Some(id))); }
    }
    fn run_plan(&mut self, plan: Result<Option<Plan>, String>, ctx: &mut AppCtx) {
        match plan { Ok(Some(p)) => self.edit_dialog = Some(EditDialog::new(p)), Ok(None) => {} Err(m) => ctx.toast(m) }
    }

    /// `visitSite`: click an enzyme name to go to its site; Shift-click another to select and copy between them.
    fn visit_site(&mut self, pos: i64, label: String, shift: bool, ctx: &mut AppCtx, ui: &Ui) {
        let n = self.ed.n();
        if shift {
            if let Some((a, la)) = self.last_site.clone().filter(|(a, _)| *a != pos) {
                let mut range = Range { from: a.min(pos), to: a.max(pos) };
                if self.ed.doc.is_circular() { let (fwd, back) = ((pos - a + n).rem_euclid(n), (a - pos + n).rem_euclid(n)); range = if fwd <= back { Range { from: a, to: pos } } else { Range { from: pos, to: a } } }
                self.ed.set_sel(Some(range));
                self.seq.scroll_to_pos(range.from);
                let len = if range.from <= range.to { range.to - range.from } else { n - range.from + range.to };
                if let Some(t) = self.ed.selected_text(false) { ui.ctx().copy_text(t); }
                ctx.toast(format!("Selected and copied {} bp between {} and {}{}. Select two sites on another map and paste to clone it in.", fmt_int(len as usize), la, label, if self.ed.doc.is_circular() { " (the shorter way round)" } else { "" }));
                self.map.marked = vec![a, pos]; self.seq.marked = vec![a, pos];
                self.last_site = Some((pos, label));
                return;
            }
        }
        self.ed.set_sel(Some(Range { from: pos, to: pos }));
        self.seq.scroll_to_pos(pos);
        self.map.marked = vec![pos]; self.seq.marked = vec![pos];
        self.last_site = Some((pos, label.clone()));
        if !shift { ctx.toast(format!("{} cuts after base {}. Shift-click another site to select and copy between them.", label, fmt_int(pos as usize))); }
    }

    fn handle(&mut self, ev: PaneEvent, ctx: &mut AppCtx, ui: &Ui) {
        match ev {
            PaneEvent::Step(_) => {}
            PaneEvent::Select(r) => { if self.selected_feature.is_some() { self.selected_feature = None } self.ed.set_sel(r); if r.is_none_or(|r| r.from == r.to) { self.map.marked.clear(); self.seq.marked.clear(); } }
            PaneEvent::Feature { id, range, .. } => { self.ed.set_sel(Some(range)); self.selected_feature = Some(id); self.seq.scroll_to_pos(range.from); }
            PaneEvent::Site { pos, name, shift } => self.visit_site(pos, name, shift, ctx, ui),
            PaneEvent::EditFeature(id) => self.open_feature(id),
            PaneEvent::Edit(a) => match a {
                EditAction::Insert(t) => { let p = self.ed.plan_insert(&t, true); self.run_plan(p, ctx) }
                EditAction::Paste(t) => { let p = self.ed.plan_insert(&t, false); self.run_plan(p, ctx) }
                EditAction::Delete(dir) => {
                    // Delete or Backspace removes the annotation that is selected; with none selected it removes bases
                    if let Some(id) = self.selected_feature.take() {
                        if let Some(f) = self.ed.feature(id).cloned() {
                            if self.ed.delete_feature(id).is_ok() {
                                self.ed.set_sel(None);
                                ctx.toast(format!("Removed {} {}. Undo brings it back.", if f.type0() == "primer_bind" { "primer" } else { "annotation" }, f.name.clone().unwrap_or_default()));
                            }
                            return;
                        }
                    }
                    let p = self.ed.plan_delete(dir); self.run_plan(p, ctx)
                }
                EditAction::Cut => { if let Some(t) = self.ed.selected_text(false) { ui.ctx().copy_text(t); let p = self.ed.plan_delete(0); self.run_plan(p, ctx) } }
                EditAction::Copy => if let Some(t) = self.ed.selected_text(false) {
                    ui.ctx().copy_text(t.clone());
                    ctx.toast(format!("Copied {} {}.", fmt_int(t.len()), if self.ed.doc.is_protein() { "aa" } else { "bp" }));
                },
            },
        }
    }

    fn undo_redo(&mut self, ctx: &mut AppCtx, ui: &Ui) {
        let (undo, redo) = ui.input(|i| {
            let mut u = false; let mut r = false;
            for e in &i.events { if let Event::Key { key, pressed: true, modifiers, .. } = e { if modifiers.command && !modifiers.alt { if *key == Key::Z && !modifiers.shift { u = true } else if (*key == Key::Z && modifiers.shift) || *key == Key::Y { r = true } } } }
            (u, r)
        });
        if undo { if self.ed.undo() { self.after_history(); } else { ctx.toast("Nothing to undo.") } }
        if redo { if self.ed.redo() { self.after_history(); } else { ctx.toast("Nothing to redo.") } }
    }
    fn after_history(&mut self) { self.selected_feature = None; self.map.marked.clear(); self.seq.marked.clear(); }
}

impl View for SeqWorkbench {
    fn title(&self) -> String { self.name.clone() }
    fn icon(&self) -> Icon { if self.ed.doc.is_protein() { Icon::Protein } else if self.ed.doc.is_circular() { Icon::Ring } else { Icon::Bar } }
    fn meta(&self) -> String { format!("{} {}", fmt_int(self.ed.n() as usize), if self.ed.doc.is_protein() { "aa" } else { "bp" }) }
    fn dirty(&self) -> bool { self.ed.dirty() }
    fn topbar_meta(&self) -> String { if self.ed.doc.is_protein() { self.meta() } else { format!("{} \u{b7} {}", self.meta(), if self.ed.doc.is_circular() { "circular" } else { "linear" }) } }
    fn doc(&self) -> Option<&Doc> { None }
    fn set_doc(&mut self, doc: Doc) { let sites = self.map.sites.clone(); *self = SeqWorkbench::new(doc); self.set_sites(sites); }
    fn dock(&self) -> Option<&'static [&'static str]> { Some(&["Cuts", "Digest", "Primers", "Align", "Features", "History", "Protein"]) }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.panel);
        let dialog_open = self.edit_dialog.is_some() || self.feature_dialog.is_some() || self.insert_dialog.is_some();
        if !dialog_open { self.undo_redo(ctx, ui); }
        // the switch between the views (`.wb-bar`: 47px, bottom hairline)
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 47.0));
        ui.painter().line_segment([pos2(bar.left(), bar.bottom() - 0.5), pos2(bar.right(), bar.bottom() - 0.5)], egui::Stroke::new(1.0_f32, p.line));
        if !self.ed.doc.is_protein() {
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(bar.min + vec2(14.0, 10.0), vec2((full.width() - 14.0 - 200.0).max(300.0), 30.0))));
            widgets::segmented(&mut bar_ui, &mut self.mode, &["Map", "Map and sequence", "Sequence"]);
        } else { self.mode = 2 }
        let body = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
        let mut events = vec![];
        let show_map = self.mode == 0 || self.mode == 1;
        let show_seq = self.mode == 1 || self.mode == 2;
        let (map_rect, seq_rect) = match (show_map, show_seq) {
            (true, true) => { let w = (body.width() * 0.42).floor(); (Rect::from_min_size(body.min, vec2(w, body.height())), Rect::from_min_max(pos2(body.left() + w + 6.0, body.top()), body.max)) }
            (true, false) => (body, body),
            _ => (body, body),
        };
        if show_map { let mut u = ui.new_child(egui::UiBuilder::new().max_rect(map_rect)); u.set_clip_rect(map_rect); events.extend(self.map.ui(&mut u, &self.ed)); }
        if show_map && show_seq { ui.painter().rect_filled(Rect::from_min_max(pos2(map_rect.right(), body.top()), pos2(seq_rect.left(), body.bottom())), 0.0, p.map_track); }
        if show_seq { let mut u = ui.new_child(egui::UiBuilder::new().max_rect(seq_rect)); u.set_clip_rect(seq_rect); events.extend(self.seq.ui(&mut u, &self.ed)); }
        // the status line: the capped site note, like `capNote()` in the workbench
        let note = self.map.cap_note();
        ctx.status = if show_map { let gc = gc_text(&self.ed); if note.is_empty() { gc } else { format!("{gc} · * {note}") } } else { gc_text(&self.ed) };
        // a dialog swallows what happens behind it
        if !dialog_open { for e in events { self.handle(e, ctx, ui); } }

        let ectx = ui.ctx().clone();
        if let Some(d) = &mut self.edit_dialog {
            match d.show(&ectx, &self.ed) {
                EditOutcome::Open => { if let Some(t) = d.toast.take() { ctx.toast(t) } }
                EditOutcome::Cancel => self.edit_dialog = None,
                EditOutcome::Apply(plan) => { if let Err(m) = self.ed.apply_plan(&plan) { ctx.toast(m) } else { self.seq.scroll_to_pos(self.ed.sel.map_or(0, |s| s.from)); } self.edit_dialog = None; self.selected_feature = None; }
            }
        }
        if let Some((d, id)) = &mut self.feature_dialog {
            let id = *id;
            match d.show(&ectx) {
                FeatureOutcome::Open => {}
                FeatureOutcome::Cancel => self.feature_dialog = None,
                FeatureOutcome::Save(c) => {
                    let name = c.name.clone();
                    if self.ed.save_feature(id, &c).is_ok() { ctx.toast(if id.is_some() { format!("Changed {name}.") } else { format!("Added {name}.") }) }
                    self.feature_dialog = None;
                }
                FeatureOutcome::Delete => {
                    if let Some(i) = id { let name = self.ed.feature(i).and_then(|f| f.name.clone()).unwrap_or_default(); if self.ed.delete_feature(i).is_ok() { ctx.toast(format!("Deleted {name}.")) } }
                    self.feature_dialog = None;
                }
            }
        }
        if let Some(d) = &mut self.insert_dialog {
            match d.show(&ectx) {
                InsertOutcome::Open => {}
                InsertOutcome::Cancel => self.insert_dialog = None,
                InsertOutcome::Insert(text) => {
                    self.insert_dialog = None;
                    if self.ed.sel.is_none() { let n = self.ed.n(); self.ed.set_sel(Some(Range { from: n, to: n })) }
                    match self.ed.plan_insert(&text, true) { Ok(Some(plan)) => { let plan = Plan { typed: false, ..plan }; if let Err(m) = self.ed.apply_plan(&plan) { ctx.toast(m) } } Ok(None) => {} Err(m) => ctx.toast(m) }
                }
            }
        }
    }
}

fn gc_text(ed: &Editor) -> String {
    if ed.doc.is_protein() || ed.doc.seq.is_empty() { return String::new() }
    format!("GC {:.1}%", clonebio_core::primers::gc_percent(&ed.doc.seq))
}
