//! The tools group: Primers, Protein (with its calculators), Transfer and BLAST panes of the sequence workbench, and the Cloning wizards tab.
//!
//! The four panes are not tabs of their own in the app: they are dock panes of the sequence workbench (built by another group), which
//! owns the document and the selection. So each pane draws through a [`PaneHost`], the small set of things the JS `api` objects offered
//! (`getDoc`, `getSelection`, `select`, `addFeatures`, `removeFeature`, `openDoc`, `sendSizes`, `notify` ...). The workbench implements
//! it over its own state; [`LocalHost`] implements it over an owned document for the screenshots, the tests and the standalone views.
//! The Cloning wizards are a real tab (`ViewKind::Cloning`) and read the other open tabs through `AppCtx`.
use crate::{state::AppCtx, theme::pal, view::{View, ViewKind}, widgets};
use clonebio_core::formats::{Doc, Feature};
use eframe::egui::{Margin, Ui};
use serde_json::Value;

pub mod kit;
pub mod figs;
pub mod blast;
pub mod transfer;
pub mod protein;
pub mod protein_tools;
pub mod primers;
pub mod cloning;
pub mod assay;
pub mod gateway;
pub mod demo;

/// What a pane needs from the workbench around it.
pub trait PaneHost {
    fn doc(&self) -> &Doc;
    /// The selected range `(from, to)`; `from == to` is a place between two bases.
    fn selection(&self) -> Option<(usize, usize)>;
    fn select(&mut self, from: usize, to: usize);
    fn add_features(&mut self, features: Vec<Feature>);
    fn remove_feature(&mut self, id: &Value);
    fn replace_feature(&mut self, id: &Value, features: Vec<Feature>);
    fn open_doc(&mut self, doc: Doc);
    /// Open the Structure Viewer linked to this protein (a no-op for hosts without one).
    fn show_structure(&mut self, _doc: Doc) {}
    /// Send fragment sizes to the gel (`api.sendSizes`).
    fn send_sizes(&mut self, label: String, sizes: Vec<f64>);
    fn notify(&mut self, text: &str);
    /// The other open sequences: `(tab id, name, document)`.
    fn sequences(&self) -> Vec<(u64, String, Doc)>;
    /// The Tm reaction conditions (Settings); the defaults unless the host knows better.
    fn conditions(&self) -> Value { serde_json::to_value(clonebio_core::thermo::load_conditions(None)).unwrap_or(Value::Null) }
    /// The e-mail NCBI may contact (Settings), empty when none.
    fn email(&self) -> String { String::new() }
    /// Keep a run record (PCR, wizard) with the sequence (`api.recordRun`). `quiet`: only if the sequence already keeps records. False when the host cannot.
    fn record_run(&mut self, _run: Value, _quiet: bool) -> bool { false }
}

/// A host over an owned document and, optionally, the shared `AppCtx` (toasts, opening tabs). Used by the standalone views and the tests.
pub struct LocalHost<'a> {
    pub ctx: Option<&'a mut AppCtx>,
    pub doc: &'a mut Doc,
    pub sel: &'a mut Option<(usize, usize)>,
    pub others: &'a [(u64, String, Doc)],
    pub log: &'a mut Vec<String>,
    pub sizes: &'a mut Vec<(String, Vec<f64>)>,
    pub opened: &'a mut Vec<Doc>,
}
impl PaneHost for LocalHost<'_> {
    fn doc(&self) -> &Doc { self.doc }
    fn selection(&self) -> Option<(usize, usize)> { *self.sel }
    fn select(&mut self, from: usize, to: usize) { *self.sel = Some((from, to)); }
    fn add_features(&mut self, features: Vec<Feature>) {
        let mut next = self.doc.features.iter().filter_map(|f| f.id.as_ref().and_then(|v| v.as_i64())).max().unwrap_or(0) + 1;
        for mut f in features { if f.id.is_none() { f.id = Some(Value::from(next)); next += 1; } self.doc.features.push(f); }
    }
    fn remove_feature(&mut self, id: &Value) { self.doc.features.retain(|f| f.id.as_ref() != Some(id)); }
    fn replace_feature(&mut self, id: &Value, features: Vec<Feature>) { self.remove_feature(id); self.add_features(features); }
    fn open_doc(&mut self, doc: Doc) { self.opened.push(doc.clone()); if let Some(c) = self.ctx.as_deref_mut() { c.open_doc(doc); } }
    fn send_sizes(&mut self, label: String, sizes: Vec<f64>) { self.sizes.push((label, sizes)); }
    fn notify(&mut self, text: &str) { self.log.push(text.to_string()); if let Some(c) = self.ctx.as_deref_mut() { c.toast(text); } }
    fn sequences(&self) -> Vec<(u64, String, Doc)> { self.others.to_vec() }
}

/// Scroll area with the `.pp`/`.bl` padding (`16px 20px 40px`) and a max content width; fills the stage with the page colour.
pub fn pane_page(ui: &mut Ui, id: &str, max_w: f32, add: impl FnOnce(&mut Ui)) { pane_page_at(ui, id, max_w, None, add) }
/// [`pane_page`] opened at a scroll offset (screenshots).
pub fn pane_page_at(ui: &mut Ui, id: &str, max_w: f32, scroll: Option<f32>, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui.ctx());
    ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);
    let mut area = eframe::egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
    if let Some(y) = scroll { area = area.vertical_scroll_offset(y); }
    widgets::scroll_with(ui, area, |ui| {
        eframe::egui::Frame::NONE.inner_margin(Margin { left: 20, right: 20, top: 16, bottom: 40 }).show(ui, |ui| {
            let w = ui.available_width().min(max_w);
            ui.set_max_width(w);
            ui.set_width(w);
            add(ui);
        });
    });
}

/// A pane of the workbench dock, drawn through a host.
pub trait Pane { fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost); }

/// A pane wrapped as a tab view over its own document. The workbench does not use this; the screenshot harness and tests do.
pub struct PaneView<P: Pane> { pub pane: P, pub doc: Doc, pub sel: Option<(usize, usize)>, pub others: Vec<(u64, String, Doc)>, pub log: Vec<String>, pub sizes: Vec<(String, Vec<f64>)>, pub opened: Vec<Doc> }
impl<P: Pane> PaneView<P> {
    pub fn new(pane: P, doc: Doc) -> Self { PaneView { pane, doc, sel: None, others: vec![], log: vec![], sizes: vec![], opened: vec![] } }
}
impl<P: Pane> View for PaneView<P> {
    fn title(&self) -> String { self.doc.name.clone() }
    fn icon(&self) -> crate::icons::Icon { if self.doc.circular { crate::icons::Icon::Ring } else { crate::icons::Icon::Bar } }
    fn meta(&self) -> String { format!("{} bp", crate::fmt_int(self.doc.seq.len())) }
    fn doc(&self) -> Option<&Doc> { Some(&self.doc) }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let mut host = LocalHost { ctx: Some(ctx), doc: &mut self.doc, sel: &mut self.sel, others: &self.others, log: &mut self.log, sizes: &mut self.sizes, opened: &mut self.opened };
        self.pane.ui(ui, &mut host);
    }
}

/// Register the tools with the app: the Cloning wizards tab.
pub fn register(ctx: &mut AppCtx) {
    ctx.register_view(ViewKind::Cloning, |_| Box::new(cloning::CloningView::default()));
    ctx.register_view(ViewKind::Assay, assay::make);
}
