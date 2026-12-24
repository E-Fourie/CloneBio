//! Icons, arrows, chevrons, crosses and ticks have round caps and round joins (the Electron look). egui cannot do that itself, so all of
//! them route through `icons::round_polyline` / `round_segment` / `round_closed` / `round_fill`. These tests fail if a new glyph is stroked
//! straight with egui (butt caps, mitred joins).
use std::fs;
use std::path::Path;

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() { sources(&p, out); }
        else if p.extension().is_some_and(|x| x == "rs") { out.push((p.display().to_string(), fs::read_to_string(&p).unwrap())); }
    }
}

#[test]
fn icon_set_strokes_only_through_the_round_helper() {
    let src = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/icons.rs")).unwrap();
    let code = src.split("// ---------------------------------------------------------------- painting").nth(1).unwrap();
    // after the helper section: paint / paint_path may not build strokes themselves
    assert!(!code.contains("closed_line"), "icons::paint* must call round_path, not Shape::closed_line");
    assert!(!code.contains("PathShape"), "icons::paint* must call round_path, not PathShape");
    assert!(code.matches("round_path(").count() >= 2);
}

#[test]
fn no_hand_drawn_chevron_cross_or_tick() {
    let mut files = vec![];
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    for (name, s) in files {
        if name.ends_with("icons.rs") { continue; }
        // a few literal points handed to egui's own line = an arrow / chevron / tick with sharp joins
        for pat in ["Shape::line(vec![", "Shape::line([", "Shape::line(pts, s)", "Shape::line(pts, Stroke::new(1.6, col))"] {
            assert!(!s.contains(pat), "{name}: `{pat}` draws sharp joins; use icons::round_polyline");
        }
        assert!(!s.contains("method_icon") || !s.contains("pa.line_segment("), "{name}: method icons must use icons::round_segment");
    }
}
