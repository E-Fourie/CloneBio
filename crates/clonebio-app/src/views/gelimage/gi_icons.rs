//! The small icon set the Gel Image Editor draws for itself (`ICONS` in `gel-image-tab.js`): 24x24, stroke 2, round caps and joins.
use crate::icons::paint_path;
use eframe::egui::{pos2, vec2, Color32, CornerRadius, Painter, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum G { Undo, Redo, Upload, Select, Pan, Text, Arrow, Line, Rect, Ellipse, Band, Crop, Level, Sliders, Lanes, Zin, Zout, Fit, X, Chart, Chevl, Chevr, Wand, Invert, Rotl, Rotr, Plus, Even, Eqw, Trash, Copy, Ladder }

enum P { D(&'static str), R(f32, f32, f32, f32, f32), E(f32, f32, f32, f32), C(f32, f32, f32), Half }
use P::*;

fn parts(g: G) -> Vec<P> {
    match g {
        G::Undo => vec![D("M9 14L4 9l5-5"), D("M4 9h10a6 6 0 0 1 0 12h-3")],
        G::Redo => vec![D("M15 14l5-5-5-5"), D("M20 9H10a6 6 0 0 0 0 12h3")],
        G::Upload => vec![D("M12 15V3m0 0L8 7m4-4l4 4M4 21h16")],
        G::Select => vec![D("M5 3l14 8-6.5 1.5L10 19z")],
        G::Pan => vec![D("M12 2v20M2 12h20M12 2l-3 3M12 2l3 3M12 22l-3-3M12 22l3-3M2 12l3-3M2 12l3 3M22 12l-3-3M22 12l-3 3")],
        G::Text => vec![D("M5 7V5h14v2M12 5v14M9 19h6")],
        G::Arrow => vec![D("M5 19L19 5M9 5h10v10")],
        G::Line => vec![D("M5 19L19 5")],
        G::Rect => vec![R(4.0, 5.0, 16.0, 14.0, 1.0)],
        G::Ellipse => vec![E(12.0, 12.0, 9.0, 7.0)],
        G::Band => vec![R(3.0, 9.0, 18.0, 6.0, 1.0), D("M12 3v3M12 18v3")],
        G::Crop => vec![D("M6 2v14a2 2 0 0 0 2 2h14M18 22V8a2 2 0 0 0-2-2H2")],
        G::Level => vec![R(2.0, 9.0, 20.0, 6.0, 1.0), D("M7 9v3M12 9v4M17 9v3")],
        G::Sliders => vec![D("M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"), C(16.0, 6.0, 2.0), C(10.0, 12.0, 2.0), C(18.0, 18.0, 2.0)],
        G::Lanes => vec![R(3.0, 3.0, 18.0, 18.0, 2.0), D("M9 3v18M15 3v18")],
        G::Zin => vec![C(11.0, 11.0, 7.0), D("M21 21l-5-5M11 8v6M8 11h6")],
        G::Zout => vec![C(11.0, 11.0, 7.0), D("M21 21l-5-5M8 11h6")],
        G::Fit => vec![D("M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5")],
        G::X => vec![D("M6 6l12 12M18 6L6 18")],
        G::Chart => vec![D("M3 20h18M5 16l4-6 4 3 5-8")],
        G::Chevl => vec![D("M15 5l-7 7 7 7")],
        G::Chevr => vec![D("M9 5l7 7-7 7")],
        G::Wand => vec![D("M12 3l1.8 4.7L18.5 9.5 13.8 11.3 12 16l-1.8-4.7L5.5 9.5l4.7-1.8zM19 16l.7 1.8 1.8.7-1.8.7L19 21l-.7-1.8-1.8-.7 1.8-.7z")],
        G::Invert => vec![C(12.0, 12.0, 9.0), Half],
        G::Rotl => vec![D("M3 12a9 9 0 1 0 3-6.7L3 8"), D("M3 3v5h5")],
        G::Rotr => vec![D("M21 12a9 9 0 1 1-3-6.7L21 8"), D("M21 3v5h-5")],
        G::Plus => vec![D("M12 5v14M5 12h14")],
        G::Even => vec![D("M4 4v16M12 4v16M20 4v16")],
        G::Eqw => vec![D("M5 8h14M5 16h14M8 5l-3 3 3 3M16 13l3 3-3 3")],
        G::Trash => vec![D("M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3")],
        G::Copy => vec![R(9.0, 9.0, 11.0, 11.0, 2.0), D("M5 15V6a2 2 0 0 1 2-2h9")],
        G::Ladder => vec![D("M4 6h8M4 11h6M4 16h8M4 21h5M16 4v17")],
    }
}

/// Draw `g` into the square `rect` (the CSS `svg.ic` is 16 px, or 14 px in the tabs).
pub fn paint(painter: &Painter, rect: Rect, g: G, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let o = rect.center() - vec2(12.0, 12.0) * s;
    let tf = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
    let st = Stroke::new(2.0 * s, color);
    for p in parts(g) {
        match p {
            D(d) => paint_path(painter, rect, 24.0, d, 2.0, color),
            // the inverted half of the invert icon: a filled half disc (`M12 3v18a9 9 0 0 0 0-18z`)
            Half => {
                let pts: Vec<_> = (0..=24).map(|k| { let a = -std::f32::consts::FRAC_PI_2 - std::f32::consts::PI * k as f32 / 24.0; tf(12.0 + 9.0 * a.cos(), 12.0 + 9.0 * a.sin()) }).collect();
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            }
            R(x, y, w, h, rx) => { painter.add(Shape::rect_stroke(Rect::from_min_size(tf(x, y), vec2(w, h) * s), CornerRadius::same((rx * s).round() as u8), st, StrokeKind::Middle)); }
            E(cx, cy, rx, ry) => { let pts: Vec<_> = (0..48).map(|k| { let a = std::f32::consts::TAU * k as f32 / 48.0; tf(cx + rx * a.cos(), cy + ry * a.sin()) }).collect(); painter.add(Shape::closed_line(pts, st)); }
            C(cx, cy, r) => { painter.circle_stroke(tf(cx, cy), r * s, st); }
        }
    }
}
