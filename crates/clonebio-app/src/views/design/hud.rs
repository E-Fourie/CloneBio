//! The workbench's linter bar, the selection HUD and the self-test window.
//!
//! * Linter bar: one line under the stage bar when the open sequence has something worth a look (`clonebio_core::docheck::lint`),
//!   with a fix button where there is one. The checks are cached until the sequence or its annotations change.
//! * Selection HUD: a small pill floating over the bottom right of the stage while bases are selected: length, GC, Tm and the
//!   translation of the selection (`docheck::selection_summary`).
//! * Self-test window: runs `clonebio_core::selftest` and lists every check with its oracle.

use crate::theme::{self, mix, pal, Palette};
use crate::widgets::{self, Btn, Dialog};
use clonebio_core::docheck::{self, Fix, Problem, Severity};
use clonebio_core::formats::Doc;
use clonebio_core::selftest;
use eframe::egui::{self, pos2, vec2, Color32, Context, CornerRadius, Rect, Sense, Stroke, Ui};
use std::hash::{Hash, Hasher};

pub const BAR_H: f32 = 30.0;

/// What the bar asks the workbench to do.
pub enum LintAction { Select(usize, usize), Fix(Fix) }

#[derive(Default)]
pub struct LintBar {
    key: u64,
    problems: Vec<Problem>,
    shown: usize,
    /// The sequence this bar was dismissed for (the key of the checks at that moment).
    dismissed_key: Option<u64>,
}

fn key_of(doc: &Doc) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    doc.seq.hash(&mut h);
    doc.circular.hash(&mut h);
    for f in &doc.features {
        f.r#type.hash(&mut h);
        f.strand.hash(&mut h);
        for l in &f.locations { (l.from, l.to, l.strand).hash(&mut h); }
        f.qualifiers.get("transl_table").hash(&mut h);
    }
    h.finish()
}

impl LintBar {
    /// Re-runs the checks when the document changed.
    pub fn refresh(&mut self, doc: &Doc) {
        let k = key_of(doc);
        if k != self.key || self.problems.is_empty() && self.key == 0 {
            self.key = k;
            self.problems = docheck::lint(doc);
            self.shown = 0;
        }
    }
    pub fn visible(&self) -> bool { !self.problems.is_empty() && self.dismissed_key != Some(self.key) }
    pub fn problems(&self) -> &[Problem] { &self.problems }

    /// Draws the bar into `r` (height [`BAR_H`]).
    pub fn show(&mut self, ui: &mut Ui, r: Rect) -> Option<LintAction> {
        let p = pal(ui.ctx());
        let n = self.problems.len();
        if n == 0 { return None; }
        self.shown %= n;
        let prob = self.problems[self.shown].clone();
        ui.painter().rect_filled(r, 0.0, p.bg);
        ui.painter().line_segment([pos2(r.min.x, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
        let dot = match prob.severity { Severity::High => p.error, Severity::Medium => mix(p.error, 45.0, p.accent_strong), Severity::Low => p.muted };
        ui.painter().circle_filled(pos2(r.min.x + 20.0, r.center().y), 4.0, dot);
        let mut action = None;
        let mut x_left = r.max.x - 12.0;
        // dismiss
        let xr = Rect::from_center_size(pos2(x_left - 10.0, r.center().y), vec2(20.0, 20.0));
        let xresp = ui.interact(xr, ui.id().with("lint-x"), Sense::click());
        if xresp.hovered() { ui.painter().rect_filled(xr, CornerRadius::same(6), p.ink_a(8.0)); }
        crate::icons::paint(ui.painter(), Rect::from_center_size(xr.center(), vec2(9.0, 9.0)), crate::icons::Icon::Close, p.muted);
        if xresp.on_hover_text("Hide until the sequence changes").clicked() { self.dismissed_key = Some(self.key); }
        x_left = xr.min.x - 8.0;
        // fix button
        if let Some(fix) = &prob.fix {
            let label = match fix { Fix::Domesticate { .. } => "Domesticate silently" };
            let g = widgets::text_galley(ui.painter(), label, theme::font(12.0), p.ink);
            let w = g.size().x + 8.0 * 2.0 + 2.0;
            let br = Rect::from_min_size(pos2(x_left - w, r.center().y - 11.0), vec2(w, 22.0));
            let b = ui.interact(br, ui.id().with("lint-fix"), Sense::click());
            ui.painter().rect_filled(br, CornerRadius::same(255), if b.hovered() { p.accent_a(40.0) } else { p.accent_a(28.0) });
            ui.painter().galley(br.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
            if b.on_hover_text("Open the Cloning wizards to change codons without changing the protein").clicked() { action = Some(LintAction::Fix(fix.clone())); }
            x_left = br.min.x - 10.0;
        }
        // more
        if n > 1 {
            let t = format!("{} of {}", self.shown + 1, n);
            let g = widgets::text_galley(ui.painter(), &t, theme::font(12.0), p.muted);
            let w = g.size().x + 16.0;
            let br = Rect::from_min_size(pos2(x_left - w, r.center().y - 11.0), vec2(w, 22.0));
            let b = ui.interact(br, ui.id().with("lint-next"), Sense::click());
            if b.hovered() { ui.painter().rect_filled(br, CornerRadius::same(255), p.ink_a(8.0)); }
            ui.painter().galley(br.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
            if b.on_hover_text("Next problem").clicked() { self.shown += 1; }
            x_left = br.min.x - 6.0;
        }
        // message (click to show where)
        let mr = Rect::from_min_max(pos2(r.min.x + 34.0, r.min.y), pos2(x_left, r.max.y));
        let g = widgets::ellipsis(ui.painter(), &prob.message, theme::font(12.5), p.ink, mr.width());
        let mresp = ui.interact(mr, ui.id().with("lint-msg"), Sense::click());
        ui.painter().galley(pos2(mr.min.x, mr.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
        if let Some((a, b)) = prob.at { if mresp.on_hover_text("Show where").clicked() { action = Some(LintAction::Select(a, b)); } }
        action
    }
}

/// The floating selection summary, over the bottom right corner of `stage`. Returns nothing; draws only when something is selected.
pub fn selection_hud(ui: &mut Ui, stage: Rect, doc: &Doc, sel: Option<(usize, usize)>, cond: &serde_json::Value) {
    let Some((a, b)) = sel else { return };
    if a == b || doc.molecule == "protein" { return; }
    let p = pal(ui.ctx());
    // cached by the selection and the sequence length: the Tm is not recomputed every frame
    let id = egui::Id::new("design-hud").with((a, b, doc.seq.len()));
    let s: std::sync::Arc<docheck::Selection> = match ui.ctx().data(|d| d.get_temp::<std::sync::Arc<docheck::Selection>>(id)) {
        Some(s) => s,
        None => { let s = std::sync::Arc::new(docheck::selection_summary(doc, a, b, cond)); ui.ctx().data_mut(|d| d.insert_temp(id, s.clone())); s }
    };
    let fmt = |v: usize| crate::fmt_int(v);
    let mut parts = vec![format!("{} bp", fmt(s.length)), format!("GC {:.1}%", s.gc_percent)];
    if let Some(t) = s.tm { parts.push(format!("Tm {}{:.1} °C", if s.tm_kind == "long" { "~" } else { "" }, t)); }
    let mut text = parts.join(" · ");
    if !s.translation.is_empty() {
        let aa: String = s.translation.chars().take(24).collect();
        text += &format!(" · {}{}", aa, if s.translation.chars().count() > 24 { "…" } else { "" });
    }
    let g = widgets::text_galley(ui.painter(), &text, theme::mono(11.5), p.ink);
    let (w, h) = (g.size().x + 20.0, 26.0);
    let r = Rect::from_min_size(pos2(stage.max.x - w - 18.0, stage.max.y - h - 12.0), vec2(w, h));
    if r.min.x < stage.min.x + 8.0 { return; }
    let painter = ui.painter();
    painter.rect_filled(r.translate(vec2(0.0, 1.0)), CornerRadius::same(255), Color32::from_black_alpha(if p.dark { 90 } else { 22 }));
    painter.rect_filled(r, CornerRadius::same(255), p.panel);
    painter.rect_stroke(r, CornerRadius::same(255), Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
    painter.galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
    let resp = ui.interact(r, egui::Id::new("design-hud-hit"), Sense::hover());
    let tip = format!("Selection {}-{}: {} bases.{}{}", a + 1, b, fmt(s.length),
        if s.tm_kind == "nn" { " Tm by nearest neighbours with the conditions in Settings." } else if s.tm_kind == "long" { " Tm by the long-DNA rule of thumb (over 60 bases); treat it as a guide." } else { "" },
        if s.translation.is_empty() { String::new() } else { format!("\nRead from the first base: {}", s.translation) });
    resp.on_hover_text(tip);
}

/// Self-test window state: the last outcome (None before the first run).
#[derive(Default)]
pub struct SelfTestState { pub outcome: Option<selftest::Outcome> }

/// Draws the window; false when closed.
pub fn selftest_window(ctx: &Context, st: &mut SelfTestState, p: &'static Palette) -> bool {
    if st.outcome.is_none() { st.outcome = Some(selftest::run()); }
    let mut open = true;
    let mut rerun = false;
    Dialog::new("dlg-selftest", "Self-test").width(620.0).show(ctx, &mut open, |ui| {
        let o = st.outcome.as_ref().unwrap();
        ui.spacing_mut().item_spacing.y = 6.0;
        let ok = o.failed == 0;
        let head = if ok { format!("All {} checks passed in {:.0} ms.", o.passed, o.micros as f64 / 1000.0) } else { format!("{} of {} checks failed.", o.failed, o.passed + o.failed) };
        let g = widgets::wrapped(ui.painter(), &head, theme::semibold(14.0), if ok { p.accent_strong } else { p.error }, ui.available_width(), 21.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
        ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
        let note = "Each check runs this program's own code against an answer made by another tool (Primer3, Biopython) or against an identity that must always hold. The large JavaScript-versus-Rust parity fixtures run in the developer test suite, not here.";
        let g = widgets::wrapped(ui.painter(), note, theme::font(12.0), p.muted, ui.available_width(), 18.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
        ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
        ui.add_space(4.0);
        for c in &o.checks {
            let line = format!("{}  ·  {}", c.name, c.oracle);
            let det = widgets::wrapped(ui.painter(), &c.detail, theme::font(12.0), if c.ok { p.muted } else { p.error }, ui.available_width() - 26.0, 18.0);
            let gl = widgets::wrapped(ui.painter(), &line, theme::semibold(12.5), p.ink, ui.available_width() - 26.0, 19.0);
            let h = gl.size().y + det.size().y + 8.0;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
            let col = if c.ok { p.accent_strong } else { p.error };
            ui.painter().circle_filled(pos2(r.min.x + 7.0, r.min.y + 11.0), 5.0, col);
            if c.ok { crate::icons::paint(ui.painter(), Rect::from_center_size(pos2(r.min.x + 7.0, r.min.y + 11.0), vec2(7.0, 7.0)), crate::icons::Icon::Check, p.panel); }
            ui.painter().galley(pos2(r.min.x + 22.0, r.min.y + 2.0), gl.clone(), Color32::PLACEHOLDER);
            ui.painter().galley(pos2(r.min.x + 22.0, r.min.y + 2.0 + gl.size().y), det, Color32::PLACEHOLDER);
            ui.painter().rect_filled(Rect::from_min_size(pos2(r.min.x, r.max.y - 1.0), vec2(r.width(), 1.0)), 0.0, p.line);
        }
        ui.add_space(8.0);
        widgets::dialog_buttons(ui, |ui| { if Btn::new("Run again").show(ui).clicked() { rerun = true; } });
    });
    if rerun { st.outcome = Some(selftest::run()); }
    open
}
