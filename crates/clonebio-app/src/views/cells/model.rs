//! The state and logic of the Cell Counter (`main:app/js/views/cellcount-tab.js`), without any drawing, so it can be tested.
//!
//! Counting runs on a background thread (the JS runs it in `core/cellcount-worker.js`); results come back through a channel that
//! [`Counter::poll`] drains. All numbers come from `clonebio_core::{cellcount, cellstats, imagecal, calc}`.
use clonebio_core::{
    calc::{self, SeedingIn},
    cellcount::{self, Analysis, Cell, Image, Levels, Options},
    cellstats::{self, AggItem, Aggregate, ConcInput, Concentration},
    imagecal, numfmt,
};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};

/// `CloneBio.numfmt.format(n)` for the default locale.
pub fn fmt(n: f64) -> String { numfmt::locale_en(n) }
/// `CloneBio.numfmt.num(text)`.
pub fn num(s: &str) -> f64 { numfmt::num(s) }
/// `Number(v.toPrecision(d)).toString()`, an en dash when not finite (`showMore`'s `num`).
pub fn prec(v: f64, d: usize) -> String {
    if !v.is_finite() { return "\u{2013}".into(); }
    let s = numfmt::to_precision(v, d);
    numfmt::js_num(s.parse::<f64>().unwrap_or(v))
}
fn pc(v: f64) -> String { format!("{}%", numfmt::to_fixed(100.0 * v, 1)) }
fn r2(v: f64) -> f64 { (v * 100.0).round() / 100.0 }
fn field(s: &str) -> Option<f64> { if s.trim().is_empty() { None } else { Some(num(s)) } }

// ---------------------------------------------------------------- presets

/// What is being counted: sets the way the picture is read and the starting values of the sliders.
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub family: Option<&'static str>,
    pub mode: Option<&'static str>,
    pub channel: Option<&'static str>,
    pub bg: f64, pub smooth: f64, pub min_d: f64, pub max_d: f64, pub split: f64,
    pub size: Option<f64>,
    pub shape: &'static str,
    pub hint: &'static str,
}

pub const PRESETS: [Preset; 8] = [
    Preset { id: "round", label: "Round cells on bright field (counting chamber)", family: None, mode: Some("round"), channel: None, bg: 0.0, smooth: 0.0, min_d: 2.0, max_d: 0.0, split: 0.0, size: Some(0.0), shape: "normal", hint: "Unstained round cells photographed down a microscope. Their centres are found by their round edge, so cells that touch are still counted one by one, and grid lines, uneven light and debris are ignored. The cell size is worked out from the picture unless you set it." },
    Preset { id: "nuclei", label: "Nuclei, fluorescence (DAPI, Hoechst)", family: Some("fluor"), mode: None, channel: Some("blue"), bg: 50.0, smooth: 1.0, min_d: 6.0, max_d: 0.0, split: 8.0, size: None, shape: "loose", hint: "Bright nuclei on a dark field. Pick the colour channel they show in." },
    Preset { id: "fda", label: "Live protoplasts or cells, FDA (green on dark)", family: Some("fluor"), mode: None, channel: Some("green"), bg: 80.0, smooth: 1.0, min_d: 12.0, max_d: 0.0, split: 10.0, size: None, shape: "normal", hint: "Cells that took up fluorescein diacetate glow green on a dark field. Only live cells are counted." },
    Preset { id: "livedead", label: "Live and dead, FDA + propidium iodide", family: Some("livedead"), mode: None, channel: None, bg: 80.0, smooth: 1.0, min_d: 12.0, max_d: 0.0, split: 10.0, size: None, shape: "normal", hint: "Green cells are live and red ones are dead, counted from the green and red parts of one picture. Click adds a live cell, Shift-click a dead one." },
    Preset { id: "green", label: "Green protoplasts on bright field", family: None, mode: Some("green"), channel: None, bg: 80.0, smooth: 1.0, min_d: 14.0, max_d: 0.0, split: 10.0, size: None, shape: "normal", hint: "Green cells on a bright field, like a counting chamber under the microscope. Grey debris and grid lines are ignored." },
    Preset { id: "clear", label: "Clear protoplasts on bright field (by their edge)", family: None, mode: Some("clear"), channel: None, bg: 40.0, smooth: 1.0, min_d: 14.0, max_d: 0.0, split: 10.0, size: None, shape: "normal", hint: "Colourless cells, found by their dark edge and bright halo. Draw a counting area to leave out the grid lines." },
    Preset { id: "dark", label: "Dark or stained cells on bright field (trypan blue, stain)", family: None, mode: Some("dark"), channel: None, bg: 50.0, smooth: 1.0, min_d: 8.0, max_d: 0.0, split: 8.0, size: None, shape: "loose", hint: "Dark cells on a bright field. On a counting chamber, draw a counting area inside a square so the grid lines are not counted." },
    Preset { id: "bright", label: "Bright spots on a dark field (any colour)", family: Some("fluor"), mode: None, channel: Some("gray"), bg: 50.0, smooth: 1.0, min_d: 6.0, max_d: 0.0, split: 8.0, size: None, shape: "loose", hint: "Anything bright on a dark field, read from all colours together." },
];

pub fn preset_of(id: &str) -> &'static Preset { PRESETS.iter().find(|p| p.id == id).unwrap_or(&PRESETS[0]) }

pub const CHANNELS: [(&str, &str); 4] = [("blue", "Blue"), ("green", "Green"), ("red", "Red"), ("gray", "All colours")];
pub const SHAPES: [(&str, &str); 4] = [("off", "Count everything"), ("loose", "Leave out the worst (fibres, fragments)"), ("normal", "Leave out broken and odd ones"), ("strict", "Whole, round cells only")];
pub const SHOWS: [(Show, &str); 4] = [(Show::All, "Cells and left-out"), (Show::Numbers, "Cells numbered"), (Show::Cells, "Cells only"), (Show::None, "Picture only")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Show { All, Numbers, Cells, None }

/// The settings of one picture (or of all that follow the shared ones). `show` is kept apart: it is not part of the count.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub preset: &'static str,
    pub channel: String,
    pub sens: f64, pub min_d: f64, pub max_d: f64, pub bg: f64, pub smooth: f64, pub split: f64, pub size: f64,
    pub shape: String,
    pub pale: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { preset: "round", channel: "blue".into(), sens: 0.0, min_d: 2.0, max_d: 0.0, bg: 0.0, smooth: 0.0, split: 0.0, size: 0.0, shape: "normal".into(), pale: true }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Lv { pub black: f64, pub white: f64, pub gamma: f64 }
impl Default for Lv { fn default() -> Self { Lv { black: 0.0, white: 255.0, gamma: 1.0 } } }
impl Lv { pub fn identity(&self) -> bool { self.black == 0.0 && self.white == 255.0 && self.gamma == 1.0 } }
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Cfg { pub st: Settings, pub lv: Lv }

/// The options for the counting engine; the sliders speak of diameters, the engine of areas.
pub fn engine_options(c: &Cfg) -> Options {
    let s = &c.st;
    let p = preset_of(s.preset);
    let area = |d: f64| std::f64::consts::PI * (d / 2.0) * (d / 2.0);
    let mode = if p.family == Some("livedead") { "livedead".to_string() } else if p.family == Some("fluor") { format!("fluor-{}", s.channel) } else { p.mode.unwrap_or("fluor-gray").to_string() };
    Options {
        mode: Some(mode), bg: Some(s.bg), smooth: Some(s.smooth), sens: Some(-s.sens),
        min_area: Some(if s.min_d != 0.0 { area(s.min_d) } else { 0.0 }), max_area: Some(if s.max_d != 0.0 { area(s.max_d) } else { 0.0 }),
        split: Some(s.split), size: Some(s.size), shape: Some(s.shape.clone()), pale: Some(s.pale),
        levels: Some(Levels { black: Some(c.lv.black), white: Some(c.lv.white), gamma: Some(c.lv.gamma) }), ..Default::default()
    }
}
pub fn signature(c: &Cfg) -> String { format!("{:?}", engine_options(c)) }

// ---------------------------------------------------------------- pictures and edits

#[derive(Clone, Debug, PartialEq)]
pub struct AddEdit { pub x: f64, pub y: f64, pub d: f64, pub kind: Option<&'static str> }
#[derive(Clone, Debug, PartialEq)]
pub struct Ge { pub x: f64, pub y: f64, pub r: f64 }
#[derive(Clone, Debug, PartialEq)]
pub enum Undo { Accept(Ge), Add(AddEdit), Remove(Ge), Unadd(AddEdit) }
#[derive(Clone, Debug, Default)]
pub struct Edits { pub add: Vec<AddEdit>, pub remove: Vec<Ge>, pub accept: Vec<Ge>, pub undo: Vec<Undo> }
impl Edits { pub fn any(&self) -> bool { !(self.add.is_empty() && self.remove.is_empty() && self.accept.is_empty()) } }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roi { pub x0: f64, pub y0: f64, pub x1: f64, pub y1: f64 }
impl Roi { pub fn has(&self, x: f64, y: f64) -> bool { x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1 } }

/// A cell as it counts: found, or added or brought back by hand.
#[derive(Clone, Debug)]
pub struct FCell { pub x: f64, pub y: f64, pub d: f64, pub area: f64, pub kind: Option<&'static str>, pub manual: bool, pub accepted: bool }

pub struct Entry {
    pub id: u64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub preloaded: Option<Arc<Image>>,
    pub n: Option<usize>,
    pub own: Option<Cfg>,
    pub edits: Edits,
    pub roi: Option<Roi>,
    pub result: Option<Analysis>,
    pub sig: String,
    pub family: Option<&'static str>,
    pub stale: bool,
}

pub struct Pic { pub image: Arc<Image>, pub hist: [u64; 64] }

/// `histogram`: 64 bins of brightness, sampled so that a big picture costs little.
pub fn histogram(img: &Image) -> [u64; 64] {
    let mut bins = [0u64; 64];
    let step = ((img.width * img.height / 200_000).max(1)) * 4;
    let d = &img.data;
    let mut i = 0;
    while i + 2 < d.len() { bins[(d[i].max(d[i + 1]).max(d[i + 2]) >> 2) as usize] += 1; i += step; }
    bins
}

/// Decode a PNG, JPEG or TIFF into RGBA bytes. (BMP, WebP and GIF are not built in: the app keeps to the smallest decoders.)
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    Ok(Image { width: w, height: h, data: img.into_raw() })
}

/// One line of the side panel: plain text pieces, some bold, grey (`cc-hint`) or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line { pub segs: Vec<(String, bool)>, pub hint: bool, pub semibold: bool }
impl Line {
    pub fn plain(s: impl Into<String>) -> Line { Line { segs: vec![(s.into(), false)], ..Default::default() } }
    pub fn hint(s: impl Into<String>) -> Line { Line { segs: vec![(s.into(), false)], hint: true, semibold: false } }
    pub fn bold_then(b: impl Into<String>, rest: impl Into<String>) -> Line { Line { segs: vec![(b.into(), true), (rest.into(), false)], ..Default::default() } }
    pub fn text(&self) -> String { self.segs.iter().map(|s| s.0.as_str()).collect() }
}
pub fn text_of(lines: &[Line]) -> String { lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n") }

#[derive(Clone, Debug, Default)]
pub struct Table { pub head: Vec<String>, pub rows: Vec<Vec<String>>, pub on_row: Option<usize> }

/// What the "Several pictures" section shows.
#[derive(Clone, Debug, Default)]
pub struct Summary { pub table: Table, pub lines: Vec<Line> }
/// What the coverage and sizes block shows.
#[derive(Clone, Debug, Default)]
pub struct Coverage { pub lines: Vec<Line>, pub bins: Option<Table> }

/// The totals of a picture: all cells, or live and dead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Totals { pub n: usize, pub live: Option<usize>, pub dead: Option<usize> }

/// The typed values of the concentration, plan and extra sections, as text (the JS keeps numbers and strings; text is what the box holds).
#[derive(Clone, Debug)]
pub struct Conc { pub chamber: String, pub squares: String, pub depth: String, pub side: String, pub dilution: String, pub susp: String, pub area: String, pub density: String, pub finalml: String }
impl Default for Conc {
    fn default() -> Self { Conc { chamber: "neubauer".into(), squares: "1".into(), depth: "0.1".into(), side: "1".into(), dilution: String::new(), susp: "5".into(), area: String::new(), density: String::new(), finalml: String::new() } }
}
#[derive(Clone, Debug, Default)]
pub struct More { pub um: String, pub known: String, pub live: String, pub dead: String, pub colonies: String, pub vol: String, pub cfudil: String, pub measuring: bool }

/// What the worker thread sends back.
pub enum Event {
    Decoded { my: u64, res: Result<Arc<Image>, String> },
    Counted { id: u64, sig: String, family: Option<&'static str>, res: Result<Analysis, String>, batch: bool },
}

struct Batch { ids: Vec<u64>, at: usize, failed: usize }

/// An action the surrounding app should carry out (file dialogs and saving are app glue, built later).
#[derive(Debug)]
pub enum Outgoing { OpenDialog, SaveImage { name: String, rgba: Image }, SaveCsv { name: String, bytes: Vec<u8> } }

pub struct Counter {
    pub files: Vec<Entry>,
    pub cur: Option<usize>,
    pub pic: Option<Pic>,
    pub st: Settings,
    pub lv: Lv,
    pub show: Show,
    pub shared: Cfg,
    pub conc: Conc,
    pub more: More,
    pub basis_mean: bool,
    pub view_zoom: f64,
    pub view_fit: bool,
    pub area_mode: bool,
    pub drag: Option<(f64, f64, f64, f64)>,
    pub busy: bool,
    pub batch_running: bool,
    pub prog: String,
    // texts shown in the side panel (kept as the JS keeps its DOM: set by show_count and friends)
    pub big: String,
    pub big_old: bool,
    pub sub: String,
    say: String,
    pub conc_lines: Vec<Line>,
    pub plan_lines: Vec<Line>,
    pub summary: Option<Summary>,
    pub via: Vec<Line>,
    pub cfu: Vec<Line>,
    pub cov: Coverage,
    pub scale_msg: String,
    pub last_per_ml: f64,
    pub outbox: Vec<Outgoing>,
    /// Bumped when the picture or its brightness changed, so the view rebuilds its texture.
    pub paint_version: u64,
    next_id: u64,
    show_id: u64,
    batch: Option<Batch>,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    repaint: Option<eframe::egui::Context>,
}

impl Default for Counter { fn default() -> Self { Counter::new() } }

impl Counter {
    pub fn new() -> Counter {
        let (tx, rx) = mpsc::channel();
        let mut c = Counter {
            files: vec![], cur: None, pic: None, st: Settings::default(), lv: Lv::default(), show: Show::All, shared: Cfg::default(), conc: Conc::default(), more: More::default(),
            basis_mean: true, view_zoom: 1.0, view_fit: true, area_mode: false, drag: None, busy: false, batch_running: false, prog: String::new(),
            big: "\u{2013}".into(), big_old: false, sub: String::new(), say: String::new(), conc_lines: vec![], plan_lines: vec![], summary: None, via: vec![], cfu: vec![],
            cov: Coverage::default(), scale_msg: String::new(), last_per_ml: 0.0, outbox: vec![], paint_version: 0, next_id: 1, show_id: 0, batch: None, tx, rx, repaint: None,
        };
        c.apply_preset("round", true);
        c.show_count();
        c
    }
    /// Lets the worker thread wake the interface when it has a result.
    pub fn set_repaint(&mut self, ctx: &eframe::egui::Context) { self.repaint = Some(ctx.clone()); }

    // ------------------------------------------------------------ settings
    pub fn preset(&self) -> &'static Preset { preset_of(self.st.preset) }
    fn cfg_of(&self, i: usize) -> Cfg { self.files[i].own.clone().unwrap_or_else(|| self.shared.clone()) }
    fn live_cfg(&self) -> Cfg { Cfg { st: self.st.clone(), lv: self.lv.clone() } }
    fn cfg_for(&self, i: usize) -> Cfg { if Some(i) == self.cur { self.live_cfg() } else { self.cfg_of(i) } }

    pub fn apply_preset(&mut self, id: &str, keep_sliders: bool) {
        let p = preset_of(id);
        self.st.preset = p.id;
        if !keep_sliders {
            self.st.bg = p.bg; self.st.smooth = p.smooth; self.st.min_d = p.min_d; self.st.max_d = p.max_d; self.st.split = p.split;
            if let Some(s) = p.size { self.st.size = s; }
            self.st.shape = p.shape.to_string(); self.st.sens = 0.0;
            if let Some(c) = p.channel { self.st.channel = c.to_string(); }
        }
    }
    pub fn value_text(&self, k: &str) -> String {
        let s = &self.st;
        let v = match k { "sens" => s.sens, "maxD" => s.max_d, "minD" => s.min_d, "bg" => s.bg, "smooth" => s.smooth, "split" => s.split, "size" => s.size, _ => 0.0 };
        match k {
            "sens" => if v > 0.0 { format!("+{}", numfmt::js_num(v)) } else { numfmt::js_num(v) },
            "maxD" => if v != 0.0 { format!("{} px", numfmt::js_num(v)) } else { "no limit".into() },
            "minD" => format!("{} px", numfmt::js_num(v)),
            "bg" | "split" => if v != 0.0 { format!("{} px", numfmt::js_num(v)) } else { "off".into() },
            "size" => if v != 0.0 { format!("{} px across", numfmt::js_num(v)) } else { "worked out from the picture".into() },
            _ => numfmt::js_num(v),
        }
    }
    pub fn stale_of(&self, i: usize) -> bool { let f = &self.files[i]; f.result.is_some() && f.sig != signature(&self.cfg_for(i)) }

    /// Any change to a setting lands here: it is kept (for the picture, or for all that follow the shared settings) and the count is only marked out of date.
    pub fn settings_changed(&mut self) {
        let cfg = self.live_cfg();
        match self.cur.and_then(|i| self.files.get_mut(i)) { Some(f) if f.own.is_some() => f.own = Some(cfg), _ => self.shared = cfg }
        self.stale_changed();
    }
    /// What the library store keeps between runs (`persist` of cellcount-tab.js): `{ v: 3, st, conc }`.
    pub fn to_saved(&self) -> serde_json::Value {
        let st = &self.st;
        let show = match self.show { Show::All => "all", Show::Numbers => "numbers", Show::Cells => "cells", Show::None => "none" };
        let num = |s: &str| -> serde_json::Value { if s.trim().is_empty() { serde_json::json!("") } else { s.trim().parse::<f64>().map(|v| serde_json::json!(v)).unwrap_or(serde_json::json!(s)) } };
        let c = &self.conc;
        serde_json::json!({ "v": 3,
            "st": { "preset": st.preset, "channel": st.channel, "sens": st.sens, "minD": st.min_d, "maxD": st.max_d, "bg": st.bg, "smooth": st.smooth, "split": st.split, "size": st.size, "shape": st.shape, "pale": st.pale, "show": show },
            "conc": { "chamber": c.chamber, "squares": num(&c.squares), "depth": num(&c.depth), "side": num(&c.side), "dilution": num(&c.dilution), "susp": num(&c.susp), "area": num(&c.area), "density": num(&c.density), "finalml": num(&c.finalml) } })
    }
    /// Bring back what [`Self::to_saved`] wrote. Version 2 and older settings that sat on "Green protoplasts" move to the round-edge way, as in the JS.
    pub fn load_saved(&mut self, v: &serde_json::Value) {
        let Some(sv) = v.get("st").filter(|s| s.is_object()) else { return };
        let ver = v["v"].as_i64().unwrap_or(0);
        let old_green = ver < 3 && sv["preset"] == "green";
        let n = |k: &str, d: f64| sv[k].as_f64().unwrap_or(d);
        let id = if old_green { "round" } else { sv["preset"].as_str().unwrap_or("round") };
        self.st.preset = preset_of(id).id;
        if let Some(c) = sv["channel"].as_str() { self.st.channel = c.into(); }
        self.st.sens = n("sens", 0.0);
        if old_green { self.st.bg = 0.0; self.st.smooth = 0.0; self.st.split = 0.0; self.st.min_d = 2.0; self.st.size = 0.0; }
        else { self.st.min_d = n("minD", 2.0); self.st.max_d = n("maxD", 0.0); self.st.bg = n("bg", 0.0); self.st.smooth = n("smooth", 0.0); self.st.split = n("split", 0.0); self.st.size = n("size", 0.0); }
        if let Some(sh) = sv["shape"].as_str() { self.st.shape = sh.into(); }
        if let Some(b) = sv["pale"].as_bool() { self.st.pale = b; }
        self.show = if sv["marks"] == false { Show::None } else { match sv["show"].as_str() { Some("numbers") => Show::Numbers, Some("cells") => Show::Cells, Some("none") => Show::None, _ => Show::All } };
        // only version 2 settings carried the chamber and the volumes
        if ver == 2 || ver == 3 {
            let t = |k: &str| match &v["conc"][k] { serde_json::Value::Number(x) => Some(numfmt::js_num(x.as_f64().unwrap_or(0.0))), serde_json::Value::String(x) => Some(x.clone()), _ => None };
            let c = &mut self.conc;
            if let Some(x) = v["conc"]["chamber"].as_str() { c.chamber = x.into(); }
            for (k, f) in [("squares", &mut c.squares), ("depth", &mut c.depth), ("side", &mut c.side), ("dilution", &mut c.dilution), ("susp", &mut c.susp), ("area", &mut c.area), ("density", &mut c.density), ("finalml", &mut c.finalml)] { if let Some(x) = t(k) { *f = x; } }
        }
        self.shared = self.live_cfg();
    }
    pub fn levels_changed(&mut self) { self.paint_version += 1; self.settings_changed(); }
    pub fn stale_changed(&mut self) {
        let mut ch = false;
        for i in 0..self.files.len() { let x = self.stale_of(i); if x != self.files[i].stale { self.files[i].stale = x; ch = true; } }
        let stale = self.cur.is_some_and(|i| self.files[i].stale);
        self.big_old = stale;
        if stale && !self.busy && !self.batch_running && self.say.is_empty() { self.sub = "Settings changed, press Count.".into(); }
        if ch { self.show_summary(); }
    }
    pub fn set_own(&mut self, own: bool) {
        let Some(i) = self.cur else { return };
        if own { self.files[i].own = Some(self.live_cfg()); }
        else { self.files[i].own = None; let sh = self.shared.clone(); self.st = sh.st; self.lv = sh.lv; self.paint_version += 1; }
        self.stale_changed(); self.show_count();
    }
    pub fn auto_levels(&mut self) {
        let Some(p) = &self.pic else { return };
        let total: u64 = p.hist.iter().sum();
        let cut = total as f64 * 0.005;
        let (mut acc, mut lo, mut hi) = (0.0, 0usize, 63usize);
        for i in 0..64 { acc += p.hist[i] as f64; if acc > cut { lo = i; break; } }
        acc = 0.0;
        for i in (0..64).rev() { acc += p.hist[i] as f64; if acc > cut { hi = i; break; } }
        self.lv.black = ((lo * 4) as f64).min(253.0);
        self.lv.white = (self.lv.black + 2.0).max(255f64.min((hi * 4 + 3) as f64));
        self.lv.gamma = 1.0;
        self.levels_changed();
    }
    pub fn reset_levels(&mut self) { self.lv = Lv::default(); self.levels_changed(); }
    /// A level slider moved: white stays above black.
    pub fn set_level(&mut self, k: &str, v: f64) {
        match k { "black" => self.lv.black = v, "white" => self.lv.white = v, _ => self.lv.gamma = v }
        if self.lv.white <= self.lv.black { if k == "black" { self.lv.black = self.lv.white - 1.0; } else { self.lv.white = self.lv.black + 1.0; } }
        self.levels_changed();
    }
    pub fn set_chamber(&mut self, id: &str) {
        self.conc.chamber = id.to_string();
        if let Some(c) = cellstats::chamber(id) {
            self.conc.depth = c.depth_mm.map(numfmt::js_num).unwrap_or_default();
            if let Some(s) = c.side_mm { self.conc.side = numfmt::js_num(s); }
        } else { self.conc.depth.clear(); }
        self.show_count();
    }

    // ------------------------------------------------------------ pictures
    fn spawn<F: FnOnce() -> Event + Send + 'static>(&self, f: F) {
        let tx = self.tx.clone(); let rp = self.repaint.clone();
        std::thread::spawn(move || { let _ = tx.send(f()); if let Some(c) = rp { c.request_repaint(); } });
    }
    pub fn say(&mut self, t: &str) { self.say = t.to_string(); if !t.is_empty() { self.sub = t.to_string(); } }
    pub fn say_text(&self) -> &str { &self.say }

    /// Add pictures from disk (the Open button, a drop). Returns false and says so when none looked like a picture.
    pub fn load_paths(&mut self, paths: Vec<PathBuf>) {
        let ok = |p: &PathBuf| { let n = p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default(); ["tif", "tiff", "png", "jpg", "jpeg", "bmp", "webp", "gif"].iter().any(|e| n.ends_with(&format!(".{e}"))) };
        let add: Vec<PathBuf> = paths.into_iter().filter(ok).collect();
        if add.is_empty() { self.say("Choose picture files (TIFF, PNG, JPEG, BMP, WebP or GIF)."); return; }
        let first = self.files.len();
        for p in add { let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(); self.push_entry(name, Some(p), None); }
        self.show_count();
        if self.cur.is_none() { self.show(first); }
    }
    /// Add an already decoded picture (tests, the screenshot harness, a pasted image).
    pub fn load_image(&mut self, name: &str, img: Image) {
        let first = self.files.len();
        self.push_entry(name.to_string(), None, Some(Arc::new(img)));
        self.show_count();
        if self.cur.is_none() { self.show(first); }
    }
    fn push_entry(&mut self, name: String, path: Option<PathBuf>, pre: Option<Arc<Image>>) {
        let id = self.next_id; self.next_id += 1;
        self.files.push(Entry { id, name, path, preloaded: pre, n: None, own: None, edits: Edits::default(), roi: None, result: None, sig: String::new(), family: None, stale: false });
    }
    pub fn show(&mut self, i: usize) {
        if i >= self.files.len() { return; }
        self.cur = Some(i); self.show_id += 1; let my = self.show_id;
        let c = self.cfg_of(i); self.st = c.st; self.lv = c.lv;
        self.say(&format!("Reading {}…", self.files[i].name));
        self.pic = None; self.paint_version += 1;
        let (path, pre) = (self.files[i].path.clone(), self.files[i].preloaded.clone());
        self.spawn(move || Event::Decoded { my, res: match pre { Some(p) => Ok(p), None => read_image(path).map(Arc::new) } });
    }
    pub fn remove_file(&mut self, i: usize) {
        if i >= self.files.len() { return; }
        self.files.remove(i);
        if self.files.is_empty() { self.cur = None; self.pic = None; self.paint_version += 1; self.show_id += 1; self.show_count(); return; }
        match self.cur {
            Some(c) if i < c => { self.cur = Some(c - 1); self.show_count(); }
            Some(c) if i == c => { let n = c.min(self.files.len() - 1); self.show(n); }
            _ => self.show_count(),
        }
    }
    pub fn step(&mut self, dir: i64) {
        let n = self.files.len() as i64; if n == 0 { return; }
        let c = self.cur.unwrap_or(0) as i64;
        self.show((((c + dir) % n + n) % n) as usize);
    }

    // ------------------------------------------------------------ worker results
    /// Take what the worker threads have finished. Call once a frame.
    pub fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() { self.handle(ev); }
    }
    /// True while a thread is still working (the view keeps asking for frames).
    pub fn working(&self) -> bool { self.busy || self.batch_running || (self.cur.is_some() && self.pic.is_none() && !self.say.starts_with("Could not read")) }
    fn handle(&mut self, ev: Event) {
        match ev {
            Event::Decoded { my, res } => {
                if my != self.show_id { return; }       // another picture was chosen while this one was being read
                match res {
                    Ok(img) => {
                        let hist = histogram(&img);
                        self.pic = Some(Pic { image: img, hist });
                        self.paint_version += 1; self.view_fit = true; self.area_mode = false; self.say("");
                        self.stale_changed(); self.show_count();    // nothing is counted until Count is pressed
                    }
                    Err(e) => { let name = self.cur.map(|i| self.files[i].name.clone()).unwrap_or_default(); self.say(&format!("Could not read {}: {}", name, e)); }
                }
            }
            Event::Counted { id, sig, family, res, batch } => {
                let Some(i) = self.files.iter().position(|f| f.id == id) else { if batch { self.batch_advance(false); } return; };
                let mut ok = false;
                match res {
                    Ok(a) => { let f = &mut self.files[i]; f.result = Some(a); f.sig = sig; f.family = family; f.n = None; let n = self.final_cells(i).len(); self.files[i].n = Some(n); ok = true; }
                    Err(e) => self.say(&format!("The count failed: {}", e)),
                }
                if !batch { self.busy = false; }
                self.stale_changed();
                if Some(i) == self.cur { self.show_count(); } else { self.show_summary(); }
                if batch { let good = ok && !self.files.iter().find(|f| f.id == id).is_none_or(|f| f.stale && Some(f.id) == self.cur.map(|c| self.files[c].id)); self.batch_advance(!good); }
            }
        }
    }

    // ------------------------------------------------------------ counting
    /// The Count button.
    pub fn run(&mut self) {
        let Some(i) = self.cur else { self.show_count(); return };
        let Some(pic) = &self.pic else { self.show_count(); return };
        if self.busy { return; }
        let cfg = self.live_cfg(); let sig = signature(&cfg); let opts = engine_options(&cfg); let img = pic.image.clone();
        let (id, fam) = (self.files[i].id, preset_of(self.cfg_of(i).st.preset).family);
        let _ = fam;
        let family = preset_of(self.st.preset).family;
        self.busy = true; self.show_count();
        self.spawn(move || Event::Counted { id, sig, family, res: Ok(cellcount::analyse(&img, &opts)), batch: false });
    }
    /// Count all: every picture, one after another, the one on show by the same path as the Count button.
    pub fn count_all(&mut self) {
        if self.busy || self.batch_running || self.files.is_empty() { return; }
        self.batch_running = true;
        self.batch = Some(Batch { ids: self.files.iter().map(|f| f.id).collect(), at: 0, failed: 0 });
        self.batch_next();
    }
    fn batch_next(&mut self) {
        let Some(b) = &self.batch else { return };
        if b.at >= b.ids.len() { self.finish_batch(); return; }
        let (id, total, at) = (b.ids[b.at], b.ids.len(), b.at);
        self.prog = format!("Counting {} of {}…", at + 1, total);
        let Some(i) = self.files.iter().position(|f| f.id == id) else { self.batch_advance(false); return; };
        let cfg = self.cfg_for(i); let sig = signature(&cfg); let opts = engine_options(&cfg);
        let family = preset_of(cfg.st.preset).family;
        let img = if Some(i) == self.cur { self.pic.as_ref().map(|p| p.image.clone()) } else { None };
        let (path, pre) = (self.files[i].path.clone(), self.files[i].preloaded.clone());
        self.spawn(move || {
            let image = match img.or(pre) { Some(x) => Ok(x), None => read_image(path).map(Arc::new) };
            let res = image.map(|im| cellcount::analyse(&im, &opts));
            Event::Counted { id, sig, family, res, batch: true }
        });
        self.update_buttons_state();
    }
    fn batch_advance(&mut self, failed: bool) {
        if let Some(b) = &mut self.batch { if failed { b.failed += 1; } b.at += 1; }
        self.batch_next();
    }
    fn finish_batch(&mut self) {
        let failed = self.batch.take().map_or(0, |b| b.failed);
        self.batch_running = false;
        self.prog = if failed > 0 { format!("Done; {} could not be counted.", failed) } else { "Done.".into() };
        self.show_count();
    }
    fn update_buttons_state(&mut self) {}
    /// Blocks until the worker is idle (tests and the screenshot harness).
    pub fn wait_idle(&mut self) {
        let t = std::time::Instant::now();
        loop {
            self.poll();
            if !self.working() { break; }
            if t.elapsed().as_secs() > 120 { break; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    // ------------------------------------------------------------ the cells that count
    /// Those found, less the ones taken away, plus the ones added, inside the counting area.
    pub fn final_cells(&self, i: usize) -> Vec<FCell> {
        let f = &self.files[i];
        let Some(r) = &f.result else { return vec![] };
        let near = |c: &Cell, g: &Ge| (c.x - g.x).hypot(c.y - g.y) <= g.r;
        let mut out: Vec<FCell> = r.cells.iter().map(|c| FCell { x: c.x, y: c.y, d: c.d, area: c.area, kind: c.kind, manual: false, accepted: false }).collect();
        if let Some(rej) = &r.rejected {
            for c in rej.iter().filter(|c| f.edits.accept.iter().any(|g| near(c, g))) { out.push(FCell { x: c.x, y: c.y, d: c.d, area: c.area, kind: c.kind, manual: false, accepted: true }); }
        }
        out.retain(|c| !f.edits.remove.iter().any(|g| (c.x - g.x).hypot(c.y - g.y) <= g.r));
        for a in &f.edits.add { out.push(FCell { x: a.x, y: a.y, d: if a.d != 0.0 { a.d } else { 2.0 * self.st.min_d }, area: 0.0, kind: a.kind, manual: true, accepted: false }); }
        match f.roi { Some(roi) => out.into_iter().filter(|c| roi.has(c.x, c.y)).collect(), None => out }
    }
    /// What was left out (and not brought back), inside the counting area.
    pub fn left_out(&self, i: usize) -> Vec<Cell> {
        let f = &self.files[i];
        let Some(r) = &f.result else { return vec![] };
        r.rejected.as_ref().map(|rej| rej.iter().filter(|c| f.roi.is_none_or(|roi| roi.has(c.x, c.y)) && !f.edits.accept.iter().any(|g| (c.x - g.x).hypot(c.y - g.y) <= g.r)).cloned().collect()).unwrap_or_default()
    }
    pub fn totals(&self, i: usize) -> Totals {
        let cells = self.final_cells(i);
        if self.files[i].family.or(self.preset().family) == Some("livedead") {
            let live = cells.iter().filter(|c| c.kind == Some("live")).count();
            let dead = cells.iter().filter(|c| c.kind == Some("dead")).count();
            return Totals { n: live + dead, live: Some(live), dead: Some(dead) };
        }
        Totals { n: cells.len(), live: None, dead: None }
    }
    /// The headline count of a picture: live cells when live and dead are counted, otherwise all.
    pub fn headline(&self, i: usize) -> usize { let t = self.totals(i); t.live.unwrap_or(t.n) }
    pub fn aggregate(&self) -> Aggregate {
        let items: Vec<Option<AggItem>> = (0..self.files.len()).map(|i| Some(AggItem { name: Some(self.files[i].name.clone()), count: self.files[i].result.as_ref().map(|_| self.headline(i) as f64), stale: self.stale_of(i) })).collect();
        cellstats::aggregate(&items)
    }
    fn typical(&self, i: usize) -> f64 {
        let mut ds: Vec<f64> = self.files[i].result.as_ref().map(|r| r.cells.iter().map(|c| c.d).collect()).unwrap_or_default();
        ds.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if ds.is_empty() { 2.0 * self.st.min_d } else { ds[ds.len() / 2] }
    }

    // ------------------------------------------------------------ clicks on the picture
    /// A click on the picture at (x, y) in picture pixels: takes a cell away, brings a left-out one back, or adds one.
    /// Returns true when it changed the count.
    pub fn click_at(&mut self, x: f64, y: f64, shift: bool) -> bool {
        let Some(i) = self.cur else { return false };
        if self.files[i].result.is_none() { return false; }
        let z = self.view_zoom.max(1e-9);
        let nearest = |list: Vec<(f64, f64, f64)>| -> Option<(usize, f64)> {   // (x, y, d)
            list.iter().enumerate().map(|(k, c)| (k, (c.0 - x).hypot(c.1 - y), c.2)).filter(|(_, dist, d)| *dist <= (d / 2.0).max(6.0 / z)).map(|(k, dist, _)| (k, dist)).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        };
        let fc = self.final_cells(i);
        if let Some((k, _)) = nearest(fc.iter().map(|c| (c.x, c.y, c.d)).collect()) {            // a click on a cell takes it away
            let c = fc[k].clone();
            let f = &mut self.files[i];
            if c.manual {
                if let Some(p) = f.edits.add.iter().position(|a| a.x == c.x && a.y == c.y) { let gone = f.edits.add.remove(p); f.edits.undo.push(Undo::Unadd(gone)); }
            } else { let g = Ge { x: c.x, y: c.y, r: c.d / 2.0 + 2.0 }; f.edits.remove.push(g.clone()); f.edits.undo.push(Undo::Remove(g)); }
        } else {
            let lo = self.left_out(i);
            let rej = if matches!(self.show, Show::All | Show::Numbers) { nearest(lo.iter().map(|c| (c.x, c.y, c.d)).collect()) } else { None };
            if let Some((k, _)) = rej {                                                          // a cell that was left out is counted after all
                let g = Ge { x: lo[k].x, y: lo[k].y, r: 1.0 };
                let f = &mut self.files[i]; f.edits.accept.push(g.clone()); f.edits.undo.push(Undo::Accept(g));
            } else {                                                                              // a click on nothing adds one (Shift-click: a dead one)
                let kind = if self.preset().family == Some("livedead") { Some(if shift { "dead" } else { "live" }) } else { None };
                let a = AddEdit { x, y, d: self.typical(i), kind };
                let f = &mut self.files[i]; f.edits.add.push(a.clone()); f.edits.undo.push(Undo::Add(a));
            }
        }
        let n = self.final_cells(i).len(); self.files[i].n = Some(n);
        self.show_count();
        true
    }
    pub fn undo_edit(&mut self) {
        let Some(i) = self.cur else { return };
        let Some(u) = self.files[i].edits.undo.pop() else { return };
        let f = &mut self.files[i];
        match u {
            Undo::Accept(g) => f.edits.accept.retain(|x| *x != g),
            Undo::Add(a) => f.edits.add.retain(|x| *x != a),
            Undo::Remove(g) => f.edits.remove.retain(|x| *x != g),
            Undo::Unadd(a) => f.edits.add.push(a),
        }
        let n = self.final_cells(i).len(); self.files[i].n = Some(n); self.show_count();
    }
    pub fn reset_edits(&mut self) {
        let Some(i) = self.cur else { return };
        self.files[i].edits = Edits::default();
        let n = self.final_cells(i).len(); self.files[i].n = Some(n); self.show_count();
    }
    pub fn clear_area(&mut self) {
        let Some(i) = self.cur else { return };
        self.files[i].roi = None; let n = self.final_cells(i).len(); self.files[i].n = Some(n); self.show_count();
    }
    pub fn toggle_area(&mut self) { self.area_mode = !self.area_mode; self.show_count(); }
    /// The end of a drag on the picture: a counting area, or (when measuring) a length that sets the scale.
    pub fn finish_drag(&mut self) {
        let Some((x0, y0, x1, y1)) = self.drag.take() else { return };
        let (w, h) = ((x1 - x0).abs(), (y1 - y0).abs());
        if self.more.measuring {                                    // the width of the dragged box, over the known length, is the scale
            self.more.measuring = false;
            match imagecal::from_known_length(w, num(&self.more.known), "um") {
                Err(e) => self.scale_msg = e,
                Ok(um) => { self.more.um = prec(um, 5); self.scale_msg = format!("Measured: {} µm per pixel ({} pixels over {} µm).", self.more.um, numfmt::js_num(w.round()), self.more.known); }
            }
            self.show_more(); return;
        }
        let (pw, ph) = self.pic.as_ref().map_or((0.0, 0.0), |p| (p.image.width as f64, p.image.height as f64));
        if let Some(i) = self.cur {
            if w > 8.0 && h > 8.0 { self.files[i].roi = Some(Roi { x0: x0.min(x1).max(0.0), y0: y0.min(y1).max(0.0), x1: pw.min(x0.max(x1)), y1: ph.min(y0.max(y1)) }); }
            let n = self.final_cells(i).len(); self.files[i].n = Some(n);
        }
        self.area_mode = false; self.show_count();
    }
    pub fn scale_from_file(&mut self) {
        let Some(i) = self.cur else { self.scale_msg = "Open a picture first.".into(); return };
        let bytes = self.files[i].path.as_ref().and_then(|p| std::fs::read(p).ok());
        let Some(bytes) = bytes else { self.scale_msg = if self.files[i].path.is_none() { "Open a picture first.".into() } else { "The file could not be read for its scale.".into() }; return };
        let r = imagecal::read_calibration(&bytes);
        match r.um_per_pixel.filter(|u| *u != 0.0) {
            Some(u) => { self.more.um = prec(u, 5); self.scale_msg = format!("Read from the file ({}): {} µm per pixel. Check it against a stage micrometre before relying on it.", r.source.unwrap_or("").to_uppercase(), self.more.um); }
            None => self.scale_msg = format!("{} Type the scale or measure a known length.", r.reason.unwrap_or("")),
        }
        self.show_more();
    }
    pub fn scale_by_drawing(&mut self) {
        if self.cur.is_none() || self.pic.is_none() { self.scale_msg = "Open a picture first.".into(); return; }
        if !(num(&self.more.known) > 0.0) { self.scale_msg = "Type the known length in micrometres first, then drag a line over it on the picture.".into(); return; }
        self.more.measuring = true; self.scale_msg = "Drag across the known length on the picture, left to right; the width of the box is used.".into();
    }

    // ------------------------------------------------------------ what the side panel says
    fn args(&self) -> ConcInput {
        ConcInput { count: None, squares: field(&self.conc.squares), dilution: field(&self.conc.dilution), chamber: Some(self.conc.chamber.clone()), depth_mm: field(&self.conc.depth),
            side_mm: if self.conc.chamber == "custom" { field(&self.conc.side) } else { None }, level: None }
    }
    fn conc_of(&self, n: f64) -> Result<Concentration, cellstats::StatError> { let mut a = self.args(); a.count = Some(n); cellstats::concentration(&a) }
    /// The volume counted, in microlitres, from the chamber's side and depth as entered (0 when something is missing).
    pub fn vol_ul(&self) -> f64 {
        let n = if self.conc.squares.is_empty() { 0.0 } else { num(&self.conc.squares) };
        let side = if self.conc.chamber == "custom" { num(&self.conc.side) } else { cellstats::chamber(&self.conc.chamber).and_then(|c| c.side_mm).unwrap_or(f64::NAN) };
        let d = num(&self.conc.depth);
        if n > 0.0 && side > 0.0 && d > 0.0 { n * cellstats::square_volume_ul(side, d) } else { 0.0 }
    }
    pub fn count_text(&self) -> String { self.cur.filter(|&i| self.files[i].result.is_some()).map_or("\u{2013}".to_string(), |i| fmt(self.totals(i).n as f64)) }

    /// Everything the JS `showCount` refreshes.
    pub fn show_count(&mut self) {
        let cur = self.cur;
        let t = cur.filter(|&i| self.files[i].result.is_some()).map(|i| (i, self.totals(i)));
        self.big = t.map_or("\u{2013}".into(), |(_, t)| fmt(t.n as f64));
        let stale = cur.is_some_and(|i| self.files[i].stale);
        let say_empty = self.say.is_empty();
        let lo = cur.map(|i| self.left_out(i)).unwrap_or_default();
        if self.busy { self.sub = "Counting…".into(); }
        else if say_empty {
            self.sub = match (cur, t) {
                (None, _) => "Open a picture to count.".into(),
                (Some(_), None) => "Press Count to count the cells in this picture.".into(),
                (Some(i), Some((_, t))) => if stale { "Settings changed, press Count.".into() } else if let (Some(live), Some(dead)) = (t.live, t.dead) {
                    format!("{} live, {} dead{}{}", fmt(live as f64), fmt(dead as f64), if t.n > 0 { format!(" · {}% viable", numfmt::to_fixed(100.0 * live as f64 / t.n as f64, 1)) } else { String::new() }, if self.files[i].roi.is_some() { " · inside the counting area" } else { "" })
                } else if self.files[i].roi.is_some() { "cells inside the counting area".into() } else { "cells in the picture".into() },
            };
        }
        if t.is_some() && !self.busy && !stale && say_empty && !lo.is_empty() {
            let mut by: Vec<(String, usize)> = vec![];
            for c in &lo { let r = c.reason.clone().unwrap_or_default(); if let Some(e) = by.iter_mut().find(|e| e.0 == r) { e.1 += 1; } else { by.push((r, 1)); } }
            let parts: Vec<String> = by.iter().map(|(r, n)| format!("{} {}", n, reason_name(r))).collect();
            self.sub.push_str(&format!(" · {} left out ({})", fmt(lo.len() as f64), parts.join(", ")));
        } else if t.is_some() { self.say.clear(); }
        self.big_old = stale;
        self.show_conc(t.map(|x| x.1));
        self.show_summary();
        self.show_more();
    }

    /// The pictures side by side, and the mean of their counts (two or more pictures).
    pub fn show_summary(&mut self) {
        if self.files.len() < 2 { self.summary = None; return; }
        let agg = self.aggregate();
        let rows: Vec<Vec<String>> = (0..self.files.len()).map(|i| vec![self.files[i].name.clone(), if self.files[i].result.is_some() { format!("{}{}", fmt(self.headline(i) as f64), if self.files[i].stale { " (old)" } else { "" }) } else { "not counted".into() }]).collect();
        let mut lines = vec![];
        if agg.n > 0 {
            lines.push(Line::bold_then(format!("Mean {}", fmt(r2(agg.mean.unwrap_or(0.0)))), " per picture"));
            lines.push(Line::hint(match agg.sd { None => "n = 1 (no spread with one picture)".to_string(), Some(sd) => format!("SD {}, SEM {}, n = {}", fmt(r2(sd)), fmt(r2(agg.sem.unwrap_or(0.0))), agg.n) }));
        } else { lines.push(Line::hint("No picture counted yet, so there is no mean.")); }
        if !agg.excluded.is_empty() { lines.push(Line::hint(format!("Not counted yet, so left out of the mean: {}. Press Count all.", agg.excluded.join(", ")))); }
        if !agg.stale.is_empty() { lines.push(Line::hint(format!("Counted with other settings than now (press Count all to refresh): {}.", agg.stale.join(", ")))); }
        self.summary = Some(Summary { table: Table { head: vec!["Picture".into(), "Count".into()], rows, on_row: self.cur }, lines });
    }

    fn show_conc(&mut self, t: Option<Totals>) {
        self.plan_lines.clear(); self.last_per_ml = 0.0;
        let agg = self.aggregate();
        let use_mean = self.basis_mean && agg.n >= 2;
        if t.is_none() && !use_mean { self.conc_lines.clear(); return; }
        let live_mode = if use_mean { (0..self.files.len()).any(|i| self.files[i].result.is_some() && self.totals(i).live.is_some()) } else { t.is_some_and(|t| t.live.is_some()) };
        let what = if live_mode { "live cells" } else { "cells" };
        let rn = |v: f64| fmt(v.round());
        let r = if use_mean { cellstats::concentration_of_mean(&agg, &self.args()) } else { let t = t.unwrap(); self.conc_of(if live_mode { t.live.unwrap_or(0) } else { t.n } as f64) };
        let r = match r {
            Err(e) => { self.conc_lines = vec![Line { segs: vec![((if use_mean { format!("Mean of {} pictures. ", agg.n) } else { String::new() }) + &e.error, false)], hint: true, semibold: true }]; return; }
            Ok(r) => r,
        };
        self.last_per_ml = r.per_ml;
        let mut ls = vec![];
        let basis = if use_mean { format!("Based on the mean count of {} pictures ({} per picture), not on this picture alone", agg.n, fmt(r2(agg.mean.unwrap_or(0.0)))) } else if self.files.len() > 1 { "Based on this picture alone".into() } else { String::new() };
        if !basis.is_empty() { ls.push(Line { segs: vec![(basis, false)], hint: true, semibold: true }); }
        ls.push(Line::bold_then(rn(r.per_ml), format!(" {} per mL", what)));
        ls.push(Line::hint(format!("{}% interval {} to {} per mL", (r.level * 100.0).round(), rn(r.lo_per_ml), rn(r.hi_per_ml))));
        let s = num(&self.conc.susp);
        if s > 0.0 { ls.push(Line::bold_then(rn(r.per_ml * s), format!(" {} in {} mL", what, numfmt::js_num(s)))); }
        if !use_mean { if let Some(t) = t { if t.live.is_some() { if let Ok(all) = self.conc_of(t.n as f64) { ls.push(Line::hint(format!("{} cells per mL in all", rn(all.per_ml)))); } } } }
        if use_mean && !agg.excluded.is_empty() { ls.push(Line::hint(format!("{} picture{} not counted yet and left out of the mean.", agg.excluded.len(), if agg.excluded.len() == 1 { " is" } else { "s are" }))); }
        for n in &r.notes { ls.push(Line::hint(n.clone())); }
        if agg.counts.len() >= 2 { if let Ok(d) = cellstats::dispersion(&agg.counts, None) { if let Some(n) = d.note { ls.push(Line::hint(n)); } } }
        self.conc_lines = ls;
        let (a, d, f) = (num(&self.conc.area), num(&self.conc.density), num(&self.conc.finalml));
        if a > 0.0 && d > 0.0 && f > 0.0 {
            let inp = SeedingIn { area_cm2: Some(a), density_per_cm2: Some(d), final_volume_ml: Some(f), stock: serde_json::json!(r.per_ml), viability_pct: None };
            match calc::seeding(&inp) {
                Ok(p) => {
                    let mut pl = vec![Line { segs: vec![(rn(p.cells), true), (" cells: ".into(), false), (format!("{} mL", prec(p.stock_ml, 3)), true), (" of suspension and ".into(), false), (format!("{} mL", prec(p.medium_ml, 3)), true), (" of medium".into(), false)], ..Default::default() }];
                    for w in p.warnings { pl.push(Line::hint(w)); }
                    self.plan_lines = pl;
                }
                Err(e) => self.plan_lines = vec![Line::hint(e)],
            }
        }
    }

    /// Viability, colonies, coverage and sizes: typed counts and the cells in the picture; nothing here changes the count.
    pub fn show_more(&mut self) {
        // trypan blue
        self.via = vec![];
        if !(self.more.live.is_empty() && self.more.dead.is_empty()) {
            let n = |s: &str| if s.is_empty() { 0.0 } else { num(s) };
            let a = self.args();
            let v = cellstats::viability(&cellstats::ViabilityInput { live: n(&self.more.live), dead: n(&self.more.dead), chamber: Some(self.conc.chamber.clone()), squares: a.squares, dilution: a.dilution, depth_mm: a.depth_mm, side_mm: a.side_mm, level: None });
            self.via = match v {
                Err(e) => vec![Line::hint(e.error)],
                Ok(v) => {
                    let mut l = vec![Line::bold_then(pc(v.viability), " viable"), Line::hint(format!("{}% interval {} to {} ({} of {})", (v.level * 100.0).round(), pc(v.lo), pc(v.hi), numfmt::js_num(v.live), numfmt::js_num(v.total)))];
                    match (&v.live_conc, &v.total_conc) {
                        (Some(lc), Some(tc)) => l.push(Line { segs: vec![(fmt(lc.per_ml.round()), true), (format!(" live cells per mL, {} in all", fmt(tc.per_ml.round())), false)], ..Default::default() }),
                        _ => l.push(Line::hint(match &v.concentration_error { Some(e) => format!("Cells per mL: {}", e.error), None => "Fill in the chamber, squares and dilution above for cells per mL.".into() })),
                    }
                    for n in v.notes { l.push(Line::hint(n)); }
                    l
                }
            };
        }
        // colonies
        self.cfu = vec![];
        if !(self.more.colonies.is_empty() && self.more.vol.is_empty() && self.more.cfudil.is_empty()) {
            let colonies: Vec<f64> = self.more.colonies.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|s| !s.is_empty()).map(num).collect();
            let r = cellstats::cfu(&cellstats::CfuInput { colonies, volume_plated_ml: num(&self.more.vol), dilution_factor: if self.more.cfudil.is_empty() { f64::NAN } else { num(&self.more.cfudil) }, range: None, level: None });
            self.cfu = match r {
                Err(e) => vec![Line::hint(e.error)],
                Ok(r) => {
                    let head = if r.upper_limit_only { format!("below {}", prec(r.hi_per_ml, 3)) } else { prec(r.cfu_per_ml, 3) };
                    let mut l = vec![Line::bold_then(head, " CFU per mL"), Line::hint(format!("{}% interval {} to {} ({} colonies on {} plate{})", (r.level * 100.0).round(), prec(r.lo_per_ml, 3), prec(r.hi_per_ml, 3), numfmt::js_num(r.total), r.plates, if r.plates == 1 { "" } else { "s" }))];
                    for n in r.notes { l.push(Line::hint(n)); }
                    l
                }
            };
        }
        // coverage and sizes of the cells counted in this picture
        self.cov = Coverage::default();
        let um = { let u = num(&self.more.um); if u > 0.0 { u } else { 0.0 } };
        if let Some(i) = self.cur.filter(|&i| self.files[i].result.is_some()) {
            let cells: Vec<FCell> = self.final_cells(i).into_iter().filter(|c| c.d > 0.0).collect();
            let f = &self.files[i];
            let bx = match f.roi { Some(r) => (r.x1 - r.x0) * (r.y1 - r.y0), None => self.pic.as_ref().map_or(0.0, |p| (p.image.width * p.image.height) as f64) };
            let area: f64 = cells.iter().map(|c| if c.area != 0.0 { c.area } else { std::f64::consts::PI * c.d * c.d / 4.0 }).sum();
            let mut ls = vec![];
            if let Ok(cv) = cellstats::confluence(area.min(bx), bx) {
                ls.push(Line::bold_then(format!("{}%", numfmt::to_fixed(cv.percent, 1)), format!(" of {} is covered by the objects counted", if f.roi.is_some() { "the counting area" } else { "the picture" })));
                ls.push(Line::hint(cv.description));
            }
            let ds: Vec<f64> = cells.iter().map(|c| c.d).collect();
            if let Ok(sd) = cellstats::size_distribution(&ds, if um > 0.0 { Some(um) } else { None }, None) {
                let unit = if sd.unit == "um" { "um" } else { "px" };
                ls.push(Line { segs: vec![("Diameter: mean ".into(), false), (prec(sd.mean, 3), true), (format!(" {}, median {}, SD {} (n = {}, {} to {})", unit, prec(sd.median, 3), sd.sd.map_or("null".to_string(), |s| prec(s, 3)), sd.n, prec(sd.min, 3), prec(sd.max, 3)), false)], ..Default::default() });
                if !sd.calibrated { ls.push(Line::hint("Sizes are in pixels: give the scale above for micrometres.")); }
                self.cov.bins = Some(Table { head: vec!["From".into(), "To".into(), "Count".into()], rows: sd.bins.iter().filter(|b| b.count > 0).map(|b| vec![prec(b.from, 3), prec(b.to, 3), b.count.to_string()]).collect(), on_row: None });
            }
            self.cov.lines = ls;
        }
    }
    pub fn cite_lines() -> Vec<String> {
        vec![cellstats::METHOD_WILSON.into(), cellstats::METHOD_GARWOOD.into(), cellstats::METHOD_TRYPAN.into(), cellstats::METHOD_CFU.into(), cellstats::METHOD_CONFLUENCE.into(),
            "Scale: PNG pHYs, TIFF resolution tags or JFIF density, as the file records them (core/imagecal.js); otherwise typed or measured from a known length.".into()]
    }

    // ------------------------------------------------------------ what leaves
    /// The table: one row for each picture (with whether it was counted), then the mean, SD and n of the counted ones and the cells per mL from that mean.
    /// Nothing is counted for the export; a picture not counted yet is a row that says so.
    pub fn csv(&self) -> String {
        let ul = self.vol_ul();
        let ul_s = if ul > 0.0 { numfmt::js_num(ul) } else { String::new() };
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let agg = self.aggregate();
        let (dil, sq) = (self.conc.dilution.clone(), self.conc.squares.clone());
        let mut rows = vec!["picture,status,count,left_out,live,dead,viable_percent,dilution,squares,volume_ul,cells_per_ml".to_string()];
        for i in 0..self.files.len() {
            let f = &self.files[i];
            if f.result.is_none() { rows.push([q(&f.name), "not counted".into(), String::new(), String::new(), String::new(), String::new(), String::new(), dil.clone(), sq.clone(), ul_s.clone(), String::new()].join(",")); continue; }
            let t = self.totals(i);
            let cm = match self.conc_of(t.live.unwrap_or(t.n) as f64) { Ok(c) => numfmt::js_num(c.per_ml.round()), Err(_) => String::new() };
            rows.push([q(&f.name), (if f.stale { "counted with other settings" } else { "counted" }).into(), t.n.to_string(), self.left_out(i).len().to_string(),
                t.live.map_or(String::new(), |v| v.to_string()), t.dead.map_or(String::new(), |v| v.to_string()),
                if t.live.is_some() && t.n > 0 { numfmt::to_fixed(100.0 * t.live.unwrap() as f64 / t.n as f64, 1) } else { String::new() }, dil.clone(), sq.clone(), ul_s.clone(), cm].join(","));
        }
        if agg.n > 0 {
            let mr = cellstats::concentration_of_mean(&agg, &self.args());
            let mc = match mr { Ok(c) => numfmt::js_num(c.per_ml.round()), Err(_) => String::new() };
            let e = String::new;
            rows.push([q(&format!("mean of {} counted pictures", agg.n)), "mean".into(), numfmt::js_num(r2(agg.mean.unwrap_or(0.0))), e(), e(), e(), e(), dil.clone(), sq.clone(), ul_s.clone(), mc].join(","));
            rows.push([q("standard deviation"), "sd".into(), agg.sd.map_or(String::new(), |s| numfmt::js_num(r2(s))), e(), e(), e(), e(), e(), e(), e(), e()].join(","));
            rows.push([q("pictures counted"), "n".into(), agg.n.to_string(), e(), e(), e(), e(), e(), e(), e(), e()].join(","));
            if !agg.excluded.is_empty() { rows.push([q(&format!("not counted: {}", agg.excluded.join("; "))), "excluded".into(), agg.excluded.len().to_string(), e(), e(), e(), e(), e(), e(), e(), e()].join(",")); }
        }
        rows.join("\n") + "\n"
    }
    pub fn export_csv(&mut self) { let b = self.csv().into_bytes(); self.outbox.push(Outgoing::SaveCsv { name: "cell-counts".into(), bytes: b }); }
    /// "Save…": the picture with the cells marked, drawn at its own size.
    pub fn save_marked(&mut self) {
        let (Some(i), Some(p)) = (self.cur, &self.pic) else { return };
        let mut img = (*p.image).clone();
        if let Some(lut) = cellcount::levels_lut(Some(&Levels { black: Some(self.lv.black), white: Some(self.lv.white), gamma: Some(self.lv.gamma) })) { img.data = cellcount::apply_lut(&img.data, &lut); }
        let img = self.marked_image(&img);
        let name = format!("{}-counted", clean_name(&self.files[i].name));
        self.outbox.push(Outgoing::SaveImage { name, rgba: img });
    }
}

pub fn clean_name(n: &str) -> String { match n.rfind('.') { Some(k) if k > 0 && n[k + 1..].chars().all(|c| c.is_ascii_alphanumeric()) && n.len() > k + 1 => n[..k].to_string(), _ => n.to_string() } }
pub fn reason_name(r: &str) -> String {
    match r { "small" => "fragments", "faint" => "faint", "elongated" => "fibres", "irregular" => "odd shapes", "broken" => "broken", "debris" => "debris", "large" => "clumps", o => o }.to_string()
}
fn read_image(path: Option<PathBuf>) -> Result<Image, String> {
    let p = path.ok_or_else(|| "no file".to_string())?;
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    decode(&bytes)
}
