//! The state and every operation of the Gel Image Editor, with no drawing in it (port of the `S` object and the functions around it in
//! `main:app/js/views/gel-image-tab.js`). All the numerical work is `clonebio_core::{gel_image, sizecal, ladders, gel, blot}`; this file keeps the
//! document (picture, lanes, bands, markup, undo) and the small geometry the editor adds on top. Tested in `tests/gelimage.rs`.
use clonebio_core::{blot, gel, gel_image as A, ladders, sizecal};
use std::{cell::OnceCell, collections::HashMap, rc::Rc};
use super::quant::Quant;

pub type Rgb = [u8; 3];
pub const ACCENT: Rgb = [0x98, 0xc6, 0xc3];
pub const ACCENT_D: Rgb = [0x4f, 0x85, 0x82];
pub const SWATCHES: [Rgb; 9] = [[255, 255, 255], [0, 0, 0], [0xef, 0x44, 0x44], [0xf5, 0x9e, 0x0b], [0x22, 0xc5, 0x5e], [0x00, 0xd5, 0xff], [0x3b, 0x82, 0xf6], [0xd9, 0x46, 0xef], [0x98, 0xc6, 0xc3]];

fn clamp(v: f64, a: f64, b: f64) -> f64 { if v < a { a } else if v > b { b } else { v } }

/// The picture: 16-bit values, one channel (grey) or three.
pub struct Img { pub w: usize, pub h: usize, pub nc: usize, pub data: Vec<u16>, gray: OnceCell<Vec<u16>> }
impl Img {
    pub fn new(w: usize, h: usize, nc: usize, data: Vec<u16>) -> Img { Img { w, h, nc, data, gray: OnceCell::new() } }
    /// Grey values (the picture itself when it is grey; 0.299 R + 0.587 G + 0.114 B otherwise), made once.
    pub fn gray(&self) -> &[u16] {
        if self.nc == 1 { return &self.data; }
        self.gray.get_or_init(|| self.data.as_chunks::<3>().0.iter().map(|p| (p[0] as f64 * 0.299 + p[1] as f64 * 0.587 + p[2] as f64 * 0.114) as u16).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels { pub black: f64, pub white: f64, pub gamma: f64, pub invert: bool }
impl Default for Levels { fn default() -> Self { Levels { black: 0.0, white: 1.0, gamma: 1.0, invert: false } } }
impl Levels {
    pub fn apply(&self, v: u16) -> f64 {
        let mut t = (v as f64 / 65535.0 - self.black) / f64::max(1e-4, self.white - self.black);
        t = t.clamp(0.0, 1.0);
        if self.gamma != 1.0 { t = t.powf(1.0 / self.gamma); }
        if self.invert { 1.0 - t } else { t }
    }
    pub fn lut8(&self) -> Vec<u8> { (0..65536u32).map(|v| (self.apply(v as u16) * 255.0).round() as u8).collect() }
}

/// What the screen shows: the stored values through the levels (and a red mark on saturated pixels when asked).
pub fn display_rgba(img: &Img, lev: &Levels, show_sat: bool, sat: u16) -> Vec<u8> {
    let lut = lev.lut8(); let n = img.w * img.h; let mut out = vec![255u8; n * 4];
    if img.nc == 1 {
        for (i, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = img.data[i];
            if show_sat && v >= sat { o[0] = 255; o[1] = 40; o[2] = 90; } else { let g = lut[v as usize]; o[0] = g; o[1] = g; o[2] = g; }
        }
    } else {
        for (i, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (r, g, b) = (img.data[3 * i], img.data[3 * i + 1], img.data[3 * i + 2]);
            if show_sat && (r >= sat || g >= sat || b >= sat) { o[0] = 255; o[1] = 40; o[2] = 90; } else { o[0] = lut[r as usize]; o[1] = lut[g as usize]; o[2] = lut[b as usize]; }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lane { pub id: u32, pub x: f64, pub w: f64, pub y0: f64, pub y1: f64, pub label: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Band { pub id: u32, pub lane: u32, pub y0: f64, pub y1: f64, pub yc: f64, pub peak: f64, pub area: f64, pub pct: f64, pub sat: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Text, Arrow, Line, Rect, Ellipse }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head { End, Start, Both, None }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font { Sans, Serif, Mono }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align { Left, Center, Right }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tbg { None, Halo, Box }

/// The look of a markup object; `Model::style` holds the one new objects start from (`color` None and `width`/`size` 0 mean automatic).
#[derive(Clone, Debug, PartialEq)]
pub struct Style { pub color: Option<Rgb>, pub width: f64, pub dash: bool, pub head: Head, pub fill: Option<Rgb>, pub fill_alpha: f64, pub size: f64, pub bold: bool, pub italic: bool, pub font: Font, pub align: Align, pub rot: f64, pub tbg: Tbg }
impl Default for Style {
    fn default() -> Self { Style { color: None, width: 0.0, dash: false, head: Head::End, fill: None, fill_alpha: 0.3, size: 0.0, bold: true, italic: false, font: Font::Sans, align: Align::Left, rot: 0.0, tbg: Tbg::None } }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Anno {
    pub id: u32, pub kind: Kind, pub color: Rgb, pub width: f64, pub dash: bool, pub head: Head, pub fill: Option<Rgb>, pub fill_alpha: f64,
    /// rect, ellipse: top-left and size; text: top-left of the unrotated box
    pub x: f64, pub y: f64, pub w: f64, pub h: f64,
    /// line, arrow
    pub x1: f64, pub y1: f64, pub x2: f64, pub y2: f64,
    pub text: String, pub size: f64, pub bold: bool, pub italic: bool, pub font: Font, pub align: Align, pub rot: f64, pub tbg: Tbg,
    /// Measured width of the text in picture pixels, set by the view when it draws (0 until then: an estimate is used).
    pub tw: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool { Select, Pan, Text, Arrow, Line, Rect, Ellipse, Band, Crop, Level }
impl Tool {
    pub fn hint(self) -> Option<&'static str> {
        Some(match self {
            Tool::Text => "Click on the image to place text", Tool::Arrow => "Drag to draw an arrow · Shift = 45° steps", Tool::Line => "Drag to draw a line · Shift = 45° steps",
            Tool::Rect => "Drag to draw a box · Shift = square", Tool::Ellipse => "Drag to draw an ellipse · Shift = circle", Tool::Band => "Click inside a lane to add a band",
            Tool::Crop => "Drag a region to crop, then Apply (Enter)", Tool::Level => "Drag along a feature that should be horizontal — or click two points on it", Tool::Pan => "Drag to pan",
            Tool::Select => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelLine { pub x1: f64, pub y1: f64, pub x2: f64, pub y2: f64, pub pending: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleKind { Dna, Protein }
/// The size-standard choices (`S.cal`).
#[derive(Clone, Debug)]
pub struct Cal { pub kind: SampleKind, pub ladder: String, pub lane: Option<u32>, pub custom: String, pub model: String }

#[derive(Clone, Debug, PartialEq)]
pub struct LaneStyle { pub rot: f64, pub size: f64, pub color: Option<Rgb> }

struct Snap { img: Rc<Img>, lanes: Vec<Lane>, bands: Vec<Band>, annos: Vec<Anno>, lane_sel: Option<u32>, sel: Option<u32> }

pub struct CalInfo { pub lane: Lane, pub markers: Vec<sizecal::Marker>, pub bands: usize, pub ladder: usize, pub fit: sizecal::Fitted, pub assist: Option<(bool, bool)> }
impl CalInfo {
    /// A size and whether it is outside the markers, or None when the fit refused.
    pub fn predict(&self, rf: f64) -> Option<(f64, bool)> { match &self.fit { sizecal::Fitted::Ok(f) => f.predict(&[rf]).first().map(|p| (p.size, p.outside)), _ => None } }
}
pub struct LadderOpt { pub id: String, pub name: String, pub sizes: Vec<f64>, pub verified: bool }

pub struct Row { pub lane_label: String, pub band_no: usize, pub band_id: u32, pub rf: f64, pub size: String, pub pct: f64, pub area: f64, pub sat: bool,
    /// The Rel. column (empty when nothing is normalised), its tooltip, the flags (S, s, L, −) and what each means
    pub rel: String, pub rel_tip: String, pub flags: String, pub flag_tip: String }

pub struct Model {
    pub img: Option<Rc<Img>>, pub orig: Option<Rc<Img>>, pub name: String,
    pub auto_pol: &'static str, pub auto_conf: Option<f64>,
    pub lev: Levels, pub show_sat: bool, pub hist: Option<A::HistStats>, pub hist_max: u16,
    pub lanes: Vec<Lane>, pub bands: Vec<Band>, pub annos: Vec<Anno>, pub cal: Cal,
    pub lane_sel: Option<u32>, pub band_sel: Option<u32>, pub sel: Option<u32>,
    pub show_lanes: bool, pub show_bands: bool, pub show_labels: bool, pub group: bool, pub link_w: bool,
    pub pol: String, pub sens: f64, pub base_pct: f64, pub do_base: bool,
    pub lane_style: LaneStyle, pub style: Style, pub angle: f64, pub crop: Option<CropRect>, pub level_line: Option<LevelLine>,
    pub unit: f64, pub tool: Tool, pub dirty: bool, pub loading: bool,
    pub prov: Option<blot::Provenance>, pub log: blot::EditLog,
    /// Measuring: background method, bit depth, normalising, the second picture (see `quant.rs`)
    pub q: Quant,
    undo: Vec<Snap>, redo: Vec<Snap>, next_id: u32,
    prof: HashMap<u32, (String, Rc<A::LaneProfile>)>, feat: Option<(String, A::Features)>,
    /// Bumped whenever the pixels shown change (the view re-uploads its texture when it differs).
    pub pix_rev: u64,
}

impl Default for Model { fn default() -> Self { Model::new() } }

impl Model {
    pub fn new() -> Model {
        Model {
            img: None, orig: None, name: String::new(), auto_pol: "bright", auto_conf: None, lev: Levels::default(), show_sat: false, hist: None, hist_max: 65535,
            lanes: vec![], bands: vec![], annos: vec![],
            cal: Cal { kind: SampleKind::Dna, ladder: String::new(), lane: None, custom: String::new(), model: "piecewise".into() },
            lane_sel: None, band_sel: None, sel: None, show_lanes: true, show_bands: true, show_labels: true, group: false, link_w: true,
            pol: "auto".into(), sens: 50.0, base_pct: 0.08, do_base: true, lane_style: LaneStyle { rot: 45.0, size: 0.0, color: None }, style: Style::default(),
            angle: 0.0, crop: None, level_line: None, unit: 1.0, tool: Tool::Select, dirty: false, loading: false, prov: None, log: blot::EditLog::new(), q: Quant::default(),
            undo: vec![], redo: vec![], next_id: 1, prof: HashMap::new(), feat: None, pix_rev: 0,
        }
    }
    pub fn nid(&mut self) -> u32 { let i = self.next_id; self.next_id += 1; i }
    pub fn has_image(&self) -> bool { self.img.is_some() }
    pub fn cur_pol(&self) -> &str { if self.pol == "auto" { self.auto_pol } else { &self.pol } }
    pub fn defaults(&self) -> (f64, f64) { (f64::round(16.0 * self.unit), f64::max(2.0, f64::round(2.5 * self.unit))) }
    pub fn ink_auto(&self) -> Rgb { match &self.img { Some(_) if self.edge_lum() >= 0.5 => [0, 0, 0], Some(_) => [255, 255, 255], None => [0, 0, 0] } }
    /// Mean brightness (0..1) of the picture's border as shown (decides the automatic label ink and the margin colour).
    pub fn edge_lum(&self) -> f64 { let c = self.edge_color(); (0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64) / 255.0 }
    pub fn edge_color(&self) -> Rgb {
        let Some(im) = &self.img else { return [0, 0, 0] };
        let (w, h) = (im.w, im.h); let k = usize::max(1, (w + h) / 120);
        let lut = self.lev.lut8(); let (mut r, mut g, mut b, mut c) = (0f64, 0f64, 0f64, 0f64);
        let mut add = |x: usize, y: usize| { let i = y * w + x; if im.nc == 1 { let v = lut[im.data[i] as usize] as f64; r += v; g += v; b += v; } else { r += lut[im.data[3 * i] as usize] as f64; g += lut[im.data[3 * i + 1] as usize] as f64; b += lut[im.data[3 * i + 2] as usize] as f64; } c += 1.0; };
        let mut x = 0; while x < w { add(x, 0); add(x, h - 1); x += k; }
        let mut y = 0; while y < h { add(0, y); add(w - 1, y); y += k; }
        [(r / c).round() as u8, (g / c).round() as u8, (b / c).round() as u8]
    }
    pub fn meta(&self) -> String { match &self.img { Some(i) => format!("{} × {} px{}", i.w, i.h, if i.nc == 3 { " · RGB" } else { " · grey" }), None => String::new() } }
    pub fn mark_dirty(&mut self) { if self.img.is_some() && !self.loading { self.dirty = true; } }

    /* ---------- loading ---------- */
    pub fn set_image(&mut self, d: super::decode::Decoded, name: &str, bytes: Option<&[u8]>) {
        let img = Rc::new(Img::new(d.w, d.h, d.nc, d.data));
        self.img = Some(img.clone()); self.orig = Some(img);
        self.prov = bytes.map(|b| blot::provenance(b, &blot::ProvMeta { name: Some(name.into()), width: Some(d.w as f64), height: Some(d.h as f64), bit_depth: Some(d.bits as f64), channels: Some(d.nc as f64) }));
        self.log = blot::EditLog::new(); self.q.new_picture();
        self.name = if name.is_empty() { "gel".into() } else { name.into() };
        self.lanes.clear(); self.bands.clear(); self.annos.clear(); self.lane_sel = None; self.band_sel = None; self.sel = None; self.angle = 0.0; self.crop = None; self.level_line = None;
        self.undo.clear(); self.redo.clear();
        self.unit = f64::max(1.0, d.w.max(d.h) as f64 / 800.0);
        self.lane_style.size = 0.0; self.style.size = 0.0; self.style.width = 0.0; self.style.color = None; self.lane_style.color = None;
        self.loading = true; self.invalidate(); self.set_auto_pol(); self.compute_hist(); self.auto_levels(); self.pix_rev += 1; self.loading = false; self.dirty = false;
    }
    pub fn set_auto_pol(&mut self) {
        let Some(im) = &self.img else { return };
        let e = A::polarity_evidence(im.gray(), im.w, im.h); self.auto_pol = e.pol; self.auto_conf = Some(e.conf);
    }
    pub fn pol_note(&self) -> (String, bool, String) {
        if self.img.is_none() || self.pol != "auto" { return (String::new(), false, String::new()); }
        let w = if self.auto_pol == "dark" { "dark bands on light" } else { "light bands on dark" };
        let sure = self.auto_conf.is_none_or(|c| c >= 0.4);
        let tip = format!("The bands look like {}{}. Choose it yourself in the list if that is wrong.", w, self.auto_conf.map_or(String::new(), |c| format!(" (confidence {}%)", f64::round(c * 100.0))));
        (format!("Auto: {}{}", w, if sure { "" } else { " (not sure: check)" }), !sure, tip)
    }
    pub fn compute_hist(&mut self) {
        let Some(im) = &self.img else { return };
        self.hist = Some(A::hist_stats(im.gray(), im.w, im.h));
        self.hist_max = im.gray().iter().copied().max().unwrap_or(0);
    }
    /// Black and white points from the 0.35% tails of the histogram (`autoLevels`).
    pub fn auto_levels(&mut self) {
        let Some(st) = &self.hist else { return };
        let n = st.n as f64; let (t1, t2) = (n * 0.0035, n * (1.0 - 0.0035));
        let (mut c, mut lo, mut hi) = (0f64, 0f64, 65535f64);
        for i in 0..4096 { c += st.hist[i] as f64; if c >= t1 { lo = (i * 16) as f64; break; } }
        c = 0.0; for i in 0..4096 { c += st.hist[i] as f64; if c >= t2 { hi = (i * 16 + 16) as f64; break; } }
        if hi - lo < 256.0 { hi = lo + 256.0; }
        self.lev.black = clamp(lo / 65535.0, 0.0, 1.0); self.lev.white = clamp(hi / 65535.0, 0.0, 1.0); self.lev.gamma = 1.0;
        self.pix_rev += 1;
    }
    pub fn levels_changed(&mut self) { self.pix_rev += 1; self.mark_dirty(); }
    pub fn sat_level(&self) -> u16 { if [65535u16, 16383, 4095].contains(&self.hist_max) { self.hist_max } else { 65535 } }

    /* ---------- undo ---------- */
    fn snap(&self) -> Snap { Snap { img: self.img.clone().unwrap(), lanes: self.lanes.clone(), bands: self.bands.clone(), annos: self.annos.clone(), lane_sel: self.lane_sel, sel: self.sel } }
    pub fn push_undo(&mut self) { if self.img.is_none() { return; } let s = self.snap(); self.undo.push(s); if self.undo.len() > 60 { self.undo.remove(0); } self.redo.clear(); self.mark_dirty(); }
    pub fn pop_undo(&mut self) { self.undo.pop(); }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    fn restore(&mut self, s: Snap) {
        let changed = !Rc::ptr_eq(&s.img, self.img.as_ref().unwrap());
        self.img = Some(s.img); self.lanes = s.lanes; self.bands = s.bands; self.annos = s.annos; self.lane_sel = s.lane_sel; self.sel = s.sel; self.band_sel = None;
        if changed { let im = self.img.as_ref().unwrap(); self.unit = f64::max(1.0, im.w.max(im.h) as f64 / 800.0); self.compute_hist(); self.pix_rev += 1; }
        self.invalidate(); self.requant_all();
    }
    pub fn undo(&mut self) { if let Some(s) = self.undo.pop() { let cur = self.snap(); self.redo.push(cur); self.restore(s); self.mark_dirty(); } }
    pub fn redo(&mut self) { if let Some(s) = self.redo.pop() { let cur = self.snap(); self.undo.push(cur); self.restore(s); self.mark_dirty(); } }
    pub fn log_op(&mut self, op: &str, params: serde_json::Value) { let _ = self.log.append(op, Some(params), None); }

    /* ---------- lanes and bands ---------- */
    pub fn invalidate(&mut self) { self.prof.clear(); }
    pub fn lane_order(&self) -> Vec<Lane> { let mut v = self.lanes.clone(); v.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal)); v }
    pub fn lane_index(&self, id: u32) -> usize { self.lane_order().iter().position(|l| l.id == id).map_or(0, |i| i + 1) }
    pub fn lane(&self, id: u32) -> Option<&Lane> { self.lanes.iter().find(|l| l.id == id) }
    pub fn profile(&mut self, id: u32) -> Option<Rc<A::LaneProfile>> {
        let l = self.lane(id)?.clone(); let im = self.img.clone()?; let pol = self.cur_pol().to_string();
        let sig = format!("{}|{}|{}|{}|{}|{}|{}", l.x, l.w, l.y0, l.y1, self.base_pct, self.do_base, pol);
        if let Some((s, p)) = self.prof.get(&id) { if *s == sig { return Some(p.clone()); } }
        let p = Rc::new(A::prep_profile(A::lane_profile(im.gray(), im.w, im.h, &pol, A::LaneBox { x: l.x, w: l.w, y0: l.y0, y1: l.y1 }), self.base_pct, self.do_base));
        self.prof.insert(id, (sig, p.clone())); Some(p)
    }
    fn default_lane_y(&self) -> (f64, f64) { match self.lanes.first() { Some(l) => (l.y0, l.y1), None => { let h = self.img.as_ref().unwrap().h as f64; (f64::round(h * 0.08), f64::round(h * 0.94)) } } }
    pub fn median_lane_w(&self) -> f64 { if self.lanes.is_empty() { f64::round(self.img.as_ref().unwrap().w as f64 / 14.0) } else { f64::round(A::median(&self.lanes.iter().map(|l| l.w).collect::<Vec<_>>())) } }

    /// Find the lanes (`detectLanesAction`); returns the message to show. The straighten angle is set when the lanes lean.
    pub fn detect_lanes(&mut self, n: f64) -> Result<String, String> {
        let Some(im) = self.img.clone() else { return Err(String::new()) };
        self.push_undo(); self.log_op("detect-lanes", serde_json::json!({ "count": n }));
        let res = match A::detect_lanes_robust(im.gray(), im.w, im.h, &self.pol, n) { Ok(r) => r, Err(e) => { self.pop_undo(); return Err(format!("Lane detection failed: {e}")); } };
        if res.lanes.is_empty() { self.pop_undo(); return Err("No lanes found — add them manually with double-click, or set the lane count".into()); }
        let old = self.lane_order(); let keep = old.len() == res.lanes.len();
        let lanes: Vec<Lane> = res.lanes.iter().enumerate().map(|(i, l)| Lane { id: self.nid(), x: l.x, w: l.w, y0: res.y0, y1: res.y1, label: if keep { old[i].label.clone() } else { String::new() } }).collect();
        self.lanes = lanes; self.bands.clear(); self.band_sel = None; self.lane_sel = None; self.invalidate();
        if self.pol == "auto" { self.auto_pol = if res.pol == "dark" { "dark" } else { "bright" }; self.feat = None; }
        let mut lean = String::new();
        if let Some(a) = res.angle { if a.abs() >= 1.0 { self.angle = clamp(-a, -10.0, 10.0); lean = format!(" The lanes lean about {:.1}°: Image > Straighten > Apply would level them.", a.abs()); } }
        let cnt = res.n as usize;
        Ok(format!("Found {} {}.{}", cnt, if cnt == 1 { "lane" } else { "lanes" }, lean))
    }
    fn ensure_features(&mut self) {
        let pol = self.cur_pol().to_string(); let im = self.img.clone().unwrap();
        if self.feat.as_ref().is_none_or(|(p, _)| *p != pol) { self.feat = Some((pol.clone(), A::features(im.gray(), im.w, im.h, &pol))); }
    }
    pub fn recompute_band(&mut self, bi: usize) {
        let Some(lane) = self.lane(self.bands[bi].lane).cloned() else { return };
        let Some(p) = self.profile(lane.id) else { return };
        let b = &mut self.bands[bi];
        b.y0 = clamp(b.y0, lane.y0, lane.y1 - 3.0); b.y1 = clamp(b.y1, b.y0 + 3.0, lane.y1);
        let st = A::band_stats(&p, b.y0, b.y1); b.peak = st.peak; b.area = st.area; b.yc = st.yc;
        self.quant_extras(bi);
    }
    pub fn update_pcts(&mut self) {
        for li in 0..self.lanes.len() {
            let id = self.lanes[li].id;
            let tot: f64 = self.bands.iter().filter(|b| b.lane == id).map(|b| f64::max(0.0, b.area)).sum();
            for b in self.bands.iter_mut().filter(|b| b.lane == id) { b.pct = if tot > 0.0 { f64::max(0.0, b.area) / tot * 100.0 } else { 0.0 }; }
        }
    }
    pub fn detect_bands(&mut self) -> Result<String, String> {
        if self.img.is_none() { return Err(String::new()); }
        if self.lanes.is_empty() { return Err("Detect or add lanes first".into()); }
        self.push_undo(); self.log_op("detect-bands", serde_json::json!({ "sensitivity": self.sens }));
        let order = self.lane_order(); let mut profs = vec![];
        for l in &order { profs.push((*self.profile(l.id).unwrap()).clone()); }
        self.ensure_features(); let sens = self.sens;
        let res = A::find_bands_t(&profs, sens, &self.feat.as_ref().unwrap().1);
        self.bands.clear();
        for (i, l) in order.iter().enumerate() { for b in &res[i] { let id = self.nid(); self.bands.push(Band { id, lane: l.id, y0: b.y0, y1: b.y1, yc: b.yc, peak: b.peak, area: b.area, pct: 0.0, sat: false }); } }
        for i in 0..self.bands.len() { self.recompute_band(i); }
        self.update_pcts(); self.band_sel = None;
        Ok(format!("{} bands found. Drag, resize or delete to correct them.", self.bands.len()))
    }
    pub fn lane_changed(&mut self, ids: &[u32]) {
        self.invalidate();
        for i in 0..self.bands.len() { if ids.contains(&self.bands[i].lane) { self.recompute_band(i); } }
        self.update_pcts();
    }
    pub fn all_lane_ids(&self) -> Vec<u32> { self.lanes.iter().map(|l| l.id).collect() }
    pub fn even_spacing(&mut self) {
        let o = self.lane_order(); if o.len() < 3 { return; } self.push_undo();
        let c0 = o[0].x + o[0].w / 2.0; let last = &o[o.len() - 1]; let c1 = last.x + last.w / 2.0; let step = (c1 - c0) / (o.len() - 1) as f64;
        for (i, l) in o.iter().enumerate() { if let Some(m) = self.lanes.iter_mut().find(|q| q.id == l.id) { m.x = f64::round(c0 + i as f64 * step - m.w / 2.0); } }
        let ids = self.all_lane_ids(); self.lane_changed(&ids);
    }
    pub fn equal_width(&mut self) {
        if self.lanes.is_empty() { return; } self.push_undo(); let w = self.median_lane_w();
        for l in &mut self.lanes { let c = l.x + l.w / 2.0; l.w = w; l.x = f64::round(c - w / 2.0); }
        let ids = self.all_lane_ids(); self.lane_changed(&ids);
    }
    pub fn add_lane(&mut self, cx: Option<f64>) {
        let Some(im) = self.img.clone() else { return }; self.push_undo();
        let (y0, y1) = self.default_lane_y(); let w = self.median_lane_w();
        let cx = cx.unwrap_or_else(|| { let o = self.lane_order(); match o.last() { Some(last) => last.x + last.w + if o.len() > 1 { (last.x - o[o.len() - 2].x) - last.w } else { w * 0.3 } + w / 2.0, None => w } });
        let id = self.nid(); let x = f64::round(clamp(cx - w / 2.0, 0.0, im.w as f64 - w));
        self.lanes.push(Lane { id, x, w, y0, y1, label: String::new() }); self.lane_sel = Some(id); self.sel = None; self.band_sel = None; self.invalidate();
    }
    pub fn delete_lane(&mut self, id: u32) {
        self.push_undo(); self.lanes.retain(|l| l.id != id); self.bands.retain(|b| b.lane != id); if self.lane_sel == Some(id) { self.lane_sel = None; } self.invalidate(); self.update_pcts();
    }
    pub fn nudge_all(&mut self, dx: f64) {
        if self.lanes.is_empty() { return; } self.push_undo(); let w = self.img.as_ref().unwrap().w as f64;
        for l in &mut self.lanes { l.x = clamp(l.x + dx, 0.0, w - l.w); } let ids = self.all_lane_ids(); self.lane_changed(&ids);
    }
    pub fn clear_lanes(&mut self) -> String {
        if self.lanes.is_empty() && self.bands.is_empty() { return "No lanes to clear".into(); }
        let (nl, nb) = (self.lanes.len(), self.bands.len());
        self.push_undo(); self.lanes.clear(); self.bands.clear(); self.lane_sel = None; self.band_sel = None; self.invalidate();
        format!("Cleared {} {}{}. Undo brings them back.", nl, if nl == 1 { "lane" } else { "lanes" }, if nb > 0 { format!(" and {} {}", nb, if nb == 1 { "band" } else { "bands" }) } else { String::new() })
    }
    pub fn quick_labels(&mut self, text: &str) {
        let parts: Vec<String> = text.split([',', ';', '\n', '\t']).map(|s| s.trim().to_string()).collect();
        if self.lanes.is_empty() || !parts.iter().any(|s| !s.is_empty()) { return; } self.push_undo();
        for (i, l) in self.lane_order().iter().enumerate() { if let (Some(p), Some(m)) = (parts.get(i), self.lanes.iter_mut().find(|q| q.id == l.id)) { m.label = p.clone(); } }
        self.mark_dirty();
    }
    pub fn add_band_at(&mut self, x: f64, y: f64) -> Result<(), String> {
        let Some(l) = self.lanes.iter().find(|l| x >= l.x && x <= l.x + l.w && y >= l.y0 && y <= l.y1).cloned() else { return Err("Click inside a lane to add a band".into()) };
        self.push_undo();
        let bs: Vec<f64> = self.bands.iter().filter(|b| b.lane == l.id).map(|b| b.y1 - b.y0).collect();
        let hh = if bs.is_empty() { f64::max(3.0, f64::round((l.y1 - l.y0) * 0.01)) } else { f64::round(A::median(&bs) / 2.0) };
        let id = self.nid();
        self.bands.push(Band { id, lane: l.id, y0: f64::round(y - hh), y1: f64::round(y + hh), yc: y, peak: 0.0, area: 0.0, pct: 0.0, sat: false });
        let i = self.bands.len() - 1; self.recompute_band(i); self.update_pcts(); self.band_sel = Some(id); self.lane_sel = Some(l.id); self.sel = None; Ok(())
    }
    pub fn delete_band(&mut self, id: u32) { self.push_undo(); self.bands.retain(|b| b.id != id); if self.band_sel == Some(id) { self.band_sel = None; } self.update_pcts(); }

    /* ---------- transforms ---------- */
    fn map_annos(&mut self, fp: &dyn Fn(f64, f64) -> (f64, f64), d_ang: f64, centre_only: bool) {
        let tg: Vec<(u32, (f64, f64, f64, f64))> = self.annos.iter().filter(|a| a.kind == Kind::Text).map(|a| (a.id, text_geom(a))).collect();
        for a in &mut self.annos {
            match a.kind {
                Kind::Line | Kind::Arrow => { let p = fp(a.x1, a.y1); let q = fp(a.x2, a.y2); a.x1 = p.0; a.y1 = p.1; a.x2 = q.0; a.y2 = q.1; }
                Kind::Text => { let g = tg.iter().find(|t| t.0 == a.id).unwrap().1; let c = fp(g.2, g.3); a.x = c.0 - g.0 / 2.0; a.y = c.1 - g.1 / 2.0; a.rot += d_ang; if a.rot > 180.0 { a.rot -= 360.0; } if a.rot < -180.0 { a.rot += 360.0; } }
                _ if centre_only => { let c = fp(a.x + a.w / 2.0, a.y + a.h / 2.0); a.x = c.0 - a.w / 2.0; a.y = c.1 - a.h / 2.0; }
                _ => { let p = fp(a.x, a.y); let q = fp(a.x + a.w, a.y + a.h); a.x = p.0.min(q.0); a.y = p.1.min(q.1); a.w = (q.0 - p.0).abs(); a.h = (q.1 - p.1).abs(); }
            }
        }
    }
    fn replace_image(&mut self, nw: usize, nh: usize, nc: usize, data: Vec<u16>) {
        self.img = Some(Rc::new(Img::new(nw, nh, nc, data))); self.unit = f64::max(1.0, nw.max(nh) as f64 / 800.0); self.set_auto_pol();
        self.lanes.clear(); self.bands.clear(); self.lane_sel = None; self.band_sel = None; self.crop = None; self.angle = 0.0; self.invalidate(); self.feat = None; self.compute_hist(); self.pix_rev += 1;
    }
    pub fn rotate90(&mut self, cw: bool) -> Option<String> {
        let im = self.img.clone()?; self.push_undo(); self.log_op("rotate90", serde_json::json!({ "clockwise": cw }));
        let (w, h, nc) = (im.w, im.h, im.nc); let mut out = vec![0u16; im.data.len()];
        for y in 0..h { for x in 0..w {
            let (nx, ny) = if cw { (h - 1 - y, x) } else { (y, w - 1 - x) };
            let (si, di) = ((y * w + x) * nc, (ny * h + nx) * nc);
            out[di..di + nc].copy_from_slice(&im.data[si..si + nc]);
        } }
        let had = !self.lanes.is_empty(); let (wf, hf) = (w as f64, h as f64);
        if cw { self.map_annos(&move |x, y| (hf - y, x), 90.0, false) } else { self.map_annos(&move |x, y| (y, wf - x), -90.0, false) }
        self.replace_image(h, w, nc, out);
        if had { Some("Image rotated — lanes cleared, re-detect them".into()) } else { None }
    }
    pub fn apply_straighten(&mut self) -> Option<String> {
        let im = self.img.clone()?; if self.angle == 0.0 { return None; }
        self.push_undo(); self.log_op("straighten", serde_json::json!({ "degrees": self.angle }));
        let th = self.angle.to_radians(); let (w, h, nc) = (im.w, im.h, im.nc); let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0); let (cs, sn) = (th.cos(), th.sin());
        let mut fill = vec![0f64; nc];
        for c in 0..nc {
            let mut v = vec![]; let sx = usize::max(1, w >> 6); let sy = usize::max(1, h >> 6);
            let mut x = 0; while x < w { v.push(im.data[x * nc + c] as f64); v.push(im.data[((h - 1) * w + x) * nc + c] as f64); x += sx; }
            let mut y = 0; while y < h { v.push(im.data[y * w * nc + c] as f64); v.push(im.data[(y * w + w - 1) * nc + c] as f64); y += sy; }
            fill[c] = A::median(&v);
        }
        let mut out = vec![0u16; im.data.len()];
        for y in 0..h { for x in 0..w {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy); let (sx, sy) = (cx + dx * cs + dy * sn, cy - dx * sn + dy * cs); let di = (y * w + x) * nc;
            if sx < 0.0 || sy < 0.0 || sx > w as f64 - 1.0 || sy > h as f64 - 1.0 { for c in 0..nc { out[di + c] = fill[c] as u16; } continue; }
            let (x0, y0) = (sx.floor() as usize, sy.floor() as usize); let (x1, y1) = (usize::min(w - 1, x0 + 1), usize::min(h - 1, y0 + 1)); let (fx, fy) = (sx - x0 as f64, sy - y0 as f64);
            for c in 0..nc {
                let g = |xx: usize, yy: usize| im.data[(yy * w + xx) * nc + c] as f64;
                out[di + c] = ((g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx) * (1.0 - fy) + (g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx) * fy) as u16;
            }
        } }
        let ang = self.angle;
        self.map_annos(&move |px, py| rot_pt(px, py, cx, cy, th), ang, true);
        self.replace_image(w, h, nc, out);
        Some(format!("Straightened by {:.1}° — lanes cleared, re-detect them", ang))
    }
    pub fn apply_crop(&mut self) -> bool {
        let (Some(r), Some(im)) = (self.crop, self.img.clone()) else { return false };
        let (iw, ih) = (im.w as f64, im.h as f64);
        let x0 = clamp(f64::round(r.x), 0.0, iw); let y0 = clamp(f64::round(r.y), 0.0, ih);
        let cw = clamp(f64::round(r.x + r.w), 0.0, iw) - x0; let ch = clamp(f64::round(r.y + r.h), 0.0, ih) - y0;
        if cw < 4.0 || ch < 4.0 { return false; }
        self.push_undo(); self.log_op("crop", serde_json::json!({ "x": x0, "y": y0, "width": cw, "height": ch }));
        let (x0u, y0u, cwu, chu, nc) = (x0 as usize, y0 as usize, cw as usize, ch as usize, im.nc);
        let mut out = Vec::with_capacity(cwu * chu * nc);
        for y in 0..chu { let s = ((y0u + y) * im.w + x0u) * nc; out.extend_from_slice(&im.data[s..s + cwu * nc]); }
        let keep: Vec<Lane> = self.lanes.iter().map(|l| Lane { x: l.x - x0, y0: l.y0 - y0, y1: l.y1 - y0, ..l.clone() }).filter(|l| l.x + l.w > 2.0 && l.x < cw - 2.0)
            .map(|l| { let x = f64::max(0.0, l.x); let xe = f64::min(cw, l.x + l.w); Lane { x, w: xe - x, y0: f64::max(0.0, l.y0), y1: f64::min(ch, l.y1), ..l } }).collect();
        self.map_annos(&move |x, y| (x - x0, y - y0), 0.0, false);
        self.tool = Tool::Select; self.replace_image(cwu, chu, nc, out); self.lanes = keep; self.invalidate(); true
    }
    pub fn revert_image(&mut self) -> String {
        let Some(o) = self.orig.clone() else { return "Already the original".into() };
        if self.img.as_ref().is_none_or(|i| Rc::ptr_eq(i, &o)) { return "Already the original".into(); }
        self.push_undo(); self.log_op("revert", serde_json::json!({}));
        let (w, h, nc, d) = (o.w, o.h, o.nc, o.data.clone()); self.replace_image(w, h, nc, d); self.img = Some(o); self.annos.clear(); String::new()
    }
    /// The tilt from a line drawn along something that should be horizontal; returns the message.
    pub fn finish_level(&mut self, l: LevelLine, zoom: f64) -> String {
        self.level_line = None; let (dx, dy) = (l.x2 - l.x1, l.y2 - l.y1);
        if dx.hypot(dy) * zoom > 20.0 {
            let mut ang = dy.atan2(dx).to_degrees(); if ang > 90.0 { ang -= 180.0; } if ang < -90.0 { ang += 180.0; }
            let mut na = -ang; let mut msg = String::new();
            if na.abs() > 10.0 { msg = "Tilt is over 10° — rotate 90° first, or draw along the other direction".into(); na = clamp(na, -10.0, 10.0); }
            self.angle = f64::round(na * 10.0) / 10.0;
            if msg.is_empty() { format!("Tilt {:.1}° — press Apply to straighten", self.angle) } else { msg }
        } else { "Points too close together — try again".into() }
    }

    /* ---------- markup ---------- */
    pub fn new_anno(&mut self, kind: Kind) -> Anno {
        let (ds, dw) = self.defaults(); let st = self.style.clone(); let col = st.color.unwrap_or_else(|| self.ink_auto()); let id = self.nid();
        Anno { id, kind, color: col, width: if st.width > 0.0 { st.width } else { dw }, dash: st.dash, head: st.head, fill: if matches!(kind, Kind::Rect | Kind::Ellipse) { st.fill } else { None }, fill_alpha: st.fill_alpha,
            x: 0.0, y: 0.0, w: 0.0, h: 0.0, x1: 0.0, y1: 0.0, x2: 0.0, y2: 0.0, text: String::new(), size: if st.size > 0.0 { st.size } else { ds }, bold: st.bold, italic: st.italic, font: st.font, align: st.align, rot: st.rot, tbg: st.tbg, tw: 0.0 }
    }
    pub fn anno(&self, id: u32) -> Option<&Anno> { self.annos.iter().find(|a| a.id == id) }
    pub fn anno_mut(&mut self, id: u32) -> Option<&mut Anno> { self.annos.iter_mut().find(|a| a.id == id) }
    pub fn dup_anno(&mut self) { let Some(a) = self.sel.and_then(|s| self.anno(s)).cloned() else { return }; self.push_undo(); let mut c = a; c.id = self.nid(); let o = 14.0 * self.unit; if matches!(c.kind, Kind::Line | Kind::Arrow) { c.x1 += o; c.x2 += o; c.y1 += o; c.y2 += o; } else { c.x += o; c.y += o; } self.sel = Some(c.id); self.lane_sel = None; self.band_sel = None; self.annos.push(c); }
    pub fn del_anno(&mut self) { let Some(id) = self.sel else { return }; self.push_undo(); self.annos.retain(|a| a.id != id); self.sel = None; }
    pub fn z_order(&mut self, front: bool) { let Some(id) = self.sel else { return }; let Some(i) = self.annos.iter().position(|a| a.id == id) else { return }; self.push_undo(); let a = self.annos.remove(i); if front { self.annos.push(a) } else { self.annos.insert(0, a) } }
    pub fn select_anno(&mut self, id: Option<u32>) { self.sel = id; if id.is_some() { self.lane_sel = None; self.band_sel = None; } }
    pub fn select_lane(&mut self, id: Option<u32>) { self.lane_sel = id; if id.is_some() { self.sel = None; } self.band_sel = None; }
    pub fn select_band(&mut self, id: Option<u32>) { self.band_sel = id; if let Some(b) = id.and_then(|i| self.bands.iter().find(|b| b.id == i)) { self.lane_sel = Some(b.lane); self.sel = None; } }
    pub fn set_tool(&mut self, t: Tool) { self.tool = t; if t != Tool::Crop { self.crop = None; } if t != Tool::Level { self.level_line = None; } }

    /* ---------- size standard ---------- */
    pub fn cal_unit(&self) -> &'static str { if self.cal.kind == SampleKind::Protein { "kDa" } else { "bp" } }
    pub fn cal_ladders(&self) -> Vec<LadderOpt> {
        match self.cal.kind {
            SampleKind::Protein => A::protein_ladders().into_iter().map(|l| LadderOpt { id: l.id.into(), name: l.name.into(), sizes: l.sizes.clone(), verified: !l.source.is_empty() }).collect(),
            SampleKind::Dna => gel::ladders().iter().map(|l| { let mut s: Vec<f64> = l.bands.iter().map(|&b| b as f64).collect(); s.sort_by(|a, b| b.partial_cmp(a).unwrap()); LadderOpt { id: l.id.clone(), name: l.name.clone(), sizes: s, verified: l.source.is_some() } }).collect(),
        }
    }
    pub fn cal_sizes(&self) -> Vec<f64> {
        if self.cal.ladder == "custom" { return A::parse_sizes(&self.cal.custom); }
        let list = self.cal_ladders(); list.iter().find(|l| l.id == self.cal.ladder).or(list.first()).map(|l| l.sizes.clone()).unwrap_or_default()
    }
    /// Keep the choice valid: the ladder must belong to the kind, the lane must exist.
    pub fn cal_sync(&mut self) {
        let list = self.cal_ladders();
        if self.cal.ladder != "custom" && !list.iter().any(|l| l.id == self.cal.ladder) { self.cal.ladder = list.first().map(|l| l.id.clone()).unwrap_or_default(); }
        let order = self.lane_order();
        if !self.cal.lane.is_some_and(|id| order.iter().any(|l| l.id == id)) { self.cal.lane = order.first().map(|l| l.id); }
    }
    pub fn cal_markers(&self) -> Option<CalInfo> {
        let order = self.lane_order(); let lane = self.cal.lane.and_then(|id| order.iter().find(|l| l.id == id)).or(order.first())?.clone();
        let mut bs: Vec<&Band> = self.bands.iter().filter(|b| b.lane == lane.id).collect(); bs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
        let sizes = self.cal_sizes(); let n = bs.len().min(sizes.len()); if n < 2 { return None; }
        let rf_of = |b: &Band| (b.yc - lane.y0) / f64::max(1.0, lane.y1 - lane.y0);
        let mut used: Vec<f64> = sizes[..n].to_vec(); let mut assist = None;
        if bs.len() >= 2 && bs.len() < sizes.len() {
            if let ladders::Assigned::Ok(a) = ladders::assign(&bs.iter().map(|b| rf_of(b)).collect::<Vec<_>>(), &sizes, None) { used = a.best.sizes.clone(); assist = Some((true, a.ambiguous)); }
        }
        let markers: Vec<sizecal::Marker> = (0..n).map(|i| sizecal::Marker { rf: rf_of(bs[i]), size: used[i] }).collect();
        let m = self.cal.model.as_str();
        let fit = sizecal::fit(&markers, Some(if m == "poly2" || m == "poly3" { "polynomial" } else { m }), Some(if m == "poly3" { 3 } else { 2 }));
        Some(CalInfo { lane, markers, bands: bs.len(), ladder: sizes.len(), fit, assist })
    }
    pub fn fmt_size(&self, v: f64) -> String {
        if self.cal.kind == SampleKind::Protein { if v >= 100.0 { format!("{}", f64::round(v)) } else { to_precision3(v) } } else { format!("{}", f64::round(v)) }
    }
    pub fn size_text(&self, b: &Band, l: &Lane, cal: &Option<CalInfo>) -> String {
        let Some(c) = cal else { return String::new() };
        match c.predict((b.yc - l.y0) / f64::max(1.0, l.y1 - l.y0)) { Some((s, out)) => format!("{}{}", if out { "≈ " } else { "" }, self.fmt_size(s)), None => String::new() }
    }
    pub fn fit_note(&self, c: &CalInfo) -> String {
        match &c.fit {
            sizecal::Fitted::Err { error } => format!(" {error}"),
            sizecal::Fitted::Ok(f) => {
                let mut s = format!(" Markers sit {:.1}% from the fit", f.rms);
                if let Some(l) = f.loo_rms { s += &format!("; predicting each marker from the others is off by {:.1}% (rms)", l); }
                s += ".";
                for w in &f.warnings { s += &format!(" {}", sizecal::warning_text(w).unwrap_or(w)); }
                if let Some((_, amb)) = c.assist { s += &format!(" Marker bands were matched to the ladder by the straightest fit{}.", if amb { " (ambiguous: check them)" } else { "" }); }
                s
            }
        }
    }
    pub fn cal_note(&self, c: &Option<CalInfo>) -> String {
        if self.lanes.is_empty() { return "Detect lanes and bands first.".into(); }
        match c {
            None => "The marker lane needs at least two detected bands, and the marker at least two sizes.".into(),
            Some(c) => format!("{}“≈” marks a size outside the marker bands, which is only a rough guide.{}",
                if c.bands != c.ladder { format!("The marker lane has {} bands and the marker {} sizes, so they are matched from the top. Add or remove bands in that lane if this is wrong. ", c.bands, c.ladder) } else { String::new() }, self.fit_note(c)),
        }
    }

    /* ---------- the band table ---------- */
    pub fn rows(&mut self) -> Vec<Row> {
        let cal = self.cal_markers(); let mut rows = vec![];
        let order = self.lane_order(); let nm = self.norm_out();
        for l in order.iter().filter(|l| self.lane_sel.is_none_or(|s| s == l.id)) {
            let mut bs: Vec<&Band> = self.bands.iter().filter(|b| b.lane == l.id).collect(); bs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
            for (i, b) in bs.iter().enumerate() {
                let (mut flags, mut tips) = (String::new(), vec![]);
                if let Some(q) = self.q.per.get(&b.id) {
                    if let Some(s) = &q.sat {
                        if s.saturated { flags += " S"; tips.push(format!("S: {} of {} pixels are at the top of the range: this band reads low", s.saturated_pixels, s.pixels)); }
                        else if s.near_saturation { flags += " s"; tips.push("s: The brightest pixel is within 5% of the top of the range".to_string()); }
                    }
                    if q.neg > 0 { flags += " −"; tips.push(format!("−: {} pixels are below the background", q.neg)); }
                }
                if let Some(f) = nm.flags.get(&b.id) { flags += " L"; tips.push(format!("L: Outside the linear range of the load series ({f})")); }
                let (rel, rel_tip) = nm.rows.get(&b.id).cloned().unwrap_or_default();
                rows.push(Row { lane_label: if l.label.is_empty() { self.lane_index(l.id).to_string() } else { l.label.clone() }, band_no: i + 1, band_id: b.id, rf: (b.yc - l.y0) / f64::max(1.0, l.y1 - l.y0), size: self.size_text(b, l, &cal), pct: b.pct, area: b.area, sat: b.sat,
                    rel, rel_tip, flags, flag_tip: tips.join("\n") });
            }
        }
        rows
    }
    /// The band table as the CSV the Band table button writes.
    pub fn csv(&mut self) -> String {
        let cal = self.cal_markers(); let sha = self.prov.as_ref().map(|p| p.sha256.clone()).unwrap_or_default();
        let tpsha = self.q.tp.as_ref().map(|t| t.prov.sha256.clone()).unwrap_or_default();
        let nm = self.norm_out(); let bg = self.q.bg_method.clone();
        let mut s = format!("lane,label,band,y_centre_px,y_top_px,y_bottom_px,Rf,peak_intensity,integrated_density,percent_of_lane_bands,size_{},saturated,relative,background,original_sha256,total_protein_sha256\n", self.cal_unit());
        for l in self.lane_order() {
            let mut bs: Vec<&Band> = self.bands.iter().filter(|b| b.lane == l.id).collect(); bs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
            for (i, b) in bs.iter().enumerate() {
                let rf = (b.yc - l.y0) / (l.y1 - l.y0); let size = cal.as_ref().and_then(|c| c.predict(rf)).map(|(v, o)| format!("{}{}", if o { "~" } else { "" }, self.fmt_size(v))).unwrap_or_default();
                let rel = nm.rows.get(&b.id).map(|r| r.0.clone()).unwrap_or_default();
                s += &format!("{},\"{}\",{},{:.1},{:.0},{:.0},{:.4},{},{},{:.2},{},{},{},{},{},{}\n", self.lane_index(l.id), l.label.replace('"', "\"\""), i + 1, b.yc, b.y0, b.y1, rf, f64::round(b.peak * 65535.0), f64::round(b.area), b.pct, size, if b.sat { "yes" } else { "no" }, rel, bg, sha, tpsha);
            }
        }
        s
    }
    pub fn orig_note(&self) -> (String, String) {
        match &self.prov {
            Some(p) => (format!("Original kept: {} bytes, SHA-256 {}…", clonebio_core::numfmt::locale_en(p.bytes as f64), &p.sha256[..12]), format!("SHA-256 {}", p.sha256)),
            None => (if self.img.is_some() { "The original file was not recorded for this picture.".into() } else { String::new() }, String::new()),
        }
    }
    pub fn edit_log_text(&self) -> Vec<String> {
        let es = self.log.entries(); if es.is_empty() { return vec!["No steps yet.".into()]; }
        let mut v: Vec<String> = es.iter().map(|e| format!("{}. {} ({}){}", e.n, e.op, e.cls, e.at.as_str().map_or(String::new(), |a| format!(" {}", a.get(..19).unwrap_or(a).replace('T', " "))))).collect();
        let d = blot::Display { black: Some(self.lev.black), white: Some(self.lev.white), gamma: Some(self.lev.gamma), invert: Some(serde_json::Value::Bool(self.lev.invert)) };
        let info = blot::integrity(&es, Some(&d)); v.extend(info.notes); v.push(info.figure_note); v
    }
}

/// `Number(v.toPrecision(3))` printed the way JS prints it.
fn to_precision3(v: f64) -> String { use clonebio_core::numfmt as n; n::js_number_to_string(n::num(&n::to_precision(v, 3))) }

pub fn rot_pt(px: f64, py: f64, cx: f64, cy: f64, ang: f64) -> (f64, f64) { let (c, s) = (ang.cos(), ang.sin()); let (dx, dy) = (px - cx, py - cy); (cx + dx * c - dy * s, cy + dx * s + dy * c) }

/// Width and height of a text object's box (a monospace estimate here; the view measures with the real font and stores nothing) and its centre.
/// Returns (w, h, cx, cy). The estimate is 0.56 em per character, close for the sans font used.
pub fn text_geom(a: &Anno) -> (f64, f64, f64, f64) {
    let lines: Vec<&str> = a.text.split('\n').collect();
    let w = if a.tw > 0.0 { a.tw } else { lines.iter().map(|l| l.chars().count() as f64 * a.size * if a.bold { 0.58 } else { 0.55 }).fold(0.0, f64::max).max(a.size * 0.6) };
    let h = lines.len() as f64 * a.size * 1.2;
    (w, h, a.x + w / 2.0, a.y + h / 2.0)
}

/// One style property of markup, as `applyProp` sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prop { Color(Rgb), Width(f64), Dash(bool), Head(Head), Fill(Option<Rgb>), FillAlpha(f64), Font(Font), Size(f64), Bold(bool), Italic(bool), Align(Align), Rot(f64), Tbg(Tbg) }

impl Model {
    /// Set a property on the selected object (when there is one) and on the style new objects start from (rotation only on the object).
    pub fn apply_prop(&mut self, p: Prop) {
        if self.img.is_none() { return; }
        if let Some(a) = self.sel.and_then(|id| self.annos.iter_mut().find(|a| a.id == id)) {
            match p { Prop::Color(c) => a.color = c, Prop::Width(v) => a.width = v, Prop::Dash(v) => a.dash = v, Prop::Head(v) => a.head = v, Prop::Fill(v) => a.fill = v, Prop::FillAlpha(v) => a.fill_alpha = v,
                Prop::Font(v) => a.font = v, Prop::Size(v) => a.size = v, Prop::Bold(v) => a.bold = v, Prop::Italic(v) => a.italic = v, Prop::Align(v) => a.align = v, Prop::Rot(v) => a.rot = v, Prop::Tbg(v) => a.tbg = v }
            if matches!(p, Prop::Size(_) | Prop::Font(_) | Prop::Bold(_) | Prop::Italic(_)) { a.tw = 0.0; }
        }
        let s = &mut self.style;
        match p { Prop::Color(c) => s.color = Some(c), Prop::Width(v) => s.width = v, Prop::Dash(v) => s.dash = v, Prop::Head(v) => s.head = v, Prop::Fill(v) => s.fill = v, Prop::FillAlpha(v) => s.fill_alpha = v,
            Prop::Font(v) => s.font = v, Prop::Size(v) => s.size = v, Prop::Bold(v) => s.bold = v, Prop::Italic(v) => s.italic = v, Prop::Align(v) => s.align = v, Prop::Rot(_) => {}, Prop::Tbg(v) => s.tbg = v }
        self.mark_dirty();
    }
    /// The type the Markup panel shows controls for: the selected object's, or the tool's.
    pub fn markup_type(&self) -> Option<Kind> {
        if let Some(a) = self.sel.and_then(|id| self.anno(id)) { return Some(a.kind); }
        match self.tool { Tool::Text => Some(Kind::Text), Tool::Arrow => Some(Kind::Arrow), Tool::Line => Some(Kind::Line), Tool::Rect => Some(Kind::Rect), Tool::Ellipse => Some(Kind::Ellipse), _ => None }
    }
    pub fn reset_levels(&mut self) { self.lev = Levels::default(); self.levels_changed(); }
}
