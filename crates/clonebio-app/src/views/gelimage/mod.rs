//! Gel Image Editor: the native view of `main:app/js/views/gel-image-tab.js` and `main:app/css/gel-image.css`.
//!
//! * [`model`]  the document and every operation on it (no drawing), over `clonebio_core::{gel_image, sizecal, ladders, gel, blot}`
//! * [`decode`] PNG, JPEG and TIFF (8 and 16 bit) into 16-bit pixels, by the `image` crate
//! * [`export`] Save As: PNG, JPEG, TIFF
//! * `panels`   the three tabs of the left panel (Image, Lanes and bands, Markup)
//! * `stage`    the bar, the picture canvas with its tools, the profile and the status line
//! * [`synth`]  a synthetic gel photograph for the screenshot scene and the tests
//!
//! The picture is turned into pixels once (`model::display_rgba`, when levels or the picture change) and uploaded as one texture; a frame only
//! draws that texture and the lane, band and markup overlays as vector shapes. Hooks for the app glue: [`GelImageView::load_bytes`] (a
//! file opened or dropped), [`GelImageView::save_image`] and [`GelImageView::save_band_table`] (write beside the picture), see the README.
pub mod decode;
pub mod export;
pub mod gi_icons;
pub mod kit;
pub mod model;
mod panels;
pub mod clip;
pub mod quant;
pub mod quant_ui;
mod stage;
pub mod synth;

use crate::{icons::Icon, state::AppCtx, theme::pal, view::{View, ViewKind}};
use eframe::egui::{self, Ui};
use model::{Model, Tool};
use std::{collections::HashMap, path::PathBuf};

/// What a pointer drag in the picture is doing (`drag` in the JS).
#[derive(Clone)]
pub(crate) enum Drag {
    Pan { ox: f32, oy: f32 },
    Draw { id: u32, sx: f64, sy: f64 },
    AMove { id: u32, orig: model::Anno, sx: f64, sy: f64, moved: bool },
    AHandle { id: String, aid: u32, orig: model::Anno, sx: f64, sy: f64, moved: bool },
    Lane { kind: String, id: u32, origs: Vec<model::Lane>, sx: f64, sy: f64, moved: bool, all: bool, alt: bool, shift: bool },
    Band { kind: String, id: u32, orig: model::Band, sy: f64, moved: bool },
    Level { sx: f32, sy: f32 },
    CropNew { sx: f64, sy: f64 },
    CropMove { orig: model::CropRect, sx: f64, sy: f64 },
    CropHandle { id: String, orig: model::CropRect },
    Hist { white: bool },
}

#[derive(Clone, PartialEq)]
pub(crate) enum EditKind { Anno, Lane }

pub struct GelImageView {
    pub m: Model,
    pub tab: usize,
    pub(crate) tex: Option<egui::TextureHandle>, pub(crate) tex_rev: u64, pub(crate) tex_nearest: bool, pub(crate) tex_scale: usize,
    pub(crate) zoom: f64, pub(crate) pan: (f64, f64), pub(crate) fitted: bool, pub(crate) vp: egui::Rect,
    pub(crate) drag: Option<Drag>, pub(crate) editing: Option<(EditKind, u32)>, pub(crate) edit_buf: String, pub(crate) edit_focus: bool,
    pub(crate) profile_open: bool, pub(crate) prop_t: f64, pub(crate) cursor_img: Option<(f64, f64)>,
    pub(crate) lane_count: String, pub(crate) quick: String, pub(crate) lane_fields: [String; 4], pub(crate) lane_fields_for: Option<u32>, pub(crate) lsize: String, pub(crate) tsize: String,
    pub(crate) dpi_s: String, pub(crate) margin_s: String,
    pub(crate) exp: export::Opts,
    pub(crate) open: HashMap<&'static str, bool>,
    pub(crate) save_dir: Option<PathBuf>,
    pub(crate) msgs: Vec<String>,
    pub(crate) loaded_once: bool,
    pub(crate) drop_hover: bool,
    pub(crate) size_for: Option<u32>,
    pub(crate) ladder_dlg: Option<String>,
    pub(crate) qui: quant_ui::QUi,
    /// Where the picture was last saved (a plain Save writes there; Save As asks again).
    pub(crate) saved_path: Option<PathBuf>,
    pub(crate) settings_done: bool,
}

impl GelImageView {
    pub fn new() -> Self {
        let mut open = HashMap::new(); open.insert("lane_options", false);
        GelImageView {
            m: Model::new(), tab: 0, tex: None, tex_rev: u64::MAX, tex_nearest: false, tex_scale: 1, zoom: 1.0, pan: (0.0, 0.0), fitted: true, vp: egui::Rect::ZERO,
            drag: None, editing: None, edit_buf: String::new(), edit_focus: false, profile_open: false, prop_t: -10.0, cursor_img: None,
            lane_count: String::new(), quick: String::new(), lane_fields: Default::default(), lane_fields_for: None, lsize: String::new(), tsize: String::new(),
            dpi_s: "300".into(), margin_s: "0".into(), exp: export::Opts::default(), open, save_dir: None, msgs: vec![], loaded_once: false, drop_hover: false, size_for: None, ladder_dlg: None, qui: Default::default(), saved_path: None, settings_done: false,
        }
    }
    /// A picture from a file or a drop (any of PNG, JPEG, TIFF); the name is the file name without its extension.
    /// The starting choices from Settings > Gel images (`applySettings`).
    pub fn apply_settings(&mut self, st: &serde_json::Value) {
        let g = &st["settings"]; let num = |v: &serde_json::Value| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()));
        let flag = |v: &serde_json::Value| v.as_bool().or_else(|| v.as_str().map(|s| s == "true"));
        if let Some(p) = g["gelImgPolarity"].as_str().filter(|p| ["auto", "dark", "bright"].contains(p)) { self.m.pol = p.into(); }
        if let Some(v) = num(&g["gelImgSensitivity"]) { self.m.sens = v.clamp(0.0, 100.0); }
        if let Some(v) = num(&g["gelImgBackground"]) { self.m.base_pct = v / 100.0; }
        if let Some(v) = flag(&g["gelImgSubtract"]) { self.m.do_base = v && self.m.base_pct > 0.0; } else { self.m.do_base = self.m.base_pct > 0.0; }
        if let Some(v) = num(&g["gelImgLabelAngle"]) { self.m.lane_style.rot = v; }
        match g["gelImgSaveAs"].as_str() { Some("png") => self.exp.fmt = export::Fmt::Png, Some("jpeg") => self.exp.fmt = export::Fmt::Jpeg, Some("tiff") => self.exp.fmt = export::Fmt::Tiff, _ => {} }
        match g["gelImgTiff"].as_str() { Some("rgb8") => self.exp.tmode = export::TMode::Rgb8, Some("g16v") => self.exp.tmode = export::TMode::G16View, Some("g16r") => self.exp.tmode = export::TMode::G16Raw, _ => {} }
        if let Some(v) = num(&g["gelImgDpi"]) { self.exp.dpi = (v as u32).clamp(36, 2400); self.dpi_s = self.exp.dpi.to_string(); }
        if let Some(v) = flag(&g["gelImgMarkup"]) { self.exp.ann = v; }
        if let Some(v) = flag(&g["gelImgOutlines"]) { self.exp.lanes_ui = v; }
        self.m.set_auto_pol();
    }
    pub fn load_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let d = decode::decode(bytes).map_err(|_| if looks_tiff(bytes) { "Could not decode this TIFF".to_string() } else { "Could not read that image".to_string() })?;
        let nm = std::path::Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
        self.m.set_image(d, &nm, Some(bytes));
        self.lane_count.clear(); self.tex_rev = u64::MAX; self.fitted = true; self.loaded_once = true; self.lane_fields_for = None; self.settings_done = false; self.saved_path = None;
        self.exp = export::Opts { dpi: self.exp.dpi, ..self.exp.clone() };
        Ok(())
    }
    /// Save: the first time (or when there is no system window, as in tests) it asks where in the system's save window; later it writes to the
    /// same file. An empty error means the window was cancelled.
    pub fn save_image(&mut self) -> Result<PathBuf, String> { self.save_image_ask(false) }
    /// Save As: always asks where (`chooseImage` in the JS: TIFF, PNG or JPEG, the type follows the file name).
    pub fn save_image_as(&mut self) -> Result<PathBuf, String> { self.save_image_ask(true) }
    pub fn save_image_ask(&mut self, ask: bool) -> Result<PathBuf, String> {
        if !self.m.has_image() { return Err("There is no picture to save.".into()); }
        let (name, _) = export::build(&self.m, &self.exp)?;
        let path = match (&self.saved_path, ask) {
            (Some(p), false) => p.clone(),
            _ if crate::native::current().is_some() => {
                let filters: [(&str, &[&str]); 3] = [("TIFF", &["tif", "tiff"]), ("PNG", &["png"]), ("JPEG", &["jpg", "jpeg"])];
                let first = match self.exp.fmt { export::Fmt::Png => 1, export::Fmt::Jpeg => 2, _ => 0 };
                let mut f: Vec<(&str, &[&str])> = vec![filters[first]]; f.extend(filters.iter().enumerate().filter(|(i, _)| *i != first).map(|(_, x)| *x));
                let p = quant_ui::choose_save(&self.target(&name), &f).ok_or_else(String::new)?;
                match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() { Some("png") => self.exp.fmt = export::Fmt::Png, Some("jpg") | Some("jpeg") => self.exp.fmt = export::Fmt::Jpeg, Some("tif") | Some("tiff") => self.exp.fmt = export::Fmt::Tiff, _ => {} }
                p
            }
            _ => self.target(&name),
        };
        let (_, bytes) = export::build(&self.m, &self.exp)?;
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        if let Some(d) = path.parent() { self.save_dir = Some(d.to_path_buf()); }
        self.saved_path = Some(path.clone()); self.m.dirty = false; Ok(path)
    }
    /// Write the band table as `<name>_bands.csv` beside the picture.
    pub fn save_band_table(&mut self) -> Result<PathBuf, String> {
        if self.m.bands.is_empty() { return Err("No bands to export".into()); }
        let csv = self.m.csv(); self.write_out(&format!("{}_bands.csv", self.m.name), "CSV", &["csv"], csv.as_bytes())
    }
    /// Write `bytes` where the system's save window says (beside the picture when there is no window), returning the path.
    pub(crate) fn write_out(&mut self, name: &str, kind: &str, exts: &[&str], bytes: &[u8]) -> Result<PathBuf, String> {
        let def = self.target(name);
        let path = if crate::native::current().is_some() { quant_ui::choose_save(&def, &[(kind, exts)]).ok_or_else(String::new)? } else { def };
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        if let Some(d) = path.parent() { self.save_dir = Some(d.to_path_buf()); }
        Ok(path)
    }
    fn target(&self, name: &str) -> PathBuf { self.save_dir.clone().or_else(|| std::env::current_dir().ok()).unwrap_or_default().join(name) }
    pub(crate) fn toast(&mut self, s: impl Into<String>) { self.msgs.push(s.into()); }
}
impl Default for GelImageView { fn default() -> Self { Self::new() } }

fn looks_tiff(b: &[u8]) -> bool { b.len() > 4 && (&b[..4] == b"II*\0" || &b[..4] == b"MM\0*") }

impl View for GelImageView {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { if self.m.has_image() { self.m.name.clone() } else { "Gel Image Editor".into() } }
    fn icon(&self) -> Icon { Icon::GelImg }
    fn meta(&self) -> String { self.m.meta() }
    fn dirty(&self) -> bool { self.m.dirty }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let r = { let mut r = ui.max_rect(); r.min.y = r.min.y.max(ui.ctx().content_rect().min.y + crate::theme::px::TITLEBAR_H); r };
        ui.painter().rect_filled(r, 0.0, p.bg);
        // Paste (the Mac menu found no text on the clipboard): a picture there opens here when this tab is empty, else as a new tab
        if clip::take_paste_request() {
            match clip::read_image_png() {
                Some(b) if !self.m.has_image() => { if let Err(e) = self.load_bytes("pasted-image", &b) { self.toast(e); } }
                Some(b) => { let mut v = GelImageView::new(); match v.load_bytes("pasted-image", &b) { Ok(_) => { ctx.open_with_view(ViewKind::GelImage, Box::new(v)); } Err(e) => self.toast(e) } }
                None => {}
            }
        }
        if !self.settings_done { self.settings_done = true; let st = ctx.glue.settings.clone(); self.apply_settings(&st); }
        self.frame(ui);
        for m in self.msgs.drain(..) { ctx.toast(m); }
        if self.m.has_image() { ctx.status = String::new(); }
    }
}

/// Registered by `views::register_all`.
pub fn register(ctx: &mut AppCtx) { ctx.register_view(ViewKind::GelImage, |_| Box::new(GelImageView::new())); }

/// The screenshot scene: the synthetic gel with lanes and bands found, labels typed, a size standard set and a markup arrow.
pub fn demo() -> GelImageView { demo_with(true) }
/// The scene as the real app shows it after the same steps: nothing selected, no arrow (`--view gelimage*`).
pub fn demo_plain() -> GelImageView { demo_with(false) }
fn demo_with(extras: bool) -> GelImageView {
    let mut v = GelImageView::new();
    v.m.set_image(synth::demo_gel(), "gel-photo", Some(b"synthetic gel"));
    v.m.detect_lanes(0.0).ok(); v.m.detect_bands().ok();
    v.m.quick_labels("M, WT, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10");
    v.quick = "M, WT, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10".into();
    if extras { v.m.lane_style.color = Some([0xff, 0xd2, 0x66]); }
    v.m.cal_sync();
    v.m.set_tool(Tool::Select);
    if !extras { v.m.dirty = false; return v; }
    let lane = v.m.lane_order()[3].clone(); v.m.select_lane(Some(lane.id));
    let mut a = v.m.new_anno(model::Kind::Arrow); a.x1 = lane.x + lane.w + 40.0; a.y1 = 260.0; a.x2 = lane.x + lane.w + 4.0; a.y2 = 330.0; v.m.annos.push(a);
    v.m.dirty = false; v
}
