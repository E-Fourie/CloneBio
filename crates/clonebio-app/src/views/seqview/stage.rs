//! The map and sequence panes of this group, plugged into the workbench's stage (`workbench::StagePane`).
//!
//! The workbench owns the document, the selection and the history in its `Model`. The panes here draw from an [`Editor`] (a core
//! `Document` with its own selection), so a [`Bridge`] keeps an editor in step with the model: it is rebuilt whenever `Model::rev`
//! changes, its selection follows the model's, and every edit the person makes (typing, pasting, the annotation window, Insert bases)
//! is made on the editor and then committed back to the model as one history step. One bridge is shared by the map and the sequence.
use super::dialogs::{EditDialog, EditOutcome, FeatureDialog, FeatureOutcome, InsertDialog, InsertOutcome};
use super::editor::{insert_where, Editor, Plan, Range};
use super::map_view::MapPane;
use super::sequence_view::SequencePane;
use super::{EditAction, PaneEvent, Site};
use crate::fmt_int;
use crate::views::workbench::{model::{Info, Model}, Display, Request, StagePane};
use clonebio_core::edit::{Feature, Location};
use eframe::egui::{Context, Ui};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

pub struct Bridge {
    pub ed: Editor,
    pub map: MapPane,
    pub seq: SequencePane,
    rev: Option<u64>,
    site_key: u64,
    reads_gen: u64,
    pub edit_dialog: Option<EditDialog>,
    pub feature_dialog: Option<(FeatureDialog, Option<i64>)>,
    pub insert_dialog: Option<InsertDialog>,
    dialog_pass: u64,
    last_site: Option<(i64, String)>,
    out: Vec<Request>,
    ctx: Option<Context>,
    /// The two enzymes and the stretch between two sites picked on this map.
    re_sel: Option<(Vec<String>, Range)>,
}

/// A stretch copied from one restriction site to another remembers where it came from, so pasting it between two sites on another map can
/// start a restriction cloning instead of a plain paste.
static RE_SOURCE: std::sync::Mutex<Option<(clonebio_core::formats::Doc, Vec<String>, String)>> = std::sync::Mutex::new(None);
fn clean(t: &str) -> String { t.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || *c == '*').collect() }

fn blank() -> Editor { Editor::new(&clonebio_core::formats::make_doc(Default::default())) }

impl Bridge {
    pub fn new() -> Self {
        Bridge { ed: blank(), map: MapPane::default(), seq: { let mut q = SequencePane::default(); q.want_focus = 3; q }, rev: None, site_key: 0, reads_gen: u64::MAX, edit_dialog: None, feature_dialog: None, insert_dialog: None, dialog_pass: u64::MAX, last_site: None, out: vec![], ctx: None, re_sel: None }
    }
    pub fn shared() -> Rc<RefCell<Bridge>> { Rc::new(RefCell::new(Bridge::new())) }
    pub fn dialog_open(&self) -> bool { self.edit_dialog.is_some() || self.feature_dialog.is_some() || self.insert_dialog.is_some() }

    /// Bring the editor, the selection and the marked enzyme sites up to date with the model.
    pub fn sync(&mut self, m: &mut Model) {
        if self.rev != Some(m.rev) {
            self.ed = Editor::new(&m.doc);
            self.ed.rev = m.rev + 1;
            self.rev = Some(m.rev);
            self.site_key = 0;
        }
        if self.reads_gen != m.reads_gen { self.reads_gen = m.reads_gen; let t = m.visible_reads(); self.map.set_tracks(t.clone()); self.seq.set_tracks(t); }
        let want = m.selection.map(|(a, b)| Range { from: a, to: b });
        if self.ed.sel != want {
            self.ed.set_sel(want);
            // set by Find, the Features table, stepping, undo...: bring it into view (a click on the pane has already set the editor's selection)
            if let Some(w) = want { self.seq.reveal = Some(w.from); }
        }
        let mut h = DefaultHasher::new();
        (m.rev, &m.filter, &m.extra, &m.hide, m.show_enzymes, m.show_alts).hash(&mut h);
        let key = h.finish();
        if key != self.site_key {
            self.site_key = key;
            let sites: Vec<Site> = m.map_sites().into_iter().map(|s| Site { name: s.name, others: s.others, cut_top: s.pos, cut_bottom: s.cut_bottom, from: Some(s.from), to: s.to, count: s.count, unique: s.count == 1 }).collect();
            self.ed.shown = m.visible_enzymes().into_iter().map(|r| (r.enzyme, r.sites.len())).collect();
            self.map.set_sites(sites.clone());
            self.seq.set_sites(sites);
        }
    }

    pub fn display(&mut self, d: &Display) {
        self.map.zoom = d.zoom; self.map.show_features = d.annotations; self.seq.show_features = d.annotations;
        self.map.show_primers = d.primers; self.seq.show_primers = d.primers;
        self.seq.translations = d.translations; self.seq.grouping = d.spaced;
        self.seq.fixed_per_row = d.per_row.trim().parse().unwrap_or(0);
    }

    /// Put what the editor now holds back in the model as one step of its history.
    fn commit(&mut self, m: &mut Model, label: &str) {
        let e = self.ed.to_doc();
        let mut d = m.doc.clone();
        d.seq = e.seq; d.features = e.features;
        m.selection = self.ed.sel.map(|r| (r.from, r.to));
        m.info = Info::default();
        m.commit(d, label);
    }

    pub fn apply(&mut self, plan: &Plan, m: &mut Model) {
        let (removed, added) = (self.ed.removed_of(plan).chars().count(), plan.text.chars().count());
        let u = if self.ed.doc.is_protein() { " aa" } else { " bp" };
        let label = if removed > 0 && added > 0 { format!("Replaced {removed} with {added}{u}") } else if added > 0 { format!("Inserted {added}{u}") } else { format!("Deleted {removed}{u}") };
        match self.ed.apply_plan(plan) {
            Ok(()) => { let at = self.ed.sel.map_or(0, |s| s.from); self.commit(m, &label); self.seq.scroll_to_pos(at); }
            Err(e) => m.notify(e, false),
        }
    }

    pub fn insert_bases(&mut self) { self.insert_dialog = Some(InsertDialog::new(insert_where(&self.ed.doc, self.ed.sel), self.ed.doc.is_protein())); }
    pub fn new_annotation(&mut self, m: &mut Model) {
        let n = self.ed.n();
        if n == 0 { m.notify("There is no sequence to annotate yet.", false); return }
        let r = self.ed.sel.filter(|r| r.from != r.to).unwrap_or(Range { from: 0, to: n });
        let f = Feature { name: Some(String::new()), type_: Some("misc_feature".into()), strand: Some(1), color: Some(clonebio_core::formats::color_for_type("misc_feature").into()), locations: vec![Location::new(r.from, r.to, 1)], ..Default::default() };
        self.feature_dialog = Some((FeatureDialog::new(&f, n, self.ed.doc.is_circular(), true), None));
    }
    fn open_feature(&mut self, id: i64) {
        if let Some(f) = self.ed.feature(id) {
            if f.type0() == "primer_bind" { self.out.push(Request::EditPrimer(id)); return }
            self.feature_dialog = Some((FeatureDialog::new(f, self.ed.n(), self.ed.doc.is_circular(), false), Some(id)));
        }
    }
    fn run_plan(&mut self, plan: Result<Option<Plan>, String>, m: &mut Model) {
        match plan { Ok(Some(p)) => self.edit_dialog = Some(EditDialog::new(p)), Ok(None) => {} Err(e) => m.notify(e, false) }
    }

    fn visit_site(&mut self, pos: i64, label: String, shift: bool, ctx: &Context, m: &mut Model) {
        let n = self.ed.n();
        let base = label.split([' ', '*', '·']).next().unwrap_or("").to_string();
        let info = Info { site: Some((label.clone(), pos)), enzyme: Some(base), ..Default::default() };
        if shift {
            if let Some((a, la)) = self.last_site.clone().filter(|(a, _)| *a != pos) {
                let mut range = Range { from: a.min(pos), to: a.max(pos) };
                if self.ed.doc.is_circular() { let (fwd, back) = ((pos - a + n).rem_euclid(n), (a - pos + n).rem_euclid(n)); range = if fwd <= back { Range { from: a, to: pos } } else { Range { from: pos, to: a } } }
                m.select(Some((range.from, range.to)), Info::default());
                self.ed.set_sel(Some(range));
                self.seq.scroll_to_pos(range.from);
                let len = if range.from <= range.to { range.to - range.from } else { n - range.from + range.to };
                // the enzyme named for a site: the first of the names sharing it that cuts this sequence just once
                let once = |label: &str, m: &mut Model| -> String {
                    let names: Vec<String> = label.split([' ', '·']).map(|x| x.replace('*', "")).filter(|x| !x.is_empty()).collect();
                    let alone = names.iter().find(|nm| m.scan().iter().any(|r| r.enzyme.name == **nm && r.sites.len() == 1)).cloned();
                    alone.or_else(|| names.first().cloned()).unwrap_or_default()
                };
                let mut enz = vec![once(&la, m), once(&label, m)]; enz.dedup();
                self.re_sel = Some((enz.clone(), range));
                let pending = RE_SOURCE.lock().ok().and_then(|g| g.clone()).filter(|(d, _, _)| d.seq != m.doc.seq);
                if pending.is_some() {
                    m.notify(format!("Selected between {la} and {label}. Paste (Ctrl or Cmd V) to clone the copied fragment in here."), true);
                    self.map.marked = vec![a, pos]; self.seq.marked = vec![a, pos];
                    self.last_site = Some((pos, label));
                    return;
                }
                if let Some(t) = self.ed.selected_text(false) {
                    if let Ok(mut g) = RE_SOURCE.lock() { *g = Some((m.doc.clone(), enz, clean(&t))); }
                    ctx.copy_text(t);
                }
                m.notify(format!("Selected and copied {} bp between {} and {}{}. Select two sites on another map and paste to clone it in.", fmt_int(len as usize), la, label, if self.ed.doc.is_circular() { " (the shorter way round)" } else { "" }), true);
                self.map.marked = vec![a, pos]; self.seq.marked = vec![a, pos];
                self.last_site = Some((pos, label));
                return;
            }
        }
        self.re_sel = None;
        m.select(Some((pos, pos)), info);
        self.ed.set_sel(Some(Range { from: pos, to: pos }));
        self.seq.scroll_to_pos(pos);
        self.map.marked = vec![pos]; self.seq.marked = vec![pos];
        self.last_site = Some((pos, label.clone()));
        if !shift { m.notify(format!("{} cuts after base {}. Shift-click another site to select and copy between them.", label, fmt_int(pos as usize)), true); }
    }

    /// After a window closes the sequence takes the keyboard again, so the next key types or deletes without another click.
    fn refocus_sequence(&mut self, ctx: &Context) { self.seq.want_focus = 4; ctx.request_repaint(); }

    pub fn handle(&mut self, ev: PaneEvent, ctx: &Context, m: &mut Model) {
        if matches!(ev, PaneEvent::Select(_) | PaneEvent::Feature { .. }) { self.re_sel = None; }
        match ev {
            PaneEvent::Select(r) => {
                m.select(r.map(|r| (r.from, r.to)), Info::default());
                self.ed.set_sel(r);
                if r.is_none_or(|r| r.from == r.to) { self.map.marked.clear(); self.seq.marked.clear(); }
            }
            PaneEvent::Feature { id, range, shift } => {
                let before = m.selection;
                let mut picked = m.select_feature(id);
                // a primer click takes the bases it pairs with, not its 5' tail
                if let Some(f) = m.doc.features.iter().find(|f| crate::views::workbench::model::feature_id(f) == id).filter(|f| f.r#type == "primer_bind").cloned() {
                    let v = crate::views::tools::kit::to_value(&m.doc);
                    if let Some(sp) = clonebio_core::primerlist::bound_range(&v, &crate::views::tools::kit::to_value_of(&f)) { m.select(Some((sp.from, sp.to)), Info { feature: Some(id), ..Default::default() }); picked = Some((sp.from, sp.to)); }
                }
                // Shift-click an annotation to stretch the selection to it, taking in everything between
                if let (true, Some(prev), Some(r)) = (shift, before, picked) {
                    let hull = (prev.0.min(r.0), prev.1.max(r.1));
                    m.select(Some(hull), Info::default());
                }
                self.seq.scroll_to_pos(range.from);
            }
            PaneEvent::Site { pos, name, shift } => self.visit_site(pos, name, shift, ctx, m),
            PaneEvent::EditFeature(id) => self.open_feature(id),
            PaneEvent::Step(dir) => { if let Some(r) = m.step_feature(dir) { self.seq.reveal = Some(r.0); } }
            PaneEvent::Edit(a) => match a {
                EditAction::Insert(t) => { let p = self.ed.plan_insert(&t, true); self.run_plan(p, m) }
                EditAction::Paste(t) => {
                    let src = RE_SOURCE.lock().ok().and_then(|g| g.clone());
                    if let (Some((sd, se, st)), Some((ve, _))) = (src, self.re_sel.clone()) {
                        if sd.seq != m.doc.seq && clean(&t) == st {
                            self.out.push(Request::CloneFromSites { vector: (m.doc.clone(), ve), insert: (sd, se) });
                            return;
                        }
                    }
                    let p = self.ed.plan_insert(&t, false); self.run_plan(p, m)
                }
                EditAction::Delete(dir) => {
                    if let Some(id) = m.info.feature {
                        if let Some(f) = self.ed.feature(id).cloned() {
                            m.delete_feature(id);
                            m.notify(format!("Removed {} {}. Undo brings it back.", if f.type0() == "primer_bind" { "primer" } else { "annotation" }, f.name.clone().unwrap_or_default()), true);
                            return;
                        }
                    }
                    let p = self.ed.plan_delete(dir); self.run_plan(p, m)
                }
                EditAction::Cut => { if let Some(t) = self.ed.selected_text(false) { self.ed.copy_payload(false); ctx.copy_text(t); let p = self.ed.plan_delete(0); self.run_plan(p, m) } }
                EditAction::Copy => if let Some(t) = self.ed.selected_text(false) {
                    let nf = self.ed.copy_payload(false).map_or(0, |c| c.features.len());
                    ctx.copy_text(t.clone());
                    m.notify(format!("Copied {} {}{}.", fmt_int(t.len()), if self.ed.doc.is_protein() { "aa" } else { "bp" }, if nf > 0 { format!(" with {} annotation{}", nf, if nf == 1 { "" } else { "s" }) } else { String::new() }), true);
                },
            },
        }
    }

    /// The edit, annotation and insert windows (drawn once a frame, by whichever pane runs first).
    fn dialogs(&mut self, ctx: &Context, m: &mut Model) {
        let pass = ctx.cumulative_pass_nr();
        if self.dialog_pass == pass { return }
        self.dialog_pass = pass;
        if let Some(d) = &mut self.edit_dialog {
            match d.show(ctx, &self.ed) {
                EditOutcome::Open => { if let Some(t) = d.toast.take() { m.notify(t, false) } }
                EditOutcome::Cancel => { self.edit_dialog = None; self.refocus_sequence(ctx); }
                EditOutcome::Apply(plan) => { self.edit_dialog = None; self.apply(&plan, m); self.refocus_sequence(ctx); }
            }
        }
        if let Some((d, id)) = &mut self.feature_dialog {
            let id = *id;
            match d.show(ctx) {
                FeatureOutcome::Open => {}
                FeatureOutcome::Cancel => { self.feature_dialog = None; self.refocus_sequence(ctx); }
                FeatureOutcome::Save(c) => {
                    self.feature_dialog = None;
                    let label = if id.is_some() { "Changed annotations".to_string() } else { format!("Added {}", c.name) };
                    self.refocus_sequence(ctx);
                    if self.ed.save_feature(id, &c).is_ok() { self.commit(m, &label); m.notify(if id.is_some() { format!("Changed {}.", c.name) } else { format!("Added {}.", c.name) }, true); }
                }
                FeatureOutcome::Delete => {
                    self.feature_dialog = None;
                    self.refocus_sequence(ctx);
                    if let Some(i) = id { let name = self.ed.feature(i).and_then(|f| f.name.clone()).unwrap_or_default(); m.delete_feature(i); m.notify(format!("Deleted {name}."), true); }
                }
            }
        }
        if let Some(d) = &mut self.insert_dialog {
            match d.show(ctx) {
                InsertOutcome::Open => {}
                InsertOutcome::Cancel => { self.insert_dialog = None; self.refocus_sequence(ctx); }
                InsertOutcome::Insert(text) => {
                    self.insert_dialog = None;
                    self.refocus_sequence(ctx);
                    if self.ed.sel.is_none() { let n = self.ed.n(); self.ed.set_sel(Some(Range { from: n, to: n })) }
                    match self.ed.plan_insert(&text, true) { Ok(Some(plan)) => { let plan = Plan { typed: false, ..plan }; self.apply(&plan, m) } Ok(None) => {} Err(e) => m.notify(e, false) }
                }
            }
        }
    }

    fn run(&mut self, ui: &mut Ui, m: &mut Model, map: bool) {
        self.sync(m);
        let ctx = ui.ctx().clone();
        self.ctx = Some(ctx.clone());
        let events = if map { let e = self.map.ui(ui, &self.ed); m.cap_note = self.map.cap_note(); e } else { self.seq.ui(ui, &self.ed) };
        if !self.dialog_open() { for e in events { self.handle(e, &ctx, m); } }
        self.dialogs(&ctx, m);
    }
}

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

pub struct MapStage(pub Rc<RefCell<Bridge>>);
pub struct SeqStage(pub Rc<RefCell<Bridge>>);

fn request(b: &mut Bridge, r: &Request, m: &mut Model) -> bool {
    let ctx = b.ctx.clone();
    match r {
        Request::InsertBases => { b.sync(m); b.insert_bases(); true }
        Request::NewAnnotation => { b.sync(m); b.new_annotation(m); true }
        Request::EditFeature(id) => { b.sync(m); b.open_feature(*id); true }
        Request::FocusSequence => { b.seq.want_focus = 4; true }
        Request::PasteText(t) => { if let Some(c) = ctx { b.sync(m); b.handle(PaneEvent::Edit(EditAction::Paste(t.clone())), &c, m); b.seq.want_focus = 4; } true }
        Request::Cut => { if let Some(c) = ctx { b.sync(m); b.handle(PaneEvent::Edit(EditAction::Cut), &c, m); } true }
        Request::DeleteSelection => { if let Some(c) = ctx { b.sync(m); b.handle(PaneEvent::Edit(EditAction::Delete(1)), &c, m); } true }
        _ => false,
    }
}

impl StagePane for MapStage {
    fn ui(&mut self, ui: &mut Ui, m: &mut Model) { self.0.borrow_mut().run(ui, m, true) }
    fn set_display(&mut self, d: &Display) { self.0.borrow_mut().display(d) }
    fn request(&mut self, r: &Request, m: &mut Model) -> bool { request(&mut self.0.borrow_mut(), r, m) }
    fn take_requests(&mut self) -> Vec<Request> { std::mem::take(&mut self.0.borrow_mut().out) }
}
impl StagePane for SeqStage {
    fn ui(&mut self, ui: &mut Ui, m: &mut Model) { self.0.borrow_mut().run(ui, m, false) }
    fn set_display(&mut self, d: &Display) { self.0.borrow_mut().display(d) }
    fn request(&mut self, r: &Request, m: &mut Model) -> bool { request(&mut self.0.borrow_mut(), r, m) }
    fn take_requests(&mut self) -> Vec<Request> { std::mem::take(&mut self.0.borrow_mut().out) }
}

/// The two panes of one document, sharing one bridge.
pub fn panes() -> (Box<dyn StagePane>, Box<dyn StagePane>) {
    let b = Bridge::shared();
    (Box::new(MapStage(b.clone())), Box::new(SeqStage(b)))
}
