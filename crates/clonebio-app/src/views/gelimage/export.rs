//! Writing the picture out (Save As): PNG, JPEG or TIFF, as shown with its markup or as 16-bit grey data (`buildExport` and
//! `renderExportCanvas` in `gel-image-tab.js`). The browser canvas is replaced by a small software raster for the lane outlines, band boxes
//! and shapes; text labels are not drawn into exports yet (see the README of this view).
use super::model::{Anno, Head, Kind, Model, Rgb};
use image::{codecs::jpeg::JpegEncoder, ExtendedColorType, ImageBuffer, ImageEncoder, ImageFormat, Rgb as IRgb, Rgba};
use std::io::Cursor;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fmt { Tiff, Png, Jpeg }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TMode { Rgb8, G16View, G16Raw }
/// Margin colour: match the gel, white, black or transparent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bg { Auto, White, Black, None }

#[derive(Clone, Debug)]
pub struct Opts { pub fmt: Fmt, pub tmode: TMode, pub dpi: u32, pub scale: u32, pub quality: u8, pub ann: bool, pub lanes_ui: bool, pub margin: u32, pub bg: Bg }
impl Default for Opts { fn default() -> Self { Opts { fmt: Fmt::Tiff, tmode: TMode::Rgb8, dpi: 300, scale: 1, quality: 95, ann: true, lanes_ui: false, margin: 0, bg: Bg::Auto } } }
impl Opts {
    pub fn is16(&self) -> bool { self.fmt == Fmt::Tiff && self.tmode != TMode::Rgb8 }
}

pub(crate) struct Canvas { pub(crate) w: usize, pub(crate) h: usize, pub(crate) px: Vec<[f32; 4]> }
impl Canvas {
    pub(crate) fn blend(&mut self, x: i64, y: i64, c: [f32; 3], a: f32) {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 || a <= 0.0 { return; }
        let p = &mut self.px[y as usize * self.w + x as usize]; let oa = p[3]; let na = a + oa * (1.0 - a);
        if na <= 0.0 { return; }
        for i in 0..3 { p[i] = (c[i] * a + p[i] * oa * (1.0 - a)) / na; } p[3] = na;
    }
    fn fill_rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: [f32; 3], a: f32) {
        for y in y0.floor().max(0.0) as i64..y1.ceil().min(self.h as f64) as i64 { for x in x0.floor().max(0.0) as i64..x1.ceil().min(self.w as f64) as i64 { self.blend(x, y, c, a); } }
    }
    fn line(&mut self, a: (f64, f64), b: (f64, f64), w: f64, c: [f32; 3], al: f32) {
        let r = w / 2.0 + 1.0; let (x0, x1) = (a.0.min(b.0) - r, a.0.max(b.0) + r); let (y0, y1) = (a.1.min(b.1) - r, a.1.max(b.1) + r);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1); let l2 = dx * dx + dy * dy;
        for y in y0.floor().max(0.0) as i64..=y1.ceil().min(self.h as f64 - 1.0) as i64 { for x in x0.floor().max(0.0) as i64..=x1.ceil().min(self.w as f64 - 1.0) as i64 {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5); let t = if l2 > 0.0 { (((px - a.0) * dx + (py - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let d = (px - (a.0 + t * dx)).hypot(py - (a.1 + t * dy)); let cov = (w / 2.0 + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 { self.blend(x, y, c, al * cov as f32); }
        } }
    }
    fn tri(&mut self, p: [(f64, f64); 3], c: [f32; 3], a: f32) {
        let (x0, x1) = (p.iter().map(|q| q.0).fold(f64::MAX, f64::min), p.iter().map(|q| q.0).fold(f64::MIN, f64::max));
        let (y0, y1) = (p.iter().map(|q| q.1).fold(f64::MAX, f64::min), p.iter().map(|q| q.1).fold(f64::MIN, f64::max));
        let den = (p[1].1 - p[2].1) * (p[0].0 - p[2].0) + (p[2].0 - p[1].0) * (p[0].1 - p[2].1); if den.abs() < 1e-9 { return; }
        for y in y0.floor().max(0.0) as i64..=y1.ceil().min(self.h as f64 - 1.0) as i64 { for x in x0.floor().max(0.0) as i64..=x1.ceil().min(self.w as f64 - 1.0) as i64 {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let a1 = ((p[1].1 - p[2].1) * (px - p[2].0) + (p[2].0 - p[1].0) * (py - p[2].1)) / den; let a2 = ((p[2].1 - p[0].1) * (px - p[2].0) + (p[0].0 - p[2].0) * (py - p[2].1)) / den; let a3 = 1.0 - a1 - a2;
            if a1 >= 0.0 && a2 >= 0.0 && a3 >= 0.0 { self.blend(x, y, c, a); }
        } }
    }
}
fn cf(c: Rgb) -> [f32; 3] { [c[0] as f32, c[1] as f32, c[2] as f32] }

/// Bounds of a markup object in picture pixels, as `annBounds` (a text object is sized by an estimate).
pub fn anno_bounds(a: &Anno) -> (f64, f64, f64, f64) {
    if a.kind == Kind::Text { let (w, h, _, _) = super::model::text_geom(a); let r = w.hypot(h) / 2.0; let (cx, cy) = (a.x + w / 2.0, a.y + h / 2.0); return (cx - r, cy - r, cx + r, cy + r); }
    let hw = a.width / 2.0 + if a.kind == Kind::Arrow { f64::max(8.0, a.width * 4.5) } else { 0.0 };
    if matches!(a.kind, Kind::Line | Kind::Arrow) { (a.x1.min(a.x2) - hw, a.y1.min(a.y2) - hw, a.x1.max(a.x2) + hw, a.y1.max(a.y2) + hw) } else { (a.x - hw, a.y - hw, a.x + a.w + hw, a.y + a.h + hw) }
}

fn render(m: &Model, o: &Opts) -> (usize, usize, Vec<[f32; 4]>) {
    let im = m.img.as_ref().unwrap(); let (w, h) = (im.w as f64, im.h as f64);
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, w, h);
    if o.ann && m.show_labels { for b in lane_label_bounds(m) { x0 = x0.min(b.0 - 2.0); y0 = y0.min(b.1 - 2.0); x1 = x1.max(b.2 + 2.0); y1 = y1.max(b.3 + 2.0); } }
    if o.ann { for a in &m.annos { let b = anno_bounds(a); x0 = x0.min(b.0 - 2.0); y0 = y0.min(b.1 - 2.0); x1 = x1.max(b.2 + 2.0); y1 = y1.max(b.3 + 2.0); } }
    let mg = o.margin as f64; x0 = (x0 - mg).floor(); y0 = (y0 - mg).floor(); x1 = (x1 + mg).ceil(); y1 = (y1 + mg).ceil();
    let sc = o.scale.max(1) as f64; let (cw, ch) = (((x1 - x0) * sc).round() as usize, ((y1 - y0) * sc).round() as usize);
    let mut c = Canvas { w: cw, h: ch, px: vec![[0.0; 4]; cw * ch] };
    let bg = match o.bg { Bg::Auto => Some(m.edge_color()), Bg::White => Some([255, 255, 255]), Bg::Black => Some([0, 0, 0]), Bg::None => None };
    if let Some(b) = bg { for p in c.px.iter_mut() { *p = [b[0] as f32, b[1] as f32, b[2] as f32, 1.0]; } }
    // the picture as shown, resampled by `scale` (bilinear when it is not 1)
    let rgba = super::model::display_rgba(im, &m.lev, false, 65535);
    let src: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(im.w as u32, im.h as u32, rgba).unwrap();
    let (iw, ih) = ((w * sc).round() as u32, (h * sc).round() as u32);
    let scaled = if o.scale > 1 { image::imageops::resize(&src, iw, ih, image::imageops::FilterType::Triangle) } else { src };
    let (ox, oy) = (((0.0 - x0) * sc).round() as i64, ((0.0 - y0) * sc).round() as i64);
    if m.angle != 0.0 {
        // a pending straighten: the picture is turned about its centre and clipped to its own box, as the canvas does
        let th = m.angle.to_radians(); let (cs, sn) = (th.cos(), th.sin()); let (cxs, cys) = (iw as f64 / 2.0, ih as f64 / 2.0);
        for y in 0..ih as i64 { for x in 0..iw as i64 {
            let (dx, dy) = (x as f64 + 0.5 - cxs, y as f64 + 0.5 - cys); let (sx, sy) = (cxs + dx * cs + dy * sn - 0.5, cys - dx * sn + dy * cs - 0.5);
            if sx < 0.0 || sy < 0.0 || sx > iw as f64 - 1.0 || sy > ih as f64 - 1.0 { continue; }
            let (x0i, y0i) = (sx.floor() as u32, sy.floor() as u32); let (x1i, y1i) = ((x0i + 1).min(iw - 1), (y0i + 1).min(ih - 1)); let (fx, fy) = ((sx - x0i as f64) as f32, (sy - y0i as f64) as f32);
            let g = |a: u32, b: u32, k: usize| scaled.get_pixel(a, b)[k] as f32; let mut px = [0f32, 0.0, 0.0, 1.0];
            for k in 0..3 { px[k] = (g(x0i, y0i, k) * (1.0 - fx) + g(x1i, y0i, k) * fx) * (1.0 - fy) + (g(x0i, y1i, k) * (1.0 - fx) + g(x1i, y1i, k) * fx) * fy; }
            let (cx, cy) = (x + ox, y + oy); if cx >= 0 && cy >= 0 && (cx as usize) < cw && (cy as usize) < ch { c.px[cy as usize * cw + cx as usize] = px; }
        } }
    } else {
    for y in 0..ih as i64 { for x in 0..iw as i64 { let (cx, cy) = (x + ox, y + oy); if cx >= 0 && cy >= 0 && (cx as usize) < cw && (cy as usize) < ch { let p = scaled.get_pixel(x as u32, y as u32); c.px[cy as usize * cw + cx as usize] = [p[0] as f32, p[1] as f32, p[2] as f32, 1.0]; } } }
    }
    let t = |x: f64, y: f64| ((x - x0) * sc, (y - y0) * sc);
    if o.lanes_ui {
        for l in m.lane_order() {
            let (a, b) = (t(l.x, l.y0), t(l.x + l.w, l.y1)); c.fill_rect(a.0, a.1, b.0, b.1, cf([152, 198, 195]), 0.14);
            let lw = 1.2 * m.unit * sc; for (p, q) in [(a, (b.0, a.1)), ((b.0, a.1), b), (b, (a.0, b.1)), ((a.0, b.1), a)] { c.line(p, q, lw, cf([79, 133, 130]), 0.95); }
        }
        for b in &m.bands { if let Some(l) = m.lane(b.lane) { let (p, q) = (t(l.x, b.y0), t(l.x + l.w, b.y1)); c.fill_rect(p.0, p.1, q.0, q.1, cf([232, 89, 12]), 0.12); let lw = 1.2 * m.unit * sc; for (u, v) in [(p, (q.0, p.1)), ((q.0, p.1), q), (q, (p.0, q.1)), ((p.0, q.1), p)] { c.line(u, v, lw, cf([232, 89, 12]), 1.0); } } }
    }
    if o.ann { if m.show_labels { draw_lane_labels(&mut c, m, &t, sc); } for a in &m.annos { draw_anno(&mut c, a, &t, sc); } }
    (cw, ch, c.px)
}

fn draw_anno(c: &mut Canvas, a: &Anno, t: &dyn Fn(f64, f64) -> (f64, f64), sc: f64) {
    let col = cf(a.color); let w = a.width * sc;
    match a.kind {
        Kind::Text => draw_text_anno(c, a, t, sc),
        Kind::Line | Kind::Arrow => {
            let (mut p1, mut p2) = (t(a.x1, a.y1), t(a.x2, a.y2)); let ang = (p2.1 - p1.1).atan2(p2.0 - p1.0); let hl = f64::max(8.0 * sc, w * 4.5); let hw = hl * 0.42; let len = (p2.0 - p1.0).hypot(p2.1 - p1.1);
            let (q1, q2) = (p1, p2);
            if a.kind == Kind::Arrow && len > hl * 0.8 {
                if matches!(a.head, Head::End | Head::Both) { p2 = (p2.0 - ang.cos() * hl * 0.85, p2.1 - ang.sin() * hl * 0.85); }
                if matches!(a.head, Head::Start | Head::Both) { p1 = (p1.0 + ang.cos() * hl * 0.85, p1.1 + ang.sin() * hl * 0.85); }
            }
            c.line(p1, p2, w, col, 1.0);
            let head = |c: &mut Canvas, at: (f64, f64), ang: f64| { let b = (at.0 - hl * ang.cos(), at.1 - hl * ang.sin()); c.tri([at, (b.0 + hw * ang.sin(), b.1 - hw * ang.cos()), (b.0 - hw * ang.sin(), b.1 + hw * ang.cos())], col, 1.0); };
            if a.kind == Kind::Arrow && len > hl * 0.8 { if matches!(a.head, Head::End | Head::Both) { head(c, q2, ang); } if matches!(a.head, Head::Start | Head::Both) { head(c, q1, ang + std::f64::consts::PI); } }
        }
        Kind::Rect => {
            let (p, q) = (t(a.x, a.y), t(a.x + a.w, a.y + a.h));
            if let Some(f) = a.fill { c.fill_rect(p.0, p.1, q.0, q.1, cf(f), a.fill_alpha as f32); }
            for (u, v) in [(p, (q.0, p.1)), ((q.0, p.1), q), (q, (p.0, q.1)), ((p.0, q.1), p)] { c.line(u, v, w, col, 1.0); }
        }
        Kind::Ellipse => {
            let (cx, cy) = t(a.x + a.w / 2.0, a.y + a.h / 2.0); let (rx, ry) = (a.w / 2.0 * sc, a.h / 2.0 * sc);
            if let Some(f) = a.fill { for y in (cy - ry).floor() as i64..=(cy + ry).ceil() as i64 { for x in (cx - rx).floor() as i64..=(cx + rx).ceil() as i64 { let (dx, dy) = ((x as f64 + 0.5 - cx) / rx.max(1e-6), (y as f64 + 0.5 - cy) / ry.max(1e-6)); if dx * dx + dy * dy <= 1.0 { c.blend(x, y, cf(f), a.fill_alpha as f32); } } } }
            let n = 120; let pt = |k: usize| { let th = std::f64::consts::TAU * k as f64 / n as f64; (cx + rx * th.cos(), cy + ry * th.sin()) };
            for k in 0..n { c.line(pt(k), pt(k + 1), w, col, 1.0); }
        }
    }
}

fn base_name(m: &Model) -> String { format!("{}_edited", m.name) }

/// The file to write: its suggested name and its bytes.
pub fn build(m: &Model, o: &Opts) -> Result<(String, Vec<u8>), String> {
    let Some(im) = &m.img else { return Err("There is no picture to save.".into()) };
    let base = base_name(m); let mut out = Cursor::new(Vec::new());
    if o.is16() {
        let src = im.gray();
        let data: Vec<u16> = if o.tmode == TMode::G16View { let lut: Vec<u16> = (0..65536u32).map(|v| (m.lev.apply(v as u16) * 65535.0).round() as u16).collect(); src.iter().map(|&v| lut[v as usize]).collect() } else { src.to_vec() };
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect(); let _ = &mut out;
        return Ok((format!("{base}.tif"), encode_tiff(im.w as u32, im.h as u32, 1, 16, &bytes, o.dpi, false)));
    }
    let (w, h, px) = render(m, o); let (w32, h32) = (w as u32, h as u32);
    let alpha = o.bg == Bg::None && o.fmt != Fmt::Jpeg;
    let to8 = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    let rgb: Vec<u8> = px.iter().flat_map(|p| { let a = p[3]; [to8(p[0] * a + 255.0 * (1.0 - a)), to8(p[1] * a + 255.0 * (1.0 - a)), to8(p[2] * a + 255.0 * (1.0 - a))] }).collect();
    let rgba: Vec<u8> = px.iter().flat_map(|p| [to8(p[0]), to8(p[1]), to8(p[2]), to8(p[3] * 255.0)]).collect();
    match o.fmt {
        Fmt::Jpeg => { JpegEncoder::new_with_quality(&mut out, o.quality.clamp(50, 100)).write_image(&rgb, w32, h32, ExtendedColorType::Rgb8).map_err(|e| e.to_string())?; Ok((format!("{base}.jpg"), out.into_inner())) }
        Fmt::Png => {
            if alpha { ImageBuffer::<Rgba<u8>, _>::from_raw(w32, h32, rgba).unwrap().write_to(&mut out, ImageFormat::Png) } else { ImageBuffer::<IRgb<u8>, _>::from_raw(w32, h32, rgb).unwrap().write_to(&mut out, ImageFormat::Png) }.map_err(|e| e.to_string())?;
            Ok((format!("{base}.png"), png_set_dpi(&out.into_inner(), o.dpi)))
        }
        Fmt::Tiff => {
            let px8: Vec<u8> = if alpha { rgba } else { rgb };
            Ok((format!("{base}.tif"), encode_tiff(w32, h32, if alpha { 4 } else { 3 }, 8, &px8, o.dpi, alpha)))
        }
    }
}

/// The line under the export options (`updateExportUI`): what will be written.
pub fn info(m: &Model, o: &Opts) -> String {
    let Some(im) = &m.img else { return String::new() };
    if o.is16() { return format!("{} × {} px, 16-bit grey, {}.", im.w, im.h, if o.tmode == TMode::G16Raw { "the raw data" } else { "with the black and white points and gamma applied" }); }
    let (w, h, _) = { let mut s = o.clone(); s.bg = Bg::None; let _ = &s; let k = o.scale.max(1) as usize; (im.w * k, im.h * k, 0) };
    format!("{} × {} px at {}×.", w, h, o.scale.max(1))
}


/* ---------- text, DPI metadata ---------- */
use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont};
use std::sync::OnceLock;

pub(crate) struct Fonts { pub(crate) sans: FontRef<'static>, pub(crate) bold: FontRef<'static>, pub(crate) mono: FontRef<'static> }
pub(crate) fn fonts() -> &'static Fonts {
    static F: OnceLock<Fonts> = OnceLock::new();
    F.get_or_init(|| Fonts {
        sans: FontRef::try_from_slice(include_bytes!("../../../assets/fonts/Inter-400.ttf")).unwrap(),
        bold: FontRef::try_from_slice(include_bytes!("../../../assets/fonts/Inter-700.ttf")).unwrap(),
        mono: FontRef::try_from_slice(include_bytes!("../../../assets/fonts/Hack-Regular.ttf")).unwrap(),
    })
}
fn font_of(a_font: super::model::Font, bold: bool) -> &'static FontRef<'static> { let f = fonts(); match a_font { super::model::Font::Mono => &f.mono, _ => if bold { &f.bold } else { &f.sans } } }
/// The width of a line of text at `size` pixels.
pub fn text_width(font: &FontRef<'static>, size: f64, text: &str) -> f64 {
    let sf = font.as_scaled(PxScale::from(size as f32)); let mut w = 0.0f32; let mut prev = None;
    for ch in text.chars() { let id = sf.glyph_id(ch); if let Some(p) = prev { w += sf.kern(p, id); } w += sf.h_advance(id); prev = Some(id); }
    w as f64
}
/// One line of text as coverage (0..1) in its own box: (width, height, baseline row, coverage).
fn raster_line(font: &FontRef<'static>, size: f64, text: &str) -> (usize, usize, f32, Vec<f32>) {
    let sc = PxScale::from(size as f32); let sf = font.as_scaled(sc);
    let (asc, desc) = (sf.ascent(), sf.descent()); let w = (text_width(font, size, text).ceil() as usize) + 4; let h = ((asc - desc).ceil() as usize) + 4;
    let mut cov = vec![0f32; w * h]; let mut x = 2.0f32; let mut prev = None;
    for ch in text.chars() {
        let id = sf.glyph_id(ch); if let Some(p) = prev { x += sf.kern(p, id); }
        let g = id.with_scale_and_position(sc, ab_glyph::point(x, 2.0 + asc));
        if let Some(o) = font.outline_glyph(g) { let b = o.px_bounds(); o.draw(|gx, gy, c| { let (px, py) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64); if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h { let i = py as usize * w + px as usize; cov[i] = (cov[i] + c).min(1.0); } }); }
        x += sf.h_advance(id); prev = Some(id);
    }
    (w, h, 2.0 + asc, cov)
}
impl Canvas {
    /// Draw a line of text. `pivot` is the point it turns about, `off` the position of the line's left end at the vertical middle of its
    /// text relative to the pivot (in output pixels before rotation), `ang` the clockwise turn in radians.
    pub(crate) fn text(&mut self, font: &FontRef<'static>, size_px: f64, text: &str, pivot: (f64, f64), off: (f64, f64), ang: f64, col: [f32; 3], alpha: f32) {
        if text.is_empty() || size_px < 1.0 { return; }
        let (w, h, base, cov) = raster_line(font, size_px, text);
        let sf = font.as_scaled(PxScale::from(size_px as f32)); let mid = (sf.ascent() + sf.descent()) / 2.0;
        // the box's top-left in text space: left end at off.0 - 2, the baseline mid below the vertical middle
        let (tx, ty) = (off.0 - 2.0, off.1 - (base as f64 - mid as f64));
        let (cs, sn) = (ang.cos(), ang.sin());
        let corners = [(tx, ty), (tx + w as f64, ty), (tx, ty + h as f64), (tx + w as f64, ty + h as f64)].map(|(x, y)| (pivot.0 + x * cs - y * sn, pivot.1 + x * sn + y * cs));
        let x0 = corners.iter().map(|c| c.0).fold(f64::MAX, f64::min).floor() as i64; let x1 = corners.iter().map(|c| c.0).fold(f64::MIN, f64::max).ceil() as i64;
        let y0 = corners.iter().map(|c| c.1).fold(f64::MAX, f64::min).floor() as i64; let y1 = corners.iter().map(|c| c.1).fold(f64::MIN, f64::max).ceil() as i64;
        for y in y0.max(0)..=y1.min(self.h as i64 - 1) { for x in x0.max(0)..=x1.min(self.w as i64 - 1) {
            let (dx, dy) = (x as f64 + 0.5 - pivot.0, y as f64 + 0.5 - pivot.1);
            let (lx, ly) = (dx * cs + dy * sn - tx, -dx * sn + dy * cs - ty);
            if lx < 0.0 || ly < 0.0 || lx >= w as f64 - 1.0 || ly >= h as f64 - 1.0 { continue; }
            let (ix, iy) = (lx.floor() as usize, ly.floor() as usize); let (fx, fy) = ((lx - ix as f64) as f32, (ly - iy as f64) as f32);
            let g = |a: usize, b: usize| cov[b * w + a];
            let c = (g(ix, iy) * (1.0 - fx) + g(ix + 1, iy) * fx) * (1.0 - fy) + (g(ix, iy + 1) * (1.0 - fx) + g(ix + 1, iy + 1) * fx) * fy;
            if c > 0.0 { self.blend(x, y, col, alpha * c); }
        } }
    }
}
fn contrast_c(c: Rgb) -> [f32; 3] { if (0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64) / 255.0 > 0.55 { [0.0; 3] } else { [255.0; 3] } }

/// The text object, drawn as the view draws it (halo or box behind, rotated about its centre).
fn draw_text_anno(c: &mut Canvas, a: &Anno, t: &dyn Fn(f64, f64) -> (f64, f64), sc: f64) {
    if a.text.is_empty() { return; }
    let font = font_of(a.font, a.bold); let size = a.size * sc; let lines: Vec<&str> = a.text.split('\n').collect();
    let tw = lines.iter().map(|l| text_width(font, size, l)).fold(0.0, f64::max).max(size * 0.6);
    let lh = size * 1.2; let th = lh * lines.len() as f64; let (hw, hh) = (tw / 2.0, th / 2.0);
    let (cx, cy) = t(a.x + tw / sc / 2.0, a.y + th / sc / 2.0); let ang = a.rot.to_radians(); let col = cf(a.color); let opp = contrast_c(a.color);
    if a.tbg == super::model::Tbg::Box {
        let pd = size * 0.18; let (cs, sn) = (ang.cos(), ang.sin());
        let q = [(-hw - pd, -hh - pd * 0.4), (hw + pd, -hh - pd * 0.4), (hw + pd, hh + pd * 0.4), (-hw - pd, hh + pd * 0.4)].map(|(x, y)| (cx + x * cs - y * sn, cy + x * sn + y * cs));
        c.tri([q[0], q[1], q[2]], opp, 0.72); c.tri([q[0], q[2], q[3]], opp, 0.72);
    }
    for (i, l) in lines.iter().enumerate() {
        let w = text_width(font, size, l); let x = match a.align { super::model::Align::Left => -hw, super::model::Align::Center => -w / 2.0, super::model::Align::Right => hw - w };
        let y = -hh + lh * i as f64 + lh / 2.0;
        if a.tbg == super::model::Tbg::Halo { let r = (size * 0.11).max(1.0); for k in 0..8 { let th = k as f64 * std::f64::consts::FRAC_PI_4; c.text(font, size, l, (cx, cy), (x + r * th.cos(), y + r * th.sin()), ang, opp, 1.0); } }
        c.text(font, size, l, (cx, cy), (x, y), ang, col, 1.0);
    }
}

/// What a lane label needs: where its pivot is (picture pixels), its angle, its width (picture pixels).
fn lane_label_items(m: &Model) -> Vec<(String, f64, f64, f64, f64)> {
    if m.lanes.is_empty() || !m.show_labels { return vec![]; }
    let (ds, _) = m.defaults(); let ls = &m.lane_style; let size = if ls.size > 0.0 { ls.size } else { ds };
    let top = m.lanes.iter().map(|l| l.y0).fold(f64::MAX, f64::min); let gap = size * 0.45; let f = &fonts().bold;
    m.lanes.iter().filter(|l| !l.label.is_empty()).map(|l| (l.label.clone(), l.x + l.w / 2.0, top - gap, ls.rot, text_width(f, size, &l.label))).collect()
}
fn lane_label_bounds(m: &Model) -> Vec<(f64, f64, f64, f64)> {
    let (ds, _) = m.defaults(); let ls = &m.lane_style; let size = if ls.size > 0.0 { ls.size } else { ds };
    lane_label_items(m).into_iter().map(|(_, cx, y, rot, w)| {
        let r = rot.to_radians(); let h = size * 1.2;
        let pts: [(f64, f64); 2] = if rot == 0.0 { [(-w / 2.0, -h - size * 0.1), (w / 2.0, -size * 0.1)] } else { [(0.0, -h / 2.0), (w, h / 2.0)] };
        let cs: Vec<(f64, f64)> = [(pts[0].0, pts[0].1), (pts[1].0, pts[0].1), (pts[1].0, pts[1].1), (pts[0].0, pts[1].1)].iter().map(|p| (cx + p.0 * r.cos() + p.1 * r.sin(), y - p.0 * r.sin() + p.1 * r.cos())).collect();
        (cs.iter().map(|p| p.0).fold(f64::MAX, f64::min), cs.iter().map(|p| p.1).fold(f64::MAX, f64::min), cs.iter().map(|p| p.0).fold(f64::MIN, f64::max), cs.iter().map(|p| p.1).fold(f64::MIN, f64::max))
    }).collect()
}
fn draw_lane_labels(c: &mut Canvas, m: &Model, t: &dyn Fn(f64, f64) -> (f64, f64), sc: f64) {
    let (ds, _) = m.defaults(); let ls = &m.lane_style; let size = (if ls.size > 0.0 { ls.size } else { ds }) * sc; let col = cf(ls.color.unwrap_or_else(|| m.ink_auto()));
    for (text, cx, y, rot, _) in lane_label_items(m) {
        let p = t(cx, y); let f = &fonts().bold;
        if rot == 0.0 { let w = text_width(f, size, &text); c.text(f, size, &text, p, (-w / 2.0, -size * 0.6), 0.0, col, 1.0); } else { c.text(f, size, &text, p, (0.0, 0.0), -rot.to_radians(), col, 1.0); }
    }
}

fn crc32(b: &[u8]) -> u32 { let mut c = 0xFFFF_FFFFu32; for &x in b { c ^= x as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } } !c }
/// A PNG with its resolution written in (a `pHYs` chunk after the header), as `pngSetDpi`.
pub fn png_set_dpi(png: &[u8], dpi: u32) -> Vec<u8> {
    if png.len() < 33 { return png.to_vec(); }
    let ppm = (dpi as f64 / 0.0254).round() as u32; let mut chunk = vec![0, 0, 0, 9]; let mut body = b"pHYs".to_vec();
    body.extend(ppm.to_be_bytes()); body.extend(ppm.to_be_bytes()); body.push(1);
    chunk.extend(&body); chunk.extend(crc32(&body).to_be_bytes());
    let mut out = png[..33].to_vec(); out.extend(chunk); out.extend(&png[33..]); out
}
/// An uncompressed little-endian TIFF with its resolution written in (`encodeTiff`): `px` is bytes, `bits` 8 or 16, `spp` samples per pixel.
pub fn encode_tiff(w: u32, h: u32, spp: u32, bits: u32, px: &[u8], dpi: u32, alpha: bool) -> Vec<u8> {
    let data_len = px.len() as u32; let mut off = 8 + data_len; if off & 1 == 1 { off += 1; }
    let bps_off = off; if spp > 1 { off += spp * 2; } let xr = off; off += 8; let yr = off; off += 8;
    let n_ent = 12 + alpha as u32; let ifd = off; let total = (ifd + 2 + n_ent * 12 + 4) as usize;
    let mut b = vec![0u8; total]; b[0] = 0x49; b[1] = 0x49; b[2..4].copy_from_slice(&42u16.to_le_bytes()); b[4..8].copy_from_slice(&ifd.to_le_bytes());
    b[8..8 + px.len()].copy_from_slice(px);
    if spp > 1 { for i in 0..spp { let o = (bps_off + 2 * i) as usize; b[o..o + 2].copy_from_slice(&(bits as u16).to_le_bytes()); } }
    for (o, v) in [(xr, dpi), (xr + 4, 1), (yr, dpi), (yr + 4, 1)] { b[o as usize..o as usize + 4].copy_from_slice(&v.to_le_bytes()); }
    let mut p = ifd as usize; b[p..p + 2].copy_from_slice(&(n_ent as u16).to_le_bytes()); p += 2;
    let mut ent = |tag: u16, ty: u16, count: u32, val: u32| { b[p..p + 2].copy_from_slice(&tag.to_le_bytes()); b[p + 2..p + 4].copy_from_slice(&ty.to_le_bytes()); b[p + 4..p + 8].copy_from_slice(&count.to_le_bytes()); if ty == 3 && count == 1 { b[p + 8..p + 10].copy_from_slice(&(val as u16).to_le_bytes()); } else { b[p + 8..p + 12].copy_from_slice(&val.to_le_bytes()); } p += 12; };
    ent(256, 4, 1, w); ent(257, 4, 1, h); ent(258, 3, spp, if spp > 1 { bps_off } else { bits }); ent(259, 3, 1, 1); ent(262, 3, 1, if spp >= 3 { 2 } else { 1 }); ent(273, 4, 1, 8); ent(277, 3, 1, spp); ent(278, 4, 1, h); ent(279, 4, 1, data_len); ent(282, 5, 1, xr); ent(283, 5, 1, yr); ent(296, 3, 1, 2);
    if alpha { ent(338, 3, 1, 2); }
    b
}

/// Horizontal alignment of a line drawn on its baseline.
#[derive(Clone, Copy)]
pub(crate) enum HA { Left, Center, Right }
impl Canvas {
    /// A line of text with its baseline at `y` (the canvas's `fillText`), left, centred or right of `x`.
    pub(crate) fn text_on_baseline(&mut self, font: &FontRef<'static>, size: f64, text: &str, x: f64, y: f64, ha: HA, col: [f32; 3]) {
        let sf = font.as_scaled(PxScale::from(size as f32)); let mid = ((sf.ascent() + sf.descent()) / 2.0) as f64;
        let w = text_width(font, size, text); let left = match ha { HA::Left => x, HA::Center => x - w / 2.0, HA::Right => x - w };
        self.text(font, size, text, (left, y - mid), (0.0, 0.0), 0.0, col, 1.0);
    }
}
