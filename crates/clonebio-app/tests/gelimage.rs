//! Non-visual tests of the Gel Image Editor: what each operation does to the document. Port of the intent of `main:test/gel-image.test.js` and
//! `main:test/e2e/gel-image*.js` (lanes found, bands found, undo, rotate, crop, size standard, decoding, export).
use clonebio_app::views::gelimage::{decode, export, model::*, synth};

fn loaded(s: &synth::Synth) -> (Model, Vec<synth::Truth>) {
    let (d, t) = synth::gel(s);
    let mut m = Model::new(); m.set_image(d, "test gel", None); (m, t)
}

#[test]
fn lanes_are_found_with_the_right_count_and_places() {
    let (mut m, t) = loaded(&synth::Synth::default());
    let msg = m.detect_lanes(0.0).unwrap();
    assert!(msg.starts_with("Found 12 lanes."), "{msg}");
    let o = m.lane_order();
    for (i, l) in o.iter().enumerate() { assert!((l.x + l.w / 2.0 - t[i].cx).abs() < 6.0, "lane {i}"); }
    assert!(m.dirty);
}

#[test]
fn a_dark_on_white_gel_is_read_as_dark_bands() {
    let (mut m, _) = loaded(&synth::Synth { invert: true, ..Default::default() });
    assert_eq!(m.auto_pol, "dark");
    assert!(m.detect_lanes(0.0).unwrap().contains("12 lanes"));
    assert!(m.pol_note().0.starts_with("Auto: dark bands on light"));
}

#[test]
fn bands_are_found_in_the_ladder_lane_and_a_size_is_given() {
    let (mut m, t) = loaded(&synth::Synth::default());
    m.detect_lanes(0.0).unwrap(); m.detect_bands().unwrap();
    let first = m.lane_order()[0].clone();
    let mut bs: Vec<&Band> = m.bands.iter().filter(|b| b.lane == first.id).collect(); bs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
    assert_eq!(bs.len(), 6, "the six ladder bands");
    for (b, y) in bs.iter().zip(&t[0].bands) { assert!((b.yc - y).abs() < 5.0); }
    // percentages of a lane add to 100
    let tot: f64 = bs.iter().map(|b| b.pct).sum(); assert!((tot - 100.0).abs() < 1e-6);
    // size standard: the first DNA ladder, lane 1, has at least two sizes -> every band gets a size
    m.cal_sync(); let cal = m.cal_markers();
    assert!(cal.is_some()); let rows = m.rows(); assert!(rows.iter().all(|r| !r.size.is_empty()), "every band has a size");
    assert!(m.cal_note(&cal).contains("outside the marker bands"));
}

#[test]
fn undo_and_redo_bring_lanes_back() {
    let (mut m, _) = loaded(&synth::Synth::default());
    m.detect_lanes(0.0).unwrap(); assert_eq!(m.lanes.len(), 12);
    let msg = m.clear_lanes(); assert!(msg.starts_with("Cleared 12 lanes."), "{msg}"); assert!(m.lanes.is_empty());
    m.undo(); assert_eq!(m.lanes.len(), 12); m.redo(); assert!(m.lanes.is_empty());
}

#[test]
fn lane_editing_operations() {
    let (mut m, _) = loaded(&synth::Synth::default());
    m.detect_lanes(0.0).unwrap();
    let before = m.lanes.len(); m.add_lane(None); assert_eq!(m.lanes.len(), before + 1); assert!(m.lane_sel.is_some());
    let id = m.lane_sel.unwrap(); m.delete_lane(id); assert_eq!(m.lanes.len(), before);
    m.equal_width(); let w0 = m.lanes[0].w; assert!(m.lanes.iter().all(|l| l.w == w0));
    m.even_spacing(); let o = m.lane_order(); let d0 = o[1].x - o[0].x; assert!(o.windows(2).all(|p| ((p[1].x - p[0].x) - d0).abs() <= 1.0));
    let x0 = m.lane_order()[0].x; m.nudge_all(4.0); assert_eq!(m.lane_order()[0].x, x0 + 4.0);
    m.quick_labels("M, WT, 1, 2"); let o = m.lane_order(); assert_eq!((o[0].label.as_str(), o[1].label.as_str(), o[3].label.as_str()), ("M", "WT", "2")); assert_eq!(o[4].label, "");
}

#[test]
fn rotate_crop_revert_and_straighten() {
    let (mut m, _) = loaded(&synth::Synth::default());
    let (w, h) = { let i = m.img.as_ref().unwrap(); (i.w, i.h) };
    m.detect_lanes(0.0).unwrap();
    let note = m.rotate90(true); assert_eq!(note.as_deref(), Some("Image rotated — lanes cleared, re-detect them"));
    { let i = m.img.as_ref().unwrap(); assert_eq!((i.w, i.h), (h, w)); } assert!(m.lanes.is_empty());
    m.rotate90(false); { let i = m.img.as_ref().unwrap(); assert_eq!((i.w, i.h), (w, h)); }
    m.crop = Some(CropRect { x: 10.0, y: 20.0, w: 300.0, h: 200.0 }); assert!(m.apply_crop());
    { let i = m.img.as_ref().unwrap(); assert_eq!((i.w, i.h), (300, 200)); }
    assert_eq!(m.revert_image(), ""); { let i = m.img.as_ref().unwrap(); assert_eq!((i.w, i.h), (w, h)); }
    assert_eq!(m.revert_image(), "Already the original");
    m.angle = 1.5; assert_eq!(m.apply_straighten().unwrap(), "Straightened by 1.5° — lanes cleared, re-detect them"); assert_eq!(m.angle, 0.0);
    m.undo(); m.undo(); // the straighten and the revert are undone one by one
    assert!(m.log.len() >= 5);
}

#[test]
fn level_by_line_sets_the_tilt() {
    let (mut m, _) = loaded(&synth::Synth::default());
    let msg = m.finish_level(LevelLine { x1: 0.0, y1: 0.0, x2: 200.0, y2: 7.0, pending: false }, 1.0);
    assert!(msg.starts_with("Tilt -2.0°"), "{msg}"); assert_eq!(m.angle, -2.0);
    let msg = m.finish_level(LevelLine { x1: 0.0, y1: 0.0, x2: 5.0, y2: 0.0, pending: false }, 1.0); assert_eq!(msg, "Points too close together — try again");
}

#[test]
fn auto_levels_and_the_display_map() {
    let (mut m, _) = loaded(&synth::Synth::default());
    assert!(m.lev.white > m.lev.black && m.lev.gamma == 1.0);
    let l = Levels { black: 0.25, white: 0.75, gamma: 1.0, invert: false };
    assert_eq!(l.apply(0), 0.0); assert_eq!(l.apply(65535), 1.0); assert!((l.apply(32768) - 0.5).abs() < 0.01);
    assert_eq!(Levels { invert: true, ..l }.apply(65535), 0.0);
    let img = m.img.clone().unwrap(); let px = display_rgba(&img, &m.lev, false, 65535); assert_eq!(px.len(), img.w * img.h * 4);
    let rev = m.pix_rev; m.lev.gamma = 2.0; m.levels_changed(); assert!(m.pix_rev > rev);
}

#[test]
fn markup_objects_are_made_with_the_style_and_edited() {
    let (mut m, _) = loaded(&synth::Synth::default());
    let (size, width) = m.defaults(); assert_eq!((size, width), (16.0, 3.0));
    m.push_undo(); let mut a = m.new_anno(Kind::Arrow); a.x1 = 10.0; a.y1 = 10.0; a.x2 = 80.0; a.y2 = 40.0; let id = a.id; m.annos.push(a);
    assert_eq!(m.anno(id).unwrap().head, Head::End); assert_eq!(m.anno(id).unwrap().width, 3.0);
    m.select_anno(Some(id)); m.dup_anno(); assert_eq!(m.annos.len(), 2); assert_ne!(m.sel, Some(id));
    m.z_order(false); assert_eq!(m.annos[0].id, m.sel.unwrap());
    m.del_anno(); assert_eq!(m.annos.len(), 1); m.undo(); assert_eq!(m.annos.len(), 2);
}

#[test]
fn band_added_by_click_and_removed() {
    let (mut m, _) = loaded(&synth::Synth::default());
    m.detect_lanes(0.0).unwrap();
    let l = m.lane_order()[1].clone();
    assert_eq!(m.add_band_at(2.0, 2.0), Err("Click inside a lane to add a band".into()));
    m.add_band_at(l.x + l.w / 2.0, 200.0).unwrap(); assert_eq!(m.bands.len(), 1);
    let id = m.band_sel.unwrap(); m.delete_band(id); assert!(m.bands.is_empty());
}

#[test]
fn csv_has_the_header_and_a_row_per_band() {
    let (mut m, _) = loaded(&synth::Synth::default());
    m.detect_lanes(0.0).unwrap(); m.detect_bands().unwrap();
    let csv = m.csv(); let lines: Vec<&str> = csv.lines().collect();
    assert!(lines[0].starts_with("lane,label,band,y_centre_px,y_top_px,y_bottom_px,Rf,peak_intensity,integrated_density,percent_of_lane_bands,size_bp,"));
    assert_eq!(lines.len(), m.bands.len() + 1);
}

#[test]
fn png_jpeg_and_tiff_round_trip_through_the_decoder_and_export() {
    let (m, _) = loaded(&synth::Synth::default());
    let img = m.img.clone().unwrap();
    // 16-bit grey TIFF, the raw data: values survive exactly
    let o = export::Opts { fmt: export::Fmt::Tiff, tmode: export::TMode::G16Raw, ..Default::default() };
    let (name, bytes) = export::build(&m, &o).unwrap(); assert_eq!(name, "test gel_edited.tif");
    let d = decode::decode(&bytes).unwrap(); assert_eq!((d.w, d.h, d.nc, d.bits), (img.w, img.h, 1, 16)); assert_eq!(d.data, img.data);
    // 8-bit RGB as shown, PNG and JPEG
    let (n, b) = export::build(&m, &export::Opts { fmt: export::Fmt::Png, ..Default::default() }).unwrap(); assert!(n.ends_with(".png"));
    let d = decode::decode(&b).unwrap(); assert_eq!((d.w, d.h), (img.w, img.h)); assert_eq!(d.nc, 1, "a grey picture stays grey");
    let (n, b) = export::build(&m, &export::Opts { fmt: export::Fmt::Jpeg, ..Default::default() }).unwrap(); assert!(n.ends_with(".jpg"));
    assert_eq!(decode::decode(&b).unwrap().w, img.w);
    // scale 2 doubles the size
    let (_, b) = export::build(&m, &export::Opts { fmt: export::Fmt::Png, scale: 2, ..Default::default() }).unwrap(); assert_eq!(decode::decode(&b).unwrap().w, img.w * 2);
    assert!(decode::decode(b"not an image").is_err());
}

#[test]
fn provenance_and_the_edit_log() {
    let (d, _) = synth::gel(&synth::Synth::default());
    let mut m = Model::new(); m.set_image(d, "g", Some(b"abc"));
    let (note, tip) = m.orig_note(); assert!(note.starts_with("Original kept: 3 bytes, SHA-256 ba7816bf8f01"), "{note}"); assert!(tip.starts_with("SHA-256 ba7816bf"));
    assert_eq!(m.edit_log_text(), vec!["No steps yet.".to_string()]);
    m.rotate90(true); assert!(m.edit_log_text()[0].starts_with("1. rotate90 (geometry)"), "{:?}", m.edit_log_text());
}

/// Writes the synthetic demo gel as a PNG for capturing the real app with the same picture: `GI_PNG=/path/gel.png cargo test -p clonebio-app --test gelimage -- --ignored`.
#[test]
#[ignore]
fn write_demo_png() {
    let Ok(path) = std::env::var("GI_PNG") else { return };
    let d = synth::demo_gel();
    let buf: image::ImageBuffer<image::Luma<u16>, Vec<u16>> = image::ImageBuffer::from_raw(d.w as u32, d.h as u32, d.data).unwrap();
    buf.save(path).unwrap();
}

// ---- measuring (port of the intent of main:test/blot-ui.test.js, blot-totalprotein.test.js and the e2e blot-total-protein scenario) ----
fn measured() -> Model {
    let (mut m, _) = loaded(&synth::Synth::default());
    m.detect_lanes(0.0).unwrap(); m.detect_bands().unwrap(); m
}

#[test]
fn another_background_method_replaces_the_number_and_back() {
    let mut m = measured();
    let rolling: Vec<f64> = m.bands.iter().map(|b| b.area).collect();
    m.set_bg_method("lane-percentile");
    assert!(m.bands.iter().all(|b| m.q.per.get(&b.id).and_then(|q| q.net).is_some()), "every band has a net signal from the core module");
    let other: Vec<f64> = m.bands.iter().map(|b| b.area).collect();
    assert_ne!(rolling, other);
    m.set_bg_method("rolling");
    let again: Vec<f64> = m.bands.iter().map(|b| b.area).collect();
    for (a, b) in rolling.iter().zip(&again) { assert!((a - b).abs() < 1e-9); }
}

#[test]
fn camera_bit_depth_sets_the_saturation_level() {
    let mut m = measured();
    assert!(m.bands.iter().all(|b| m.q.per[&b.id].sat.as_ref().unwrap().level == 65535.0));
    m.set_cam_bits(12);
    assert!(m.bands.iter().all(|b| m.q.per[&b.id].sat.as_ref().unwrap().level == 4095.0));
}

#[test]
fn sensitivity_table_lists_the_methods_with_a_spread() {
    let mut m = measured();
    let t = m.sensitivity_table();
    assert_eq!(t.rows.len(), 4);
    assert!(t.text.contains("moves by") && t.text.contains("of lane 1"), "{}", t.text);
}

#[test]
fn normalising_to_a_control_band_gives_relative_values_and_a_csv_column() {
    let mut m = measured();
    m.q.norm.mode = "total".into();
    let rows = m.rows();
    assert!(rows.iter().any(|r| !r.rel.is_empty()), "the Rel. column is filled");
    let csv = m.csv();
    let line = csv.lines().nth(1).unwrap(); let cols: Vec<&str> = line.split(',').collect();
    assert_eq!(cols.len(), 16);
    assert_eq!(csv.lines().next().unwrap().split(',').count(), 16);
}

#[test]
fn a_dilution_series_gets_a_linear_range_note() {
    let mut m = measured();
    let n = m.lanes.len();
    m.q.norm.mode = "total".into(); m.q.norm.lmode = "series".into(); m.q.norm.lfirst = "1".into(); m.q.norm.lstep = "2".into();
    let out = m.norm_out();
    assert!(out.warnings.iter().any(|w| w.starts_with("Linear range")) || out.warnings.iter().any(|w| w.contains("loads")), "{:?} ({n} lanes)", out.warnings);
}

#[test]
fn total_protein_from_a_second_picture_is_matched_lane_for_lane() {
    let mut m = measured();
    assert!(m.tp_open("stain.png", b"nonsense").is_err());
    // the same synthetic picture as a PNG stands in for the stain
    let png = { let o = export::Opts { fmt: export::Fmt::Png, ..Default::default() }; export::build(&m, &o).unwrap().1 };
    m.tp_open("stain.png", &png).unwrap();
    m.q.norm.mode = "total-pic".into();
    assert!(m.tp_note().starts_with("Stain picture: stain.png"));
    let out = m.norm_out();
    assert!(!out.rows.is_empty(), "{:?}", out.warnings);
    m.tp_clear(); assert!(m.q.tp.is_none());
}

#[test]
fn the_report_is_built_by_the_core_benchreport() {
    let mut m = measured();
    let rep = m.build_report("1.0.0");
    let txt = clonebio_core::benchreport::to_text(&rep);
    assert!(txt.contains("gel or blot report") && txt.contains("Bands"), "{txt}");
    assert!(clonebio_core::benchreport::to_csv(&rep).lines().count() == m.bands.len() + 1);
    let svg = clonebio_core::scene::to_svg(&clonebio_core::figures::report_scene(&rep)); assert!(svg.contains("<svg"));
}

#[test]
fn saved_files_carry_the_resolution_and_the_text_labels() {
    let mut m = measured();
    m.quick_labels("M, WT, 1, 2, 3");
    let png = export::build(&m, &export::Opts { fmt: export::Fmt::Png, dpi: 600, ..Default::default() }).unwrap().1;
    assert!(png.windows(4).any(|w| w == b"pHYs"));
    let ppm = (600.0f64 / 0.0254).round() as u32; assert!(png.windows(4).any(|w| w == ppm.to_be_bytes()));
    let tif = export::build(&m, &export::Opts { fmt: export::Fmt::Tiff, dpi: 600, ..Default::default() }).unwrap().1;
    assert!(decode::decode(&tif).is_ok());
    // the labels are inked: more picture area changes with labels than without
    let with = export::build(&m, &export::Opts { fmt: export::Fmt::Png, ..Default::default() }).unwrap().1;
    let mut m2 = measured(); m2.quick_labels("");
    let without = export::build(&m2, &export::Opts { fmt: export::Fmt::Png, ..Default::default() }).unwrap().1;
    let (a, b) = (decode::decode(&with).unwrap(), decode::decode(&without).unwrap());
    let w = a.w.min(b.w); let diff = (0..a.h.min(b.h)).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| a.data[(y * a.w + x) * a.nc] != b.data[(y * b.w + x) * b.nc]).count();
    assert!(diff > 50, "lane labels were drawn ({diff} pixels differ)");
}
