//! The trace viewer: the four fluorescence traces of a Sanger read with the base calls above their peaks and a quality bar for each
//! base. Scroll sideways, zoom, turn channels off, view the reverse complement, trim the weak ends, compare with a reference, edit
//! the base calls (every change logged and undoable). Port of `main:app/js/views/trace-view.js` and the `.tv-*` CSS.
//!
//! The window of bases to trust is automatic until a start and end are typed; it is kept in the shared `window` so the Sanger reads
//! tab uses it (the JS `trimState.window`). Dye blobs can be hidden and mixed peaks marked with their ambiguity codes.
use super::{data_table, fixed, n, num_field, open_sequences, publish_trace, qc_trace, rich, slider, withdraw_trace, OpenTrace, Request, Span};
use crate::{icons::Icon, state::AppCtx, theme::{self, pal}, view::View, widgets::{self, Btn}};
use clonebio_core::{abif, align, dna, formats::{make_doc, Doc, DocParts}, trace_qc::{self as qc, BlobOpts, Mixed, MixedOpts, Traces, TrimOpts}};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Rect, Sense, Stroke, Ui};
use serde_json::Value;
use std::sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex};

pub const HEIGHT: f32 = 300.0;
pub const QBAR: f32 = 28.0;
pub const TOP: f32 = 46.0;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// `A`, `C`, `G`, `T` as the view colours them; G is drawn in the text colour so it shows in both themes.
pub fn channel_color(c: char, ink: Color32) -> Color32 {
    match c { 'A' => Color32::from_rgb(0x2d, 0x9d, 0x57), 'C' => Color32::from_rgb(0x2f, 0x6f, 0xd6), 'T' => Color32::from_rgb(0xd9, 0x46, 0x3f), _ => ink }
}

/// The read as shown (turned round when "reverse complement" is on).
#[derive(Clone, Debug, Default)]
pub struct Shown { pub bases: String, pub quality: Vec<f64>, pub peaks: Vec<f64>, pub edited: Vec<bool>, pub traces: Traces, pub length: f64 }
impl Shown {
    pub fn qc(&self) -> qc::Trace { qc::Trace { bases: self.bases.clone(), quality: self.quality.clone(), peaks: self.peaks.clone(), traces: self.traces.clone(), length: Some(self.length) } }
    pub fn len(&self) -> usize { self.bases.chars().count() }
    pub fn base(&self, k: usize) -> char { self.bases.chars().nth(k).unwrap_or('N') }
    fn series(&self, c: char) -> &[f64] { match c { 'A' => &self.traces.a, 'C' => &self.traces.c, 'G' => &self.traces.g, _ => &self.traces.t } }
}

/// The reverse complement of a shown read: bases complemented, everything else turned round, the channels swapped A<->T, C<->G.
pub fn reversed(b: &Shown) -> Shown {
    let n = b.length;
    let flip = |a: &[f64]| a.iter().rev().copied().collect::<Vec<f64>>();
    Shown {
        bases: dna::reverse_complement(&b.bases),
        quality: flip(&b.quality),
        edited: b.edited.iter().rev().copied().collect(),
        peaks: b.peaks.iter().map(|p| n - 1.0 - p).rev().collect(),
        traces: Traces { a: flip(&b.traces.t), c: flip(&b.traces.g), g: flip(&b.traces.c), t: flip(&b.traces.a) },
        length: n,
    }
}

/// A difference between the read and the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff { pub k: usize, pub kind: &'static str, pub ref_pos: usize, pub ref_: String, pub base: String }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum St { Mm, Ins, Del }

/// The result of comparing the called bases with a reference.
#[derive(Clone, Debug, Default)]
pub struct Compared { pub diffs: Vec<Diff>, pub status: Vec<Option<St>>, pub note: String, pub cover: Option<(usize, usize)> }

/// Align the read to the reference (overlap alignment: the read may overhang it); each difference inside the aligned part is marked.
pub fn compare_with(reference: &str, read_bases: &str) -> Compared {
    let mut out = Compared::default();
    let (rf, rd) = (reference.to_uppercase(), read_bases.to_uppercase());
    let o = align::Options { mode: align::Mode::Overlap, ..Default::default() };
    let fwd = match align::pairwise(&rf, &rd, &o) { Ok(r) => r, Err(e) => { out.note = e; return out; } };
    let rev = match align::pairwise(&rf, &dna::reverse_complement(&rd), &o) { Ok(r) => r, Err(e) => { out.note = e; return out; } };
    if rev.score > fwd.score { out.note = "This read matches the reference on the other strand. Tick \"Reverse complement\" to compare it.".into(); return out; }
    if fwd.score <= 0.0 || fwd.matches < 20 { out.note = "This read does not match the reference.".into(); return out; }
    let (a, b): (Vec<char>, Vec<char>) = (fwd.a.chars().collect(), fwd.b.chars().collect());
    let (mut first, mut last) = (-1i64, -1i64);
    for i in 0..a.len() { if a[i] != '-' && b[i] != '-' { if first < 0 { first = i as i64; } last = i as i64; } }
    let (mut ri, mut ki) = (0usize, 0usize);
    let (mut c0, mut c1) = (-1i64, -1i64);
    out.status = vec![None; rd.chars().count() + 2];
    for i in 0..a.len() {
        let (x, y) = (a[i], b[i]);
        let inside = (i as i64) > first && (i as i64) < last;
        if x != '-' && y != '-' {
            if c0 < 0 { c0 = ri as i64; }
            c1 = ri as i64 + 1;
            if x != y && y != 'N' { out.status[ki] = Some(St::Mm); out.diffs.push(Diff { k: ki, kind: "mismatch", ref_pos: ri, ref_: x.to_string(), base: y.to_string() }); }
            ri += 1; ki += 1;
        } else if x == '-' {
            if inside { out.status[ki] = Some(St::Ins); out.diffs.push(Diff { k: ki, kind: "insertion", ref_pos: ri, ref_: String::new(), base: y.to_string() }); }
            ki += 1;
        } else {
            if inside { out.status[ki] = out.status[ki].or(Some(St::Del)); out.diffs.push(Diff { k: ki, kind: "deletion", ref_pos: ri, ref_: x.to_string(), base: String::new() }); }
            ri += 1;
        }
    }
    out.note = if out.diffs.is_empty() { "No differences from the reference over the part of it this read covers.".into() } else { String::new() };
    out.cover = Some(((c0 + 1).max(0) as usize, c1.max(0) as usize));
    out
}

/// A time stamp like `2026-12-10T09:30:00.000Z` for the change log.
pub fn iso_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", if m <= 2 { y + 1 } else { y }, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// The window of bases to trust as the view reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region { pub from: f64, pub to: f64, pub manual: bool }

/// Everything about the trace tab except drawing.
pub struct TraceModel {
    pub name: String,
    pub instrument: String,
    pub base: qc::Trace,
    pub length: f64,
    pub editor: Option<qc::Editor>,
    pub cur_unrev: Shown,
    pub cur: Shown,
    pub scale: f32,
    pub channels: [bool; 4],
    pub reverse: bool,
    pub min_q: f64,
    pub selected: Option<usize>,
    pub show_q: bool,
    pub ref_sel: Option<usize>,
    pub refs: Vec<(String, String)>,
    pub cmp: Compared,
    pub window: Arc<Mutex<Option<(f64, f64)>>>,
    pub mask: bool,
    pub mixed_on: bool,
    pub blobs: Vec<qc::Span>,
    pub mixed: Option<Mixed>,
    pub edit: bool,
    pub info: String,
    pub scroll_x: f32,
    pub w: f32,
    pub reason: String,
    pub ins_base: usize,
}

impl TraceModel {
    pub fn new(t: &abif::Trace, name: &str) -> Self {
        let base = qc_trace(t);
        let length = t.length as f64;
        let editor = qc::Editor::new(&base).ok();
        let cur_unrev = Shown { bases: base.bases.clone(), quality: base.quality.clone(), peaks: base.peaks.clone(), edited: vec![false; base.bases.chars().count()], traces: base.traces.clone(), length };
        let mut m = TraceModel {
            name: if name.is_empty() { if t.name.is_empty() { "Trace".into() } else { t.name.clone() } } else { name.to_string() }, instrument: t.instrument.clone(), base, length, editor,
            cur: cur_unrev.clone(), cur_unrev, scale: 1.6, channels: [true; 4], reverse: false, min_q: 20.0, selected: None, show_q: true, ref_sel: None, refs: vec![], cmp: Compared::default(),
            window: Arc::new(Mutex::new(None)), mask: true, mixed_on: false, blobs: vec![], mixed: None, edit: false, info: String::new(), scroll_x: 0.0, w: 800.0, reason: String::new(), ins_base: 4,
        };
        m.redraw();
        m.select(None);
        m
    }
    fn sync_base(&mut self) {
        if let Some(e) = &self.editor {
            let c = e.current();
            self.cur_unrev = Shown { bases: c.bases, quality: c.quality, peaks: c.peaks, edited: c.edited, traces: self.base.traces.clone(), length: self.length };
        }
    }
    /// Recompute what depends on the read as shown.
    pub fn redraw(&mut self) {
        self.cur = if self.reverse { reversed(&self.cur_unrev) } else { self.cur_unrev.clone() };
        let q = self.cur.qc();
        self.blobs = if self.mask { qc::find_blobs(&q, &BlobOpts::default()) } else { vec![] };
        self.mixed = if self.mixed_on { Some(qc::mixed_peaks(&q, &MixedOpts::default())) } else { None };
        self.compare();
    }
    pub fn compare(&mut self) {
        self.cmp = Compared::default();
        if let Some((_, seq)) = self.ref_sel.and_then(|i| self.refs.get(i)) { self.cmp = compare_with(seq, &self.cur.bases); }
    }
    pub fn win(&self) -> Option<(f64, f64)> { *self.window.lock().unwrap() }
    pub fn region(&self) -> Region {
        let n = self.cur.len() as f64;
        let mut o = TrimOpts { min_q: Some(self.min_q), mask_blobs: false, ..Default::default() };
        if let Some((a, b)) = self.win() { if self.reverse { o.from = Some(n - b); o.to = Some(n - a); } else { o.from = Some(a); o.to = Some(b); } }
        let t = qc::trim(&self.cur.qc(), &o);
        Region { from: t.from, to: t.to, manual: t.manual }
    }
    pub fn set_window(&mut self, from_shown: f64, to_shown: f64) {
        let n = self.cur.len() as f64;
        let a = from_shown.clamp(0.0, n);
        let b = to_shown.clamp(a, n);
        *self.window.lock().unwrap() = Some(if self.reverse { (n - b, n - a) } else { (a, b) });
    }
    /// Set the window in the read's own direction (what the Sanger tab sees); for tests.
    pub fn set_window_for_test(&self, from: f64, to: f64) { *self.window.lock().unwrap() = Some((from, to)); }
    pub fn auto_window(&mut self) { *self.window.lock().unwrap() = None; }
    pub fn in_blob(&self, k: usize) -> bool { self.mask && self.blobs.iter().any(|b| k >= b.from && k < b.to) }
    pub fn set_reverse(&mut self, on: bool) { self.reverse = on; self.selected = None; self.redraw(); self.scroll_x = 0.0; self.select(None); }
    pub fn set_ref(&mut self, i: Option<usize>) { self.ref_sel = i; self.compare(); }
    /// Click a base to see its quality.
    pub fn select(&mut self, k: Option<usize>) {
        self.selected = k;
        self.info = match k {
            Some(k) if k < self.cur.len() => {
                let q = self.cur.quality[k];
                format!("Base {}: {} \u{b7} quality {} ({}) \u{b7} scan point {}", k + 1, self.cur.base(k), crate::views::align::fixed(q, 0).trim_end_matches(".0"), if q >= 30.0 { "high" } else if q >= self.min_q { "fair" } else { "low" }, crate::views::align::fixed(self.cur.peaks[k], 0))
            }
            _ => "Click a base to see its quality. Left and right arrow keys move along the read.".into(),
        };
    }
    pub fn center_on(&mut self, k: usize) { self.scroll_x = (self.cur.peaks[k] as f32 * self.scale - self.w / 2.0).max(0.0); self.clamp(); }
    pub fn content_w(&self) -> f32 { (self.cur.length as f32 * self.scale + 40.0).max(self.w) }
    pub fn clamp(&mut self) { self.scroll_x = self.scroll_x.clamp(0.0, (self.content_w() - self.w).max(0.0)); }
    pub fn set_scale(&mut self, s: f32) {
        let mid = (self.scroll_x + self.w / 2.0) / self.scale;
        self.scale = s;
        self.scroll_x = mid * s - self.w / 2.0;
        self.clamp();
    }
    /// Left and right arrows: move the selected base by one and keep it in view.
    pub fn arrow(&mut self, right: bool) {
        let n = self.cur.len();
        if n == 0 { return; }
        let k = (self.selected.unwrap_or(0) as i64 + if right { 1 } else { -1 }).clamp(0, n as i64 - 1) as usize;
        self.select(Some(k));
        let x = self.cur.peaks[k] as f32 * self.scale;
        if x < self.scroll_x + 30.0 || x > self.scroll_x + self.w - 30.0 { self.scroll_x = (x - self.w / 2.0).max(0.0); self.clamp(); }
    }
    /// The base nearest a click at `x` (canvas pixels from the left), if within 20 px.
    pub fn base_at(&self, x: f32) -> Option<usize> {
        let x = x + self.scroll_x;
        let (mut best, mut bd) = (None, f32::MAX);
        for (k, p) in self.cur.peaks.iter().enumerate() { let d = (*p as f32 * self.scale - x).abs(); if d < bd { bd = d; best = Some(k); } }
        best.filter(|_| bd < 20.0)
    }
    fn shift_window(&mut self, index: usize, delta: f64) {
        let Some((from, to)) = self.win() else { return };
        let (mut f, mut t) = (from, to);
        let i = index as f64;
        if i < f { f += delta; t += delta; } else if i < t { t += delta; }
        *self.window.lock().unwrap() = Some((f, t));
    }
    /// `kind`: "set" (with a base), "remove", "insert" (with a base) or "undo". Changes only the forward read with editing on.
    pub fn apply_edit(&mut self, kind: &str, arg: Option<&str>) {
        if self.editor.is_none() || self.reverse || !self.edit { return; }
        let now = Value::String(iso_now());
        let reason = self.reason.trim().to_string();
        let r = if reason.is_empty() { None } else { Some(reason.as_str()) };
        let k = self.selected;
        let res: Result<(), String> = (|| {
            let e = self.editor.as_mut().unwrap();
            match kind {
                "set" => { let Some(k) = k else { return Err("Click a base first, then type A, C, G, T or N.".into()) }; e.set(k as f64, arg, r, Some(&now)).map(|_| ()).map_err(|x| x.message) }
                "remove" => { let Some(k) = k else { return Err("Click the base to remove first.".into()) }; e.remove(k as f64, r, Some(&now)).map(|_| ()).map_err(|x| x.message) }
                "insert" => { let Some(k) = k else { return Err("Click the base to insert before first.".into()) }; e.insert(k as f64, arg, r, Some(&now)).map(|_| ()).map_err(|x| x.message) }
                _ => e.undo(Some(&now)).map(|_| ()).map_err(|x| x.message),
            }
        })();
        if let Err(msg) = res { self.info = msg; return; }
        // the window keeps its place when a base goes in or out
        match kind { "remove" => self.shift_window(k.unwrap_or(0), -1.0), "insert" => self.shift_window(k.unwrap_or(0), 1.0), _ => {} }
        let before = self.cur_unrev.len() as i64;
        self.sync_base();
        if kind == "undo" { let d = self.cur_unrev.len() as i64 - before; if d != 0 { self.shift_window(k.unwrap_or(0), d as f64); } }
        self.redraw();
        let len = self.cur.len() as i64;
        let sel = self.selected.map(|s| (s as i64).min(len - 1)).filter(|s| *s >= 0).map(|s| s as usize);
        self.select(sel);
    }
    /// The bases of the whole read, or of the reliable part, as a document to open as a sequence.
    pub fn as_doc(&self, good: bool) -> Result<Doc, String> {
        let r = if good { let r = self.region(); (r.from as usize, r.to as usize) } else { (0, self.cur.len()) };
        if r.1 <= r.0 { return Err(format!("No reliable part at Q{}. Lower the quality level or open all the bases.", self.min_q)); }
        let codes: std::collections::HashMap<usize, String> = self.mixed.as_ref().map(|m| m.calls.iter().map(|c| (c.index, c.code.clone())).collect()).unwrap_or_default();
        let mut sq = String::new();
        for k in r.0..r.1 {
            if self.in_blob(k) { sq.push('N'); } else if let Some(c) = codes.get(&k) { sq.push_str(c); } else { sq.push(self.cur.base(k)); }
        }
        let sq: String = sq.chars().map(|c| if "ACGTRYSWKMBDHVN".contains(c) { c } else { 'N' }).collect();
        let name = format!("{}{}{}", self.name, if good { " (reliable part)" } else { " (called bases)" }, if self.reverse { " rc" } else { "" });
        Ok(make_doc(DocParts { name: Some(name), molecule: Some("DNA".into()), seq: Some(sq), circular: false, ..Default::default() }))
    }
    /// The header line as spans: (text, bold).
    pub fn head(&self) -> Vec<(String, bool)> {
        let r = self.region();
        let nb = self.cur.len();
        let mut s = format!(" \u{b7} {} bases \u{b7} {} scan points", n(nb), n(self.length as usize));
        if !self.instrument.is_empty() { s += &format!(" \u{b7} {}", self.instrument); }
        s += &format!(" \u{b7} {}: bases {}", if r.manual { "your window" } else { "reliable part" }, if r.to > r.from { format!("{}\u{2013}{} ({})", n(r.from as usize + 1), n(r.to as usize), n((r.to - r.from) as usize)) } else { format!("none at Q{}", self.min_q) });
        if self.mask && !self.blobs.is_empty() { s += &format!(" \u{b7} {} dye blob{} hidden", self.blobs.len(), if self.blobs.len() == 1 { "" } else { "s" }); }
        if let Some(m) = &self.mixed { s += &format!(" \u{b7} {} mixed position{}", m.calls.len(), if m.calls.len() == 1 { "" } else { "s" }); }
        vec![(self.name.clone(), true), (s, false)]
    }
    /// The change log lines for the table: (n, change, why, when).
    pub fn log_rows(&self) -> Vec<Vec<String>> {
        let Some(e) = &self.editor else { return vec![] };
        e.log().iter().map(|l| {
            let idx = clonebio_core::numfmt::js_num(l.index);
            vec![l.n.to_string(),
                match l.op.as_str() { "set" => format!("base {}: {} \u{2192} {}", idx, l.was, l.now), "remove" => format!("removed base {} ({})", idx, l.was), "insert" => format!("inserted {} before base {}", l.now, idx), _ => format!("undid change {}", l.undoes.unwrap_or(0)) },
                if l.op == "undo" { String::new() } else { l.reason.clone() },
                l.at.as_str().unwrap_or("").replace('T', " ").trim_end_matches(".000Z").to_string() + if l.at.as_str().is_some() { "Z" } else { "" }]
        }).collect()
    }
}

/// The trace tab.
pub struct TraceView {
    pub id: u64,
    pub m: Option<TraceModel>,
    pub requests: Vec<Request>,
    ref_labels: Vec<(u64, String)>,
    /// Choose this open sequence (by name) as the comparison as soon as the list of open sequences is known.
    pub want_ref: Option<String>,
}

impl Drop for TraceView { fn drop(&mut self) { withdraw_trace(self.id); } }

impl TraceView {
    /// A tab with no trace yet (what the app makes when the tab is opened without one).
    pub fn empty() -> Self { TraceView { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), m: None, requests: vec![], ref_labels: vec![], want_ref: None } }
    pub fn new(trace: &abif::Trace, name: &str) -> Self {
        let mut v = TraceView::empty();
        let m = TraceModel::new(trace, name);
        publish_trace(OpenTrace { id: v.id, name: m.name.clone(), trace: Arc::new(m.base.clone()), window: m.window.clone() });
        v.m = Some(m);
        v
    }
    pub fn from_bytes(name: &str, bytes: &[u8]) -> Result<Self, String> { let t = clonebio_core::tracefiles::parse_any(bytes)?; Ok(TraceView::new(&t, name)) }
}

impl View for TraceView {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { self.m.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| "Trace".into()) }
    fn icon(&self) -> Icon { Icon::Trace }
    fn meta(&self) -> String { self.m.as_ref().map(|m| format!("{} bp", n(m.cur_unrev.len()))).unwrap_or_default() }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, p.bg);
        let Some(m) = self.m.as_mut() else {
            ui.painter().text(full.center(), Align2::CENTER_CENTER, "No trace is open. Open an .ab1 file.", theme::font(13.0), p.muted);
            return;
        };
        // the sequences open in other tabs, for "Compare with"
        let labels: Vec<(u64, String)> = ctx.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).filter(|d| d.molecule != "protein").map(|d| (t.id, d.name.clone()))).collect();
        if labels != self.ref_labels {
            let chosen = m.ref_sel.and_then(|i| self.ref_labels.get(i)).map(|x| x.0);
            self.ref_labels = labels;
            m.refs = open_sequences(ctx).into_iter().filter(|(_, _, d)| d.molecule != "protein").map(|(_, name, d)| (name, d.seq)).collect();
            m.ref_sel = chosen.and_then(|id| self.ref_labels.iter().position(|x| x.0 == id));
            if let Some(w) = self.want_ref.take() { m.ref_sel = m.refs.iter().position(|r| r.0 == w); }
            m.compare();
        }
        let mut open: Option<Doc> = None;
        let mut cmp: Option<Doc> = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(16.0, 12.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut child;
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let avail_w = ui.available_width() - 12.0;
        widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("tv-all").auto_shrink([false, false]), |ui| {
            ui.set_max_width(avail_w);
            let spans: Vec<Span> = m.head().into_iter().map(|(t, b)| if b { Span::b(t) } else { Span::t(t) }).collect();
            rich(ui, &spans, 13.0, 19.5, p.ink);
            let w0 = ui.available_width();
            bar(ui, m, &mut open, &mut cmp);
            // some control in the bar widens the parent's rect; keep the stage's width for what follows
            let rest = Rect::from_min_size(ui.cursor().min, vec2(w0, 100000.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 316.0), Sense::click_and_drag());
            canvas(ui, m, rect, &resp);
            rich(ui, &[Span::t(if m.info.is_empty() { " ".to_string() } else { m.info.clone() })], 13.0, 20.0, p.muted);
            tables(ui, m);
            });
        });
        if let Some(d) = open { ctx.open_doc(d); }
        if let Some(d) = cmp { self.requests.push(Request::CompareWith { name: d.name.clone(), seq: d.seq.clone() }); }
    }
}

fn check(ui: &mut Ui, v: &mut bool, label: &str, enabled: bool) -> bool {
    fit(ui, lw(ui, label) + 24.0);
    let mut b = *v;
    let r = ui.add_enabled_ui(enabled, |ui| widgets::checkbox(ui, &mut b, label)).inner;
    let ch = r.changed() || b != *v;
    *v = b;
    ch && enabled
}

/// `.tv-bar` is a flex-wrap row whose items are label + control pairs: a nested `ui.horizontal` is one block to egui and would run off the
/// edge, so start a new row when the pair (about `w` px) does not fit in what is left.
fn fit(ui: &mut Ui, w: f32) {
    // the visible edge, not the layout rect: a control that is wider than the pane widens the rect and `available_width` then lies
    let room = ui.available_width().min(ui.clip_rect().right() - 12.0 - ui.cursor().min.x);
    if room < w + 14.0 { ui.end_row(); }
}
fn lw(ui: &Ui, t: &str) -> f32 { ui.painter().layout_no_wrap(t.to_string(), theme::font(13.0), pal(ui.ctx()).ink).size().x + 8.0 }

fn bar(ui: &mut Ui, m: &mut TraceModel, open: &mut Option<Doc>, cmp: &mut Option<Doc>) {
    let p = pal(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 8.0);
        for (i, c) in ['A', 'C', 'G', 'T'].into_iter().enumerate() {
            let mut on = m.channels[i];
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if widgets::checkbox(ui, &mut on, "").changed() { m.channels[i] = on; }
                ui.add_space(-6.0);
                let r = ui.label(egui::RichText::new(format!(" {c}")).font(theme::bold(14.0)).color(channel_color(c, p.ink)));
                if r.interact(Sense::click()).clicked() { m.channels[i] = !m.channels[i]; }
            });
        }
        fit(ui, lw(ui, "Zoom") + 129.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Zoom").font(theme::font(13.0)).color(p.ink));
            let mut s = m.scale;
            if slider(ui, &mut s, 0.4, 6.0, 0.1, 129.0).changed() { m.set_scale(s); }
        });
        if !m.refs.is_empty() {
            fit(ui, lw(ui, "Compare with") + 150.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Compare with").font(theme::font(13.0)).color(p.ink));
                let mut opts: Vec<String> = vec!["nothing".into()];
                opts.extend(m.refs.iter().map(|r| r.0.clone()));
                let refs: Vec<&str> = opts.iter().map(|s| s.as_str()).collect();
                let mut sel = m.ref_sel.map(|i| i + 1).unwrap_or(0);
                if widgets::dropdown(ui, "tv-ref", &mut sel, &refs) { m.set_ref(if sel == 0 { None } else { Some(sel - 1) }); }
            });
        }
        let mut rev = m.reverse;
        if check(ui, &mut rev, "Reverse complement", true) { m.set_reverse(rev); }
        check(ui, &mut m.show_q, "Quality", true);
        fit(ui, lw(ui, "Reliable at Q") + 64.0);
        {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(egui::RichText::new("Reliable at Q").font(theme::font(13.0)).color(p.ink));
            if let Some(v) = num_field(ui, egui::Id::new("tv-minq"), m.min_q, 64.0) { m.min_q = v.clamp(1.0, 60.0); }
            ui.spacing_mut().item_spacing.x = 14.0;
        }
        let r = m.region();
        let wf; let wt;
        fit(ui, lw(ui, "Window from") + 64.0);
        {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(egui::RichText::new("Window from").font(theme::font(13.0)).color(p.ink));
            wf = num_field(ui, egui::Id::new(("tv-winfrom", r.from as i64)), r.from + 1.0, 64.0);
            ui.spacing_mut().item_spacing.x = 14.0;
        }
        fit(ui, lw(ui, "to") + 64.0);
        {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(egui::RichText::new("to").font(theme::font(13.0)).color(p.ink));
            wt = num_field(ui, egui::Id::new(("tv-winto", r.to as i64)), r.to, 64.0);
            ui.spacing_mut().item_spacing.x = 14.0;
        }
        if wf.is_some() || wt.is_some() { m.set_window(wf.map(|a| a - 1.0).unwrap_or(r.from), wt.unwrap_or(r.to)); }
        if Btn::new("Automatic window").enabled(m.win().is_some()).show(ui).clicked() { m.auto_window(); }
        if m.editor.is_some() {
            let mut e = m.edit;
            if check(ui, &mut e, "Edit bases", !m.reverse) { m.edit = e; }
            if m.edit && !m.reverse {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Why").font(theme::font(13.0)).color(p.ink));
                    widgets::TextInput::new(&mut m.reason).hint("optional").width(150.0).show(ui);
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Insert").font(theme::font(13.0)).color(p.ink));
                    widgets::dropdown(ui, "tv-ins", &mut m.ins_base, &["A", "C", "G", "T", "N"]);
                });
                if Btn::new("Insert before selected").show(ui).clicked() { let b = ["A", "C", "G", "T", "N"][m.ins_base]; m.apply_edit("insert", Some(b)); }
                if Btn::new("Remove selected").show(ui).clicked() { m.apply_edit("remove", None); }
            }
        }
        let mut mask = m.mask;
        if check(ui, &mut mask, "Hide dye blobs", true) { m.mask = mask; m.redraw(); }
        let mut mx = m.mixed_on;
        if check(ui, &mut mx, "Mark mixed peaks", true) { m.mixed_on = mx; m.redraw(); }
        if Btn::new("Open all bases as a sequence").show(ui).clicked() { match m.as_doc(false) { Ok(d) => *open = Some(d), Err(e) => m.info = e } }
        if Btn::new("Open reliable part").show(ui).clicked() { match m.as_doc(true) { Ok(d) => *open = Some(d), Err(e) => m.info = e } }
        if Btn::new("Compare with a sequence\u{2026}").show(ui).clicked() { match m.as_doc(false) { Ok(d) => *cmp = Some(d), Err(e) => m.info = e } }
    });
}

fn tables(ui: &mut Ui, m: &mut TraceModel) {
    let p = pal(ui.ctx());
    let mut jump: Option<usize> = None;
    // differences from the reference
    if let Some(label) = m.ref_sel.and_then(|i| m.refs.get(i)).map(|r| r.0.clone()) {
        if !m.cmp.note.is_empty() { rich(ui, &[Span::t(m.cmp.note.clone())], 12.0, 18.0, p.muted); }
        if !m.cmp.diffs.is_empty() {
            let cover = m.cmp.cover.map(|c| format!(" over its bases {}\u{2013}{}", n(c.0), n(c.1))).unwrap_or_default();
            rich(ui, &[Span::t(format!("{} difference{} from {}{}. A difference at low quality is more likely a miscall than a real change.", m.cmp.diffs.len(), if m.cmp.diffs.len() == 1 { "" } else { "s" }, label, cover))], 12.0, 18.0, p.muted);
            let rows: Vec<Vec<String>> = m.cmp.diffs.iter().map(|d| {
                let q = m.cur.quality.get(d.k).copied().unwrap_or(0.0);
                vec![(d.k + 1).to_string(), n(d.ref_pos + 1), match d.kind { "mismatch" => format!("{} \u{2192} {}", d.ref_, d.base), "insertion" => format!("extra {}", d.base), _ => format!("missing {}", d.ref_) }, format!("{}{}", fixed(q, 0), if q < m.min_q { " (low)" } else { "" })]
            }).collect();
            if let Some(i) = data_table(ui, "tv-diffs", &[110.0, 130.0, 0.0, 130.0], &["Read base", "Reference", "Difference", "Quality"], &rows, Some(220.0), None) { jump = Some(m.cmp.diffs[i].k); }
        }
    }
    // mixed peaks
    if let Some(mx) = &m.mixed {
        let r = m.region();
        let inwin: Vec<&qc::MixedCall> = mx.calls.iter().filter(|c| c.index as f64 >= r.from && (c.index as f64) < r.to).collect();
        let mut t = format!("{} mixed position{} inside the window (a second peak at least {}% as tall as the main one). Each is written as its ambiguity code when you open the bases as a sequence. A run of them usually means two templates or an insertion or deletion in one copy, not separate changes.", inwin.len(), if inwin.len() == 1 { "" } else { "s" }, (mx.thresholds.ratio * 100.0).round());
        if !mx.regions.is_empty() { t += &format!(" Stretches: {}.", mx.regions.iter().map(|x| format!("{}\u{2013}{}", x.from + 1, x.to)).collect::<Vec<_>>().join(", ")); }
        rich(ui, &[Span::t(t)], 12.0, 18.0, p.muted);
        if !inwin.is_empty() {
            let rows: Vec<Vec<String>> = inwin.iter().take(300).map(|c| vec![(c.index + 1).to_string(), c.called.clone().unwrap_or_default(), c.code.clone(), c.set.join("/"), format!("{}% of the main", (c.ratio * 100.0).round()), fixed(c.quality, 0)]).collect();
            if let Some(i) = data_table(ui, "tv-mixed", &[80.0, 90.0, 80.0, 110.0, 160.0, 0.0], &["Base", "Called", "Code", "Peaks", "Second peak", "Quality"], &rows, Some(220.0), None) { jump = Some(inwin[i].index); }
        }
    }
    if let Some(k) = jump { m.select(Some(k)); m.center_on(k); }
    // edits
    let rows = m.log_rows();
    if m.editor.is_some() && (m.edit || !rows.is_empty()) {
        let log = m.editor.as_ref().unwrap().log();
        let changes = log.iter().filter(|e| e.op != "undo").count();
        let undone = log.len() - changes;
        let t = if !log.is_empty() { format!("{} change{} to the base calls ({} undone). An edited base has quality 0 and is marked blue; the traces themselves are the instrument's and are not changed. The Sanger reads tab still uses the read as called by the instrument.", changes, if changes == 1 { "" } else { "s" }, undone) } else { "No changes yet. Click a base, then type A, C, G, T or N to change it; Delete removes it.".to_string() };
        rich(ui, &[Span::t(t)], 12.0, 18.0, p.muted);
        if !rows.is_empty() {
            data_table(ui, "tv-edits", &[50.0, 0.0, 200.0, 200.0], &["#", "Change", "Why", "When"], &rows, None, None);
            ui.horizontal(|ui| {
                if Btn::new("Undo the last change").enabled(m.editor.as_ref().is_some_and(|e| e.can_undo())).show(ui).clicked() { m.apply_edit("undo", None); }
                if Btn::new("Copy the change log").show(ui).clicked() { let t = m.editor.as_ref().map(|e| e.log_text()).unwrap_or_default(); ui.ctx().copy_text(t); m.info = "The change log is copied.".into(); }
            });
        }
    }
}

fn canvas(ui: &mut Ui, m: &mut TraceModel, rect: Rect, resp: &egui::Response) {
    let p = pal(ui.ctx());
    m.w = (rect.width() - 2.0).max(300.0);
    m.clamp();
    // input: wheel and drag scroll, click selects, keys
    if resp.hovered() { let s = ui.input(|i| i.smooth_scroll_delta); m.scroll_x -= s.x + if s.x == 0.0 { s.y } else { 0.0 }; m.clamp(); }
    if resp.dragged() { m.scroll_x -= resp.drag_delta().x; m.clamp(); }
    if resp.clicked() {
        resp.request_focus();
        if let Some(pt) = resp.interact_pointer_pos() { if let Some(k) = m.base_at(pt.x - rect.min.x - 1.0) { m.select(Some(k)); } }
    }
    if resp.has_focus() {
        let (left, right) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowLeft), i.consume_key(Modifiers::NONE, Key::ArrowRight)));
        if left { m.arrow(false); } if right { m.arrow(true); }
        if m.edit && m.editor.is_some() && !m.reverse {
            for (key, b) in [(Key::A, "A"), (Key::C, "C"), (Key::G, "G"), (Key::T, "T"), (Key::N, "N")] { if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) { m.apply_edit("set", Some(b)); } }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace)) { m.apply_edit("remove", None); }
        }
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 8.0, p.panel);
    let inner = rect.shrink(1.0);
    let cp = painter.with_clip_rect(inner.intersect(painter.clip_rect()));
    let (s, left, w) = (m.scale, m.scroll_x, m.w);
    let x0 = left / s; let x1 = (left + w) / s;
    let ox = inner.min.x; let oy = inner.min.y;
    let r = m.region();
    let (muted, ink) = (p.muted, p.ink);
    let peak = |k: usize| m.cur.peaks.get(k).copied().unwrap_or(0.0) as f32;
    // shade the unreliable ends
    let shade = Color32::from_rgba_unmultiplied(127, 136, 150, 36);
    let (xr0, xr1) = (peak(r.from as usize) * s - left, peak((r.to as usize).saturating_sub(1).max(r.from as usize)) * s - left);
    if r.to > r.from {
        if xr0 > 0.0 { cp.rect_filled(Rect::from_min_max(pos2(ox, oy), pos2(ox + xr0.min(w), oy + HEIGHT)), 0.0, shade); }
        if xr1 < w { cp.rect_filled(Rect::from_min_max(pos2(ox + xr1.max(0.0), oy), pos2(ox + w, oy + HEIGHT)), 0.0, shade); }
    } else { cp.rect_filled(Rect::from_min_size(pos2(ox, oy), vec2(w, HEIGHT)), 0.0, shade); }
    // dye blobs are hatched
    if m.mask { for b in &m.blobs {
        let xa = peak(b.from) * s - left - 6.0; let xb = peak(b.to.saturating_sub(1).max(b.from)) * s - left + 6.0;
        if xb < 0.0 || xa > w { continue; }
        cp.rect_filled(Rect::from_min_max(pos2(ox + xa, oy), pos2(ox + xb, oy + HEIGHT)), 0.0, Color32::from_rgba_unmultiplied(154, 95, 192, 41));
        cp.text(pos2(ox + (xa + 2.0).max(2.0), oy + 12.0), Align2::LEFT_BOTTOM, "dye blob", theme::font(10.0), muted);
    } }
    // traces, scaled so the tallest peak in view fills the height
    let base0 = HEIGHT - 8.0; let plot_h = HEIGHT - TOP - QBAR - 20.0;
    let len = m.cur.length as usize;
    let i0 = (x0.floor() as i64 - 1).max(0) as usize; let i1 = ((x1.ceil() as i64) + 1).min(len as i64 - 1).max(0) as usize;
    let mut top = 1.0f64;
    for (ci, c) in ['A', 'C', 'G', 'T'].into_iter().enumerate() { if m.channels[ci] { let d = m.cur.series(c); for i in i0..=i1.min(d.len().saturating_sub(1)) { if d[i] > top { top = d[i]; } } } }
    for (ci, c) in ['A', 'C', 'G', 'T'].into_iter().enumerate() {
        if !m.channels[ci] { continue; }
        let d = m.cur.series(c);
        let mut pts = vec![];
        for i in i0..=i1.min(d.len().saturating_sub(1)) { pts.push(pos2(ox + i as f32 * s - left, oy + base0 - (d[i].max(0.0) / top) as f32 * plot_h)); }
        if pts.len() > 1 { cp.add(egui::Shape::line(pts, Stroke::new(1.4_f32, channel_color(c, ink)))); }
    }
    // base letters, quality bars and numbers
    let mixed_at: std::collections::HashMap<usize, &str> = m.mixed.as_ref().map(|x| x.calls.iter().map(|c| (c.index, c.code.as_str())).collect()).unwrap_or_default();
    let accent = p.accent;
    for k in 0..m.cur.len() {
        let pk = peak(k) as f64;
        if pk < x0 as f64 - 8.0 || pk > x1 as f64 + 8.0 { continue; }
        let x = ox + pk as f32 * s - left;
        let b = m.cur.base(k);
        if m.show_q {
            let q = m.cur.quality.get(k).copied().unwrap_or(0.0);
            let h = ((q.min(60.0) / 60.0) as f32 * QBAR).max(1.0);
            let c = if q >= 30.0 { Color32::from_rgba_unmultiplied(80, 170, 120, 191) } else if q >= m.min_q { Color32::from_rgba_unmultiplied(220, 180, 70, 191) } else { Color32::from_rgba_unmultiplied(220, 100, 100, 179) };
            cp.rect_filled(Rect::from_min_size(pos2(x - (s * 2.5).max(1.0), oy + TOP - 6.0 - h), vec2((s * 5.0).max(2.0), h)), 0.0, c);
        }
        if m.cur.edited.get(k).copied().unwrap_or(false) {
            cp.rect_filled(Rect::from_min_size(pos2(x - 8.0, oy + TOP - 6.0), vec2(16.0, 18.0)), 0.0, Color32::from_rgba_unmultiplied(47, 111, 214, 71));
            cp.rect_filled(Rect::from_min_size(pos2(x - 8.0, oy + TOP + 12.0), vec2(16.0, 2.0)), 0.0, accent);
        }
        match m.cmp.status.get(k).copied().flatten() {
            Some(St::Mm) => { cp.rect_filled(Rect::from_min_size(pos2(x - 8.0, oy + TOP - 6.0), vec2(16.0, 18.0)), 0.0, Color32::from_rgba_unmultiplied(224, 90, 90, 77)); }
            Some(St::Ins) => { cp.rect_filled(Rect::from_min_size(pos2(x - 8.0, oy + TOP - 6.0), vec2(16.0, 18.0)), 0.0, Color32::from_rgba_unmultiplied(154, 95, 192, 77)); }
            Some(St::Del) => { cp.rect_filled(Rect::from_min_size(pos2(x - 9.0, oy + TOP - 6.0), vec2(2.0, 18.0)), 0.0, Color32::from_rgba_unmultiplied(138, 138, 138, 115)); }
            None => {}
        }
        let col = channel_color(b, ink);
        cp.text(pos2(x, oy + TOP + 11.0), Align2::CENTER_BOTTOM, if m.in_blob(k) { 'N' } else { b }, theme::mono(13.0), col);
        if let Some(code) = mixed_at.get(&k) {
            cp.text(pos2(x, oy + TOP + 41.0), Align2::CENTER_BOTTOM, *code, theme::mono(13.0), accent);
            cp.rect_filled(Rect::from_min_size(pos2(x - 5.0, oy + TOP + 12.0), vec2(10.0, 2.0)), 0.0, accent);
        }
        if m.selected == Some(k) { cp.rect_stroke(Rect::from_min_size(pos2(x - 7.0, oy + TOP - 6.0), vec2(14.0, 18.0)), 0.0, Stroke::new(2.0_f32, accent), egui::StrokeKind::Middle); }
        if (k + 1) % 10 == 0 { cp.text(pos2(x, oy + TOP + 27.0), Align2::CENTER_BOTTOM, (k + 1).to_string(), theme::font(10.0), muted); }
    }
    // a thin scroll bar under the picture
    let total = m.content_w();
    if total > m.w + 0.5 {
        let tw = (m.w / total * m.w).max(24.0);
        let tx = left / (total - m.w) * (m.w - tw);
        cp.rect_filled(Rect::from_min_size(pos2(ox + tx, inner.max.y - 7.0), vec2(tw, 5.0)), 3.0, theme::scroll_thumb(p, false));
    }
    widgets::bordered(ui, rect, 8, Color32::TRANSPARENT, if resp.has_focus() { p.accent } else { p.line });
}
