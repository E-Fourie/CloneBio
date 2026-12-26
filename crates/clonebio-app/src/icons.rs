//! The icons of `main:app/js/icons.js`, drawn as vectors with egui's painter (no SVG library, no image files).
//!
//! Every icon is a 24x24 line drawing with stroke width 1.8, round caps and round joins, taking the colour of the text around it,
//! exactly as in the JavaScript. The path strings below are copied from `icons.js`; [`paint`] parses them (M m L l H h V v C c S s A a Z z)
//! and strokes them scaled to the rectangle you give.
//!
//! ```ignore
//! icons::paint(ui.painter(), rect, Icon::Search, color);          // draw into a rect
//! icons::icon(ui, Icon::Gear, 17.0, ui.visuals().text_color());     // allocate and draw
//! ```
use eframe::egui::{self, epaint::PathStroke, pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Logo, Plus, Open, Save, Gel, GelImg, Plate, Cells, Primers, Keys, Sun, Moon, System, Folders, Align, Cloning, Sidebar, Search,
    Ring, Bar, Protein, Trace, Pin, Check, Help, Gear, Info,
    /// The 12x12 cross of `.tab-close` (stroke 1.6).
    Close,
    /// The 12x12 chevron of the Display button and dropdowns (stroke 1.6).
    ChevronDown,
}

/// A piece of an icon: SVG path data, a rect, or a circle, with its stroke width.
enum El { Path(&'static str, f32), Rect(f32, f32, f32, f32, f32), Circle(f32, f32, f32) }
use El::*;
const W: f32 = 1.8;

fn elements(i: Icon) -> Vec<El> {
    match i {
        Icon::Logo => vec![],
        Icon::Plus => vec![Path("M12 5v14M5 12h14", W)],
        Icon::Open => vec![Path("M3 7.5A1.5 1.5 0 0 1 4.5 6h4.3l2 2.2h8.7A1.5 1.5 0 0 1 21 9.7v8.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z", W)],
        Icon::Save => vec![Path("M5 4h11l3 3v13H5z", W), Path("M8 4v5h7V4M8 20v-6h8v6", W)],
        Icon::Gel => vec![Rect(4.0, 4.0, 16.0, 16.0, 2.0), Path("M8 8h2M8 12h2M8 16h2M14 10h2M14 14h2", W)],
        Icon::GelImg => vec![Rect(3.0, 4.0, 18.0, 16.0, 2.0), Path("M6 7.5h2.5M10.7 7.5h2.5M15.5 7.5h2.5M6 12.5h2.5M10.7 15.5h2.5M15.5 11h2.5M6 16.5h2.5", W)],
        Icon::Plate => vec![Rect(3.0, 5.0, 18.0, 14.0, 2.5), Circle(7.5, 9.5, 1.1), Circle(12.0, 9.5, 1.1), Circle(16.5, 9.5, 1.1), Circle(7.5, 14.5, 1.1), Circle(12.0, 14.5, 1.1), Circle(16.5, 14.5, 1.1)],
        Icon::Cells => vec![Circle(8.0, 8.5, 3.6), Circle(16.5, 9.0, 3.0), Circle(11.0, 16.5, 3.8), Circle(18.0, 17.0, 2.2)],
        Icon::Primers => vec![Path("M4 9h13m-3-3 3 3-3 3M20 15H7m3-3-3 3 3 3", W)],
        Icon::Keys => vec![Rect(3.0, 6.0, 18.0, 12.0, 2.0), Path("M7 10h.01M10 10h.01M13 10h.01M16 10h.01M7 14h10", W)],
        Icon::Sun => vec![Circle(12.0, 12.0, 4.0), Path("M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4", W)],
        Icon::Moon => vec![Path("M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z", W)],
        Icon::System => vec![Rect(3.0, 4.0, 18.0, 12.0, 2.0), Path("M8 20h8M12 16v4", W)],
        Icon::Folders => vec![Path("M3 9a1.5 1.5 0 0 1 1.5-1.5h4l2 2h8A1.5 1.5 0 0 1 20 11v6.5A1.5 1.5 0 0 1 18.5 19h-14A1.5 1.5 0 0 1 3 17.5z", W), Path("M7 6h4l2 2", W)],
        Icon::Align => vec![Path("M4 7h9M4 12h13M4 17h7M16 7h4M20 17h-5", W)],
        Icon::Cloning => vec![Circle(12.0, 12.0, 7.0), Path("M12 5v4M12 15v4M5 12h4M15 12h4", W)],
        Icon::Sidebar => vec![Rect(3.0, 5.0, 18.0, 14.0, 2.5), Path("M9.5 5v14", W)],
        Icon::Search => vec![Circle(11.0, 11.0, 6.5), Path("M20 20l-4.2-4.2", W)],
        Icon::Ring => vec![Circle(12.0, 12.0, 7.5), Path("M12 4.5a7.5 7.5 0 0 1 6.5 3.8", 3.2)],
        Icon::Bar => vec![Rect(3.0, 9.5, 18.0, 5.0, 2.5), Path("M8 9.5v5M13 9.5v5", 1.2)],
        Icon::Protein => vec![Path("M4 15c2.4 0 2.4-6 4.8-6s2.4 6 4.8 6 2.4-6 4.8-6", W), Circle(19.5, 9.0, 1.2)],
        Icon::Trace => vec![Path("M3 17c2.5 0 2.5-10 5-10s2.5 10 5 10 2.5-6 4-6 2 6 4 6", W)],
        Icon::Pin => vec![Path("M9 4h6l-1 5.5 3 3.5H7l3-3.5zM12 13v7", W)],
        Icon::Check => vec![Path("M5 12.5l4.5 4.5L19 7.5", W)],
        Icon::Help => vec![Circle(12.0, 12.0, 9.0), Path("M9.6 9.4a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1.1.9-1.1 1.7M12 17h.01", W)],
        Icon::Gear => vec![Path(COG_PLACEHOLDER, W), Circle(12.0, 12.0, 2.8)],
        Icon::Info => vec![Circle(12.0, 12.0, 9.0), Path("M12 11v5M12 8h.01", W)],
        Icon::Close => vec![Path("M2 2l8 8M10 2l-8 8", 1.6)],
        Icon::ChevronDown => vec![Path("M2.5 4.5 6 8l3.5-3.5", 1.6)],
    }
}
const COG_PLACEHOLDER: &str = "@cog";

/// The cog of icons.js: eight teeth round a hub.
fn cog_path() -> String {
    let pt = |r: f32, deg: f32| { let a = deg.to_radians(); format!("{:.2} {:.2}", 12.0 + r * a.sin(), 12.0 - r * a.cos()) };
    let mut d = String::new();
    for i in 0..8 {
        let a = i as f32 * 45.0;
        d += &format!("{}{}L{}L{}L{}", if i == 0 { "M" } else { "L" }, pt(7.0, a - 15.0), pt(9.6, a - 9.0), pt(9.6, a + 9.0), pt(7.0, a + 15.0));
    }
    d + "Z"
}

/// Size of the drawing's own coordinate system.
fn view_box(i: Icon) -> f32 { match i { Icon::Close | Icon::ChevronDown => 12.0, Icon::Logo => 512.0, _ => 24.0 } }

// ---------------------------------------------------------------- path parsing

struct Sub { pts: Vec<Pos2>, closed: bool }

fn parse(d: &str) -> Vec<Sub> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut subs: Vec<Sub> = vec![];
    let (mut cur, mut start) = (Pos2::ZERO, Pos2::ZERO);
    let mut last_ctrl: Option<Pos2> = None;
    let mut cmd = b'M';
    let num = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1; }
        let s = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') { *i += 1; }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) { if b[*i] == b'.' { dot = true; } *i += 1; }
        if *i == s { None } else { d[s..*i].parse().ok() }
    };
    let more = |i: &mut usize| { while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1; } *i < b.len() && !b[*i].is_ascii_alphabetic() };
    while i < b.len() {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') { i += 1; }
        if i >= b.len() { break; }
        if b[i].is_ascii_alphabetic() { cmd = b[i]; i += 1; }
        let rel = cmd.is_ascii_lowercase();
        let base = |c: Pos2| if rel { c } else { Pos2::ZERO };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (Some(x), Some(y)) = (num(&mut i), num(&mut i)) else { break };
                cur = base(cur) + vec2(x, y); start = cur;
                subs.push(Sub { pts: vec![cur], closed: false });
                cmd = if rel { b'l' } else { b'L' }; last_ctrl = None;
            }
            b'L' | b'H' | b'V' => {
                loop {
                    let c = cmd.to_ascii_uppercase();
                    let n = match c {
                        b'L' => { let (Some(x), Some(y)) = (num(&mut i), num(&mut i)) else { break }; base(cur) + vec2(x, y) }
                        b'H' => { let Some(x) = num(&mut i) else { break }; pos2(if rel { cur.x + x } else { x }, cur.y) }
                        _ => { let Some(y) = num(&mut i) else { break }; pos2(cur.x, if rel { cur.y + y } else { y }) }
                    };
                    cur = n; if let Some(s) = subs.last_mut() { s.pts.push(cur); }
                    if !more(&mut i) { break; }
                }
                last_ctrl = None;
            }
            b'C' | b'S' => {
                loop {
                    let is_s = cmd.eq_ignore_ascii_case(&b'S');
                    let c1 = if is_s { match last_ctrl { Some(c) => cur + (cur - c), None => cur } } else {
                        let (Some(x), Some(y)) = (num(&mut i), num(&mut i)) else { break }; base(cur) + vec2(x, y) };
                    let (Some(x2), Some(y2), Some(x), Some(y)) = (num(&mut i), num(&mut i), num(&mut i), num(&mut i)) else { break };
                    let c2 = base(cur) + vec2(x2, y2); let end = base(cur) + vec2(x, y);
                    let p0 = cur;
                    for k in 1..=14 {
                        let t = k as f32 / 14.0; let u = 1.0 - t;
                        let p = p0.to_vec2() * (u * u * u) + c1.to_vec2() * (3.0 * u * u * t) + c2.to_vec2() * (3.0 * u * t * t) + end.to_vec2() * (t * t * t);
                        if let Some(s) = subs.last_mut() { s.pts.push(p.to_pos2()); }
                    }
                    cur = end; last_ctrl = Some(c2);
                    if !more(&mut i) { break; }
                }
            }
            b'A' => {
                #[allow(clippy::while_let_loop)] // repeats while implicit arc arguments follow
                loop {
                    let (Some(rx), Some(ry), Some(rot), Some(fa), Some(fs), Some(x), Some(y)) =
                        (num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i), num(&mut i)) else { break };
                    let end = base(cur) + vec2(x, y);
                    if let Some(s) = subs.last_mut() { arc(&mut s.pts, cur, rx, ry, rot, fa != 0.0, fs != 0.0, end); }
                    cur = end; last_ctrl = None;
                    if !more(&mut i) { break; }
                }
            }
            b'Z' => { if let Some(s) = subs.last_mut() { s.closed = true; } cur = start; last_ctrl = None; }
            _ => break,
        }
    }
    subs
}

/// SVG elliptical arc (endpoint form, appendix F.6 of the SVG spec) flattened into points.
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<Pos2>, p0: Pos2, mut rx: f32, mut ry: f32, rot_deg: f32, large: bool, sweep: bool, p1: Pos2) {
    if p0 == p1 { return; }
    if rx == 0.0 || ry == 0.0 { out.push(p1); return; }
    rx = rx.abs(); ry = ry.abs();
    let phi = rot_deg.to_radians(); let (sp, cp) = phi.sin_cos();
    let dx = (p0.x - p1.x) / 2.0; let dy = (p0.y - p1.y) / 2.0;
    let x1 = cp * dx + sp * dy; let y1 = -sp * dx + cp * dy;
    let lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lam > 1.0 { let s = lam.sqrt(); rx *= s; ry *= s; }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = if den == 0.0 { 0.0 } else { (num / den).max(0.0).sqrt() };
    if large == sweep { co = -co; }
    let cxp = co * rx * y1 / ry; let cyp = -co * ry * x1 / rx;
    let cx = cp * cxp - sp * cyp + (p0.x + p1.x) / 2.0; let cy = sp * cxp + cp * cyp + (p0.y + p1.y) / 2.0;
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| {  (ux * vy - uy * vx).atan2(ux * vx + uy * vy) };
    let th1 = ang(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dth = ang((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
    if !sweep && dth > 0.0 { dth -= std::f32::consts::TAU; }
    if sweep && dth < 0.0 { dth += std::f32::consts::TAU; }
    let n = ((dth.abs() / std::f32::consts::FRAC_PI_2) * 8.0).ceil().max(4.0) as usize;
    for k in 1..=n {
        let t = th1 + dth * k as f32 / n as f32; let (st, ct) = t.sin_cos();
        out.push(pos2(cx + rx * ct * cp - ry * st * sp, cy + rx * ct * sp + ry * st * cp));
    }
}


// ---------------------------------------------------------------- round caps and joins

/// egui strokes have butt caps and mitred joins; the Electron icons (`stroke-linecap/-linejoin: round`) have round ones. This is the ONE place
/// strokes of icons, arrows, chevrons, crosses and ticks are drawn: the polyline, plus a filled disc of radius `width/2` at both ends and at every
/// vertex that turns by more than a few degrees (smooth curve vertices need none). Every stroked glyph in the app goes through here.
pub fn round_polyline(painter: &Painter, pts: &[Pos2], stroke: Stroke) { round_path(painter, pts, false, stroke) }

/// As [`round_polyline`] but the last point joins back to the first.
pub fn round_closed(painter: &Painter, pts: &[Pos2], stroke: Stroke) { round_path(painter, pts, true, stroke) }

/// One round-capped segment.
pub fn round_segment(painter: &Painter, a: Pos2, b: Pos2, stroke: Stroke) { round_path(painter, &[a, b], false, stroke) }

/// A filled triangle/arrowhead with rounded corners: the fill plus a round-joined outline `round * 2` wide in the same colour.
pub fn round_fill(painter: &Painter, pts: &[Pos2], color: Color32, round: f32) {
    painter.add(Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
    round_path(painter, pts, true, Stroke::new(round * 2.0, color));
}

fn round_path(painter: &Painter, pts: &[Pos2], closed: bool, stroke: Stroke) {
    if pts.is_empty() || stroke.width <= 0.0 { return; }
    let r = stroke.width / 2.0;
    let col = stroke.color;
    if pts.len() == 1 { painter.circle_filled(pts[0], r, col); return; }
    if closed && pts.len() > 2 { painter.add(Shape::closed_line(pts.to_vec(), stroke)); }
    else { painter.add(Shape::Path(egui::epaint::PathShape { points: pts.to_vec(), closed: false, fill: Color32::TRANSPARENT, stroke: PathStroke::new(stroke.width, col) })); }
    if stroke.width <= 0.6 { return; } // hairlines: a disc would only blur them
    let n = pts.len();
    for i in 0..n {
        let end = !closed && (i == 0 || i == n - 1);
        if end { painter.circle_filled(pts[i], r, col); continue; }
        let prev = pts[(i + n - 1) % n]; let next = pts[(i + 1) % n];
        let (a, b) = (pts[i] - prev, next - pts[i]);
        if a.length() < 1e-4 || b.length() < 1e-4 { continue; }
        let cos = a.normalized().dot(b.normalized());
        if cos < 0.97 { painter.circle_filled(pts[i], r, col); } // turns by more than ~14 degrees
    }
}

// ---------------------------------------------------------------- painting

/// Draw `icon` filling `rect` (square rects only look right), stroked in `color`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    if icon == Icon::Logo { return paint_logo(painter, rect); }
    let scale = rect.width().min(rect.height()) / view_box(icon);
    let o = rect.center() - vec2(view_box(icon), view_box(icon)) * 0.5 * scale;
    let tf = |p: Pos2| o + p.to_vec2() * scale;
    for el in elements(icon) {
        match el {
            Rect(x, y, w, h, rx) => {
                let r = Rect::from_min_size(tf(pos2(x, y)), vec2(w, h) * scale);
                painter.add(Shape::rect_stroke(r, CornerRadius::same((rx * scale).round() as u8), Stroke::new(W * scale, color), StrokeKind::Middle));
            }
            Circle(cx, cy, r) => { painter.circle_stroke(tf(pos2(cx, cy)), r * scale, Stroke::new(W * scale, color)); }
            Path(d, sw) => {
                let owned; let d = if d == COG_PLACEHOLDER { owned = cog_path(); owned.as_str() } else { d };
                let w = sw * scale;
                for sub in parse(d) {
                    let pts: Vec<Pos2> = sub.pts.iter().map(|p| tf(*p)).collect();
                    let len: f32 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
                    if len < 0.05 * scale { // `h.01` dots: a round cap alone
                        painter.circle_filled(pts[0], w / 2.0, color);
                        continue;
                    }
                    round_path(painter, &pts, sub.closed, Stroke::new(w, color));
                }
            }
        }
    }
}

/// The app logo (`build/icon.svg`): teal rounded square, a dark open ring, a white dot. Colours are fixed, as in the SVG.
pub fn paint_logo(painter: &Painter, rect: Rect) {
    let s = rect.width().min(rect.height()) / 512.0;
    let c = rect.center();
    painter.rect_filled(rect, CornerRadius::same((112.0 * s) as u8), Color32::from_rgb(0x98, 0xc6, 0xc3));
    // ring r=136, stroke 40, dash 760 of 854.5 (gap 94), starting at -70deg, round caps
    let r = 136.0 * s; let w = 40.0 * s;
    let circ = std::f32::consts::TAU * 136.0;
    let sweep = std::f32::consts::TAU * 760.0 / circ; // radians covered by the dash
    let start = (-70.0f32).to_radians();
    let n = 64;
    let col = Color32::from_rgb(0x12, 0x30, 0x3a);
    let pts: Vec<Pos2> = (0..=n).map(|k| { let t = start + sweep * k as f32 / n as f32; c + vec2(t.cos(), t.sin()) * r }).collect();
    painter.add(Shape::line(pts.clone(), Stroke::new(w, col)));
    painter.circle_filled(pts[0], w / 2.0, col);
    painter.circle_filled(*pts.last().unwrap(), w / 2.0, col);
    painter.circle_filled(c, 60.0 * s, Color32::WHITE);
}

/// Allocate a `size`x`size` square and draw the icon in it.
pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) { paint(ui.painter(), rect, icon, color); }
    resp
}

/// Stroke one SVG path (in a `view` x `view` box) into `rect` with round caps and joins. For the icon sets that are not `icons.js`, such as the
/// small one the Gel Image Editor draws for itself (`views/gelimage/gi_icons.rs`).
pub fn paint_path(painter: &Painter, rect: Rect, view: f32, d: &str, stroke_w: f32, color: Color32) {
    let scale = rect.width().min(rect.height()) / view;
    let o = rect.center() - vec2(view, view) * 0.5 * scale;
    let w = stroke_w * scale;
    for sub in parse(d) {
        let pts: Vec<Pos2> = sub.pts.iter().map(|p| o + p.to_vec2() * scale).collect();
        if pts.is_empty() { continue; }
        let len: f32 = pts.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        if len < 0.05 * scale { painter.circle_filled(pts[0], w / 2.0, color); continue; }
        round_path(painter, &pts, sub.closed, Stroke::new(w, color));
    }
}
