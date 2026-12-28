//! The three windows of the sequence workbench: the edit check (`edit-dialog.js`), the annotation window (`feature-dialog.js`) and
//! Insert bases (`insert-dialog.js`). Each is a state struct; call `show` every frame while it is `Some`, and act on what it returns.
//! Texts are byte for byte those of the JS and of `workbench.js` (`describeEdit`).
use super::editor::{Description, Editor, FeatureChanges, Plan, Tone};
use crate::fmt_int;
use crate::theme::{self, pal};
use crate::widgets::{dialog_buttons, checkbox, dropdown_w, radio, section_label, Btn, Dialog, TextInput};
use clonebio_core::edit::Feature;
use clonebio_core::layout::{self, Span};
use eframe::egui::{self, pos2, vec2, Color32, Context, CornerRadius, Event, Key, Rect, Sense, Stroke, StrokeKind, Ui};

// ───────────────────────────── the edit check window ─────────────────────────────

pub enum EditOutcome { Open, Apply(Plan), Cancel }

/// `V.askEdit`: shows what an edit will add and remove, in context; Enter applies, Esc cancels; keys still adjust the edit.
pub struct EditDialog { pub plan: Plan, open: bool, pub toast: Option<String>, fresh: bool }

impl EditDialog {
    pub fn new(plan: Plan) -> Self { EditDialog { plan, open: true, toast: None, fresh: true } }

    pub fn show(&mut self, ctx: &Context, ed: &Editor) -> EditOutcome {
        let d = ed.describe(&self.plan);
        let mut outcome = EditOutcome::Open;
        let mut open = self.open;
        let mut apply = false;
        let mut cancel = false;
        // the key that opened this window is already in its plan; the frame it opens in must not count it again
        let fresh = std::mem::replace(&mut self.fresh, false);
        Dialog::new("edit-check", &d.title).look(22, 24, 18, 18, 21.0, 12.0).width(600.0 - 2.0 - 48.0).show(ctx, &mut open, |ui| {
            // keys: Enter applies, Esc cancels, anything else may change the plan (more typed bases, one more deleted). They are read from
            // the window the dialog is drawn in: in the app that is a window of its own, and the main window's `ctx` never sees its keys.
            let evs: Vec<Event> = if fresh { vec![] } else { ui.input(|i| i.events.clone()) };
            for e in evs {
                match e {
                    Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if !modifiers.shift && !ed.describe(&self.plan).blocked => outcome = EditOutcome::Apply(self.plan.clone()),
                    Event::Key { key: Key::Escape, pressed: true, .. } => outcome = EditOutcome::Cancel,
                    Event::Key { key: k @ (Key::Backspace | Key::Delete), pressed: true, modifiers, .. } if !modifiers.command && !modifiers.alt => {
                        match ed.adjust_plan(if k == Key::Backspace { "Backspace" } else { "Delete" }, &self.plan) { Ok(Some(p)) => self.plan = p, Ok(None) => {} Err(m) => self.toast = Some(m) }
                    }
                    Event::Text(t) => for c in t.chars() {
                        match ed.adjust_plan(&c.to_string(), &self.plan) { Ok(Some(p)) => self.plan = p, Ok(None) => {} Err(m) => self.toast = Some(m) }
                    },
                    _ => {}
                }
            }
            let d = ed.describe(&self.plan);
            self.body(ui, &d);
            dialog_buttons(ui, |ui| {
                if Btn::new("Apply").primary().enabled(!d.blocked).show(ui).clicked() { apply = true }
                if Btn::new("Cancel").show(ui).clicked() { cancel = true }
            });
        });
        if !open || cancel { return EditOutcome::Cancel }
        if apply { return EditOutcome::Apply(self.plan.clone()) }
        outcome
    }

    fn body(&self, ui: &mut Ui, d: &Description) {
        let p = pal(ui.ctx());
        if let Some(note) = &d.note { ui.label(egui::RichText::new(note).font(theme::font(12.0)).color(p.muted)); return }
        if let Some((a, del, ins, b)) = &d.preview {
            // `.ec-preview`: mono 14px, line-height 1.9, 12px 14px padding, radius 12, deleted text struck red, added underlined green
            let mut job = egui::text::LayoutJob::default();
            let f = theme::mono(14.0);
            let plain = |c| egui::text::TextFormat { font_id: f.clone(), color: c, line_height: Some(26.6), ..Default::default() };
            job.append(a, 0.0, plain(p.muted));
            job.append(del, 0.0, egui::text::TextFormat { background: Color32::from_rgba_unmultiplied(220, 38, 38, 56), strikethrough: Stroke::new(1.0_f32, p.ink), ..plain(p.ink) });
            job.append(ins, 0.0, egui::text::TextFormat { background: Color32::from_rgba_unmultiplied(22, 163, 74, 64), underline: Stroke::new(1.0_f32, p.ink), ..plain(p.ink) });
            job.append(b, 0.0, plain(p.muted));
            job.wrap.max_width = ui.available_width() - 28.0;
            egui::Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| { ui.set_width(ui.available_width()); ui.label(job); });
        }
        ui.add_space(12.0);
        // `.ec-tiles`: a grid of at least 120px columns; the wide tiles take the whole row
        let w = ui.available_width();
        let cols = ((w + 8.0) / 128.0).floor().max(1.0);
        let cell = (w - 8.0 * (cols - 1.0)) / cols;
        let mut x = 0.0;
        let mut y = 0.0;
        let mut row_h = 0.0f32;
        let origin = ui.cursor().min;
        for t in &d.tiles {
            // a tile grows past the usual column when its value is wider (8,060 → 8,010 bp), rather than running out of its box
            let font_for = match t.mono { Some(_) => theme::mono(14.0), None => theme::semibold(14.0) };
            let need = ui.painter().layout_no_wrap(t.value.clone(), font_for, p.ink).size().x + 24.0 + 4.0;
            let tw = if t.wide { w } else { cell.max(need).min(w) };
            if x > 0.0 && (t.wide || x + tw > w + 0.5) { y += row_h + 8.0; x = 0.0; row_h = 0.0 }
            let th = 8.0 * 2.0 + 14.0 + 20.0 + if t.extra.is_empty() { 0.0 } else { 16.0 };
            let rect = Rect::from_min_size(origin + vec2(x, y), vec2(tw, th));
            ui.painter().rect(rect, CornerRadius::same(12), p.bg, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
            let pt = ui.painter();
            let g = crate::widgets::tracked(pt, &t.label.to_uppercase(), theme::semibold(10.5), p.muted, 0.63);
            pt.galley(rect.min + vec2(12.0, 8.0), g, Color32::PLACEHOLDER);
            let (font, color) = match t.mono { Some(_) => (theme::mono(14.0), p.ink), None => (theme::semibold(14.0), p.ink) };
            let bg = match t.mono { Some(Tone::Bad) => Some(Color32::from_rgba_unmultiplied(220, 38, 38, 46)), Some(Tone::Ok) => Some(Color32::from_rgba_unmultiplied(22, 163, 74, 51)), _ => None };
            let g = pt.layout_no_wrap(t.value.clone(), font, color);
            let pos = rect.min + vec2(12.0, 8.0 + 15.0);
            if let Some(bg) = bg { pt.rect_filled(Rect::from_min_size(pos, g.size()).expand2(vec2(3.0, 0.0)), 3.0, bg); }
            pt.galley(pos, g, color);
            if !t.extra.is_empty() { pt.text(rect.min + vec2(12.0, 8.0 + 15.0 + 22.0), egui::Align2::LEFT_TOP, &t.extra, theme::font(12.0), p.muted); }
            row_h = row_h.max(th);
            x += tw + 8.0;
            if x >= w { y += row_h + 8.0; x = 0.0; row_h = 0.0 }
        }
        let total = y + row_h;
        ui.allocate_space(vec2(w, total));
        if let Some(bad) = &d.bad { ui.add_space(6.0); ui.label(egui::RichText::new(bad).font(theme::font(13.0)).color(p.error)); }
        if !d.annotations.is_empty() {
            ui.add_space(14.0);
            section_label(ui, "Annotations");
            ui.add_space(6.0);
            egui::Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin { left: 28, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (segs, tone) in &d.annotations {
                    let color = match tone { Tone::Bad => p.error, Tone::Ok => theme::mix(Color32::from_rgb(0x16, 0xa3, 0x4a), 70.0, p.ink), Tone::Muted => p.muted, Tone::Plain => p.ink };
                    let mut job = egui::text::LayoutJob::default();
                    for s in segs { job.append(&s.text, 0.0, egui::text::TextFormat { font_id: if s.bold { theme::semibold(13.0) } else { theme::font(13.0) }, color, ..Default::default() }) }
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                    ui.add_space(2.0);
                }
            });
        }
        for (title, list) in [("Annotations that come with it", &d.lists.0), ("Restriction sites you are showing", &d.lists.1)] {
            if list.is_empty() { continue }
            ui.add_space(14.0);
            section_label(ui, title);
            ui.add_space(6.0);
            egui::Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin { left: 28, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (segs, tone) in list {
                    let color = match tone { Tone::Bad => p.error, Tone::Ok => theme::mix(Color32::from_rgb(0x16, 0xa3, 0x4a), 70.0, p.ink), Tone::Muted => p.muted, Tone::Plain => p.ink };
                    let mut job = egui::text::LayoutJob::default();
                    for s in segs { job.append(&s.text, 0.0, egui::text::TextFormat { font_id: if s.bold { theme::semibold(13.0) } else { theme::font(13.0) }, color, ..Default::default() }) }
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                    ui.add_space(2.0);
                }
            });
        }
        ui.add_space(4.0);
        let _ = fmt_int(0);
    }
}

// ───────────────────────────── the annotation window ─────────────────────────────

pub const TYPES: [&str; 18] = ["CDS", "gene", "promoter", "terminator", "rep_origin", "regulatory", "enhancer", "RBS", "sig_peptide", "polyA_signal", "protein_bind", "tag", "misc_recomb", "misc_feature", "repeat_region", "primer_bind", "intron", "exon"];

pub enum FeatureOutcome { Open, Save(FeatureChanges), Delete, Cancel }

#[derive(Clone)]
struct Seg { from: String, to: String }

/// `V.editFeature`: change an annotation or a primer; double-click one in the map or the sequence.
pub struct FeatureDialog {
    pub is_new: bool,
    is_primer: bool,
    length: i64,
    circular: bool,
    name: String,
    types: Vec<String>,
    type_idx: usize,
    strand_idx: usize,
    colour: Color32,
    colour_touched: bool,
    colour_hex: String,
    original_colour: Option<String>,
    segs: Vec<Seg>,
    note: String,
    error: String,
    open: bool,
    focus_name: bool,
}

fn parse_pos(s: &str) -> Option<i64> { s.trim().replace(',', "").parse::<i64>().ok().filter(|v| *v >= 1) }
/// Only the characters a position can be made of (`<input type="number">`), so a letter cannot be typed into one.
fn digits_only(s: &mut String) { if s.chars().any(|c| !c.is_ascii_digit()) { *s = s.chars().filter(|c| c.is_ascii_digit()).collect() } }
fn scene_colour_hex(c: Option<&str>) -> String { c.and_then(from_hex).map(hex_of).unwrap_or_else(|| "#b8bec6".into()) }

/// The colours CloneBio gives each feature type (`formats::TYPE_COLORS`), in the order of the Type list, without repeats:
/// the swatches the colour popup offers.
pub fn palette_swatches() -> Vec<(&'static str, Color32)> {
    let mut out: Vec<(&'static str, Color32)> = vec![];
    for t in TYPES.iter().chain(["mRNA", "source"].iter()) {
        let hex = clonebio_core::formats::color_for_type(t);
        if out.iter().any(|(_, c)| hex_of(*c) == hex) { continue }
        if let Some(c) = from_hex(hex) { out.push((t, c)) }
    }
    out
}

/// `.fe-grid input[type=color]`: a 56x34 well with the colour inside it (radius 5, 3px of padding). A click opens the palette:
/// the colour of every feature type, a hex box, and egui's own picker for anything else. (The real app hands this to the operating
/// system's colour panel, which an egui window cannot borrow, so the palette stands in for it — pastels first, as the app's own are.)
fn colour_field(ui: &mut Ui, colour: &mut Color32, hex: &mut String) -> bool {
    let p = pal(ui.ctx());
    let id = ui.make_persistent_id("fe-colour");
    let (rect, resp) = ui.allocate_exact_size(vec2(56.0, 34.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    if ui.is_rect_visible(rect) {
        let border = if open || resp.hovered() || resp.has_focus() { p.accent } else { p.ctl_line };
        ui.painter().rect(rect, CornerRadius::same(crate::theme::px::R_INPUT), p.panel, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        ui.painter().rect_filled(rect.shrink(3.0), CornerRadius::same(5), *colour);
        if open || resp.has_focus() { ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(crate::theme::px::R_INPUT + 3), Stroke::new(3.0_f32, p.focus_ring()), StrokeKind::Inside); }
    }
    resp.clone().on_hover_text("Pick a colour for this annotation");
    let mut changed = false;
    let frame = egui::Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(crate::theme::px::R_DROPDOWN_MENU))
        .inner_margin(egui::Margin::same(10)).shadow(theme::shadow_dropdown());
    egui::Popup::menu(&resp).id(id).frame(frame).width(252.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        section_label(ui, "Annotation colours");
        ui.add_space(2.0);
        let sw = palette_swatches();
        for row in sw.chunks(8) {
            ui.horizontal(|ui| {
                for (name, c) in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    ui.painter().rect(r, CornerRadius::same(6), *c, Stroke::new(if *c == *colour { 2.0 } else { 1.0_f32 }, if *c == *colour { p.accent_strong } else { p.ctl_line }), StrokeKind::Inside);
                    if resp.on_hover_text(*name).clicked() { *colour = *c; *hex = hex_of(*c); changed = true; }
                }
            });
        }
        ui.add_space(4.0);
        section_label(ui, "Any colour");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if TextInput::new(hex).width(96.0).show(ui).changed() { if let Some(c) = from_hex(hex.trim()) { *colour = c; changed = true; } }
            let before = *colour;
            egui::widgets::color_picker::color_edit_button_srgba(ui, colour, egui::widgets::color_picker::Alpha::Opaque);
            if *colour != before { *hex = hex_of(*colour); changed = true; }
        });
    });
    changed
}
fn hex_of(c: Color32) -> String { format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()) }
fn from_hex(h: &str) -> Option<Color32> {
    let h = h.strip_prefix('#')?;
    if h.len() != 6 { return None }
    Some(Color32::from_rgb(u8::from_str_radix(&h[0..2], 16).ok()?, u8::from_str_radix(&h[2..4], 16).ok()?, u8::from_str_radix(&h[4..6], 16).ok()?))
}

impl FeatureDialog {
    pub fn new(f: &Feature, length: i64, circular: bool, is_new: bool) -> Self {
        let ty = f.type0().to_string();
        let mut types: Vec<String> = TYPES.iter().map(|s| s.to_string()).collect();
        if !types.contains(&ty) { types.push(ty.clone()) }
        let type_idx = types.iter().position(|t| *t == ty).unwrap_or(0);
        let note = f.qualifiers.get("note").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        let segs = f.locations.iter().map(|l| Seg { from: (l.from + 1).to_string(), to: (if l.to == 0 { length } else { l.to }).to_string() }).collect();
        FeatureDialog {
            is_new, is_primer: ty == "primer_bind", length, circular, name: f.name.clone().unwrap_or_default(), types, type_idx,
            strand_idx: match f.strand0() { s if s > 0 => 0, s if s < 0 => 1, _ => 2 },
            colour: f.color.as_deref().and_then(from_hex).unwrap_or(Color32::from_rgb(0xb8, 0xbe, 0xc6)), colour_touched: false,
            colour_hex: scene_colour_hex(f.color.as_deref()), original_colour: f.color.clone(),
            segs, note, error: String::new(), open: true, focus_name: true,
        }
    }
    /// What the position boxes hold (1-based, as typed), what the window is complaining about, and the colour it will save:
    /// the window's own state, for the view and for tests.
    pub fn parts(&self) -> Vec<(String, String)> { self.segs.iter().map(|g| (g.from.clone(), g.to.clone())).collect() }
    pub fn set_part(&mut self, i: usize, from: &str, to: &str) { if let Some(g) = self.segs.get_mut(i) { g.from = from.into(); g.to = to.into(); } }
    pub fn error(&self) -> &str { &self.error }
    pub fn colour_text(&self) -> String { hex_of(self.colour) }
    /// Pick a colour, as a swatch or the hex box does.
    pub fn set_colour(&mut self, hex: &str) -> bool {
        let Some(c) = from_hex(hex) else { return false };
        self.colour = c; self.colour_hex = hex_of(c); self.colour_touched = true; true
    }

    fn size(&self, g: &Seg) -> Option<i64> {
        let (a, b) = (parse_pos(&g.from)?, parse_pos(&g.to)?);
        Some(if a <= b { b - a + 1 } else { self.length - a + 1 + b })
    }

    /// Read the form, check it as the JS does, and return the changes (or set the error sentence).
    pub fn commit(&mut self) -> Option<FeatureChanges> {
        let name = self.name.trim().to_string();
        if name.is_empty() { self.error = "Give it a name.".into(); return None }
        let mut locs = vec![];
        let mut parts: Vec<(i64, i64)> = vec![];
        let len = self.length;
        for g in self.segs.iter_mut() {
            // a position typed but not yet confirmed counts too, and one past the end is pulled back, as the JS does on `change`
            let (a, b) = (parse_pos(&g.from).map(|v| v.min(len)), parse_pos(&g.to).map(|v| v.min(len)));
            if let Some(a) = a { g.from = a.to_string() }
            if let Some(b) = b { g.to = b.to_string() }
            let (Some(a), Some(b)) = (a, b) else { self.error = format!("The positions must be between 1 and {}.", len); return None };
            if a > b && !self.circular { self.error = "A part must start before it ends (only a circular sequence can run over the origin).".into(); return None }
            locs.push((a - 1, b));
            parts.push((a, b));
        }
        let spans: Vec<Span> = parts.iter().map(|p| Span { from: p.0 as f64, to: p.1 as f64 }).collect();
        if let Some(c) = layout::parts_overlap(&spans, self.length as f64) {
            let (pa, pb) = (parts[c.a], parts[c.b]);
            self.error = format!("Part {} ({} to {}) and part {} ({} to {}) overlap, and the parts of one annotation cannot share bases.{}", c.a + 1, pa.0, pa.1, c.b + 1, pb.0, pb.1,
                match (c.part, c.end_at_most) { (Some(p), Some(e)) => format!(" Part {} can end at {} at the latest.", p + 1, clonebio_core::scene::js_num(e)), _ => String::new() });
            return None;
        }
        let colour = if self.colour_touched { hex_of(self.colour) } else { self.original_colour.clone().unwrap_or_else(|| hex_of(self.colour)) };
        self.error.clear();
        Some(FeatureChanges { name, type_: self.types[self.type_idx].clone(), strand: [1, -1, 0][self.strand_idx], locations: locs, color: colour, note: self.note.trim().to_string() })
    }

    pub fn show(&mut self, ctx: &Context) -> FeatureOutcome {
        let p = pal(ctx);
        let mut open = self.open;
        let mut out = FeatureOutcome::Open;
        let title = if self.is_primer { "Primer" } else if self.is_new { "New annotation" } else { "Annotation" };
        Dialog::new("feature", title).look(22, 26, 22, 10, 17.0, 14.0).width(520.0 - 2.0 - 52.0).show(ctx, &mut open, |ui| {
            // Enter saves from a one-line box, or with Cmd/Ctrl anywhere; in Notes it is a new line (`e.target.tagName === 'INPUT'` of
            // the JS). Read before the boxes are drawn: a one-line `TextEdit` eats the Enter itself, and the focus is last frame's.
            let focused = ui.memory(|m| m.focused());
            let (enter, cmd) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.command));
            let name_id = egui::Id::new("fe-name");
            let seg_id = |i: usize, k: &str| egui::Id::new(("fe-seg", i, k));
            let mut one_line = vec![name_id];
            for i in 0..self.segs.len() { one_line.push(seg_id(i, "from")); one_line.push(seg_id(i, "to")); }

            ui.spacing_mut().item_spacing = vec2(16.0, 14.0);
            let half = (ui.available_width() - 16.0) / 2.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(half);
                    field_label(ui, "Name");
                    let r = TextInput::new(&mut self.name).id(name_id).width(half).show(ui);
                    // the window opens with the name picked out, ready to be typed over (`#fe-name`.select())
                    if self.focus_name {
                        self.focus_name = false;
                        r.request_focus();
                        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), name_id) {
                            let end = egui::text::CCursor::new(self.name.chars().count());
                            st.cursor.set_char_range(Some(egui::text_selection::CCursorRange::two(egui::text::CCursor::new(0), end)));
                            st.store(ui.ctx(), name_id);
                        }
                    }
                });
                ui.vertical(|ui| { ui.set_width(half); field_label(ui, "Type"); let labels: Vec<&str> = self.types.iter().map(|s| s.as_str()).collect(); dropdown_w(ui, "fe-type", &mut self.type_idx, &labels, Some(half)); });
            });
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| { ui.set_width(half); field_label(ui, "Direction"); dropdown_w(ui, "fe-strand", &mut self.strand_idx, &["Forward (top strand)", "Reverse (bottom strand)", "No direction"], Some(half)); });
                // an intron is a black bar, so it has no colour
                if !self.types[self.type_idx].to_ascii_lowercase().contains("intron") {
                    ui.vertical(|ui| { ui.set_width(half); field_label(ui, "Colour"); if colour_field(ui, &mut self.colour, &mut self.colour_hex) { self.colour_touched = true } });
                }
            });
            // positions
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Position").font(theme::semibold(13.0)).color(p.ink));
                let tot: i64 = self.segs.iter().map(|g| self.size(g).unwrap_or(0).max(0)).sum();
                if self.segs.len() > 1 { ui.label(egui::RichText::new(format!("{} parts, {} bp in all", self.segs.len(), fmt_int(tot as usize))).font(theme::font(12.5)).color(p.muted)); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if Btn::new("Add a part").show(ui).clicked() {
                    let l = self.segs.last().cloned().unwrap_or(Seg { from: "1".into(), to: "1".into() });
                    let from = parse_pos(&l.to).map(|t| (t + 1).min(self.length)).unwrap_or(1);
                    self.segs.push(Seg { from: from.to_string(), to: (from + 9).min(self.length).to_string() });
                    self.error.clear();
                } });
            });
            let mut remove = None;
            let mut split = None;
            let n_segs = self.segs.len();
            // `.fe-seg { grid-template-columns: 22px 1fr auto 1fr 80px auto auto; gap: 6px }`
            let box_w = ((ui.available_width() - (22.0 + 16.0 + 80.0 + 54.0 + 30.0 + 6.0 * 6.0)) / 2.0).max(60.0);
            for i in 0..n_segs {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_sized([22.0, 20.0], egui::Label::new(egui::RichText::new((i + 1).to_string()).font(theme::font(12.0)).color(p.muted)));
                    let sz = self.size(&self.segs[i]);
                    if TextInput::new(&mut self.segs[i].from).id(seg_id(i, "from")).width(box_w).show(ui).changed() { digits_only(&mut self.segs[i].from); }
                    ui.label(egui::RichText::new("to").font(theme::font(13.0)).color(p.ink));
                    if TextInput::new(&mut self.segs[i].to).id(seg_id(i, "to")).width(box_w).show(ui).changed() { digits_only(&mut self.segs[i].to); }
                    ui.add_sized([80.0, 20.0], egui::Label::new(egui::RichText::new(sz.filter(|s| *s >= 0).map(|s| format!("{} bp", fmt_int(s as usize))).unwrap_or_default()).font(theme::font(12.0)).color(p.muted)));
                    if Btn::new("Split").enabled(sz.unwrap_or(0) >= 2).show(ui).on_hover_text("Split this part in two").clicked() { split = Some(i) }
                    if Btn::new("×").enabled(n_segs > 1).show(ui).on_hover_text("Remove this part").clicked() { remove = Some(i) }
                });
            }
            if let Some(i) = remove { self.segs.remove(i); self.error.clear(); }
            if let Some(i) = split {
                if let (Some(a), Some(b)) = (parse_pos(&self.segs[i].from), parse_pos(&self.segs[i].to)) {
                    if a < b { let m = (a + b) / 2; self.segs[i].to = m.to_string(); self.segs.insert(i + 1, Seg { from: (m + 1).to_string(), to: b.to_string() }); self.error.clear(); }
                }
            }
            field_label(ui, "Notes");
            TextInput::new(&mut self.note).id(egui::Id::new("fe-note")).rows(3).width(ui.available_width()).show(ui);
            // `.fe-error { min-height: 18px; margin: 10px 0 0 }`
            ui.add_space(-4.0);
            let (er, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            if !self.error.is_empty() {
                let g = crate::widgets::wrapped(ui.painter(), &self.error, theme::font(13.0), p.error, er.width(), 18.0);
                ui.painter().galley(er.min, g, Color32::PLACEHOLDER);
            }
            // Delete on the left, Cancel and Save on the right
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if !self.is_new && Btn::new("Delete").danger().show(ui).clicked() { out = FeatureOutcome::Delete }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if Btn::new("Save").primary().show(ui).clicked() { if let Some(c) = self.commit() { out = FeatureOutcome::Save(c) } }
                    if Btn::new("Cancel").show(ui).clicked() { out = FeatureOutcome::Cancel }
                });
            });
            if enter && (cmd || focused.is_some_and(|f| one_line.contains(&f))) && matches!(out, FeatureOutcome::Open) {
                if let Some(c) = self.commit() { out = FeatureOutcome::Save(c) }
            }
        });
        if !open { return FeatureOutcome::Cancel }
        let _ = (pos2(0.0, 0.0), Sense::hover());
        out
    }
}

fn field_label(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); ui.label(egui::RichText::new(text).font(theme::font(12.5)).color(p.muted)); ui.add_space(-8.0); }

// ───────────────────────────── Insert bases ─────────────────────────────

pub enum InsertOutcome { Open, Insert(String), Cancel }

/// `V.askInsert`: type or paste a sequence (or ask for a run of N), optionally as its reverse complement.
pub struct InsertDialog {
    where_: String,
    protein: bool,
    pub text: String,
    pub rc: bool,
    pub n_mode: bool,
    pub n_count: String,
    open: bool,
    focus: bool,
}

/// `plain` of insert-dialog.js: upper case, only the letters that belong.
pub fn plain(t: &str, protein: bool) -> String {
    t.to_uppercase().chars().filter(|c| if protein { c.is_ascii_uppercase() || *c == '*' } else { "ACGTBDHKMNRSVWY".contains(*c) }).collect()
}

impl InsertDialog {
    pub fn new(where_: String, protein: bool) -> Self { InsertDialog { where_, protein, text: String::new(), rc: false, n_mode: false, n_count: "100".into(), open: true, focus: true } }
    /// The bases that will go in.
    pub fn bases(&self) -> String {
        if !self.protein && self.n_mode { return "N".repeat(self.n_count.trim().replace(',', "").parse::<f64>().map(|v| v.floor().clamp(0.0, 100000.0) as usize).unwrap_or(0)) }
        let t = plain(&self.text, self.protein);
        if !self.protein && self.rc { clonebio_core::dna::reverse_complement(&t) } else { t }
    }
    /// The banner under the box: `(text, ok)`.
    pub fn banner(&self) -> (String, bool) {
        let b = self.bases();
        if b.is_empty() { return ("Nothing to insert yet".into(), false) }
        let unit = if self.protein { "aa" } else { "bp" };
        let mut s = format!("{} {} will be inserted", fmt_int(b.len()), unit);
        if !self.protein && !self.n_mode {
            let f = clonebio_core::primers::dna_facts(&b, &clonebio_core::primers::conditions(&serde_json::Value::Null));
            s.push_str(&format!(" · GC {}", if f.gc.is_finite() { format!("{:.1}%", f.gc) } else { "–".into() }));
            if f.tm.is_finite() { s.push_str(&format!(" · Tm {:.1} °C", f.tm)) }
        }
        (s, true)
    }

    pub fn show(&mut self, ctx: &Context) -> InsertOutcome {
        let p = pal(ctx);
        let mut open = self.open;
        let mut out = InsertOutcome::Open;
        let title = if self.protein { "Insert amino acids" } else { "Insert bases" };
        let mut enter = false;
        Dialog::new("insert-bases", title).look(22, 24, 18, 18, 21.0, 12.0).width(620.0 - 2.0 - 48.0).show(ctx, &mut open, |ui| {
            // Enter inserts (Shift+Enter is a new line). Read, and taken, before the box is drawn so the box does not make the new line,
            // and from this window's own input: in the app the dialog is a window of its own, and the main window never sees its keys.
            enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            let bases_now = self.bases();
            ui.label(egui::RichText::new(&self.where_).font(theme::font(13.0)).color(p.muted));
            ui.add_space(8.0);
            if !self.protein {
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut mode = if self.n_mode { 1 } else { 0 };
                radio(ui, &mut mode, 0, "Type or paste a sequence");
                let n_on = mode == 1;
                ui.horizontal(|ui| { radio(ui, &mut mode, 1, "Insert unknown bases (N)"); ui.add_space(6.0); ui.add_enabled_ui(n_on, |ui| { TextInput::new(&mut self.n_count).width(90.0).show(ui); }); });   // `.ins-n:disabled` is half faded
                self.n_mode = mode == 1;
                ui.add_space(4.0);
            }
            let hint = if self.protein { "MKTAYIAK… (one-letter amino acid codes; spaces and numbers are ignored)" } else { "ATGC… (any DNA letters, spaces and numbers are ignored)" };
            ui.add_enabled_ui(self.protein || !self.n_mode, |ui| { let r = TextInput::new(&mut self.text).hint(hint).mono().rows(9).width(ui.available_width()).show(ui); if self.focus { r.request_focus(); self.focus = false } });
            ui.add_space(10.0);
            if !self.protein { checkbox(ui, &mut self.rc, "Insert the reverse complement"); }
            // `.ins-banner`
            let (text, ok) = self.banner();
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(vec2(w, 13.0 * 1.5 + 18.0 + 2.0), Sense::hover());
            let green = Color32::from_rgb(0x6c, 0xc7, 0x9a);
            ui.painter().rect(rect, CornerRadius::same(10), if ok { theme::mix(green, 22.0, Color32::TRANSPARENT) } else { p.bg }, Stroke::new(1.0_f32, if ok { theme::mix(green, 55.0, Color32::TRANSPARENT) } else { p.line }), StrokeKind::Inside);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, theme::font(13.0), if ok { p.ink } else { p.muted });
            dialog_buttons(ui, |ui| {
                if Btn::new("Insert").primary().enabled(!bases_now.is_empty()).show(ui).clicked() { out = InsertOutcome::Insert(self.bases()) }
                if Btn::new("Cancel").show(ui).clicked() { out = InsertOutcome::Cancel }
            });
        });
        if enter && matches!(out, InsertOutcome::Open) { let b = self.bases(); if !b.is_empty() { out = InsertOutcome::Insert(b) } }
        if !open { return InsertOutcome::Cancel }
        out
    }
}
