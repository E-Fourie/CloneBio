//! The `View` trait: what a tab shows. Every screen of the app (sequence workbench, gel, cell counter, alignment, cloning wizards,
//! gel image editor, trace viewer ...) is one `impl View`. See `docs/rust-rewrite/ui/BUILDING-VIEWS.md`.
use crate::{icons::Icon, state::AppCtx};
use clonebio_core::formats::Doc;
use eframe::egui::Ui;

/// The kinds of tab, in the order the sidebar's Tools list shows them (the first five) and then documents.
/// Matches `ITEM_ICON` in app.js, which picks the sidebar icon from what the tab holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewKind { Sequence, Gel, GelImage, Cells, Align, Cloning, Trace, Sanger, Bam, Structure, Assay }

impl ViewKind {
    /// Sidebar label of the Tools button and of the command palette entry.
    pub fn tool_label(self) -> &'static str {
        match self { ViewKind::Gel => "Simulate Gel", ViewKind::GelImage => "Gel Image Editor", ViewKind::Cells => "Cell Counter",
            ViewKind::Align => "Alignment", ViewKind::Cloning => "Cloning wizards", ViewKind::Sequence => "Sequence", ViewKind::Trace => "Trace", ViewKind::Sanger => "Sanger Reads", ViewKind::Bam => "Reads from a BAM file", ViewKind::Structure => "Structure Viewer", ViewKind::Assay => "Assay design" }
    }
    pub fn icon(self) -> Icon {
        match self { ViewKind::Gel => Icon::Gel, ViewKind::GelImage => Icon::GelImg, ViewKind::Cells => Icon::Cells, ViewKind::Align => Icon::Align,
            ViewKind::Cloning => Icon::Cloning, ViewKind::Trace | ViewKind::Sanger => Icon::Trace, ViewKind::Bam => Icon::Align, ViewKind::Structure => Icon::Protein, ViewKind::Assay => Icon::Primers, ViewKind::Sequence => Icon::Bar }
    }
    /// The five tools of the sidebar, in order.
    pub const TOOLS: [ViewKind; 7] = [ViewKind::Gel, ViewKind::GelImage, ViewKind::Cells, ViewKind::Align, ViewKind::Cloning, ViewKind::Assay, ViewKind::Structure];
    /// Name used by `--view <name>` of the screenshot harness.
    pub fn slug(self) -> &'static str {
        match self { ViewKind::Sequence => "sequence", ViewKind::Gel => "gel", ViewKind::GelImage => "gelimage", ViewKind::Cells => "cells",
            ViewKind::Align => "align", ViewKind::Cloning => "cloning", ViewKind::Trace => "trace", ViewKind::Sanger => "sanger", ViewKind::Bam => "bam", ViewKind::Structure => "structure", ViewKind::Assay => "assay" }
    }
}

/// One tab's content. Implement this, register a constructor with [`crate::state::AppCtx::register_view`], done.
pub trait View {
    /// Name shown in the sidebar row and the top bar (`.sb-name`, `.tb-doc`).
    fn title(&self) -> String;
    /// Sidebar icon (`ITEM_ICON` in app.js: ring for circular DNA, bar for linear, protein, trace ...).
    fn icon(&self) -> Icon;
    /// Small grey text after the name in the sidebar and top bar, like "2,657 bp" or "2,657 bp · circular".
    fn meta(&self) -> String { String::new() }
    /// The top bar's version of [`meta`](View::meta): `app.js` adds " · circular" / " · linear" there (the sidebar row keeps the short one).
    fn topbar_meta(&self) -> String { self.meta() }
    /// Unsaved changes: draws the dot in the sidebar row.
    fn dirty(&self) -> bool { false }
    /// The document this tab holds, if it is one.
    fn doc(&self) -> Option<&Doc> { None }
    /// Receive a (new) document: called when a file is opened into this tab or the document is replaced.
    fn set_doc(&mut self, _doc: Doc) {}
    /// Names of the dock tabs ("Cuts", "Digest", ...) the shell draws under the stage together with the status line, or `None` for
    /// no dock (the tools). The workbench returns `Some(&["Cuts", "Digest", "Primers", "Align", "Features", "History", "Protein"])`.
    fn dock(&self) -> Option<&'static [&'static str]> { None }
    /// Draw into the stage area. `ui` is the whole stage (everything under the top bar, above the status line); you fill it.
    /// Use `ctx` for shared state: the theme, toasts, opening other tabs, the status line text.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx);
    /// For tools that other tools talk to (the gel receives digests): hand out `self` so the caller can downcast it.
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { None }
}

/// Placeholder used until a real view is registered for a kind: a quiet centred message, like `.cc-empty`.
pub struct Placeholder { pub kind: ViewKind, pub doc: Option<Doc>, pub name: String }

impl Placeholder {
    pub fn new(kind: ViewKind, doc: Option<Doc>) -> Self {
        let name = doc.as_ref().map(|d| d.name.clone()).unwrap_or_else(|| kind.tool_label().to_string());
        Placeholder { kind, doc, name }
    }
}

impl View for Placeholder {
    fn title(&self) -> String { self.name.clone() }
    fn icon(&self) -> Icon {
        match &self.doc { Some(d) if d.molecule == "protein" => Icon::Protein, Some(d) if d.circular => Icon::Ring, Some(_) => Icon::Bar, None => self.kind.icon() }
    }
    fn meta(&self) -> String { self.doc.as_ref().map(|d| format!("{} {}", crate::fmt_int(d.seq.len()), if d.molecule == "protein" { "aa" } else { "bp" })).unwrap_or_default() }
    fn doc(&self) -> Option<&Doc> { self.doc.as_ref() }
    fn dock(&self) -> Option<&'static [&'static str]> {
        if self.kind == ViewKind::Sequence { Some(&["Cuts", "Digest", "Primers", "Align", "Features", "History", "Protein"]) } else { None }
    }
    fn set_doc(&mut self, doc: Doc) { self.name = doc.name.clone(); self.doc = Some(doc); }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = crate::theme::pal(ui.ctx());
        let _ = ctx;
        let r = ui.max_rect();
        ui.painter().rect_filled(r, 0.0, p.panel);
        ui.painter().text(r.center() - eframe::egui::vec2(0.0, 10.0), eframe::egui::Align2::CENTER_CENTER, &self.name, crate::theme::semibold(15.0), p.ink);
        ui.painter().text(r.center() + eframe::egui::vec2(0.0, 12.0), eframe::egui::Align2::CENTER_CENTER, "This view is not built yet.", crate::theme::font(13.0), p.muted);
    }
}
