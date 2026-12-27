//! The sequence workbench (`main:app/js/views/workbench.js` + `views.css`): one document's window. A bar with the layout switch, Find and Display, the stage
//! (map and sequence, which are views of another group and plug in through [`StagePane`]), the dock of tools along the bottom (Cuts, Digest, Primers,
//! Align, Features, History, Protein), details of what is selected, and the status bar.
//!
//! Files: `model` (state and logic, no drawing), `tables` (the `.wb-table` look), `enzyme_chips`, `site_picker`, `fragment_strip`,
//! `feature_detect`, `record_picker`.
pub mod enzyme_chips;
pub mod feature_detect;
pub mod fragment_strip;
pub mod host;
pub mod lists;
pub mod model;
pub mod prefs;
pub mod record_picker;
pub mod side;
pub mod site_picker;
pub mod tables;

use crate::{
    icons::{self, Icon},
    state::AppCtx,
    theme::{self, pal, Palette},
    view::{View, ViewKind},
    widgets::{self, ctx_item, ctx_menu, ctx_sep, dock_tab, dropdown, pill_button, scroll_area, segmented, Btn, TextInput},
};
use clonebio_core::formats::{make_doc, Doc, DocParts};
use eframe::egui::{self, pos2, vec2, Align, Area, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Modifiers, Order, Rect, RichText, Sense, Stroke, Ui, UiBuilder};
use enzyme_chips::EnzymeChips;
use feature_detect::FeatureDetect;
use model::Model;
use tables::{Cell, Col};

/// One registration line for `views::register_all`.
pub fn register(ctx: &mut AppCtx) {
    ctx.register_view(ViewKind::Sequence, |doc| Box::new(WorkbenchView::new(doc)));
}

/// A pane that has the keyboard (the sequence, the map) says so each frame it draws: its keys are not a text box, so menu commands
/// such as Undo and Select All must still run as commands and not be sent on to it as plain keys.
pub fn note_pane_keys(ctx: &egui::Context) { let pass = ctx.cumulative_pass_nr() + 1; ctx.data_mut(|d| d.insert_temp(Id::new("pane-keys"), pass)); }
/// Is a text box (not the sequence or the map) the thing with the keyboard?
pub fn typing_in_a_box(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.wants_keyboard_input() && !ctx.data(|d| d.get_temp::<u64>(Id::new("pane-keys"))).is_some_and(|p| pass <= p)
}

/// What was under the pointer when a pane was right-clicked.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum CtxTarget { #[default] Bare, Feature(i64), Site { pos: i64, name: String } }

thread_local! {
    /// What the map and sequence panes drew this frame; the workbench hangs its right-click menu on them (see `WorkbenchView::ui`).
    static PANE_RESPONSES: std::cell::RefCell<Vec<(egui::Response, CtxTarget)>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// A pane hands over its response, and what is under its pointer, for the workbench's right-click menu.
pub fn share_pane_response(r: egui::Response, under: CtxTarget) { PANE_RESPONSES.with(|v| v.borrow_mut().push((r, under))); }

/// What the map and the sequence panes (built by their own group) implement. They read and change the selection in [`Model`] (`select`,
/// `select_feature`, `visit_next_site`, `map_sites()`, `doc`, `selection`) and draw into `ui`.
pub trait StagePane {
    fn ui(&mut self, ui: &mut Ui, m: &mut Model);
    /// The Display popover's choices, given before each draw.
    fn set_display(&mut self, _d: &Display) {}
    /// A request of the workbench this pane can carry out (Insert bases, New annotation); `true` when it did.
    fn request(&mut self, _r: &Request, _m: &mut Model) -> bool { false }
    /// Requests the pane makes of the workbench (editing a primer).
    fn take_requests(&mut self) -> Vec<Request> { vec![] }
}

/// Things the workbench asks the application to do (the glue is built later; `take_requests` drains them).
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// "Show on gel": open Simulate Gel with this digest in a lane.
    SendToGel { doc_name: String, enzymes: Vec<String>, partial: bool, singles: bool },
    NewAnnotation, NewPrimer, Mutagenesis, InsertBases, Paste,
    /// Paste this text where the cursor is (what `Paste` becomes once the clipboard has been read).
    PasteText(String),
    /// Cut the selection to the clipboard.
    Cut,
    /// Delete the selected annotation, or the selected bases.
    DeleteSelection,
    /// Open the annotation window for this annotation.
    EditFeature(i64),
    /// Give the sequence the keyboard.
    FocusSequence,
    /// A stretch copied between two sites on one map was pasted between two sites on another: start the restriction cloning.
    CloneFromSites { vector: (Doc, Vec<String>), insert: (Doc, Vec<String>) },
    CopyText(String),
    /// A figure or file for the person to save (the glue opens the save window).
    SaveFile { name: String, bytes: Vec<u8>, ext: String },
    /// Double-click on a primer: open it in the Primers tab.
    EditPrimer(i64),
    /// Fragment sizes for the gel (`api.sendSizes`).
    SendSizes { label: String, sizes: Vec<f64> },
    /// A document a tool made (a product, a protein): open it in a new tab.
    OpenDoc(Doc),
    ShowStructure(Doc),
    /// A run record (PCR, wizard) to keep with the sequence in its hidden folder; `quiet` records only when the sequence already keeps records.
    RecordRun { run: serde_json::Value, quiet: bool },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Cuts, Digest, Primers, Align, Features, History, Protein, Blast, Transfer, Crispr }
impl Tab {
    pub fn label(self) -> &'static str { match self { Tab::Cuts => "Cuts", Tab::Digest => "Digest", Tab::Primers => "Primers", Tab::Align => "Align", Tab::Features => "Features", Tab::History => "History", Tab::Protein => "Protein", Tab::Blast => "BLAST", Tab::Transfer => "Transfer", Tab::Crispr => "CRISPR" } }
    /// The tabs of the dock, in order (BLAST is reached from Tools, not a tab).
    pub fn all(dna: bool) -> Vec<Tab> { if dna { vec![Tab::Cuts, Tab::Digest, Tab::Primers, Tab::Align, Tab::Features, Tab::Crispr, Tab::History, Tab::Protein] } else { vec![Tab::Features, Tab::History, Tab::Protein] } }
}

/// The choices of the Display popover that the map and the sequence read.
#[derive(Clone, Debug)]
pub struct Display { pub annotations: bool, pub primers: bool, pub translations: bool, pub spaced: bool, pub map_above: bool, pub palette: usize, pub per_row: String, pub zoom: f32 }
impl Default for Display { fn default() -> Self { Display { annotations: true, primers: true, translations: true, spaced: true, map_above: false, palette: 0, per_row: String::new(), zoom: 1.0 } } }

pub const BAR_H: f32 = 7.0 + 12.5 * 1.5 + 8.0 + 2.0 + 7.0 + 1.0;
const TABS_H: f32 = 5.0 + 13.0 * 1.5 + 6.0 + 2.0 + 5.0 + 1.0;
const STATUS_H: f32 = 5.0 + 12.0 * 1.5 + 5.0 + 1.0;

pub struct WorkbenchView {
    pub model: Model,
    /// 0 Map, 1 Map and sequence, 2 Sequence.
    pub layout: usize,
    pub split: f32,
    pub tab: Tab,
    pub dock_open: bool,
    pub dock_h: Option<f32>,
    /// A tool opened from the menu or palette asks for the dock to be at least this share of the window tall (taken on the next frame).
    pub dock_want: Option<f32>,
    pub display: Display,
    pub display_open: bool,
    pub map: Option<Box<dyn StagePane>>,
    pub sequence: Option<Box<dyn StagePane>>,
    pub requests: Vec<Request>,
    chips: EnzymeChips,
    cut_search: String,
    feat_search: String,
    fd: FeatureDetect,
    fd_open: bool,
    /// the other two folds under the Features table ("Carry annotations from another sequence", "Add annotations from a file")
    tr_open: bool,
    /// screenshot helper: open the Carry fold and press Compare once the other sequences are known
    pub demo_compare: bool,
    file_open: bool,
    card_closed: Option<String>,
    /// What the last right-click landed on (the open menu is built from it).
    ctx_target: CtxTarget,
    notice_until: Option<f64>,
    notice_seen: Option<(String, bool)>,
    pub primers: crate::views::tools::primers::PrimersPane,
    pub protein: crate::views::tools::protein::ProteinPane,
    pub transfer: crate::views::tools::transfer::TransferPane,
    pub crispr: crate::views::crispr::CrisprPane,
    pub blast: crate::views::tools::blast::BlastPane,
    /// The other open sequences, the Tm conditions and the NCBI e-mail, refreshed from the application each frame.
    others: Vec<(u64, String, Doc)>,
    conditions: serde_json::Value,
    email: String,
    /// The linter bar under the stage bar (cached checks of the open sequence).
    lint: crate::views::design::hud::LintBar,
    /// What was last written to the layout file, so it is written only when a choice changes.
    saved_prefs: serde_json::Value,
    /// The protocol card chosen in the History tab (0 is none) and the boxes typed into it.
    card_idx: usize,
    lists: lists::ListsEditor,
    side: side::Side,
    side_ctx: Option<side::SideCtx>,
    card_inputs: std::collections::BTreeMap<String, String>,
    /// The earlier states SnapGene stored in the file this sequence was opened from (read once), and the one picked in the History tab.
    sg: Option<Vec<clonebio_core::snapgene::HistoryNode>>,
    sg_sel: Option<usize>,
}

fn blank() -> Doc { make_doc(DocParts { name: Some("Untitled".into()), seq: Some(String::new()), ..Default::default() }) }

impl WorkbenchView {
    pub fn new(doc: Option<Doc>) -> Self { Self::with_dirty(doc.unwrap_or_else(blank), false) }
    pub fn with_dirty(doc: Doc, start_dirty: bool) -> Self {
        let dna = doc.molecule == "DNA";
        let layout = if dna && !doc.seq.is_empty() { 1 } else { 2 };
        let model = Model::new(doc, start_dirty);
        let mut w = WorkbenchView::build(model, layout);
        let (mut l, mut sp, mut dh, mut d) = (w.layout, w.split, w.dock_h, w.display.clone());
        let saved = prefs::load();
        prefs::apply(&saved, &mut l, &mut sp, &mut dh, &mut d, dna, !w.model.doc.seq.is_empty());
        w.layout = l; w.split = sp; w.dock_h = dh; w.display = d;
        w.saved_prefs = prefs::snapshot(w.layout, w.split, w.dock_h, &w.display);
        w
    }
    fn build(model: Model, layout: usize) -> Self {
        let (map, sequence) = crate::views::seqview::stage::panes();
        WorkbenchView { model, layout, split: 0.42, tab: Tab::Cuts, dock_open: false, dock_h: None, dock_want: None, display: Display::default(), display_open: false, map: Some(map), sequence: Some(sequence), requests: vec![],
            chips: EnzymeChips::default(), cut_search: String::new(), feat_search: String::new(), fd: FeatureDetect::default(), fd_open: false, tr_open: false, demo_compare: false, file_open: false, card_closed: None, ctx_target: CtxTarget::Bare, notice_until: None, notice_seen: None,
            primers: Default::default(), protein: Default::default(), transfer: Default::default(), crispr: Default::default(), blast: Default::default(), others: vec![], conditions: serde_json::Value::Null, email: String::new(), lint: Default::default(), saved_prefs: serde_json::Value::Null, card_idx: 0, lists: Default::default(), side: Default::default(), side_ctx: None, card_inputs: Default::default(), sg: None, sg_sel: None }
    }
    /// Screenshot helper: pick one of the SnapGene history rows.
    pub fn demo_pick_sg(&mut self, k: usize) { self.sg_sel = Some(k); }
    pub fn take_requests(&mut self) -> Vec<Request> { std::mem::take(&mut self.requests) }
    fn dna(&self) -> bool { self.model.is_dna() }

    // ---- what the menus call (`api` in the JS) ----
    /// Open a dock tab, or close the dock when its own tab is clicked again (`b.onclick`).
    pub fn click_tab(&mut self, t: Tab) { if self.dock_open && self.tab == t { self.dock_open = false; } else { self.show_tab(t); } }
    pub fn show_tab(&mut self, t: Tab) { self.tab = t; self.dock_open = true; }
    pub fn close_dock(&mut self) { self.dock_open = false; }
    pub fn set_layout(&mut self, l: usize) { self.layout = if self.dna() { l.min(2) } else { 2 }; }
    pub fn find(&mut self) { if self.layout == 0 && self.dna() { self.layout = 1; } self.model.open_find(); }
    /// Screenshot helper: select the MCS, open Primers > Design, design primers; `add` also takes the first pair onto the sequence.
    pub fn demo_design(&mut self, run: bool, add: bool) {
        if let Some(id) = self.model.doc.features.iter().find(|f| f.r#type == "misc_feature").map(|f| f.id.as_ref().and_then(|v| v.as_i64()).unwrap_or(0)) { self.model.select_feature(id); }
        self.show_tab(Tab::Primers); self.primers.sub = crate::views::tools::primers::Sub::Design;
        if run { let mut host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email }; self.primers.run_design(&host); if add { self.primers.use_first_pair(&mut host); } }
    }
    /// Screenshot helper: select the feature of type `ty` (e.g. "CDS").
    pub fn demo_select_type(&mut self, ty: &str) { if let Some(id) = self.model.doc.features.iter().find(|f| f.r#type == ty).map(|f| f.id.as_ref().and_then(|v| v.as_i64()).unwrap_or(0)) { self.model.select_feature(id); } }
    pub fn tr_open_demo(&mut self) { self.tr_open = true; }
    pub fn detect_features(&mut self) { if !self.dna() { return; } self.show_tab(Tab::Features); self.fd_open = true; let doc = self.model.doc.clone(); self.fd.detect(&doc); }
    pub fn select_all(&mut self) { self.model.select_all(); }
    pub fn undo(&mut self) -> bool { self.model.undo() }
    pub fn redo(&mut self) -> bool { self.model.redo() }
    pub fn mark_saved(&mut self) { self.model.mark_saved(); }
    pub fn rename(&mut self, name: &str) { self.model.rename(name); }
    pub fn toggle_topology(&mut self) { if let Err(m) = self.model.toggle_topology() { self.model.notify(m, false); } }
    pub fn digest_setup(&self) -> (Vec<String>, bool) { (self.model.digest.enzymes.clone(), self.model.digest.partial) }

    fn copy(&mut self, reverse: bool) -> bool {
        match self.model.selected_text() {
            Some(t) => {
                // the annotations inside the copy go in memory so pasting into another sequence brings them along
                let mut ed = crate::views::seqview::editor::Editor::new(&self.model.doc);
                ed.sel = self.model.selection.map(|(a, b)| crate::views::seqview::editor::Range { from: a, to: b });
                let nf = ed.copy_payload(reverse).map_or(0, |c| c.features.len());
                let t = if reverse { clonebio_core::dna::reverse_complement(&t) } else { t };
                self.model.notify(format!("Copied {} {}{}{}.", crate::fmt_int(t.len()), self.model.unit(), if reverse { " (reverse complement)" } else { "" }, if nf > 0 { format!(" with {} annotation{}", nf, if nf == 1 { "" } else { "s" }) } else { String::new() }), true); self.requests.push(Request::CopyText(t)); true }
            None => { self.model.notify("Select some bases first.", false); false }
        }
    }
    /// Edit > Copy Reverse Complement (0), Copy as 1-Letter (1) and 3-Letter (2) Amino Acids.
    pub fn copy_command(&mut self, which: usize) { match which { 0 => { self.copy(true); } 1 => self.copy_translation(false), _ => self.copy_translation(true) } }
    fn copy_translation(&mut self, three: bool) {
        let Some(t) = self.model.selected_text() else { self.model.notify(if self.dna() { "Select some bases first." } else { "Select some amino acids first." }, false); return };
        let aa = if self.dna() {
            // exactly a minus-strand CDS is read off the other strand
            let sel = self.model.selection;
            let minus = self.model.doc.features.iter().any(|f| f.r#type == "CDS" && f.strand < 0 && f.locations.len() == 1 && Some((f.locations[0].from, f.locations[0].to)) == sel);
            let src = if minus { clonebio_core::dna::reverse_complement(&t) } else { t };
            clonebio_core::aacodes::translate(&src, 0)
        } else { t };
        if aa.is_empty() { self.model.notify("Select at least three bases to translate.", false); return; }
        let out = if three { clonebio_core::aacodes::to_three(&aa, "") } else { aa.clone() };
        self.model.notify(format!("Copied the {} ({} aa, {}).", if self.dna() { "translation" } else { "amino acids" }, crate::fmt_int(aa.len()), if three { "3-letter" } else { "1-letter" }), false);
        self.requests.push(Request::CopyText(out));
    }

    // ---- keys ----
    fn keys(&mut self, ui: &mut Ui) {
        let typing = ui.ctx().wants_keyboard_input();
        let cmd = Modifiers::COMMAND;
        if ui.input_mut(|i| i.consume_key(cmd, Key::F)) { self.find(); }
        if ui.input_mut(|i| i.consume_key(cmd, Key::R)) { self.new_primer(); }
        // undo and redo work whenever the sequence or the map has the keyboard (they are not text boxes)
        if !typing_in_a_box(ui.ctx()) {
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)) { self.redo(); }
            else if ui.input_mut(|i| i.consume_key(cmd, Key::Z)) { self.undo(); }
        }
        if typing { return; }
        if ui.input_mut(|i| i.consume_key(cmd, Key::A)) { self.select_all(); }
        if self.dna() && ui.input(|i| !i.modifiers.any()) {
            if ui.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowDown)) { self.model.step_feature(1); }
            if ui.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp)) { self.model.step_feature(-1); }
        }
    }
}

fn at<R>(ui: &mut Ui, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    let mut c = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
    c.set_clip_rect(r.intersect(ui.clip_rect()));
    f(&mut c)
}
fn text(s: &str, size: f32, c: Color32) -> RichText { RichText::new(s).font(theme::font(size)).color(c) }
fn hline(ui: &Ui, r: Rect, y: f32, c: Color32) { ui.painter().line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(1.0_f32, c)); }

/// `.wb-bar`: padding 8px 12px, items 12px apart, a line under it.
fn bar(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    let out = Frame::NONE.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(w - 24.0);
        ui.set_min_height(33.0);
        ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(12.0, 8.0); add(ui) });
    });
    let r = out.response.rect;
    hline(ui, r, r.max.y - 0.5, p.line);
}

impl View for WorkbenchView {
    fn title(&self) -> String { self.model.doc.name.clone() }
    fn icon(&self) -> Icon { if self.model.is_protein() { Icon::Protein } else if self.model.doc.circular { Icon::Ring } else { Icon::Bar } }
    fn meta(&self) -> String { format!("{} {}", crate::fmt_int(self.model.doc.seq.len()), self.model.unit()) }
    fn topbar_meta(&self) -> String { if self.model.is_protein() { self.meta() } else { format!("{} \u{b7} {}", self.meta(), if self.model.doc.circular { "circular" } else { "linear" }) } }
    fn dirty(&self) -> bool { self.model.dirty() }
    fn doc(&self) -> Option<&Doc> { Some(&self.model.doc) }
    fn set_doc(&mut self, doc: Doc) { *self = WorkbenchView::with_dirty(doc, false); }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    // the dock is drawn here (it opens panes under the stage, which the shell's tab row cannot), so the shell draws none
    fn dock(&self) -> Option<&'static [&'static str]> { None }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.panel);
        self.conditions = ctx.tm_conditions.clone();
        self.email = ctx.ncbi_email.clone();
        self.others = ctx.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).map(|d| (t.id, t.title.clone(), d.clone()))).collect();
        if self.demo_compare { self.demo_compare = false; self.tr_open = true; let host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email }; self.transfer.compare(&host); }
        self.model.drop_stale_reads();
        // where this sequence's file is, for its notes, attachments and named versions
        self.side_ctx = match (ctx.glue.native.clone(), ctx.active) {
            (Some(n), Some(id)) => ctx.glue.files.get(&id).and_then(|f| f.path.clone()).map(|path| side::SideCtx { native: n, path, seq_id: ctx.glue.x.tab(id).seq_id.clone() }),
            _ => None,
        };
        // the person's own enzyme lists and which built-in ones are on come from the settings
        let (cl, hl) = lists::read(&ctx.glue.settings);
        if lists::lists_value(&cl) != lists::lists_value(&self.model.custom_lists) || hl != self.model.hidden_lists { self.model.custom_lists = cl; self.model.hidden_lists = hl; if !self.model.offered().iter().any(|o| o.0 == self.model.filter) { self.model.set_filter("unique6"); } }
        if let Some(ch) = self.lists.show(ui.ctx(), &self.model.custom_lists.clone(), &self.model.hidden_lists.clone()) {
            let st = &mut ctx.glue.settings["settings"];
            if !st.is_object() { *st = serde_json::json!({}); }
            match ch { lists::Change::Lists(l) => st["enzymeLists"] = lists::lists_value(&l), lists::Change::Hidden(h) => st["hiddenLists"] = serde_json::json!(h) }
        }
        self.keys(ui);
        // layout of the column: bar, stage, dock (tabs + panes), status
        let status = Rect::from_min_max(pos2(full.min.x, full.max.y - STATUS_H), full.max);
        // the design panes (CRISPR) are lists to work in: they may take more of the column, down to a sliver of map above
        let stage_min = if self.tab == Tab::Crispr { 150.0 } else { 220.0 };
        if let Some(f) = self.dock_want.take() { let want = (ui.ctx().content_rect().height() * f).round(); if self.dock_h.is_none_or(|h| h < want) { self.dock_h = Some(want); } }
        let dock_total = if self.dock_open { self.dock_h.unwrap_or(ui.ctx().content_rect().height() * 0.42).clamp(160.0, (full.height() - stage_min).max(160.0)).max(TABS_H + 60.0) } else { TABS_H };
        let dock = Rect::from_min_max(pos2(full.min.x, status.min.y - dock_total), pos2(full.max.x, status.min.y));
        let bar_r = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
        let mut stage = Rect::from_min_max(pos2(full.min.x, bar_r.max.y), pos2(full.max.x, dock.min.y));
        self.stage_bar(ui, p, bar_r);
        // the linter bar: one line of problems with the open sequence, and a fix where there is one
        if self.dna() {
            self.lint.refresh(&self.model.doc);
            if self.lint.visible() {
                let lr = Rect::from_min_size(stage.min, vec2(stage.width(), crate::views::design::hud::BAR_H));
                stage.min.y = lr.max.y;
                match self.lint.show(ui, lr) {
                    Some(crate::views::design::hud::LintAction::Select(a, b)) => { self.model.selection = Some((a as i64, b as i64)); }
                    Some(crate::views::design::hud::LintAction::Fix(clonebio_core::docheck::Fix::Domesticate { enzymes })) => {
                        crate::views::design::request_domestication(self.model.doc.clone(), enzymes);
                        ctx.glue.queue.push(crate::glue::Cmd::Cloning("domesticate"));
                    }
                    None => {}
                }
            }
        }
        self.stage(ui, ctx, p, stage);
        if self.dna() {
            let sel = self.model.selection.and_then(|(a, b)| if a == b { None } else { Some((a.max(0) as usize, b.max(0) as usize)) });
            crate::views::design::hud::selection_hud(ui, stage, &self.model.doc, sel, &self.conditions);
        }
        self.dock_ui(ui, ctx, p, dock);
        self.local_requests(ui);
        self.status_ui(ui, p, status);
        self.display_popover(ui, p, bar_r);
        // layout choices are kept between runs (only once a drag or click has finished)
        if !ui.input(|i| i.pointer.any_down()) { let now = prefs::snapshot(self.layout, self.split, self.dock_h, &self.display); if now != self.saved_prefs { prefs::save(&now); self.saved_prefs = now; } }
        // what was asked for
        ctx.status = self.model.status_text();
    }
}

impl WorkbenchView {
    // ---------------------------------------------------------------- the bar above the stage
    fn stage_bar(&mut self, ui: &mut Ui, p: &'static Palette, r: Rect) {
        ui.painter().rect_filled(r, 0.0, p.bg);
        hline(ui, r, r.max.y - 0.5, p.line);
        let inner = Rect::from_min_max(pos2(r.min.x + 14.0, r.min.y + 7.0), pos2(r.max.x - 14.0, r.max.y - 8.0));
        let pw = |t: &str, icon: bool, caret: bool| widgets::text_galley(ui.painter(), t, theme::font(12.5), p.ink).size().x + (if icon { 20.0 } else { 0.0 }) + (if caret { 17.0 } else { 0.0 }) + 26.0;
        let (find_w, disp_w) = (pw("Find", true, false), pw("Display", false, true));
        let right_w = find_w + disp_w + 10.0;
        if self.dna() {
            let seg = Rect::from_min_size(inner.min, vec2((inner.width() - right_w - 10.0).max(60.0), inner.height()));
            at(ui, seg, |ui| { let mut l = self.layout; if segmented(ui, &mut l, &["Map", "Map and sequence", "Sequence"]) { self.set_layout(l); } });
        }
        let pills = Rect::from_min_max(pos2(inner.max.x - right_w, inner.min.y), inner.max);
        at(ui, pills, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if pill_button(ui, "Find", Some(Icon::Search), false, self.model.find.open).on_hover_text("Find in the sequence (Ctrl or Cmd F)").clicked() { self.find(); }
                let d = pill_button(ui, "Display", None, true, self.display_open);
                if d.clicked() { self.display_open = !self.display_open; }
            });
        });
    }

    // ---------------------------------------------------------------- the stage
    fn stage(&mut self, ui: &mut Ui, ctx: &mut AppCtx, p: &'static Palette, r: Rect) {
        let _ = ctx;
        ui.painter().rect_filled(r, 0.0, p.panel);
        let dna = self.dna();
        let both = dna && self.layout == 1;
        let stacked = self.display.map_above || r.width() < 880.0;
        let (map_r, div_r, seq_r) = if !dna { (None, None, Some(r)) } else {
            match self.layout {
                0 => (Some(r), None, None),
                2 => (None, None, Some(r)),
                _ => if stacked {
                    let h = (r.height() * self.split).round();
                    (Some(Rect::from_min_size(r.min, vec2(r.width(), h))), Some(Rect::from_min_size(pos2(r.min.x, r.min.y + h), vec2(r.width(), 6.0))), Some(Rect::from_min_max(pos2(r.min.x, r.min.y + h + 6.0), r.max)))
                } else {
                    let w = (r.width() * self.split).round();
                    (Some(Rect::from_min_size(r.min, vec2(w, r.height()))), Some(Rect::from_min_size(pos2(r.min.x + w, r.min.y), vec2(6.0, r.height()))), Some(Rect::from_min_max(pos2(r.min.x + w + 6.0, r.min.y), r.max)))
                },
            }
        };
        if let Some(d) = div_r {
            let resp = ui.interact(d, Id::new("wb-divider"), Sense::drag());
            ui.painter().rect_filled(d, 0.0, if resp.hovered() || resp.dragged() { p.accent } else { p.line });
            if resp.hovered() { ui.ctx().set_cursor_icon(if stacked { egui::CursorIcon::ResizeVertical } else { egui::CursorIcon::ResizeHorizontal }); }
            if resp.dragged() { if let Some(pt) = resp.interact_pointer_pos() { let f = if stacked { (pt.y - r.min.y) / r.height() } else { (pt.x - r.min.x) / r.width() }; self.split = f.clamp(0.2, 0.8); } }
        }
        let _ = both;
        // the stage panes of the other group, or a quiet note until they exist
        let mut m_taken = self.map.take();
        let mut s_taken = self.sequence.take();
        if let Some(m) = m_taken.as_mut() { m.set_display(&self.display); }
        if let Some(s) = s_taken.as_mut() { s.set_display(&self.display); }
        if let Some(mr) = map_r { at(ui, mr, |ui| match m_taken.as_mut() { Some(pane) => pane.ui(ui, &mut self.model), None => placeholder(ui, p, mr, "Map") }); }
        if let Some(sr) = seq_r {
            let mut body = sr;
            if self.model.find.open { body = self.find_bar(ui, p, sr); }
            at(ui, body, |ui| match s_taken.as_mut() { Some(pane) => pane.ui(ui, &mut self.model), None => placeholder(ui, p, body, "Sequence") });
        }
        // right-click on the sequence or the map: the panes' own responses carry it (a catcher laid over them would take every click)
        for (r, under) in PANE_RESPONSES.with(|v| std::mem::take(&mut *v.borrow_mut())) {
            if r.secondary_clicked() {
                // the thing right-clicked becomes the selection, so the menu acts on it
                if let CtxTarget::Feature(id) = &under { self.model.select_feature(*id); }
                self.ctx_target = under;
            }
            self.context_menu(&r);
        }
        // what the panes ask of the workbench (double-click on a primer), and what the workbench asks of them (Insert bases, New annotation)
        for pane in [m_taken.as_mut(), s_taken.as_mut()].into_iter().flatten() { self.requests.extend(pane.take_requests()); }
        let mut rest = vec![];
        for r in std::mem::take(&mut self.requests) {
            let done = [m_taken.as_mut(), s_taken.as_mut()].into_iter().flatten().any(|pane| pane.request(&r, &mut self.model));
            if !done { rest.push(r); }
        }
        self.requests = rest;
        self.map = m_taken; self.sequence = s_taken;
        self.card(ui, p, r);
    }

    /// The find bar over the top of the sequence (`.wb-find`); returns the rest of the pane.
    fn find_bar(&mut self, ui: &mut Ui, p: &'static Palette, r: Rect) -> Rect {
        let mut used = r;
        let mut close = false;
        let mut rerun = false;
        let (mut go, mut step) = (false, 0i64);
        let out = at(ui, r, |ui| {
            let w = ui.available_width();
            let f = Frame::NONE.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let id = Id::new("wb-find-input");
                    let first = !ui.memory(|m| m.has_focus(id)) && self.model.find.query.is_empty() && !ui.memory(|m| m.data.get_temp::<bool>(id.with("seen")).unwrap_or(false));
                    if first { ui.memory_mut(|m| { m.request_focus(id); m.data.insert_temp(id.with("seen"), true); }); }
                    let enter = ui.input_mut(|i| i.key_pressed(Key::Enter));
                    let shift = ui.input(|i| i.modifiers.shift);
                    let focused = ui.memory(|m| m.has_focus(id));
                    let r = TextInput::new(&mut self.model.find.query).hint("Find bases, or type a base number…").width((w - 24.0 - 90.0 - 2.0 * 33.0 - 3.0 * 8.0 - 10.0).clamp(320.0, 520.0)).id(id).show(ui);
                    if r.changed() { rerun = true; }
                    if focused && enter { if self.model.find.hits.is_empty() { rerun = true; } else { go = true; step = if shift { -1 } else { 1 }; } }
                    if focused && ui.input(|i| i.key_pressed(Key::Escape)) { close = true; }
                    ui.label(text(&self.model.find.count, 12.0, p.muted));
                    if Btn::new("↑").size(13.0, 9.0, 2.75).show(ui).clicked() { if self.model.find.hits.is_empty() { rerun = true; } else { go = true; step = -1; } }
                    if Btn::new("↓").size(13.0, 9.0, 2.75).show(ui).clicked() { if self.model.find.hits.is_empty() { rerun = true; } else { go = true; step = 1; } }
                    if self.model.is_dna() { let mut b = self.model.find.both; if widgets::checkbox(ui, &mut b, "Both strands").clicked() { self.model.find.both = b; rerun = true; } }
                    ui.label(text("Differ in up to", 13.0, p.ink));
                    if TextInput::new(&mut self.model.find.mismatches).width(56.0).show(ui).changed() { rerun = true; }
                    ui.label(text("places", 13.0, p.ink));
                    if Btn::new("×").size(13.0, 9.0, 2.75).show(ui).clicked() { close = true; }
                });
            });
            f.response.rect
        });
        hline(ui, out, out.max.y - 0.5, p.line);
        used.min.y = out.max.y;
        if rerun { self.model.run_find(true); }
        if go { self.model.go_hit(step); }
        if close { self.model.find.open = false; }
        used
    }

    /// Details of what is selected float over the stage (`.wb-card`): a feature or a restriction site.
    fn card(&mut self, ui: &mut Ui, p: &'static Palette, stage: Rect) {
        let m = &mut self.model;
        let mut lines: Vec<(String, Vec<(String, String)>, Option<String>)> = vec![];
        if let Some(id) = m.info.feature {
            if let Some(f) = m.doc.features.iter().find(|f| model::feature_id(f) == id) {
                let n = m.n();
                let mut rows = vec![("Type".to_string(), f.r#type.clone()), ("Location".into(), clonebio_core::layout::locations_text(&f.locations.iter().map(|l| (l.from, l.to)).collect::<Vec<_>>(), n)),
                    ("Direction".into(), if f.strand > 0 { "forward" } else if f.strand < 0 { "reverse" } else { "none" }.to_string())];
                for k in f.qualifiers.keys() { if k == "translation" || k.starts_with("ApEinfo") { continue; } if let Some(v) = f.qualifiers.get(k) { rows.push((k.to_string(), v.join("; ").chars().take(300).collect())); } }
                lines.push((f.name.clone(), rows, None));
                if f.r#type == "CDS" && m.is_dna() {
                    let mut bases = String::new();
                    for l in &f.locations { let s = &m.doc.seq; let (a, b) = (l.from as usize, (l.to as usize).min(s.len())); if a <= b { bases += &s[a..b]; } else { bases += &s[a..]; bases += &s[..b]; } }
                    let bases = if f.strand < 0 { clonebio_core::dna::reverse_complement(&bases) } else { bases };
                    let prot = clonebio_core::dna::translate(&bases, 0);
                    lines.push(("Protein".into(), vec![("Length".into(), format!("{} aa", prot.trim_end_matches('*').len()))], Some(prot)));
                }
            }
        }
        if let Some((_, _)) = &m.info.site {
            let name = m.info.enzyme.clone().or_else(|| m.info.site.as_ref().map(|s| s.0.clone()));
            if let Some(e) = name.and_then(|nm| clonebio_core::enzymes::by_name(nm.split(" (").next().unwrap_or(&nm))) {
                let sites: Vec<i64> = m.scan().iter().find(|x| x.enzyme.name == e.name).map(|x| x.sites.iter().map(|s| s.cut_top).collect()).unwrap_or_default();
                let o = clonebio_core::enzymes::overhang_of(e);
                lines.push((e.name.clone(), vec![("Recognises".into(), e.site.clone()),
                    ("Ends".into(), format!("{}{}", clonebio_core::enzymes::overhang_kind(e), if o != 0 { format!(" overhang, {} nt", o.abs()) } else { String::new() })),
                    ("Cuts here".into(), format!("{} time{}", sites.len(), if sites.len() == 1 { "" } else { "s" })),
                    ("Cut after base".into(), sites.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", "))], None));
            }
        }
        let key = format!("{:?}|{:?}", m.selection, m.info);
        if self.card_closed.as_deref() == Some(&key) { return; } else if self.card_closed.is_some() && !lines.is_empty() { self.card_closed = None; }
        if lines.is_empty() { return; }
        let mut close = false; let mut copy_protein: Option<String> = None;
        Area::new(Id::new("wb-card")).order(Order::Foreground).fixed_pos(pos2(stage.max.x - 14.0 - 280.0, stage.min.y + 12.0)).show(ui.ctx(), |ui| {
            Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(14)).inner_margin(Margin::symmetric(14, 12)).shadow(theme::shadow_card()).show(ui, |ui| {
                ui.set_width(280.0 - 28.0 - 2.0);
                let x = Rect::from_min_size(pos2(ui.min_rect().max.x - 12.0, ui.min_rect().min.y - 8.0), vec2(26.0, 22.0));
                let xr = ui.interact(x, Id::new("wb-card-x"), Sense::click());
                let g = widgets::text_galley(ui.painter(), "×", theme::font(18.0), if xr.hovered() { p.ink } else { p.muted });
                ui.painter().galley(x.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
                if xr.clicked() { close = true; }
                widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("wb-card-scroll").max_height((stage.height() - 24.0 - 24.0).max(60.0)).auto_shrink([false, true]), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;   // rows are 3px apart (`.wb-card dl { gap: 3px 10px }`), added below
                    for (i, (title, rows, body)) in lines.iter().enumerate() {
                        if i > 0 { ui.add_space(16.0); hline(ui, ui.available_rect_before_wrap(), ui.cursor().min.y, p.line); ui.add_space(12.0); }
                        ui.label(RichText::new(title).font(theme::semibold(13.0)).color(p.ink));
                        ui.add_space(5.0);
                        // `dl { display: grid; grid-template-columns: auto 1fr; gap: 3px 10px }`: values line up in one column
                        let kw = rows.iter().map(|(k, _)| widgets::text_galley(ui.painter(), k, theme::font(13.0), p.muted).size().x).fold(0.0f32, f32::max);
                        for (k, v) in rows {
                            ui.add_space(3.0);
                            let vg = ui.painter().layout(v.clone(), theme::font(13.0), p.ink, (ui.available_width() - kw - 10.0).max(40.0));
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), vg.size().y.max(19.5)), Sense::hover());
                            let kg = widgets::text_galley(ui.painter(), k, theme::font(13.0), p.muted);
                            ui.painter().galley(pos2(r.min.x, r.min.y + (19.5 - kg.size().y) / 2.0), kg, Color32::PLACEHOLDER);
                            ui.painter().galley(pos2(r.min.x + kw + 10.0, r.min.y + (19.5 - vg.size().y.min(19.5)) / 2.0), vg, Color32::PLACEHOLDER);
                        }
                        if let Some(b) = body {
                            ui.add_space(6.0);
                            let shown: String = b.chars().take(400).collect();
                            ui.label(RichText::new(format!("{}{}", shown, if b.chars().count() > 400 { "…" } else { "" })).font(theme::mono(12.0)).color(p.ink));
                            if title == "Protein" {
                                ui.add_space(6.0);
                                if wide_button(ui, "Copy protein").clicked() { copy_protein = Some(b.clone()); }
                            }
                        }
                    }
                });
            });
        });
        if let Some(t) = copy_protein { let n = t.trim_end_matches('*').len(); self.requests.push(Request::CopyText(t.trim_end_matches('*').to_string())); self.model.notify(format!("Copied the protein ({n} aa)."), false); }
        if close { self.card_closed = Some(key); }
    }

    /// The right-click menu of the stage (`contextItems` in the JS), the entries that need no other dialog.
    fn context_menu(&mut self, resp: &egui::Response) {
        let key = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        let has_sel = self.model.selection.is_some_and(|(a, b)| a != b);
        let dna = self.dna();
        let mut act: Option<&'static str> = None;
        let target = self.ctx_target.clone();
        let feat = if let CtxTarget::Feature(id) = &target { self.model.doc.features.iter().find(|f| model::feature_id(f) == *id).map(|f| (f.r#type.clone(), f.strand)) } else { None };
        let protein_doc = !dna;
        ctx_menu(resp, |ui| {
            if let (CtxTarget::Feature(_), Some((ty, _))) = (&target, &feat) {
                let primer = ty == "primer_bind";
                if ctx_item(ui, if primer { "Edit primer…" } else { "Edit annotation…" }, "", true) { act = Some("editf"); }
                ctx_sep(ui);
                if ctx_item(ui, if protein_doc { "Copy its residues" } else { "Copy its sequence" }, "", true) { act = Some("copy"); }
                if dna {
                    if ctx_item(ui, "Copy its reverse complement", "", true) { act = Some("copyrc"); }
                    if ty == "CDS" {
                        if ctx_item(ui, "Copy its translation (1-letter)", "", true) { act = Some("tr1"); }
                        if ctx_item(ui, "Copy its translation (3-letter)", "", true) { act = Some("tr3"); }
                    }
                }
                ctx_sep(ui);
                if ctx_item(ui, if primer { "Delete primer" } else { "Delete annotation" }, "", true) { act = Some("delf"); }
                return;
            }
            if let CtxTarget::Site { name, .. } = &target {
                let base = name.split([' ', '*', '·']).next().unwrap_or("").to_string();
                if ctx_item(ui, "Go to this cut site", "", true) { act = Some("gosite"); }
                if ctx_item(ui, &format!("Hide {base}"), "", true) { act = Some("hidesite"); }
                return;
            }
            if has_sel {
                if ctx_item(ui, "Copy", &format!("{key} C"), true) { act = Some("copy"); }
                if ctx_item(ui, "Cut", &format!("{key} X"), true) { act = Some("cut"); }
                if dna {
                    if ctx_item(ui, "Copy reverse complement", "", true) { act = Some("copyrc"); }
                    if ctx_item(ui, "Copy translation (1-letter)", "", true) { act = Some("tr1"); }
                    if ctx_item(ui, "Copy translation (3-letter)", "", true) { act = Some("tr3"); }
                } else {
                    if ctx_item(ui, "Copy as 1-letter codes", "", true) { act = Some("tr1"); }
                    if ctx_item(ui, "Copy as 3-letter codes", "", true) { act = Some("tr3"); }
                }
            }
            if ctx_item(ui, "Paste", &format!("{key} V"), true) { act = Some("paste"); }
            ctx_sep(ui);
            if ctx_item(ui, if has_sel { "New annotation from selection…" } else { "New annotation…" }, &format!("{key} T"), true) { act = Some("annot"); }
            if dna {
                if ctx_item(ui, if has_sel { "New primer from selection…" } else { "New primer…" }, "", true) { act = Some("primer"); }
                if ctx_item(ui, "Mutagenesis primers for selection…", "", true) { act = Some("mut"); }
            }
            ctx_sep(ui);
            if ctx_item(ui, "Insert bases…", &format!("{key} I"), true) { act = Some("insert"); }
            if ctx_item(ui, "Select all", &format!("{key} A"), true) { act = Some("all"); }
            if ctx_item(ui, "Find…", &format!("{key} F"), true) { act = Some("find"); }
            if dna && ctx_item(ui, "Find known features", "", true) { act = Some("known"); }
            ctx_sep(ui);
            if ctx_item(ui, "Undo", &format!("{key} Z"), self.model.can_undo()) { act = Some("undo"); }
            if ctx_item(ui, "Redo", "", true) { act = Some("redo"); }
        });
        match act {
            Some("copy") => { self.copy(false); }
            Some("copyrc") => { self.copy(true); }
            Some("tr1") => self.copy_translation(false),
            Some("tr3") => self.copy_translation(true),
            Some("paste") => self.requests.push(Request::Paste),
            Some("cut") => self.requests.push(Request::Cut),
            Some("editf") => if let CtxTarget::Feature(id) = self.ctx_target { self.requests.push(Request::EditFeature(id)) },
            Some("delf") => self.requests.push(Request::DeleteSelection),
            Some("gosite") => if let CtxTarget::Site { pos, .. } = self.ctx_target { self.model.select(Some((pos, pos)), model::Info::default()); },
            Some("hidesite") => if let CtxTarget::Site { name, .. } = self.ctx_target.clone() { let base = name.split([' ', '*', '·']).next().unwrap_or("").to_string(); self.model.hide_enzyme(&base); },
            Some("annot") => self.requests.push(Request::NewAnnotation),
            Some("primer") => self.requests.push(Request::NewPrimer),
            Some("mut") => self.requests.push(Request::Mutagenesis),
            Some("insert") => self.requests.push(Request::InsertBases),
            Some("all") => self.select_all(),
            Some("find") => self.find(),
            Some("known") => self.detect_features(),
            Some("undo") => { self.undo(); }
            Some("redo") => { self.redo(); }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- the Display popover
    fn display_popover(&mut self, ui: &mut Ui, p: &'static Palette, bar: Rect) {
        if !self.display_open { return; }
        let mut close = false;
        let area = Area::new(Id::new("wb-pop")).order(Order::Foreground).fixed_pos(pos2(bar.max.x - 14.0 - 300.0, bar.min.y + 7.0 + 28.75 + 6.0)).show(ui.ctx(), |ui| {
            Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(14)).inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 10 }).shadow(theme::shadow_card()).show(ui, |ui| {
                ui.set_width(300.0 - 34.0);
                // `.wb-pop { max-height: min(72vh, 580px); overflow: auto }`
                let max_h = (ui.ctx().content_rect().height() * 0.72).min(580.0) - 14.0;
                widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("wb-pop-scroll").max_height(max_h).auto_shrink([false, true]), |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let group = |ui: &mut Ui, title: &str, first: bool| {
                    if !first { ui.add_space(12.0); hline(ui, ui.available_rect_before_wrap(), ui.cursor().min.y, p.line); ui.add_space(8.0); } else { ui.add_space(12.0); }
                    widgets::tracked(ui.painter(), "", theme::semibold(11.0), p.muted, 0.0);
                    widgets::section_label(ui, title);
                };
                let mut first = true;
                if self.dna() {
                    group(ui, "Shape", first); first = false;
                    let mut s = if self.model.doc.circular { 1 } else { 0 };
                    if segmented(ui, &mut s, &["Linear", "Circular"]) { self.toggle_topology(); }
                    group(ui, "Enzymes", false);
                    ui.label(text("Which enzymes", 12.0, p.muted));
                    let offered = self.model.offered();
                    let labels: Vec<&str> = offered.iter().map(|o| o.1.as_str()).collect();
                    let mut sel = offered.iter().position(|o| o.0 == self.model.filter).unwrap_or(0);
                    if dropdown(ui, "wb-filter", &mut sel, &labels) { let v = offered[sel].0.clone(); self.model.set_filter(&v); }
                    if wide_button(ui, "Manage enzyme lists…").clicked() { self.lists.open = true; }
                    widgets::checkbox(ui, &mut self.model.show_enzymes, "Show enzyme sites");
                    widgets::checkbox(ui, &mut self.model.show_alts, "Other names for the same site");
                }
                group(ui, if self.dna() { "Show" } else { "Sequence" }, first);
                widgets::checkbox(ui, &mut self.display.annotations, "Annotations");
                if self.dna() { widgets::checkbox(ui, &mut self.display.primers, "Primers"); widgets::checkbox(ui, &mut self.display.translations, "Amino acids under coding features"); }
                widgets::checkbox(ui, &mut self.display.spaced, "Space the bases in tens");
                if self.dna() { widgets::checkbox(ui, &mut self.display.map_above, "Map above the sequence"); }
                if self.dna() && self.layout != 2 {
                    group(ui, "Map", false);
                    ui.label(text("Zoom", 12.0, p.muted));
                    ui.spacing_mut().slider_width = ui.available_width();
                    ui.add(egui::Slider::new(&mut self.display.zoom, 1.0..=3.0).step_by(0.25).show_value(false));
                    for (label, what) in [("Save map as PNG", "png"), ("Save map as SVG…", "svg"), ("Save map as PDF…", "pdf")] {
                        if wide_button(ui, label).clicked() { self.export_figure(true, what); }
                    }
                }
                group(ui, "Colours and lines", false);
                ui.label(text("Annotation colours", 12.0, p.muted));
                dropdown(ui, "wb-palette", &mut self.display.palette, &["Standard", "Colour-blind safe"]);
                ui.label(text("Bases per line", 12.0, p.muted));
                TextInput::new(&mut self.display.per_row).hint("fit window").show(ui);
                for (label, what) in [("Print the sequence rows…", "print"), ("Save rows as SVG…", "svg"), ("Save rows as PDF…", "pdf")] {
                    if wide_button(ui, label).clicked() { self.export_figure(false, what); }
                }
                });
            });
        });
        // a click outside closes it (the Display button toggles it itself)
        let r = area.response.rect;
        let outside = ui.input(|i| i.pointer.any_pressed()) && ui.input(|i| i.pointer.interact_pos()).is_some_and(|pt| !r.contains(pt) && pt.y > bar.max.y);
        if outside || ui.input(|i| i.key_pressed(Key::Escape)) { close = true; }
        if close { self.display_open = false; }
    }

    // ---------------------------------------------------------------- the dock
    fn dock_ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx, p: &'static Palette, r: Rect) {
        let _ = ctx;
        ui.painter().rect_filled(r, 0.0, p.panel);
        hline(ui, r, r.min.y + 0.5, p.line);
        let tabs = Rect::from_min_size(r.min, vec2(r.width(), TABS_H));
        at(ui, Rect::from_min_size(tabs.min + vec2(12.0, 6.0), vec2(tabs.width() - 24.0 - 30.0, TABS_H - 6.0)), |ui| {
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for t in Tab::all(self.dna()).into_iter().chain((self.tab == Tab::Blast).then_some(Tab::Blast)) { if dock_tab(ui, t.label(), self.dock_open && self.tab == t).clicked() { self.click_tab(t); } }
            });
        });
        if self.dock_open {
            let x = Rect::from_min_size(pos2(tabs.max.x - 12.0 - 25.0, tabs.min.y + 6.0), vec2(25.0, 17.0 + 8.0));
            let resp = ui.interact(x, Id::new("wb-dock-x"), Sense::click());
            if resp.hovered() { ui.painter().rect_filled(x, CornerRadius::same(7), p.ink_a(8.0)); }
            icons::paint(ui.painter(), Rect::from_center_size(x.center(), vec2(11.0, 11.0)), Icon::ChevronDown, if resp.hovered() { p.ink } else { p.muted });
            if resp.on_hover_text("Hide the tools").clicked() { self.close_dock(); }
            hline(ui, tabs, tabs.max.y - 0.5, p.line);
            // the grip along the top edge
            let grip = Rect::from_min_size(pos2(r.min.x, r.min.y - 3.0), vec2(r.width(), 6.0));
            let g = ui.interact(grip, Id::new("wb-grip"), Sense::drag());
            if g.hovered() || g.dragged() { ui.painter().rect_filled(grip, 0.0, p.accent); ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical); }
            if g.dragged() { if let Some(pt) = g.interact_pointer_pos() { self.dock_h = Some((r.max.y - pt.y).max(160.0)); } }
            let body = Rect::from_min_max(pos2(r.min.x, tabs.max.y), r.max);
            at(ui, body, |ui| self.pane(ui, p));
        }
    }

    /// `figureFor` and the save buttons: the map or the rows, drawn from the document's numbers (core figures), as SVG or PDF with real text.
    /// PNG comes from `raster`; Print writes the PDF and opens it in the OS viewer.
    pub fn export_figure(&mut self, map: bool, what: &str) {
        let palette = if self.display.palette == 1 { "safe" } else { "standard" }.to_string();
        let per_row = self.display.per_row.trim().parse::<f64>().ok().map(|v| v.clamp(10.0, 500.0)).filter(|v| *v > 0.0).unwrap_or(60.0);
        let name = self.model.doc.name.clone();
        let fdoc: clonebio_core::figures::Doc = serde_json::from_value(serde_json::to_value(&self.model.doc).unwrap_or_default()).unwrap_or_else(|_| clonebio_core::figures::Doc { name: name.clone(), molecule: None, seq: String::new(), circular: false, features: vec![], extra: Default::default() });
        let (bytes, ext, stem) = if map {
            if !self.dna() { self.model.notify("Only DNA sequences have a map.", false); return }
            let sites = self.model.map_sites().into_iter().map(|s| clonebio_core::figures::SiteMark { name: s.name, pos: Some(s.pos as f64), count: Some(s.count as f64) }).collect();
            let scene = clonebio_core::figures::map_scene(&fdoc, &clonebio_core::figures::MapOpts { sites, palette, primers: self.display.primers, ..Default::default() });
            if what == "png" { match crate::raster::scene_to_png(&scene, 2.0) { Ok(b) => (b, "png", format!("{name}-map")), Err(e) => { self.model.notify(format!("Could not draw the map: {e}"), false); return } } }
            else if what == "pdf" { (clonebio_core::scene::to_pdf(&[scene]), "pdf", format!("{name}-map")) } else { (clonebio_core::scene::to_svg(&scene).into_bytes(), "svg", format!("{name}-map")) }
        } else {
            let fit = what == "svg";
            let r = clonebio_core::figures::rows_pages(&fdoc, &clonebio_core::figures::RowsOpts { per_row, group: if self.display.spaced { 10.0 } else { 0.0 }, translations: self.display.translations, palette, fit, ..Default::default() });
            if r.pages.is_empty() { self.model.notify("There is nothing to draw yet.", false); return }
            if what == "print" {
                // the pages go to a PDF that the system's own viewer opens, which has the print dialog
                let bytes = clonebio_core::scene::to_pdf(&r.pages);
                if crate::native::current().is_none() { self.requests.push(Request::SaveFile { name: format!("{name}-rows"), bytes, ext: "pdf".into() }); return }
                let path = std::env::temp_dir().join(format!("CloneBio-{}-rows.pdf", name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>()));
                match std::fs::write(&path, bytes) {
                    Ok(()) => {
                        let ok = if cfg!(target_os = "macos") { std::process::Command::new("open").arg(&path).spawn().is_ok() } else if cfg!(windows) { clonebio_host::fsutil::no_window(std::process::Command::new("explorer").arg(&path)).spawn().is_ok() } else { false };
                        self.model.notify(if ok { "Opened the pages in your PDF viewer: print from there." } else { "Could not open a PDF viewer." }, ok);
                    }
                    Err(e) => self.model.notify(format!("Could not write the pages: {e}"), false),
                }
                return;
            }
            if fit { (clonebio_core::scene::to_svg(&r.pages[0]).into_bytes(), "svg", format!("{name}-rows")) } else { (clonebio_core::scene::to_pdf(&r.pages), "pdf", format!("{name}-rows")) }
        };
        self.requests.push(Request::SaveFile { name: stem, bytes, ext: ext.into() });
    }

    /// The requests the workbench can carry out itself: the clipboard, opening a primer for editing, products as new tabs.
    fn local_requests(&mut self, ui: &mut Ui) {
        let mut keep = vec![];
        for r in std::mem::take(&mut self.requests) {
            match r {
                Request::CopyText(t) => ui.ctx().copy_text(t),
                Request::EditPrimer(id) => { self.show_tab(Tab::Primers); let host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email }; self.primers.edit_primer(&host, &serde_json::Value::from(id)); }
                Request::Paste => { let t = crate::glue::menu::system_clipboard(); if t.trim().is_empty() { self.model.notify("The clipboard has no text to paste.", false); } else { keep.push(Request::PasteText(t)); } }
                other => keep.push(other),
            }
        }
        keep.extend(std::mem::take(&mut self.requests));
        self.requests = keep;
    }
    /// Ctrl or Cmd R: a new primer from the selection.
    pub fn new_primer(&mut self) {
        if !self.dna() { return; }
        self.show_tab(Tab::Primers);
        let sel = self.model.selected_text().and_then(|t| self.model.selection.map(|(a, _)| (a.max(0) as usize, t)));
        let host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email };
        self.primers.new_primer(&host, None, None, sel);
    }

    fn pane(&mut self, ui: &mut Ui, p: &'static Palette) {
        ui.spacing_mut().item_spacing.y = 0.0;
        match self.tab {
            Tab::Cuts => self.cuts_pane(ui, p),
            Tab::Digest => self.digest_pane(ui, p),
            Tab::Features => self.features_pane(ui, p),
            Tab::History => self.history_pane(ui, p),
            Tab::Align => self.align_pane(ui, p),
            t => {
                use crate::views::tools::Pane;
                let mut host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email };
                match t {
                    Tab::Primers => self.primers.ui(ui, &mut host),
                    Tab::Protein => self.protein.ui(ui, &mut host),
                    Tab::Transfer => self.transfer.ui(ui, &mut host),
                    Tab::Crispr => self.crispr.ui(ui, &mut host),
                    _ => self.blast.ui(ui, &mut host),
                }
            }
        }
        for o in self.crispr.take_out() {
            match o {
                crate::views::crispr::Out::Primer(name, seq) => {
                    self.show_tab(Tab::Primers);
                    let host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email };
                    self.primers.new_primer(&host, Some(name), Some(seq), None);
                }
            }
        }
    }

    // ---- Cuts ----
    fn cuts_pane(&mut self, ui: &mut Ui, p: &'static Palette) {
        bar(ui, p, |ui| {
            TextInput::new(&mut self.cut_search).hint("Find an enzyme or site…").width(320.0).show(ui);
            ui.label(text("* = blocked by Dam/Dcm methylation", 12.0, p.muted));
        });
        let search = self.cut_search.trim().to_lowercase();
        let rows = self.model.cut_rows(&search);
        // widths measured on the real table with the example plasmid (its columns size to their content)
        let cols = [Col::new("Show", 65.0), Col::new("Enzyme", 83.0), Col::new("Site", 127.0), Col::new("Cuts", 59.0), Col::new("Cut after base", 131.0), Col::new("Ends", 70.0), Col::new("Sold by", 162.0), Col::new("Same site, other names", 0.0)];
        let mut tick: Option<(String, bool)> = None;
        let mut visit: Option<String> = None;
        tables::header(ui, &cols);
        scroll_area(ui, "wb-cuts", true, false, |ui| {
            if rows.is_empty() { empty(ui, p, "No enzymes to show."); }
            for r in &rows {
                let dim = if r.no_cut { Some(p.muted) } else { None };
                let mut on = r.shown;
                let mut name = Cell::text(&r.name).color(dim);
                if r.star { name = name.star(); }
                let cells = [Cell::check(&mut on, !r.no_cut), name, Cell::text(&r.site).mono().color(dim), Cell::text(&r.cuts).color(dim), Cell::text(&r.positions).color(dim), Cell::text(&r.ends).color(dim), Cell::text(&r.sold).color(dim), Cell::text(&r.others).small().color(Some(p.muted))];
                let out = tables::row(ui, &cols, false, cells);
                if out.changed { tick = Some((r.name.clone(), on)); }
                else if out.resp.clicked() && !out.on_check && !r.no_cut { visit = Some(r.name.clone()); }
                if r.star { out.resp.on_hover_text(model::BLOCK_TIP); }
            }
        });
        if let Some((n, on)) = tick { self.model.tick_enzyme(&n, on); }
        if let Some(n) = visit { self.model.visit_next_site(&n); }
    }

    // ---- Digest ----
    fn digest_pane(&mut self, ui: &mut Ui, p: &'static Palette) {
        if !self.dna() { return; }
        let result = self.model.digest_result();
        self.chips.names = self.model.digest.enzymes.clone();
        self.chips.labels = self.model.digest.enzymes.iter().filter_map(|n| model::Model::digest_chip_label(&result, n).map(|l| (n.clone(), l))).collect();
        // `.dg-bar`: the chip box, 320 to 640 wide
        let mut changed = false;
        let w = ui.available_width().min(ui.clip_rect().right() - ui.cursor().min.x);
        let out = Frame::NONE.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| { ui.set_width(w - 24.0); changed = self.chips.show(ui, "dg-chips", (w - 24.0).clamp(320.0, 640.0)); });
        hline(ui, out.response.rect, out.response.rect.max.y - 0.5, p.line);
        if changed { self.model.digest.enzymes = self.chips.names.clone(); }
        let result = if changed { self.model.digest_result() } else { result };
        let mut send = false;
        bar(ui, p, |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            widgets::checkbox(ui, &mut self.model.digest.partial, "Partial digest");
            widgets::checkbox(ui, &mut self.model.digest.singles, "Also put each enzyme alone on the gel");
            if Btn::new("Show on gel").primary().show(ui).on_hover_text("Open Simulate Gel with this digest in a lane").clicked() { send = true; }
        });
        if send {
            match self.model.gel_setup() {
                Ok((doc_name, enzymes, partial, singles)) => self.requests.push(Request::SendToGel { doc_name, enzymes, partial, singles }),
                Err(m) => self.model.notify(m, false),
            }
        }
        let notes = self.model.digest_notes(&result);
        if !notes.is_empty() {
            Frame::NONE.inner_margin(Margin::symmetric(14, 0)).show(ui, |ui| { for n in &notes { ui.add_space(6.0); ui.label(text(n, 12.0, p.muted)); } ui.add_space(6.0); });
        }
        let n = self.model.n();
        let cols = [Col::new("#", 44.0), Col::new("Size (bp)", 120.0), Col::new("Position", 205.0), Col::new("Left end", 250.0), Col::new("Right end", 250.0), Col::new("Methylation", 0.0)];
        tables::header(ui, &cols);
        let mut picked: Option<usize> = None;
        let selected = self.model.selection;
        let explain = self.model.explain(&result);
        scroll_area(ui, "wb-digest", true, false, |ui| {
            let flags_at = |pos: i64| result.cuts.iter().find(|c| c.pos == pos).map(|c| c.flags.clone()).unwrap_or_default();
            for f in &result.fragments {
                let end = |enz: &Option<String>, e: &Option<clonebio_core::digest::End>| match (enz, e) {
                    (Some(nm), Some(e)) => format!("{} · {}", nm, if e.kind == "blunt" { "blunt".to_string() } else { format!("{} {} nt{}", e.kind, e.nt, if e.bases.is_empty() { String::new() } else { format!(" ({})", e.bases) }) }),
                    _ => "molecule end".to_string(),
                };
                let mut flags: Vec<String> = flags_at(f.from); for x in flags_at(f.to) { if !flags.contains(&x) { flags.push(x); } }
                let uncut = f.uncut == Some(true);
                let pos = if uncut { "not cut".to_string() } else { clonebio_core::layout::range_text(f.from, if f.to == 0 { n } else { f.to }, n) };
                let (l, rr) = if uncut { (String::new(), String::new()) } else { (end(&f.left_enzyme, &f.left_end), end(&f.right_enzyme, &f.right_end)) };
                let me = if f.from == f.to { Some((0, n)) } else { Some((f.from, if f.to == 0 { n } else { f.to })) };
                let sel = !uncut && selected == me;
                let muted = |s: &str| if s == "molecule end" { Some(p.muted) } else { None };
                let cells = [Cell::text(&f.id.to_string()), Cell::text(&format!("{}{}", crate::fmt_int(f.length.max(0) as usize), if f.linearised == Some(true) { " (opened circle)" } else { "" })), Cell::text(&pos),
                    Cell::text(&l).color(muted(&l)), Cell::text(&rr).color(muted(&rr)), Cell::text(&flags.join(", ")).color(Some(p.error)).bold()];
                if tables::row(ui, &cols, sel, cells).resp.clicked() && !uncut { picked = Some(f.id); }
            }
            let total: i64 = result.fragments.iter().map(|f| f.length).sum();
            let k = result.fragments.len();
            ui.add_space(8.0);
            Frame::NONE.inner_margin(Margin::symmetric(12, 0)).show(ui, |ui| ui.label(text(&format!("{} fragment{}{}", k, if k == 1 { "" } else { "s" }, if result.partial { String::new() } else { format!(" · total {} bp", crate::fmt_int(total.max(0) as usize)) }), 12.0, p.muted)));
            if let Some(ex) = &explain {
                ui.add_space(6.0);
                egui::CollapsingHeader::new(RichText::new("How this was worked out").font(theme::font(13.0)).color(p.ink)).id_salt("dg-explain").show(ui, |ui| {
                    Frame::NONE.inner_margin(Margin::symmetric(12, 0)).show(ui, |ui| ui.label(text(ex, 13.0, p.ink)));
                });
            }
        });
        if let Some(id) = picked { self.model.select_fragment(id); }
    }

    // ---- Features ----
    fn features_pane(&mut self, ui: &mut Ui, p: &'static Palette) {
        bar(ui, p, |ui| {
            TextInput::new(&mut self.feat_search).hint("Find an annotation…").width(320.0).show(ui);
            ui.label(text(&self.model.feature_count_text(), 12.0, p.muted));
        });
        let any_open = self.fd_open || self.tr_open || self.file_open;
        let tools_h = if self.dna() { if any_open { (ui.available_height() * 0.55).max(120.0) } else { 36.5 * 3.0 } } else { 0.0 };
        let list_h = (ui.available_height() - tools_h).max(40.0);
        let rows = self.model.feature_rows(&self.feat_search.trim().to_lowercase());
        let cols = [Col::new("Name", 0.0), Col::new("Type", 170.0), Col::new("Location", 230.0), Col::new("Length", 110.0), Col::new("Direction", 110.0)];
        let sel = self.model.info.feature;
        let mut picked = None;
        let top = ui.cursor().min;
        at(ui, Rect::from_min_size(top, vec2(ui.available_width(), list_h)), |ui| {
            tables::header(ui, &cols);
            scroll_area(ui, "wb-features", true, false, |ui| {
                if rows.is_empty() { empty(ui, p, if self.model.doc.features.is_empty() { "This sequence has no annotations." } else { "No annotations match." }); }
                for r in &rows {
                    let mut c0 = Cell::text(&r.name);
                    c0 = c0.swatch(parse_colour(r.colour.as_deref()));
                    let cells = [c0, Cell::text(&r.kind), Cell::text(&r.location), Cell::text(&r.length), Cell::text(r.direction)];
                    if tables::row(ui, &cols, sel == Some(r.id), cells).resp.clicked() { picked = Some(r.id); }
                }
            });
        });
        // Home, End, PageUp and PageDown walk the list (Up and Down step through the annotations already)
        if !ui.ctx().wants_keyboard_input() && !rows.is_empty() {
            let at_now = rows.iter().position(|r| Some(r.id) == sel);
            let (home, end, up, down) = ui.input(|i| (i.key_pressed(Key::Home), i.key_pressed(Key::End), i.key_pressed(Key::PageUp), i.key_pressed(Key::PageDown)));
            let go = if home { Some(0) } else if end { Some(rows.len() - 1) } else if up { Some(at_now.map_or(0, |i| i.saturating_sub(10))) } else if down { Some(at_now.map_or(0, |i| (i + 10).min(rows.len() - 1))) } else { None };
            if let Some(i) = go { picked = Some(rows[i].id); }
        }
        if let Some(id) = picked { self.model.select_feature(id); }
        if self.dna() {
            let tr = Rect::from_min_size(pos2(ui.max_rect().min.x, ui.max_rect().max.y - tools_h), vec2(ui.max_rect().width(), tools_h));
            ui.painter().rect_filled(tr, 0.0, p.panel);
            hline(ui, tr, tr.min.y + 0.5, p.line);
            at(ui, tr, |ui| {
                // `.wb-tool`: a summary row (▸ / ▾, semibold 13px), a rule under it when open, the content below; all in one scroll area
                let fold = |ui: &mut Ui, label: &str, open: &mut bool, last: bool| -> bool {
                    let w = ui.available_width();
                    let (sr, resp) = ui.allocate_exact_size(vec2(w, 36.5), Sense::click());
                    if resp.hovered() { ui.painter().rect_filled(sr, 0.0, p.hover); }
                    let c = pos2(sr.min.x + 12.0 + 4.0, sr.center().y);
                    let tri = if *open { vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)] } else { vec![c + vec2(-2.5, -4.0), c + vec2(-2.5, 4.0), c + vec2(3.0, 0.0)] };
                    ui.painter().add(egui::Shape::convex_polygon(tri, p.muted, Stroke::NONE));
                    let g = widgets::text_galley(ui.painter(), label, theme::semibold(13.0), p.ink);
                    ui.painter().galley(pos2(sr.min.x + 12.0 + 11.0 + 8.0, sr.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                    if resp.clicked() { *open = !*open; }
                    if *open { hline(ui, sr, sr.max.y - 0.5, p.line); } else if !last { hline(ui, sr, sr.max.y - 0.5, p.line); }
                    *open
                };
                let doc = self.model.doc.clone();
                let mut add = None;
                let mut fd_open = self.fd_open; let mut tr_open = self.tr_open; let mut file_open = self.file_open;
                scroll_area(ui, "wb-tools", true, false, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if fold(ui, "Find known features", &mut fd_open, false) {
                        Frame::NONE.inner_margin(Margin::symmetric(12, 0)).show(ui, |ui| { add = self.fd.show(ui, &doc); });
                        hline(ui, ui.min_rect(), ui.min_rect().max.y - 0.5, p.line);
                    }
                    if fold(ui, "Carry annotations from another sequence", &mut tr_open, false) {
                        let mut host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email };
                        Frame::NONE.inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 8 }).show(ui, |ui| { self.transfer.transfer_ui(ui, &mut host); });
                        hline(ui, ui.min_rect(), ui.min_rect().max.y - 0.5, p.line);
                    }
                    if fold(ui, "Add annotations from a file", &mut file_open, true) {
                        let mut host = host::WbHost { model: &mut self.model, requests: &mut self.requests, others: &self.others, conditions: &self.conditions, email: &self.email };
                        Frame::NONE.inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 8 }).show(ui, |ui| { self.transfer.file_ui(ui, &mut host); });
                    }
                });
                self.fd_open = fd_open; self.tr_open = tr_open; self.file_open = file_open;
                if let Some(f) = add { if !f.is_empty() { self.model.add_features(f, "Changed annotations"); let d = self.model.doc.clone(); let msg = std::mem::take(&mut self.fd.message); self.fd.detect(&d); self.fd.message = msg; } }
            });
        }
    }

    // ---- History ----
    fn history_pane(&mut self, ui: &mut Ui, p: &'static Palette) {
        if self.sg.is_none() { self.sg = Some(clonebio_core::snapgene::history_of_doc(&self.model.doc).into_iter().filter(|n| n.child.is_some() || n.has_data).collect()); } // the newest node with no stored data is the file's own current state
        let sg: Vec<clonebio_core::snapgene::HistoryNode> = self.sg.clone().unwrap_or_default();
        bar(ui, p, |ui| { ui.label(text("Everything done to this sequence. Click a row from this session to go back to that point; the whole record is saved in GenBank and EMBL files and read back when they are opened again.", 12.0, p.muted)); });
        if let Some(h) = self.sg_sel.and_then(|k| sg.get(k)) {
            let name = format!("{} (history {})", self.model.doc.name, h.id);
            let (mut open, mut cmp) = (false, false);
            bar(ui, p, |ui| {
                ui.label(text(&format!("{} from SnapGene{}", name, h.comment.as_deref().map(|c| format!(" · {c}")).unwrap_or_default()), 12.0, p.ink).strong());
                open = Btn::new("Open this version").show(ui).clicked();
                cmp = Btn::new("Compare with now").show(ui).clicked();
            });
            match &h.doc {
                Some(d) if open => { let mut d = d.clone(); d.name = name; self.requests.push(Request::OpenDoc(d)); }
                Some(d) if cmp => {
                    let conv = |x: &Doc| serde_json::from_value::<clonebio_core::edit::Document>(serde_json::to_value(x).unwrap_or_default()).unwrap_or_default();
                    let r = clonebio_core::docdiff::diff(&conv(d), &conv(&self.model.doc), None);
                    let msg = if r.same { "No difference from this version.".to_string() } else { format!("Since this version: {}", r.lines.iter().take(3).cloned().collect::<Vec<_>>().join("; ")) };
                    self.model.notify(msg, true);
                }
                None if open || cmp => self.model.notify("SnapGene did not store the sequence of this earlier state in the file, so it cannot be opened.", false),
                _ => {}
            }
        }
        let cols = [Col::new("#", 50.0), Col::new("Change", 0.0), Col::new("Time", 110.0), Col::new("Length", 130.0), Col::new("Annotations", 130.0)];
        tables::header(ui, &cols);
        let (mut go, mut pick) = (None, None);
        let unit = if self.model.doc.molecule == "protein" { "aa" } else { "bp" };
        scroll_area(ui, "wb-history", true, false, |ui| {
            for i in (0..self.model.history.len()).rev() {
                let h = &self.model.history[i];
                let cur = i == self.model.hist_at;
                let mut label = Cell::text(&format!("{}{}", h.label, if cur { " (now)" } else { "" }));
                if cur { label = label.bold(); }
                let cells = [Cell::text(&(i + 1).to_string()), label, Cell::text(&model::clock(h.at)), Cell::text(&format!("{} {}", crate::fmt_int(h.doc.seq.len()), if h.doc.molecule == "protein" { "aa" } else { "bp" })), Cell::text(&h.doc.features.len().to_string())];
                if tables::row(ui, &cols, cur, cells).resp.clicked() { go = Some(i); self.sg_sel = None; }
            }
            // the earlier states SnapGene kept in the file: older than everything above, newest first like the rows above them
            for (k, h) in sg.iter().enumerate().rev() {
                let op = if h.operation.is_empty() || h.operation == "invalid" { "Earlier state".to_string() } else { h.operation.clone() };
                let cur = self.sg_sel == Some(k);
                let len = h.doc.as_ref().map(|d| d.seq.len()).or(h.seq_len).map(|l| format!("{} {unit}", crate::fmt_int(l))).unwrap_or_default();
                let ann = h.doc.as_ref().map(|d| d.features.len().to_string()).unwrap_or_else(|| "–".into());
                let cells = [Cell::text(&format!("SG {}", h.id)), Cell::text(&format!("{op} · from SnapGene")), Cell::text(h.modified.as_deref().unwrap_or("")), Cell::text(&len), Cell::text(&ann)];
                if tables::row(ui, &cols, cur, cells).resp.clicked() { pick = Some(k); }
            }
            if self.dna() { self.protocol_card(ui, p); }
            self.side_ui(ui, p);
        });
        if let Some(i) = go { self.model.goto(i); }
        if let Some(k) = pick { self.sg_sel = Some(k); }
    }

    /// `addAligned` and the Align tab: reads lined up under this sequence, on the map and under the rows.
    pub fn show_reads(&mut self, reads: &[(String, String)]) -> usize {
        let added = self.model.add_reads(reads);
        if added > 0 { self.show_tab(Tab::Align); if self.layout == 0 { self.layout = 1; } self.model.notify(format!("Aligned {added} sequence{} to {}.", if added == 1 { "" } else { "s" }, self.model.doc.name), true); }
        added
    }

    fn align_pane(&mut self, ui: &mut Ui, p: &'static Palette) {
        bar(ui, p, |ui| {
            if !self.model.reads.is_empty() && Btn::new("Remove all").show(ui).clicked() { self.model.reads.clear(); self.model.reads_gen += 1; }
            ui.label(text("Reads are lined up under this sequence. Use \"Show under\" in an alignment of reads, or open reads from Tools.", 12.0, p.muted));
        });
        if self.model.reads.is_empty() { empty(ui, p, "No aligned sequences yet. Align reads in Tools, then choose Show under this sequence."); return }
        let (mut del, mut up, mut down, mut toggled) = (None, None, None, false);
        let count = self.model.reads.len();
        scroll_area(ui, "wb-reads", true, false, |ui| {
            for (i, r) in self.model.reads.iter_mut().enumerate() {
                Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 8)).outer_margin(Margin::symmetric(14, 3)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if widgets::checkbox(ui, &mut r.visible, &r.name).changed() { toggled = true; }
                        let t = &r.track;
                        ui.label(text(&format!("{}bases {}–{}", if r.reversed { "reverse strand · " } else { "" }, crate::fmt_int(t.covered[0] + 1), crate::fmt_int(t.covered[1])), 12.0, p.muted));
                        let pct = if t.matches + t.mismatches > 0 { (t.matches as f64 / (t.matches + t.mismatches) as f64 * 1000.0).round() / 10.0 } else { 0.0 };
                        ui.label(text(&format!("{pct}% identical"), 12.0, if pct >= 98.0 { Color32::from_rgb(0x16, 0xa3, 0x4a) } else if pct >= 90.0 { p.ink } else { p.error }).strong());
                        ui.label(text(&format!("{} differ · {} missing · {} extra", t.mismatches, t.deletions, t.insertions), 12.0, p.muted));
                        if i > 0 && Btn::new("↑").show(ui).clicked() { up = Some(i); }
                        if i + 1 < count && Btn::new("↓").show(ui).clicked() { down = Some(i); }
                        if Btn::new("×").show(ui).clicked() { del = Some(i); }
                    });
                });
            }
        });
        if let Some(i) = del { self.model.reads.remove(i); toggled = true; }
        if let Some(i) = up { self.model.reads.swap(i - 1, i); toggled = true; }
        if let Some(i) = down { self.model.reads.swap(i, i + 1); toggled = true; }
        if toggled { self.model.reads_gen += 1; }
    }

    /// Notes, attachments and named versions kept beside the file (`renderSide`, `renderVersions`).
    fn side_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        let c = self.side_ctx.clone();
        self.side.refresh(c.as_ref());
        ui.add_space(10.0);
        hline(ui, ui.available_rect_before_wrap(), ui.cursor().min.y, p.line);
        Frame::NONE.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.label(text("Notes, attachments and versions", 13.0, p.ink).strong());
            let Some(c) = c else { ui.label(text("Save this sequence to a file to keep notes, files and named versions with it.", 12.0, p.muted)); return };
            ui.label(text(&self.side.ident.clone(), 12.0, p.muted));
            ui.horizontal(|ui| {
                if Btn::new("Attach a file…").show(ui).clicked() { self.side.attach(&c); }
            });
            ui.horizontal(|ui| {
                let mut note = std::mem::take(&mut self.side.note);
                TextInput::new(&mut note).hint("Write a note about this sequence…").show(ui);
                let go = Btn::new("Add note").show(ui).clicked();
                if go && !note.trim().is_empty() && self.side.add_note(&c, note.trim()) { note.clear(); }
                self.side.note = note;
            });
            ui.horizontal(|ui| {
                let mut name = std::mem::take(&mut self.side.version_name);
                TextInput::new(&mut name).hint("Name this version…").show(ui);
                if Btn::new("Save version").show(ui).clicked() {
                    if name.trim().is_empty() { self.side.message = Some("Give this version a name first.".into()); }
                    else if self.side.save_version(&c, name.trim(), &self.model.doc) { name.clear(); self.side.message = Some("Saved the version.".into()); }
                }
                self.side.version_name = name;
            });
            if let Some(m) = self.side.message.clone() { ui.label(text(&m, 12.0, p.muted)); }
            let items = self.side.items.clone();
            if items.is_empty() { ui.label(text("Nothing attached yet. Notes, files and versions are kept in a hidden folder beside this file.", 12.0, p.muted)); }
            let mut act: Option<(&'static str, String)> = None;
            for it in &items {
                let kind = it["kind"].as_str().unwrap_or("");
                let id = it["id"].as_str().unwrap_or("").to_string();
                let when = it["created"].as_str().unwrap_or("").replace('T', " ");
                Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let (label, body) = match kind {
                            "attachment" => ("File", format!("{} · {} KB", it["label"].as_str().or(it["fileName"].as_str()).unwrap_or(""), crate::fmt_int((it["size"].as_f64().unwrap_or(0.0) / 1024.0).round() as usize))),
                            "note" => ("Note", it["text"].as_str().unwrap_or("").chars().take(600).collect()),
                            "version" => ("Version", format!("{} · {} bp · {} annotations", it["name"].as_str().unwrap_or(""), crate::fmt_int(it["length"].as_f64().unwrap_or(0.0) as usize), it["features"].as_f64().unwrap_or(0.0))),
                            "history" => ("Steps", "saved steps".to_string()),
                            _ => ("Run", it["tool"].as_str().unwrap_or("recorded").to_string()),
                        };
                        ui.label(text(label, 12.0, p.muted).strong());
                        ui.label(text(&body, 12.5, p.ink));
                        ui.label(text(&when, 11.5, p.muted));
                        if kind == "attachment" {
                            if Btn::new("Open").show(ui).clicked() { act = Some(("open", id.clone())); }
                            if Btn::new("Save a copy…").show(ui).clicked() { act = Some(("copy", id.clone())); }
                            if Btn::new("Remove…").show(ui).clicked() { act = Some(("remove", id.clone())); }
                        }
                        if kind == "version" && Btn::new("Restore").show(ui).clicked() { act = Some(("restore", id.clone())); }
                    });
                });
            }
            if let Some((a, id)) = act {
                match a {
                    "open" => self.side.open_attachment(&c, &id),
                    "copy" => self.side.save_copy(&c, &id),
                    "remove" => self.side.remove(&c, &id),
                    _ => if let Some(d) = self.side.read_version(&c, &id) {
                        let name = items.iter().find(|i| i["id"] == id.as_str()).and_then(|i| i["name"].as_str()).unwrap_or("version").to_string();
                        let mut next = self.model.doc.clone();
                        next.seq = d.seq; next.features = d.features; next.circular = d.circular;
                        self.model.commit(next, &format!("Restored version \"{name}\""));
                        self.model.notify(format!("Restored \"{name}\". Undo brings back what was here."), true);
                    },
                }
            }
        });
    }

    /// "Protocol card": amounts worked out from this sequence as it is now (core `protocol`); generic starting points, not a kit sheet.
    fn protocol_card(&mut self, ui: &mut Ui, p: &'static Palette) {
        let cards = clonebio_core::protocol::cards();
        let cards = cards.as_array().cloned().unwrap_or_default();
        ui.add_space(8.0);
        Frame::NONE.inner_margin(Margin::symmetric(12, 4)).show(ui, |ui| {
            ui.label(text("Protocol card", 13.0, p.ink).strong());
            let mut labels = vec!["choose a card…".to_string()];
            labels.extend(cards.iter().map(|c| c["title"].as_str().unwrap_or("").replace("{name}", "this sequence")));
            let refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            dropdown(ui, "wb-card-pick", &mut self.card_idx, &refs);
            ui.label(text("Amounts are worked out from this sequence as it is now. Generic starting points, not a kit sheet.", 12.0, p.muted));
            let Some(card) = self.card_idx.checked_sub(1).and_then(|i| cards.get(i)) else { return };
            let mut vals = serde_json::Map::new();
            for inp in card["inputs"].as_array().cloned().unwrap_or_default() {
                let key = inp["key"].as_str().unwrap_or("").to_string();
                let label = format!("{}{}", inp["label"].as_str().unwrap_or(""), inp["unit"].as_str().map(|u| format!(" ({u})")).unwrap_or_default());
                ui.label(text(&label, 12.0, p.muted));
                let buf = self.card_inputs.entry(format!("{}:{}", card["id"].as_str().unwrap_or(""), key)).or_default();
                TextInput::new(buf).show(ui);
                let t = buf.trim();
                if t.is_empty() { continue }
                if inp["type"] == "number" { if let Ok(v) = t.replace(',', "").parse::<f64>() { vals.insert(key, serde_json::json!(v)); } } else { vals.insert(key, serde_json::Value::String(t.to_string())); }
            }
            let docv = serde_json::to_value(&self.model.doc).unwrap_or_default();
            let shown = clonebio_core::protocol::context(&docv, Some(&serde_json::Value::Object(vals))).and_then(|c| clonebio_core::protocol::render(card, &c));
            match shown {
                Ok(r) => {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&r.text).font(theme::mono(12.5)).color(p.ink));
                    if Btn::new("Copy").show(ui).clicked() { self.requests.push(Request::CopyText(r.text.clone())); self.model.notify("Copied the protocol card.", true); }
                }
                Err(e) => { ui.label(text(&if e.code == "MISSING_FIELD" { format!("Fill in the boxes above: this card needs \"{}\".", e.field.clone().unwrap_or_default()) } else { e.message.clone() }, 12.5, p.muted)); }
            }
        });
    }

    // ---------------------------------------------------------------- the status bar
    fn status_ui(&mut self, ui: &mut Ui, p: &'static Palette, r: Rect) {
        ui.painter().rect_filled(r, 0.0, p.panel);
        hline(ui, r, r.min.y + 0.5, p.line);
        // a notice shows for a while, then the selection's details come back
        let now = ui.input(|i| i.time);
        // every new notice (even one that follows another closely) gets its whole 4.5 seconds
        if self.model.notice.is_some() && self.notice_seen != self.model.notice { self.notice_seen = self.model.notice.clone(); self.notice_until = Some(now + 4.5); }
        if self.model.notice.is_none() { self.notice_seen = None; }
        if let Some(t) = self.notice_until { if now > t { self.model.notice = None; self.notice_until = None; } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(500)); } }
        let (txt, warn) = match &self.model.notice { Some((m, w)) => (m.clone(), *w), None => (self.model.status_text(), false) };
        let g = widgets::ellipsis(ui.painter(), &txt, if warn { theme::semibold(12.0) } else { theme::font(12.0) }, if warn { p.error } else { p.muted }, r.width() - 28.0);
        ui.painter().galley(pos2(r.min.x + 14.0, r.center().y - g.size().y / 2.0 + 0.5), g, Color32::PLACEHOLDER);
        // the melting-temperature method, on hover
        let tip = if self.model.notice.is_none() { self.model.status_tip() } else { String::new() };
        if !tip.is_empty() { ui.interact(r, Id::new("wb-status-tip"), Sense::hover()).on_hover_text(tip); }
    }
}

/// A `.wb-btn` in the Display popover: the width of the popover.
fn wide_button(ui: &mut Ui, label: &str) -> egui::Response { Btn::new(label).min_width(ui.available_width()).show(ui) }

fn placeholder(ui: &mut Ui, p: &Palette, r: Rect, what: &str) {
    let g = widgets::text_galley(ui.painter(), what, theme::font(13.0), p.muted);
    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
}
fn empty(ui: &mut Ui, p: &Palette, msg: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0 * 1.5 + 48.0), Sense::hover());
    let g = widgets::text_galley(ui.painter(), msg, theme::font(13.0), p.muted);
    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
}
/// A colour from a file goes into a style, so only `#rgb`, `#rrggbb` and plain colour words pass (`safeColour`); anything else is grey.
pub fn parse_colour(c: Option<&str>) -> Color32 {
    let grey = Color32::from_rgb(0xb8, 0xbe, 0xc6);
    let Some(s) = c else { return grey };
    let h = s.strip_prefix('#').unwrap_or("");
    let v = |i: usize, w: usize| u8::from_str_radix(&h[i..i + w], 16).ok();
    match h.len() {
        6 if h.is_ascii() => match (v(0, 2), v(2, 2), v(4, 2)) { (Some(r), Some(g), Some(b)) => Color32::from_rgb(r, g, b), _ => grey },
        3 if h.is_ascii() => match (v(0, 1), v(1, 1), v(2, 1)) { (Some(r), Some(g), Some(b)) => Color32::from_rgb(r * 17, g * 17, b * 17), _ => grey },
        _ => grey,
    }
}

/// The selection read in the frame of the nearest coding sequence (overlapping it, or within 60 bases of it), so DNA added next to a gene can be
/// checked for staying in frame. Codons follow the gene's own frame and direction. Returns the gene's name and the amino acids.
pub fn in_frame(doc: &Doc, from: i64, to: i64) -> Option<(String, String)> {
    let mut best: Option<(&clonebio_core::formats::Feature, i64, i64, i64)> = None;
    for f in &doc.features {
        if f.r#type != "CDS" || f.locations.is_empty() || f.locations.iter().any(|l| l.from > l.to) { continue; }
        let lo = f.locations.iter().map(|l| l.from).min()?; let hi = f.locations.iter().map(|l| l.to).max()?;
        let gap = if to <= lo { lo - to } else if from >= hi { from - hi } else { 0 };
        if gap <= 60 && best.is_none_or(|b| gap < b.1) { best = Some((f, gap, lo, hi)); }
    }
    let (f, _, lo, hi) = best?;
    let anchor = if f.strand < 0 { hi } else { lo };
    let b0 = from + ((anchor - from) % 3 + 3) % 3;
    let codons = (to - b0).div_euclid(3);
    if codons < 1 { return None; }
    let seg = doc.seq.get(b0 as usize..(b0 + 3 * codons) as usize)?;
    let seg = if f.strand < 0 { clonebio_core::dna::reverse_complement(seg) } else { seg.to_string() };
    Some((f.name.clone(), clonebio_core::dna::translate(&seg, 0)))
}
