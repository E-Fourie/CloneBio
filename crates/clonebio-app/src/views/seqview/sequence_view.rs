//! The sequence rows (`sequence-view.js`): both strands in lines of bases in groups of ten with a position number, annotation bars,
//! enzyme names and cut marks, amino acids under coding annotations, selection and cursor, typing, paste, IME and keyboard movement.
//! The rows (which annotation is in which lane of which line, where the amino acids are) come from `clonebio_core::rows`;
//! only the pixel sizes of the live view (`LINE_H` and so on) are here. Only the rows on screen are painted.
use super::editor::{Editor, Range};
use super::{EditAction, PaneEvent, Site};
use crate::theme::{self, pal, Palette};
use clonebio_core::edit::Document;
use clonebio_core::{layout, rows};
use eframe::egui::{self, pos2, text::{LayoutJob, TextFormat}, vec2, Align2, Color32, CornerRadius, Event, EventFilter, Key, Rect, Sense, Stroke, StrokeKind, Ui};

pub const LINE_H: f32 = 23.0;
pub const LANE_H: f32 = 22.0;
pub const ENZ_H: f32 = 15.0;
pub const TRANS_H: f32 = 26.0;
const TRACK_H: f32 = 17.0;
const BULGE_H: f32 = 12.0;
const TAIL_RISE: f32 = 6.0;
pub const GUTTER_CH: f32 = 9.0;
pub const PAD: f32 = 12.0;
pub const MAX_FEAT_LANES: usize = 6;
pub const MAX_TRANS_LANES: usize = 3;
pub const PR_H: f32 = 26.0;
pub const MAX_PRIMER_LANES: usize = 8;
const FONT: f32 = 14.0;
const SPACING: f32 = 0.04 * FONT; // letter-spacing: .04em

struct RowInfo { xf: f32, xr: f32, lk: Vec<rows::RowTranslation>, top: f32, h: f32, row: rows::Row, enz: usize, feat: usize, trans: usize, pf: usize, pr: usize }
impl RowInfo { fn pf_h(&self) -> f32 { self.pf as f32 * PR_H + self.xf } fn pr_h(&self) -> f32 { self.pr as f32 * PR_H + self.xr } }

/// A primer lined up letter by letter with the DNA it binds (`primerAlignment`).
struct Pa { fwd: bool, p: Vec<char>, ops: Vec<clonebio_core::primeralign::Op>, tail: usize, trim: usize, from: i64, len: i64, n: i64, bulges: Vec<(String, i64)>, mismatches: usize, insertions: usize, deletions: usize, three_prime_ok: bool, own: bool }
impl Pa {
    fn modn(&self, v: i64) -> i64 { v.rem_euclid(self.n) }
    fn pos_t(&self, j: usize) -> i64 { self.modn(self.from + if self.fwd { j as i64 } else { self.len - 1 - j as i64 }) }
    fn tail_pos(&self, k: usize) -> i64 { let (t, tr, k) = (self.tail as i64, self.trim as i64, k as i64); self.modn(if self.fwd { self.from + tr - t + k } else { self.from + self.len - 1 - tr + t - k }) }
    fn tip(&self, name: &str, bound: i64) -> String {
        let mut t = format!("Primer {name}");
        if self.own { t += &format!("\n5′-{}-3′ ({} bases)", self.p.iter().collect::<String>(), self.p.len()); }
        t += &format!("\nbinds {bound} bases");
        if self.tail > 0 { t += &format!("\n{} unpaired bases at its 5′ end (pale, dashed)", self.tail); }
        if self.mismatches > 0 { t += &format!("\n{} mismatch{}", self.mismatches, if self.mismatches > 1 { "es" } else { "" }); }
        if self.insertions > 0 { t += &format!("\n{} extra base{} in the primer (bulge)", self.insertions, if self.insertions > 1 { "s" } else { "" }); }
        if self.deletions > 0 { t += &format!("\n{} base{} missing from the primer", self.deletions, if self.deletions > 1 { "s" } else { "" }); }
        if self.own && !self.three_prime_ok { t += "\n⚠ the 3′ end does not pair here, so a polymerase could not extend this primer"; }
        t
    }
}

fn primer_alignment(f: &clonebio_core::edit::Feature, seq: &str, n: i64) -> Option<Pa> {
    if f.locations.len() != 1 { return None }
    let l = &f.locations[0];
    let len = if l.from < l.to { l.to - l.from } else { n - l.from + l.to };
    if !(1..=600).contains(&len) { return None }
    let fwd = f.strand0() >= 0;
    let up = seq.to_uppercase();
    let top: String = if l.from < l.to { up.chars().skip(l.from as usize).take(len as usize).collect() } else { up.chars().skip(l.from as usize).chain(up.chars().take(l.to as usize)).collect() };
    let t = if fwd { top } else { clonebio_core::dna::reverse_complement(&top) };
    // the primer's own letters, from its note ("primer ACGT…")
    let own: String = f.qualifiers.get("note").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|x| x.as_str()).find_map(|x| { let x = x.trim_start(); let r = x.strip_prefix("primer").or_else(|| x.strip_prefix("Primer"))?; if !r.starts_with(char::is_whitespace) { return None } let w: String = r.trim_start().chars().take_while(|c| "ACGTRYSWKMBDHVNacgtrywskmbdhvn".contains(*c)).collect(); if w.is_empty() { None } else { Some(w.to_uppercase()) } }).unwrap_or_default();
    let pseq = if own.is_empty() { t.clone() } else { own.clone() };
    let aln = clonebio_core::primeralign::align(&pseq, &t);
    let p: Vec<char> = pseq.chars().collect();
    let mut pa = Pa { fwd, p, ops: aln.ops.clone(), tail: aln.tail, trim: aln.trim, from: l.from, len, n, bulges: vec![], mismatches: aln.mismatches, insertions: aln.insertions, deletions: aln.deletions, three_prime_ok: aln.three_prime_ok, own: !own.is_empty() };
    let mut last_after: Option<usize> = None;
    for o in &aln.ops {
        if o.t != 'i' { continue }
        let (Some(after), Some(pi)) = (o.after, o.p) else { continue };
        if last_after == Some(after) { if let Some(b) = pa.bulges.last_mut() { b.0.push(pa.p[pi]); } continue }
        let pj = pa.pos_t(after);
        pa.bulges.push((pa.p[pi].to_string(), if fwd { pj + 1 } else { pj }));
        last_after = Some(after);
    }
    Some(pa)
}

struct Primer { pa: Option<Pa>, bound: i64, id: i64, name: String, fwd: bool, spans: Vec<(i64, i64)>, lane: usize, tip: bool }

pub struct SequencePane {
    pub translations: bool,
    /// Bases separated in groups of ten (`setGrouping`).
    pub grouping: bool,
    /// A fixed number of bases per line, 0 to fit the window (`setPerRow`).
    pub fixed_per_row: usize,
    pub show_features: bool,
    pub show_primers: bool,
    pub sites: Vec<Site>,
    pub marked: Vec<i64>,
    /// Aligned reads shown under each row (`setTracks`).
    pub tracks: Vec<super::ReadTrack>,
    /// Codons that straddle a gap between the parts of an annotation: their band covers one base, not three.
    split: std::collections::HashSet<(i64, usize)>,
    /// What the amino-acid letters under the pointer say (`title`): the codon's number, or "linker".
    aa_tips: std::cell::RefCell<std::collections::HashMap<(i64, i64), String>>,
    pub per_row: i64,
    cw: f32,
    rows: Vec<RowInfo>,
    total: f32,
    primers: Vec<Primer>,
    key: (u64, i32, bool, bool, usize, bool, bool, usize),
    /// The id the view's keyboard focus lives under (set each frame), so a window that closes can hand focus back.
    pub focus_widget: Option<egui::Id>,
    /// Take the keyboard on the next draw (a window that had it has closed).
    pub want_focus: u8,
    /// Scroll to this base only if it is off screen.
    pub reveal: Option<i64>,
    ctx_under: crate::views::workbench::CtxTarget,
    drag: Option<i64>,
    aa_anchor: Option<Range>,
    aa_drag: bool,
    last_aa: Option<Range>,
    hot: Option<i64>,
    scroll_to: Option<f32>,
    /// Row to bring into view next frame (`scrollTo`).
    pub pending_scroll: Option<i64>,
    /// IME text being composed.
    pub preedit: String,
    focus_id: egui::Id,
}

impl Default for SequencePane {
    fn default() -> Self {
        SequencePane { translations: true, grouping: true, fixed_per_row: 0, show_features: true, show_primers: true, sites: vec![], marked: vec![], per_row: 60, cw: 8.4, rows: vec![], total: 0.0,
            focus_widget: None, want_focus: 0, reveal: None, ctx_under: Default::default(), tracks: vec![], split: Default::default(), aa_tips: Default::default(), primers: vec![], key: (u64::MAX, 0, false, false, 0, false, false, 0), drag: None, aa_anchor: None, aa_drag: false, last_aa: None, hot: None, scroll_to: None, pending_scroll: None,
            preedit: String::new(), focus_id: egui::Id::new("seqview-focus") }
    }
}

fn safe_colour(c: Option<&str>) -> Color32 {
    let c = c.unwrap_or("");
    let hex = c.strip_prefix('#').filter(|h| matches!(h.len(), 3 | 6 | 8) && h.chars().all(|x| x.is_ascii_hexdigit()));
    match hex {
        Some(h) if h.len() == 6 => Color32::from_rgb(u8::from_str_radix(&h[0..2], 16).unwrap(), u8::from_str_radix(&h[2..4], 16).unwrap(), u8::from_str_radix(&h[4..6], 16).unwrap()),
        Some(h) if h.len() == 3 => { let v = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).unwrap() * 17; Color32::from_rgb(v(0), v(1), v(2)) }
        _ => Color32::from_rgb(0xb8, 0xbe, 0xc6),
    }
}
fn ink_on(c: Option<&str>) -> Color32 {
    match c.and_then(|c| c.strip_prefix('#')).filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) {
        Some(v) => { let l = (0.299 * (v >> 16) as f32 + 0.587 * ((v >> 8) & 255) as f32 + 0.114 * (v & 255) as f32) / 255.0; if l < 0.55 { Color32::WHITE } else { Color32::from_rgb(0x26, 0x30, 0x3c) } }
        None => Color32::from_rgb(0x26, 0x30, 0x3c),
    }
}
fn is_intron(t: &str) -> bool { t.to_ascii_lowercase().contains("intron") }
fn clip(s: &str, k: usize) -> String { if s.chars().count() > k { format!("{}…", s.chars().take(k.saturating_sub(1)).collect::<String>()) } else { s.to_string() } }

/// The text of a line with a space after each group (`group` in renderRow).
pub fn grouped(s: &str, g: usize) -> String {
    if g == 0 { return s.to_string() }
    let mut out = String::with_capacity(s.len() + s.len() / g);
    for (i, c) in s.chars().enumerate() { if i > 0 && i % g == 0 { out.push(' ') } out.push(c) }
    out
}

/// Bases that fit on a line of `width` points (`computeLayers`).
pub fn per_row_for(width: f32, cw: f32, group: usize, fixed: usize) -> i64 {
    if fixed > 0 { return fixed.max(10) as i64 }
    let avail = (width - 24.0).max(200.0) - GUTTER_CH * cw;
    if group > 0 { (((avail / cw + 1.0) / (group as f32 + 1.0)).floor() as i64 * group as i64).max(10) } else { ((avail / cw / 10.0).floor() as i64 * 10).max(10) }
}

impl SequencePane {
    fn group(&self) -> usize { if self.grouping { 10 } else { 0 } }
    pub fn col_x(&self, i: i64) -> f32 { (i + if self.grouping { i / 10 } else { 0 }) as f32 * self.cw }
    pub fn boundary_x(&self, i: i64) -> f32 { if self.grouping && i % 10 == 0 && i > 0 { self.col_x(i) - self.cw / 2.0 } else { self.col_x(i) } }
    fn gutter(&self) -> f32 { GUTTER_CH * self.cw }
    pub fn set_sites(&mut self, s: Vec<Site>) { self.sites = s; self.key.0 = u64::MAX; }
    pub fn set_tracks(&mut self, t: Vec<super::ReadTrack>) { self.tracks = t; self.key.0 = u64::MAX; }
    pub fn scroll_to_pos(&mut self, pos: i64) { self.pending_scroll = Some(pos) }

    /// The document as the rows model sees it: hidden annotations and the primers (drawn separately) left out.
    fn rows_doc(&self, d: &Document) -> Document {
        let mut x = d.clone();
        x.features.retain(|f| f.type0() != "primer_bind" && self.show_features);
        x
    }

    fn rebuild(&mut self, ed: &Editor, width: f32, cw: f32) {
        let d = &ed.doc;
        let n = ed.n();
        self.cw = cw;
        self.per_row = per_row_for(width, cw, self.group(), self.fixed_per_row);
        let model = rows::build_model(&self.rows_doc(d), Some(rows::Opts { per_row: self.per_row as f64, group: 10.0, translations: self.translations, complement: false, max_lanes: MAX_FEAT_LANES }));
        let is_dna = !d.is_protein();
        // primers: forward ones above the DNA, reverse ones below, stacked in lanes of their own
        self.primers.clear();
        if self.show_primers {
            for f in d.features.iter().filter(|f| f.type0() == "primer_bind") {
                { let pa = primer_alignment(f, &d.seq, n); let bound = pa.as_ref().map_or(0, |x| x.len - x.trim as i64); self.primers.push(Primer { pa, bound, id: f.id.as_ref().and_then(|v| v.as_i64()).unwrap_or(0), name: f.name.clone().unwrap_or_default(), fwd: f.strand0() >= 0,
                    spans: f.locations.iter().flat_map(|l| layout::intervals(layout::Span { from: l.from as f64, to: l.to as f64 }, n as f64)).map(|iv| (iv[0] as i64, iv[1] as i64)).collect(), lane: 0, tip: true }); }
            }
            for fwd in [true, false] {
                let idx: Vec<usize> = (0..self.primers.len()).filter(|&i| self.primers[i].fwd == fwd).collect();
                let items: Vec<layout::LaneItem> = idx.iter().map(|&i| layout::LaneItem { parts: self.primers[i].spans.iter().map(|s| layout::Span { from: s.0 as f64, to: s.1 as f64 + 6.0 }).collect() }).collect();
                for (k, l) in layout::assign_lanes(&items, n as f64).into_iter().enumerate() { self.primers[idx[k]].lane = l.min(MAX_PRIMER_LANES - 1) }
            }
        }
        // a linker: a short stretch between two coding annotations that keeps them in one reading frame is translated too (`linkerFeatures`)
        let (linkers, split) = if is_dna_doc(d) && self.translations { linker_features(d) } else { (vec![], Default::default()) };
        self.split = split;
        let linker_model = if linkers.is_empty() { None } else { let mut ld = d.clone(); ld.features = linkers; Some(rows::build_model(&ld, Some(rows::Opts { per_row: self.per_row as f64, group: 10.0, translations: true, complement: false, max_lanes: MAX_FEAT_LANES }))) };
        let count = model.row_count.max(1) as usize;
        let (mut pf, mut pr) = (vec![0usize; count], vec![0usize; count]);
        for p in &self.primers {
            for &(a, b) in &p.spans {
                let (r0, r1) = ((a / self.per_row) as usize, ((b.max(a + 1) - 1) / self.per_row) as usize);
                for r in r0..=r1.min(count - 1) { let u = if p.fwd { &mut pf } else { &mut pr }; u[r] = u[r].max(p.lane + 1) }
            }
        }
        // a row with a bulge or a tail in a primer gets a little room above (forward) or below (reverse) for the raised letters
        let (mut xf, mut xr) = (vec![0f32; count], vec![0f32; count]);
        for pr in &self.primers {
            let Some(pa) = &pr.pa else { continue };
            let u = if pr.fwd { &mut xf } else { &mut xr };
            for (_, b) in &pa.bulges { let r = if b % self.per_row == 0 && *b > 0 { b / self.per_row - 1 } else { b / self.per_row }; if r >= 0 && (r as usize) < count { u[r as usize] = BULGE_H; } }
            for k in 0..pa.tail { let r = pa.tail_pos(k) / self.per_row; if r >= 0 && (r as usize) < count { u[r as usize] = BULGE_H; } }
        }
        let mut enz = vec![0usize; count];
        if is_dna { for s in &self.sites { let r = ((s.cut_top / self.per_row) as usize).min(count - 1); enz[r] = 2 } }
        self.rows.clear();
        let mut top = 0.0;
        for r in 0..count {
            let row = model.row(r as i64).unwrap_or_else(|_| rows::Row { index: r as i64, from: 0, to: 0, seq: String::new(), comp: String::new(), features: vec![], translations: vec![], feature_lanes: 0, translation_lanes: 0 });
            let feat = row.feature_lanes.min(MAX_FEAT_LANES);
            let lk = linker_model.as_ref().and_then(|m| m.row(r as i64).ok()).map(|x| x.translations).unwrap_or_default();
            let trans = row.translation_lanes.min(MAX_TRANS_LANES).max(if lk.is_empty() { 0 } else { 1 });
            let h = PAD + enz[r] as f32 * ENZ_H + feat as f32 * LANE_H + xf[r] + pf[r] as f32 * PR_H + if is_dna { 2.0 } else { 1.0 } * LINE_H + pr[r] as f32 * PR_H + xr[r] + trans as f32 * TRANS_H + if self.tracks.is_empty() { 0.0 } else { self.tracks.len() as f32 * TRACK_H + 8.0 } + PAD;
            self.rows.push(RowInfo { xf: xf[r], xr: xr[r], lk, top, h, row, enz: enz[r], feat, trans, pf: pf[r], pr: pr[r] });
            top += h;
        }
        self.total = top;
    }

    fn row_at(&self, y: f32) -> usize {
        let (mut lo, mut hi) = (0usize, self.rows.len().saturating_sub(1));
        while lo < hi { let mid = (lo + hi).div_ceil(2); if self.rows[mid].top <= y { lo = mid } else { hi = mid - 1 } }
        lo
    }
    /// The base boundary under a point of the content (`boundaryAt`).
    pub fn boundary_at(&self, x: f32, y: f32, n: i64) -> i64 {
        let r = self.row_at(y.max(0.0));
        let x = x - self.gutter();
        let g = if self.grouping { 10.0 } else { 0.0 };
        let f = if g > 0.0 {
            let gi = (x / ((g + 1.0) * self.cw)).floor().max(0.0);
            let within = x - gi * (g + 1.0) * self.cw;
            gi * g + (within / self.cw).clamp(0.0, g)
        } else { (x / self.cw).max(0.0) };
        (r as i64 * self.per_row + (f.round() as i64).min(self.per_row)).clamp(0, n)
    }

    /// Bring a base into view on the next frame (`scrollIntoView`).
    fn into_view(&mut self, pos: i64, n: i64, offset: f32, view_h: f32) {
        let Some(row) = self.rows.get((pos.clamp(0, (n - 1).max(0)) / self.per_row) as usize) else { return };
        if row.top < offset { self.scroll_to = Some(row.top) } else if row.top + row.h > offset + view_h { self.scroll_to = Some(row.top + row.h - view_h) }
    }

    /// Draw the pane (the whole `ui`). `focus` is true while the person is working here; keys are read only then.
    pub fn ui(&mut self, ui: &mut Ui, ed: &Editor) -> Vec<PaneEvent> {
        let p = pal(ui.ctx());
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, p.panel);
        let mut events = vec![];
        let n = ed.n();
        let font = theme::mono(FONT);
        let cw = ui.fonts_mut(|f| f.glyph_width(&font, '0')) + SPACING;
        let key = (ed.rev, (area.width() / 4.0) as i32, self.translations, self.grouping, self.fixed_per_row, self.show_features, self.show_primers, self.sites.len());
        if key != self.key || (cw - self.cw).abs() > 0.01 { self.rebuild(ed, area.width(), cw); self.key = key; }
        if let Some(pos) = self.pending_scroll.take() {
            if let Some(r) = self.rows.get((pos.clamp(0, (n - 1).max(0)) / self.per_row) as usize) { self.scroll_to = Some((r.top - area.height() / 3.0).max(0.0)); }
        }
        let is_dna = !ed.doc.is_protein();
        let focus_id = ui.id().with(self.focus_id);
        self.focus_widget = Some(focus_id);
        let mut sa = egui::ScrollArea::vertical().id_salt("seq-scroll").auto_shrink([false, false]);
        if let Some(y) = self.scroll_to.take() { sa = sa.vertical_scroll_offset(y) }
        let saved = ui.style().clone();
        let mut offset = 0.0f32;
        let out = ui.scope(|ui| {
            let v = &mut ui.style_mut().visuals.widgets;
            v.inactive.bg_fill = theme::scroll_thumb(p, false); v.hovered.bg_fill = theme::scroll_thumb(p, true); v.active.bg_fill = theme::scroll_thumb(p, true);
            for w in [&mut v.inactive, &mut v.hovered, &mut v.active] { w.corner_radius = CornerRadius::same(8); }
            sa.show_viewport(ui, |ui, viewport| {
                ui.set_style(saved);
                offset = viewport.min.y;
                if let Some(pos) = self.reveal.take() { self.into_view(pos, n, offset, area.height()); }
                let origin = ui.min_rect().min;
                let (rect, _) = ui.allocate_exact_size(vec2(area.width() - 12.0, self.total.max(1.0)), Sense::hover());
                let resp = ui.interact(rect, focus_id, Sense::click_and_drag());
                // asked for a few frames running, so one lost to the window that is closing does not leave the keys dead; never taken from a box someone is typing in
                if self.want_focus > 0 { self.want_focus -= 1; if ui.memory(|m| m.focused().is_none()) || self.want_focus == 3 { resp.request_focus(); } }
                ui.memory_mut(|m| m.set_focus_lock_filter(focus_id, EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape: false }));
                let painter = ui.painter_at(area);
                if self.rows.is_empty() { return (resp, origin, viewport) }
                let first = self.row_at(viewport.min.y).saturating_sub(2);
                let last = (self.row_at(viewport.max.y) + 2).min(self.rows.len() - 1);
                let pointer = resp.hover_pos();
                let mut hot = None;
                let mut hits: Vec<(Rect, Hit)> = vec![];
                self.aa_tips.borrow_mut().clear();
                for r in first..=last { self.paint_row(&painter, p, ed, r, origin, &mut hits, is_dna, n); }
                // what is under the pointer
                let under = pointer.and_then(|q| hits.iter().rev().find(|(rc, _)| rc.contains(q)).map(|(_, h)| h.clone()));
                if let Some(Hit::Enz(pos)) = &under { hot = Some(*pos) }
                // tooltips (`title` on the pieces of the JS view)
                let tip: Option<String> = match &under {
                    Some(Hit::Feature(id)) => ed.feature(*id).map(|f| if f.type0() == "primer_bind" && self.primers.iter().any(|q| q.id == *id && q.pa.is_some()) { let q = self.primers.iter().find(|q| q.id == *id).unwrap(); q.pa.as_ref().unwrap().tip(&q.name, q.bound) } else if f.type0() == "primer_bind" { let len: i64 = f.locations.iter().map(|l| (l.to - l.from).abs()).sum(); format!("Primer {}\nbinds {} bases", f.name.clone().unwrap_or_default(), len) } else { format!("{} ({})", f.name.clone().unwrap_or_default(), f.type0()) }),
                    Some(Hit::Enz(_)) => Some("Click to go to this site. Shift-click another to select and copy between them.".to_string()),
                    Some(Hit::Aa(lo, hi)) => self.aa_tips.borrow().get(&(*lo, *hi)).cloned(),
                    None => None,
                };
                self.ctx_under = match &under {
                    Some(Hit::Feature(id)) => crate::views::workbench::CtxTarget::Feature(*id),
                    Some(Hit::Enz(pos)) => { let name = self.sites.iter().find(|s| s.cut_top == *pos).map(|s| s.label()).unwrap_or_default(); crate::views::workbench::CtxTarget::Site { pos: *pos, name } }
                    _ => crate::views::workbench::CtxTarget::Bare,
                };
                let resp = if let Some(t) = tip { resp.on_hover_text(t) } else { resp };
                self.hot = hot;
                if let Some(h) = hot { self.paint_hot(&painter, p, h, origin, first, last, is_dna) }
                // the faint caret that follows the mouse
                if let (Some(q), None) = (pointer, &under) {
                    if self.drag.is_none() && !self.aa_drag {
                        let b = self.boundary_at(q.x - origin.x, q.y - origin.y, n);
                        let r = (b / self.per_row).min(self.rows.len() as i64 - 1).max(0) as usize;
                        let ri = &self.rows[r];
                        let off = PAD + ri.enz as f32 * ENZ_H;
                        let x = origin.x + self.gutter() + self.boundary_x(b - r as i64 * self.per_row);
                        painter.rect_filled(Rect::from_min_size(pos2(x - 1.0, origin.y + ri.top + off), vec2(2.0, ri.h - off)), 0.0, p.accent.gamma_multiply(0.5));
                    }
                }
                if under.is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand) }
                // pointer: press, drag, release
                let shift = ui.input(|i| i.modifiers.shift);
                if resp.double_clicked() { if let Some(Hit::Feature(id)) = &under { events.push(PaneEvent::EditFeature(*id)); self.drag = None; return (resp, origin, viewport) } }
                if resp.drag_started() || resp.clicked() && self.drag.is_none() && !self.aa_drag {
                    // where the button went down, not where the pointer is once egui has called it a drag (a few pixels on)
                    let press = if resp.drag_started() { ui.input(|i| i.pointer.press_origin()) } else { None };
                    let under = match press { Some(o) => hits.iter().rev().find(|(rc, _)| rc.contains(o)).map(|(_, h)| h.clone()), None => under.clone() };
                    if let Some(q) = press.or_else(|| resp.interact_pointer_pos()) {
                        match &under {
                            Some(Hit::Enz(pos)) => { let name = self.sites.iter().find(|s| s.cut_top == *pos).map(|s| s.label()).unwrap_or_default(); events.push(PaneEvent::Site { pos: *pos, name, shift }) }
                            Some(Hit::Aa(lo, hi)) => {
                                let (lo, hi) = (*lo, *hi + 1);
                                let range = match (shift, self.aa_anchor) { (true, Some(a)) => Range { from: a.from.min(lo), to: a.to.max(hi) }, _ => Range { from: lo, to: hi } };
                                if !(shift && self.aa_anchor.is_some()) { self.aa_anchor = Some(Range { from: lo, to: hi }) }
                                resp.request_focus();
                                events.push(PaneEvent::Select(Some(range)));
                                if !shift { self.aa_drag = true; self.last_aa = None }
                            }
                            Some(Hit::Feature(id)) => if let Some(f) = ed.feature(*id) {
                                let range = if f.locations.len() == 1 { Range { from: f.locations[0].from, to: f.locations[0].to } } else { Range { from: f.locations.iter().map(|l| l.from).min().unwrap_or(0), to: f.locations.iter().map(|l| l.to).max().unwrap_or(0) } };
                                resp.request_focus();
                                events.push(PaneEvent::Feature { id: *id, range, shift });
                            },
                            None => {
                                resp.request_focus();
                                let b = self.boundary_at(q.x - origin.x, q.y - origin.y, n);
                                // Shift-click selects from the cursor (or the fixed end of the selection) to the click
                                let anchor = if shift && ed.sel.is_some() { ed.ends().0 } else { b };
                                self.drag = Some(anchor);
                                events.push(PaneEvent::Select(Some(Range { from: anchor.min(b), to: anchor.max(b) })));
                            }
                        }
                    }
                }
                if resp.dragged() {
                    if let Some(q) = resp.interact_pointer_pos() {
                        if self.aa_drag {
                            if let Some(Hit::Aa(lo, hi)) = &under {
                                let r = match self.aa_anchor { Some(a) => Range { from: a.from.min(*lo), to: a.to.max(*hi + 1) }, None => Range { from: *lo, to: *hi + 1 } };
                                if self.last_aa != Some(r) { self.last_aa = Some(r); events.push(PaneEvent::Select(Some(r))) }
                            }
                        } else if let Some(start) = self.drag {
                            let b = self.boundary_at(q.x - origin.x, q.y - origin.y, n);
                            events.push(PaneEvent::Select(Some(Range { from: start.min(b), to: start.max(b) })));
                            // dragging past an edge scrolls
                            if q.y < area.top() + 16.0 { self.scroll_to = Some((offset - 30.0).max(0.0)) } else if q.y > area.bottom() - 16.0 { self.scroll_to = Some(offset + 30.0) }
                            ui.ctx().request_repaint();
                        }
                    }
                }
                if resp.drag_stopped() || resp.clicked() { self.drag = None; self.aa_drag = false }
                // the shift-held hover over amino acids after a click lights up the bases too
                if shift && self.aa_anchor.is_some() && self.drag.is_none() && !self.aa_drag {
                    if let Some(Hit::Aa(lo, hi)) = &under { let a = self.aa_anchor.unwrap(); let r = Range { from: a.from.min(*lo), to: a.to.max(*hi + 1) }; if self.last_aa != Some(r) { self.last_aa = Some(r); events.push(PaneEvent::Select(Some(r))) } }
                }
                (resp, origin, viewport)
            }).inner
        }).inner;
        let (resp, origin, _viewport) = out;
        // the focus ring (`.sv-scroll:focus-visible`)
        let focused = ui.memory(|m| m.has_focus(focus_id));
        if focused { ui.painter().rect_stroke(area, 0.0, Stroke::new(2.0_f32, p.accent), StrokeKind::Inside); }
        // IME: tell the system where the cursor is so its candidate window opens beside it
        if focused {
            let (_, f) = ed.ends();
            let r = ((f / self.per_row).max(0) as usize).min(self.rows.len().saturating_sub(1));
            if let Some(ri) = self.rows.get(r) {
                let x = origin.x + self.gutter() + self.boundary_x(f - r as i64 * self.per_row);
                let y = origin.y + ri.top + PAD + ri.enz as f32 * ENZ_H + ri.feat as f32 * LANE_H + ri.pf_h();
                let cur = Rect::from_min_size(pos2(x, y), vec2(1.0, LINE_H));
                ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput { rect: cur.expand2(vec2(200.0, 0.0)), cursor_rect: cur }));
                if !self.preedit.is_empty() { ui.painter().text(pos2(x + 2.0, y + LINE_H / 2.0), Align2::LEFT_CENTER, &self.preedit, theme::mono(FONT), p.ink); }
            }
        }
        if focused { crate::views::workbench::note_pane_keys(ui.ctx()); self.keys(ui, ed, offset, area.height(), &mut events); }
        crate::views::workbench::share_pane_response(resp, self.ctx_under.clone());
        events
    }

    fn keys(&mut self, ui: &mut Ui, ed: &Editor, offset: f32, view_h: f32, events: &mut Vec<PaneEvent>) {
        let n = ed.n();
        let evs: Vec<Event> = ui.input(|i| i.events.clone());
        // a working copy of the selection, so several keys in one frame add up
        let mut ghost = Editor::new(&ed.to_doc());
        ghost.sel = ed.sel; ghost.focus_at_start = ed.focus_at_start;
        let protein = ed.doc.is_protein();
        let typed_ok = |c: char| if protein { "ACDEFGHIKLMNPQRSTVWYXacdefghiklmnpqrstvwyx*".contains(c) } else { "ACGTUBDHKMNRSVWYacgtubdhkmnrsvwy".contains(c) };
        for e in evs {
            match e {
                Event::Key { key, pressed: true, modifiers, .. } => {
                    let cmd = modifiers.command;
                    if cmd && key == Key::A { events.push(PaneEvent::Select(Some(Range { from: 0, to: n }))); ghost.select_all(); continue }
                    if cmd || modifiers.alt { continue }
                    let name = match key { Key::ArrowLeft => "ArrowLeft", Key::ArrowRight => "ArrowRight", Key::ArrowUp => "ArrowUp", Key::ArrowDown => "ArrowDown", Key::Home => "Home", Key::End => "End", _ => "" };
                    if !name.is_empty() {
                        if let Some(f) = ghost.key_move(name, modifiers.shift, self.per_row) { events.push(PaneEvent::Select(ghost.sel)); self.into_view(f, n, offset, view_h); }
                    } else if key == Key::Backspace { events.push(PaneEvent::Edit(EditAction::Delete(-1))) }
                    else if key == Key::Delete { events.push(PaneEvent::Edit(EditAction::Delete(1))) }
                }
                // typing adds the letters of the alphabet; an IME commit is typing too
                Event::Text(t) => for c in t.chars() { if typed_ok(c) { events.push(PaneEvent::Edit(EditAction::Insert(c.to_string()))) } },
                Event::Ime(egui::ImeEvent::Commit(t)) => { self.preedit.clear(); if !t.is_empty() { events.push(PaneEvent::Edit(EditAction::Insert(t))) } }
                Event::Ime(egui::ImeEvent::Preedit(t)) => self.preedit = t,
                Event::Ime(egui::ImeEvent::Disabled) => self.preedit.clear(),
                Event::Paste(t) => if !t.is_empty() { events.push(PaneEvent::Edit(EditAction::Paste(t))) },
                Event::Copy => events.push(PaneEvent::Edit(EditAction::Copy)),
                Event::Cut => events.push(PaneEvent::Edit(EditAction::Cut)),
                _ => {}
            }
        }
    }

    fn paint_hot(&self, painter: &egui::Painter, p: &Palette, pos: i64, origin: egui::Pos2, first: usize, last: usize, is_dna: bool) {
        let red = Color32::from_rgb(0xe0, 0x31, 0x2b);
        let Some(s) = self.sites.iter().find(|s| s.cut_top == pos) else { return };
        for r in first..=last {
            let ri = &self.rows[r];
            let (a, b) = (r as i64 * self.per_row, (r as i64 * self.per_row + self.per_row).min(ri.row.to.max(ri.row.from)));
            let gx = origin.x + self.gutter();
            let dna_top = origin.y + ri.top + PAD + ri.enz as f32 * ENZ_H + ri.feat as f32 * LANE_H + ri.pf_h();
            if let Some(f) = s.from {
                let spans = if s.to > f { vec![(f, s.to)] } else { vec![(f, 1 << 40), (0, s.to)] };
                for (x0, x1) in spans {
                    let (lo, hi) = (x0.max(a), x1.min(b));
                    if lo < hi { painter.rect_filled(Rect::from_min_size(pos2(gx + self.col_x(lo - a), dna_top), vec2(self.col_x(hi - 1 - a) + self.cw - self.col_x(lo - a), 2.0 * LINE_H)), 6.0, p.site_bg); }
                }
            }
            if is_dna {
                if s.cut_top >= a && s.cut_top <= b { let x = gx + self.boundary_x(s.cut_top - a); painter.line_segment([pos2(x, dna_top), pos2(x, dna_top + LINE_H - 2.0)], Stroke::new(3.0_f32, red)); }
                if s.cut_bottom >= a && s.cut_bottom <= b { let x = gx + self.boundary_x(s.cut_bottom - a); painter.line_segment([pos2(x, dna_top + LINE_H), pos2(x, dna_top + 2.0 * LINE_H - 2.0)], Stroke::new(3.0_f32, red)); }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(&self, painter: &egui::Painter, p: &Palette, ed: &Editor, r: usize, origin: egui::Pos2, hits: &mut Vec<(Rect, Hit)>, is_dna: bool, n: i64) {
        let ri = &self.rows[r];
        let (a, b) = (ri.row.from, ri.row.to);
        let per = self.per_row;
        let gx = origin.x + self.gutter();
        let top = origin.y + ri.top;
        let mut y = top + PAD;
        let enz_top = y;
        let line_h = LINE_H;
        // selection behind the text, or the caret
        if let Some(sel) = ed.sel {
            let sy = enz_top + ri.enz as f32 * ENZ_H;
            if sel.from != sel.to {
                let spans = if sel.from <= sel.to { vec![(sel.from, sel.to)] } else { vec![(sel.from, n), (0, sel.to)] };
                for (s0, s1) in spans {
                    let (lo, hi) = (s0.max(a), s1.min(b));
                    if lo < hi { painter.rect_filled(Rect::from_min_max(pos2(gx + self.col_x(lo - a), sy), pos2(gx + self.col_x(hi - 1 - a) + self.cw, top + ri.h)), 5.0, p.sel); }
                }
            } else if sel.from >= a && sel.from <= b && (sel.from < b || b == n) {
                let x = gx + self.boundary_x(sel.from - a);
                painter.rect_filled(Rect::from_min_max(pos2(x - 1.0, sy), pos2(x + 1.0, top + ri.h)), 0.0, p.accent);
            }
        }
        // enzyme names with their leader lines
        let dna_top = enz_top + ri.enz as f32 * ENZ_H + ri.feat as f32 * LANE_H + ri.pf_h();
        if ri.enz > 0 {
            let mut ends = [f32::MIN; 2];
            for s in &self.sites {
                let pos = s.cut_top;
                if pos < a || pos > b || (pos == b && b != n) { continue }
                let x = gx + self.boundary_x(pos - a);
                let label = s.label();
                let row = if ends[0] < x { 0 } else if ends[1] < x { 1 } else { continue };
                ends[row] = x + (label.chars().count() as f32 + 1.0) * self.cw * 1.05;
                let label_top = enz_top + row as f32 * ENZ_H;
                painter.line_segment([pos2(x, label_top + ENZ_H - 1.0), pos2(x, dna_top)], Stroke::new(1.0_f32, p.site.gamma_multiply(0.55)));
                let marked = self.marked.contains(&pos);
                let hot = self.hot == Some(pos);
                let font = if s.unique || marked || hot { theme::bold(12.0) } else { theme::font(12.0) };
                let color = if hot { Color32::from_rgb(0xe0, 0x31, 0x2b) } else { p.site };
                let g = painter.layout_no_wrap(label, font, color);
                let rect = Rect::from_min_size(pos2(x - 2.0, label_top), vec2(g.size().x, 14.0));
                if hot { painter.rect(rect.expand2(vec2(6.0, 0.0)), 8.0, p.panel, Stroke::new(1.0_f32, color), StrokeKind::Inside); }
                if marked { painter.rect_stroke(rect.expand(1.0), 3.0, Stroke::new(2.0_f32, p.accent), StrokeKind::Outside); }
                painter.galley(pos2(x - 2.0, label_top), g, color);
                hits.push((rect, Hit::Enz(pos)));
            }
        }
        y = enz_top + ri.enz as f32 * ENZ_H;
        // annotation bars
        let fy0 = y;
        for f in &ri.row.features {
            let color = safe_colour(f.color.as_deref());
            let lane = f.lane.min(MAX_FEAT_LANES - 1);
            let x1 = gx + self.col_x(f.c0);
            let x2 = gx + self.col_x(f.c1 - 1) + self.cw;
            let fy = fy0 + lane as f32 * LANE_H;
            let rect = Rect::from_min_size(pos2(x1, fy), vec2(x2 - x1, 18.0));
            let id = f.id.as_ref().and_then(|v| v.as_i64()).unwrap_or(0);
            let name = f.name.clone().unwrap_or_default();
            let fwd = f.strand.unwrap_or(0) > 0 && f.ends_here;
            let rev = f.strand.unwrap_or(0) < 0 && f.starts_here;
            if f.type_.as_deref().is_some_and(is_intron) {
                // an intron is a line through the gene with its name on a patch of the background
                painter.rect_filled(Rect::from_min_size(pos2(x1, fy + 7.5), vec2(x2 - x1, 3.0)), 2.0, p.ink);
                let g = painter.layout_no_wrap(clip(&name, 40), theme::font(11.0), p.ink);
                let w = (g.size().x + 18.0).min(x2 - x1);
                let lr = Rect::from_center_size(pos2((x1 + x2) / 2.0, fy + 9.0), vec2(w, 18.0));
                painter.rect(lr, 9.0, p.bg, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
                painter.galley(pos2(lr.center().x - g.size().x / 2.0, fy + 9.0 - g.size().y / 2.0), g, p.ink);
            } else {
                painter.rect_filled(rect, 9.0, color);
                painter.rect_stroke(rect, 9.0, Stroke::new(1.0_f32, Color32::from_black_alpha(25)), StrokeKind::Inside);
                let ink = ink_on(f.color.as_deref());
                let (pl, pr) = (if rev { 16.0 } else { 9.0 }, if fwd { 16.0 } else { 9.0 });
                let avail = (rect.width() - pl - pr).max(0.0);
                let g = crate::widgets::ellipsis(painter, &name, theme::semibold(11.0), ink, avail);
                painter.with_clip_rect(rect).galley(pos2(rect.left() + pl, rect.center().y - g.size().y / 2.0), g, ink);
                if fwd { painter.text(pos2(rect.right() - 6.0, rect.center().y), Align2::RIGHT_CENTER, "›", theme::font(13.0), ink.gamma_multiply(0.6)); }
                if rev { painter.text(pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, "‹", theme::font(13.0), ink.gamma_multiply(0.6)); }
            }
            hits.push((rect, Hit::Feature(id)));
        }
        // dashed bridge over the gap between the parts of one annotation (`.sv-seg-link`)
        y = fy0 + ri.feat as f32 * LANE_H;
        // forward primers above the top strand
        self.paint_primers(painter, p, ri, true, a, b, gx, y, hits);
        y += ri.pf_h();
        // position number, then the two strands
        let numfont = theme::mono(FONT);
        painter.text(pos2(origin.x + 8.0 + (self.gutter() - 2.0 * self.cw), y + line_h / 2.0), Align2::RIGHT_CENTER, (a + 1).to_string(), numfont.clone(), p.muted);
        debug_assert_eq!(y, dna_top);
        let job = |s: &str, color: Color32| { let mut j = LayoutJob::single_section(grouped(s, self.group()), TextFormat { font_id: numfont.clone(), color, extra_letter_spacing: SPACING, ..Default::default() }); j.wrap.max_width = f32::INFINITY; painter.layout_job(j) };
        let g = job(&ri.row.seq, p.ink);
        painter.galley(pos2(gx, y + (line_h - g.size().y) / 2.0), g, p.ink);
        y += line_h;
        if is_dna {
            let comp = clonebio_core::dna::complement(&ri.row.seq);
            let g = job(&comp, p.muted);
            painter.galley(pos2(gx, y + (line_h - g.size().y) / 2.0), g, p.muted);
            y += line_h;
            self.paint_primers(painter, p, ri, false, a, b, gx, y, hits);
            y += ri.pr_h();
        }
        // amino acids under the coding annotations
        for t in ri.row.translations.iter().chain(ri.lk.iter()) {
            let lane = t.lane.min(MAX_TRANS_LANES - 1);
            let ty = y + lane as f32 * TRANS_H;
            for c in &t.codons {
                // one band across the codon's three bases (cut at the ends of the line), the letter on the middle base
                let is_split = t.id.as_ref().and_then(|v| v.as_i64()).is_some_and(|id| self.split.contains(&(id, c.index)));
                let (lo, hi) = if is_split { (c.col, c.col) } else { ((c.col - 1).max(0), (c.col + 1).min(per - 1).min(b - a - 1)) };
                let (x1, x2) = (gx + self.col_x(lo), gx + self.col_x(hi) + self.cw);
                let fill = if c.aa == "*" { Color32::from_rgb(0xff, 0xc4, 0xc9) } else if c.index % 2 == 1 { Color32::from_rgb(0xcf, 0xe3, 0xf7) } else { Color32::from_rgb(0xe3, 0xd9, 0xf6) };
                let rect = Rect::from_min_size(pos2(x1, ty + 10.0), vec2(x2 - x1 - 1.0, 15.0));
                painter.rect_filled(rect, 6.0, fill);
                painter.text(pos2(gx + self.col_x(c.col) + self.cw / 2.0, rect.center().y), Align2::CENTER_CENTER, &c.aa, theme::semibold(13.0), Color32::from_rgb(0x26, 0x30, 0x3c));
                if c.index == 0 || (c.index + 1) % 5 == 0 { painter.text(pos2(x1, ty + 5.0), Align2::LEFT_CENTER, (c.index + 1).to_string(), theme::font(9.0), p.muted); }
                let (glo, ghi) = (a + c.col - 1, a + c.col + 1);
                self.aa_tips.borrow_mut().insert((glo.max(0), ghi.min(n - 1)), if t.name.as_deref() == Some("linker") && t.id.as_ref().and_then(|v| v.as_i64()).is_some_and(|i| i < 0) { "linker".to_string() } else { (c.index + 1).to_string() });
                hits.push((rect, Hit::Aa(glo.max(0), ghi.min(n - 1))));
            }
        }
        // aligned reads under the reference, one line each: dots where the read agrees, its base where it differs, a dash where it lacks the base
        if !self.tracks.is_empty() {
            let ty = y + ri.trans as f32 * TRANS_H + 6.0;
            let refseq: Vec<char> = ed.doc.seq.chars().collect();
            for (k, t) in self.tracks.iter().enumerate() {
                let top = ty + k as f32 * TRACK_H;
                painter.text(pos2(origin.x + self.gutter() - 6.0, top + TRACK_H / 2.0), Align2::RIGHT_CENTER, &t.name, theme::semibold(11.0), p.muted);
                for i in a..b {
                    let c = t.cells.get(i as usize).copied().unwrap_or(' ');
                    if c == ' ' { continue }
                    let x = gx + self.col_x(i - a);
                    let rect = Rect::from_min_size(pos2(x, top), vec2(self.cw, TRACK_H));
                    let ref_base = refseq.get(i as usize).copied().unwrap_or(' ');
                    let (ch, col) = if c == '-' { ('–', p.muted) } else if !c.eq_ignore_ascii_case(&ref_base) { painter.rect_filled(rect.shrink2(vec2(0.0, 1.0)), 3.0, Color32::from_rgba_unmultiplied(240, 120, 110, 102)); (c, p.ink) } else { ('·', p.muted.gamma_multiply(0.7)) };
                    if t.ins.contains(&(i as usize)) { painter.line_segment([pos2(x, top + 1.0), pos2(x, top + TRACK_H - 1.0)], Stroke::new(2.0_f32, Color32::from_rgb(0x9a, 0x5f, 0xc0))); }
                    painter.text(rect.center(), Align2::CENTER_CENTER, ch, numfont.clone(), col);
                }
            }
        }
    }

    /// A primer drawn as its own letters lined up with the DNA it binds: paired letters tinted, mismatches red, a 5′ tail raised and
    /// italic, bulges in a small raised box, an arrowhead and the name at the 3′ end (`primersHtml` with a primer alignment).
    #[allow(clippy::too_many_arguments)]
    fn paint_aligned_primer(&self, painter: &egui::Painter, p: &Palette, pr: &Primer, pa: &Pa, a: i64, b: i64, gx: f32, top: f32, hits: &mut Vec<(Rect, Hit)>) {
        let rise = if pa.fwd { -TAIL_RISE } else { TAIL_RISE };
        let tint = p.primer.gamma_multiply(0.17);
        let (mut span_b, mut span_t): (Option<(i64, i64)>, Option<(i64, i64)>) = (None, None);
        let note = |s: &mut Option<(i64, i64)>, pos: i64| { *s = Some(s.map_or((pos, pos), |(l, h)| (l.min(pos), h.max(pos)))) };
        let cell = |painter: &egui::Painter, pos: i64, ch: char, mismatch: bool, tail: bool, dy: f32, hits: &mut Vec<(Rect, Hit)>| {
            if pos < a || pos >= b { return }
            let rect = Rect::from_min_size(pos2(gx + self.col_x(pos - a), top + dy), vec2(self.cw, 17.0));
            if mismatch { painter.rect_filled(rect, 2.0, Color32::from_rgba_unmultiplied(224, 90, 90, 72)); } else if !tail { painter.rect_filled(rect, 0.0, tint); }
            let col = if mismatch { p.error } else if tail { p.primer.gamma_multiply(0.75) } else { p.primer };
            painter.text(rect.center(), Align2::CENTER_CENTER, ch, theme::mono(14.0), col);
            hits.push((rect, Hit::Feature(pr.id)));
        };
        for o in &pa.ops {
            match o.t {
                't' => { if let Some(k) = o.p { let pos = pa.tail_pos(k); if pos >= a && pos < b { note(&mut span_t, pos - a); } cell(painter, pos, pa.p[k], false, true, rise, hits); } }
                'm' | 'x' => if let (Some(k), Some(j)) = (o.p, o.j) { let pos = pa.pos_t(j); if pos >= a && pos < b { note(&mut span_b, pos - a); } cell(painter, pos, pa.p[k], o.t == 'x', false, 0.0, hits); },
                'd' => if let Some(j) = o.j { let pos = pa.pos_t(j); if pos >= a && pos < b { note(&mut span_b, pos - a); } cell(painter, pos, '–', true, false, 0.0, hits); },
                _ => {}
            }
        }
        // one outline round the whole primer (`roundedPath(pts, 7)`): with a tail and a paired part in this row, ONE stepped outline that
        // follows the raised tail (two rectangles meeting at the seam); otherwise a plain box, raised when it is only the tail
        match (span_b, span_t) {
            (Some(gb), Some(gt)) => {
                let (lo, hi) = (gb.0.min(gt.0), gb.1.max(gt.1));
                let (l, w, r) = (gx + self.col_x(lo) - 6.0, self.col_x(hi) - self.col_x(lo) + self.cw + 12.0, TAIL_RISE);
                let seam = (if pa.fwd { self.col_x(gt.1) + self.cw + self.col_x(gb.0) } else { self.col_x(gb.1) + self.cw + self.col_x(gt.0) }) / 2.0 + gx - l;
                let h = 21.0;
                let (tail_y, pair_y) = if pa.fwd { (0.0, r) } else { (r, 0.0) };
                let pts: Vec<(f32, f32)> = if pa.fwd {
                    vec![(0.0, tail_y), (seam, tail_y), (seam, pair_y), (w, pair_y), (w, pair_y + h), (seam, pair_y + h), (seam, tail_y + h), (0.0, tail_y + h)]
                } else {
                    vec![(0.0, pair_y), (seam, pair_y), (seam, tail_y), (w, tail_y), (w, tail_y + h), (seam, tail_y + h), (seam, pair_y + h), (0.0, pair_y + h)]
                };
                let oy = top - if pa.fwd { r } else { 0.0 } - 1.0;
                let poly: Vec<egui::Pos2> = rounded_outline(&pts, 7.0).into_iter().map(|(x, y)| pos2(l + x, oy + y)).collect();
                crate::views::seqview::scene_paint::fill_polygon(painter, &poly, p.primer.gamma_multiply(0.09));
                painter.add(egui::Shape::closed_line(poly, Stroke::new(1.5_f32, p.primer)));
                hits.push((Rect::from_min_size(pos2(l, oy + tail_y), vec2(seam, h)), Hit::Feature(pr.id)));
                hits.push((Rect::from_min_size(pos2(l + seam, oy + pair_y), vec2(w - seam, h)), Hit::Feature(pr.id)));
            }
            (g, t) => if let Some((lo, hi)) = g.or(t) {
                let dy = if g.is_some() { 0.0 } else { rise };
                let r = Rect::from_min_max(pos2(gx + self.col_x(lo) - 6.0, top + dy - 1.0), pos2(gx + self.col_x(hi) + self.cw + 6.0, top + dy + 20.0));
                painter.rect_filled(r, 7.0, p.primer.gamma_multiply(0.09));
                painter.rect_stroke(r, 7.0, Stroke::new(1.5_f32, p.primer), StrokeKind::Inside);
            }
        }
        // bulges: the extra letters in a small red box above (forward) or below (reverse) the place they interrupt
        for (seq, bnd) in &pa.bulges {
            let r = if bnd % self.per_row == 0 && *bnd > 0 { bnd / self.per_row - 1 } else { bnd / self.per_row };
            if r * self.per_row != a { continue }
            let x = gx + self.boundary_x(bnd - a);
            let w = seq.chars().count() as f32 * self.cw * 0.78 + 8.0;
            let by = if pa.fwd { top - BULGE_H + 1.0 } else { top + PR_H - 3.0 };
            let rect = Rect::from_min_size(pos2(x - w / 2.0, by), vec2(w, BULGE_H + 2.0));
            painter.rect(rect, 4.0, Color32::from_rgba_unmultiplied(224, 90, 90, 72), Stroke::new(1.0_f32, p.error), StrokeKind::Inside);
            painter.text(rect.center(), Align2::CENTER_CENTER, seq, theme::mono(10.0), p.error);
            hits.push((rect, Hit::Feature(pr.id)));
        }
        // the 3′ end: an arrowhead and the name
        let end = pa.pos_t((pa.len - 1) as usize);
        if end >= a && end < b {
            let ec = end - a;
            let (ax, nx) = if pa.fwd { (gx + self.col_x(ec) + self.cw + 10.0, gx + self.col_x(ec) + 2.0 * self.cw + 14.0) } else { (gx + self.col_x(ec) - self.cw - 10.0, gx + self.col_x(ec) - self.cw - 14.0) };
            painter.text(pos2(ax + self.cw / 2.0, top + 8.0), Align2::CENTER_CENTER, if pa.fwd { "›" } else { "‹" }, theme::semibold(17.0), p.primer);
            let g = painter.layout_no_wrap(pr.name.clone(), theme::semibold(11.0), p.primer);
            let gp = if pa.fwd { pos2(nx, top + 8.5 - g.size().y / 2.0) } else { pos2(nx - g.size().x, top + 8.5 - g.size().y / 2.0) };
            hits.push((Rect::from_min_size(gp, g.size()), Hit::Feature(pr.id)));
            painter.galley(gp, g, p.primer);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_primers(&self, painter: &egui::Painter, p: &Palette, ri: &RowInfo, fwd: bool, a: i64, b: i64, gx: f32, y: f32, hits: &mut Vec<(Rect, Hit)>) {
        let lanes = if fwd { ri.pf } else { ri.pr };
        for pr in self.primers.iter().filter(|q| q.fwd == fwd) {
            let top = y + if fwd { ri.xf + (lanes.max(1) - 1).saturating_sub(pr.lane) as f32 * PR_H } else { pr.lane as f32 * PR_H };
            if let Some(pa) = &pr.pa { self.paint_aligned_primer(painter, p, pr, pa, a, b, gx, top, hits); continue }
            for &(s0, s1) in &pr.spans {
                let (lo, hi) = (s0.max(a), s1.min(b));
                if lo >= hi { continue }
                let (x1, x2) = (gx + self.col_x(lo - a), gx + self.col_x(hi - 1 - a) + self.cw);
                let rect = Rect::from_min_size(pos2(x1, top), vec2(x2 - x1, 14.0));
                // `.sv-primer`: a line on the side away from the DNA, an arrowhead at the 3' end, the name in italics
                let ly = if fwd { rect.bottom() } else { rect.top() };
                painter.line_segment([pos2(x1, ly), pos2(x2, ly)], Stroke::new(2.0_f32, p.primer));
                let tip = if fwd { vec![pos2(x2 + 1.0, ly - 4.0), pos2(x2 + 9.0, ly), pos2(x2 + 1.0, ly + 4.0)] } else { vec![pos2(x1 - 1.0, ly - 4.0), pos2(x1 - 9.0, ly), pos2(x1 - 1.0, ly + 4.0)] };
                if (fwd && s1 <= b) || (!fwd && s0 >= a) { painter.add(egui::Shape::convex_polygon(tip, p.primer, Stroke::NONE)); }
                let g = crate::widgets::ellipsis(painter, &pr.name, theme::semibold(10.5), p.primer, (rect.width() - 11.0).max(0.0));
                painter.galley(pos2(x1 + if fwd { 2.0 } else { 9.0 }, rect.center().y - g.size().y / 2.0 - if fwd { 1.0 } else { -1.0 }), g, p.primer);
                hits.push((rect, Hit::Feature(pr.id)));
            }
            let _ = pr.tip;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Hit { Feature(i64), Enz(i64), Aa(i64, i64) }

fn is_dna_doc(d: &Document) -> bool { d.molecule.as_deref() == Some("DNA") }

const LINKER_MAX: i64 = 90;

/// `linkerFeatures` plus the codons that straddle a gap (found by the same reading as the rows model).
pub fn linker_features(d: &Document) -> (Vec<clonebio_core::edit::Feature>, std::collections::HashSet<(i64, usize)>) {
    use clonebio_core::edit::{Feature, Location};
    let mut split = std::collections::HashSet::new();
    let cds: Vec<&Feature> = d.features.iter().filter(|f| f.type0() == "CDS").collect();
    for f in &cds {
        let Some(id) = f.id.as_ref().and_then(|v| v.as_i64()) else { continue };
        if f.locations.len() < 2 { continue }
        for c in rows::codons_of(&d.seq, f) { if c.hi - c.lo != 2 { split.insert((id, c.index)); } }
    }
    let simple: Vec<&&Feature> = cds.iter().filter(|f| f.locations.iter().all(|l| l.from < l.to)).collect();
    let mut sorted: Vec<(&Feature, i64, i64, i64)> = simple.iter().map(|f| (**f, f.locations.iter().map(|l| l.from).min().unwrap_or(0), f.locations.iter().map(|l| l.to).max().unwrap_or(0), f.locations.iter().map(|l| l.to - l.from).sum())).collect();
    sorted.sort_by_key(|x| x.1);
    let mut out = vec![];
    for w in sorted.windows(2) {
        let (a, b) = (w[0], w[1]);
        let gap = b.1 - a.2;
        if a.0.strand0() != b.0.strand0() || a.0.strand0() == 0 || gap <= 0 || gap > LINKER_MAX || gap % 3 != 0 { continue }
        if a.3 % 3 != 0 || b.3 % 3 != 0 { continue }
        out.push(Feature { id: Some(serde_json::json!(-(out.len() as i64) - 1)), type_: Some("CDS".into()), name: Some("linker".into()), strand: a.0.strand, locations: vec![Location::new(a.2, b.1, a.0.strand0())], ..Default::default() });
    }
    (out, split)
}

/// `roundedPath(pts, r)` of the Electron sequence view, flattened: a closed outline whose every corner is a quadratic curve through the
/// corner, starting and ending at most `r` (or half the shorter edge) away from it.
pub fn rounded_outline(pts: &[(f32, f32)], r: f32) -> Vec<(f32, f32)> {
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (p, c, q) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (li, lo) = ((c.0 - p.0).hypot(c.1 - p.1), (q.0 - c.0).hypot(q.1 - c.1));
        let k = r.min(li / 2.0).min(lo / 2.0);
        let a = (c.0 + (p.0 - c.0) * k / li, c.1 + (p.1 - c.1) * k / li);
        let b = (c.0 + (q.0 - c.0) * k / lo, c.1 + (q.1 - c.1) * k / lo);
        for s in 0..=6 { let t = s as f32 / 6.0; let u = 1.0 - t; out.push((u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)); }
    }
    out
}

#[cfg(test)]
mod outline_tests {
    use super::*;
    #[test]
    fn stepped_outline_stays_inside_its_corners_and_is_one_polygon() {
        let pts = [(0.0, 0.0), (50.0, 0.0), (50.0, 6.0), (120.0, 6.0), (120.0, 27.0), (50.0, 27.0), (50.0, 21.0), (0.0, 21.0)];
        let o = rounded_outline(&pts, 7.0);
        assert_eq!(o.len(), pts.len() * 7);
        for (x, y) in &o { assert!(*x >= 0.0 && *x <= 120.0 && *y >= 0.0 && *y <= 27.0) }
        assert!(!o.iter().any(|(x, y)| *x < 0.5 && *y < 0.5));
    }
}
