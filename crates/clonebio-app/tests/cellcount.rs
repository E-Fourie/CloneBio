//! Non-visual tests of the Cell Counter view logic: what a click, a setting or a key does, and the text produced.
//! Ports the intent of `main:test/cellcount*.test.js` and the chamber-photo notes (323 px squares, 16 squares = a third of the frame).
use clonebio_app::views::cells::model::*;
use clonebio_app::views::cells::synth::*;

fn counter_with(name: &str, img: clonebio_core::cellcount::Image) -> Counter { let mut c = Counter::new(); c.load_image(name, img); c.wait_idle(); c }
fn nuclei_counter(n: usize) -> Counter {
    let cs = centres(n, 600.0, 450.0, 40.0, 25.0, 1);
    let mut c = counter_with("nuclei.png", nuclei(600, 450, &cs, 2));
    c.apply_preset("nuclei", false); c.settings_changed();
    c
}

#[test]
fn nothing_counts_until_count_is_pressed_and_a_setting_only_marks_it_old() {
    let mut c = nuclei_counter(30);
    assert_eq!(c.count_text(), "\u{2013}");
    assert_eq!(c.sub, "Press Count to count the cells in this picture.");
    c.run(); c.wait_idle();
    assert_eq!(c.count_text(), "30");
    assert_eq!(c.sub, "cells in the picture");
    c.st.sens = 5.0; c.settings_changed();
    assert_eq!(c.count_text(), "30", "the old count stays");
    assert!(c.big_old && c.files[0].stale);
    assert_eq!(c.sub, "Settings changed, press Count.");
    c.run(); c.wait_idle();
    assert!(!c.files[0].stale && !c.big_old);
}

#[test]
fn clicks_add_remove_and_undo() {
    let mut c = nuclei_counter(20);
    c.run(); c.wait_idle();
    assert_eq!(c.totals(0).n, 20);
    let (x, y) = { let f = c.final_cells(0); (f[0].x, f[0].y) };
    c.view_zoom = 1.0;
    assert!(c.click_at(x + 1.0, y, false));              // a click on a cell takes it away
    assert_eq!(c.totals(0).n, 19);
    assert!(c.click_at(5.0, 5.0, false));                // a click on nothing adds one
    assert_eq!(c.totals(0).n, 20);
    assert!(c.final_cells(0).iter().any(|k| k.manual));
    c.undo_edit(); assert_eq!(c.totals(0).n, 19);
    c.undo_edit(); assert_eq!(c.totals(0).n, 20);
    c.click_at(5.0, 5.0, false); c.click_at(5.0, 5.0, false);   // add, then remove what was added
    assert_eq!(c.totals(0).n, 20);
    c.undo_edit(); assert_eq!(c.totals(0).n, 21, "undo of the removal brings the added cell back");
    c.reset_edits(); assert_eq!(c.totals(0).n, 20);
    assert!(!c.files[0].edits.any());
}

#[test]
fn a_counting_area_limits_the_count_and_the_sizes() {
    let mut c = nuclei_counter(40);
    c.run(); c.wait_idle();
    let all = c.totals(0).n;
    c.toggle_area(); assert!(c.area_mode);
    c.drag = Some((0.0, 0.0, 300.0, 225.0)); c.finish_drag();
    assert!(!c.area_mode);
    let inside = c.totals(0).n;
    assert!(inside < all && inside > 0, "{inside} of {all}");
    assert_eq!(c.sub, "cells inside the counting area");
    assert!(c.cov.lines[0].text().contains("of the counting area is covered"));
    c.drag = Some((10.0, 10.0, 12.0, 12.0)); c.area_mode = true; c.finish_drag();    // a drag of 2 px is not an area
    assert_eq!(c.totals(0).n, inside);
    c.clear_area(); assert_eq!(c.totals(0).n, all);
}

#[test]
fn chamber_geometry_16_squares_are_a_third_of_the_frame() {
    // the owner's photos: 2584 x 1936, a square is 323 px, 16 squares are a 1292 px block
    let block = 4.0 * CHAMBER_SQUARE_PX;
    assert_eq!(block, 1292.0);
    let frac = block * block / (2584.0 * 1936.0);
    assert!((frac - 1.0 / 3.0).abs() < 0.001, "{frac}");
}

#[test]
fn round_cells_on_a_chamber_with_a_323_px_grid_are_counted_inside_the_area() {
    let rad = 30.0;
    let (w, h) = (1292usize, 970usize);                  // a half-size frame keeps the test quick; the squares are the real 323 px
    let cs: Vec<(f64, f64, f64)> = centres(24, w as f64, h as f64, 2.4 * rad, 50.0, 7).into_iter().map(|(x, y)| (x, y, rad)).collect();
    let img = chamber(w, h, &cs, &ChamberOpts { grid: CHAMBER_SQUARE_PX, ..Default::default() });
    let mut c = counter_with("TC_synthetic.png", img);
    assert_eq!(c.preset().id, "round");
    c.run(); c.wait_idle();
    assert_eq!(c.totals(0).n, 24, "every cell, none of the grid lines");
    // a block of 2 x 2 squares as the counting area
    let b = 2.0 * CHAMBER_SQUARE_PX;
    c.area_mode = true; c.drag = Some((0.0, 0.0, b, b)); c.finish_drag();
    let inside = cs.iter().filter(|k| k.0 >= 0.0 && k.0 <= b && k.1 >= 0.0 && k.1 <= b).count();
    assert_eq!(c.totals(0).n, inside);
}

#[test]
fn cells_per_ml_from_the_chamber_squares_and_the_dilution() {
    let mut c = nuclei_counter(24);
    c.run(); c.wait_idle();
    assert!(c.conc_lines.iter().any(|l| l.text().contains("Enter the dilution factor")), "the dilution is never assumed: {:?}", c.conc_lines);
    c.set_chamber("neubauer-s");
    c.conc.squares = "16".into(); c.conc.dilution = "2".into(); c.show_count();
    // 24 cells in 16 small squares of 0.25 x 0.25 x 0.1 mm = 0.1 uL, dilution 2: 24 / 0.1 uL x 1000 x 2 = 480,000 per mL
    let t = text_of(&c.conc_lines);
    assert!(t.contains("480,000 cells per mL"), "{t}");
    assert!(t.contains("95% interval"));
    assert_eq!(c.last_per_ml, 480000.0);
    assert!(t.contains("2,400,000 cells in 5 mL"), "{t}");
    c.conc.area = "9.6".into(); c.conc.density = "50000".into(); c.conc.finalml = "10".into(); c.show_count();
    assert!(text_of(&c.plan_lines).contains("cells:"), "{:?}", c.plan_lines);
    assert_eq!(c.vol_ul(), 0.1);
}

#[test]
fn live_and_dead_follow_the_colour_and_shift_click() {
    let live = centres(12, 500.0, 400.0, 50.0, 30.0, 3);
    let dead: Vec<(f64, f64)> = centres(20, 500.0, 400.0, 50.0, 30.0, 9).into_iter().filter(|d| live.iter().all(|l| (l.0 - d.0).hypot(l.1 - d.1) > 50.0)).take(5).collect();
    let mut c = counter_with("fda-pi.png", live_dead(500, 400, &live, &dead, 14.0, 4));
    c.apply_preset("livedead", false); c.settings_changed();
    c.run(); c.wait_idle();
    let t = c.totals(0);
    assert_eq!((t.live, t.dead), (Some(12), Some(5)), "{t:?}");
    assert!(c.sub.starts_with("12 live, 5 dead · 70.6% viable"), "{}", c.sub);
    c.view_zoom = 1.0;
    c.click_at(3.0, 3.0, false); c.click_at(3.0, 380.0, true);
    let t = c.totals(0);
    assert_eq!((t.live, t.dead), (Some(13), Some(6)));
}

#[test]
fn several_pictures_one_table_and_a_mean() {
    let mut c = Counter::new();
    for (k, n) in [20usize, 24, 28].iter().enumerate() {
        let cs = centres(*n, 600.0, 450.0, 40.0, 25.0, 10 + k as u32);
        c.load_image(&format!("p{}.png", k + 1), nuclei(600, 450, &cs, 2));
    }
    c.wait_idle();
    assert_eq!(c.files.len(), 3);
    c.apply_preset("nuclei", false); c.settings_changed();
    c.conc.dilution = "1".into();
    c.count_all(); c.wait_idle();
    assert!(!c.batch_running);
    assert_eq!(c.prog, "Done.");
    assert_eq!((0..3).map(|i| c.headline(i)).collect::<Vec<_>>(), vec![20, 24, 28]);
    let s = c.summary.clone().unwrap();
    assert_eq!(s.table.rows[1], vec!["p2.png".to_string(), "24".to_string()]);
    assert_eq!(s.lines[0].text(), "Mean 24 per picture");
    assert_eq!(s.lines[1].text(), "SD 4, SEM 2.31, n = 3");
    assert!(text_of(&c.conc_lines).contains("Based on the mean count of 3 pictures (24 per picture), not on this picture alone"));
    let csv = c.csv();
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(rows[0], "picture,status,count,left_out,live,dead,viable_percent,dilution,squares,volume_ul,cells_per_ml");
    assert!(rows[1].starts_with("\"p1.png\",counted,20,"), "{}", rows[1]);
    assert!(rows.iter().any(|r| r.starts_with("\"mean of 3 counted pictures\",mean,24,")));
    assert!(rows.iter().any(|r| r.starts_with("\"standard deviation\",sd,4,")));
    assert!(rows.iter().any(|r| r.starts_with("\"pictures counted\",n,3,")));
    // a setting that only one picture carries goes with that picture
    c.set_own(true); assert!(c.files[0].own.is_some());
    c.st.sens = 7.0; c.settings_changed();
    assert!(c.files[0].stale && !c.files[1].stale);
    assert!(c.summary.clone().unwrap().table.rows[0][1].ends_with("(old)"));
    c.basis_mean = false; c.show_count();
    assert!(text_of(&c.conc_lines).contains("Based on this picture alone"));
}

#[test]
fn a_picture_not_counted_is_a_row_that_says_so() {
    let mut c = Counter::new();
    let cs = centres(10, 600.0, 450.0, 40.0, 25.0, 5);
    c.load_image("a.png", nuclei(600, 450, &cs, 2)); c.load_image("b.png", nuclei(600, 450, &cs, 3)); c.wait_idle();
    let csv = c.csv();
    assert!(csv.lines().nth(1).unwrap().starts_with("\"a.png\",not counted,"));
    assert!(c.summary.clone().unwrap().lines[0].text().contains("No picture counted yet"));
}

#[test]
fn files_are_read_from_disk_and_a_bad_one_is_named() {
    let dir = std::env::temp_dir().join(format!("cc-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cs = centres(15, 300.0, 240.0, 30.0, 20.0, 1);
    let img = nuclei(300, 240, &cs, 2);
    let rgba = image::RgbaImage::from_raw(300, 240, img.data.clone()).unwrap();
    let png = dir.join("good.png"); rgba.save(&png).unwrap();
    let tif = dir.join("good.tif"); rgba.save(&tif).unwrap();
    let jpg = dir.join("good.jpg"); image::DynamicImage::ImageRgba8(rgba.clone()).to_rgb8().save(&jpg).unwrap();
    let bad = dir.join("broken.png"); std::fs::write(&bad, b"not a picture").unwrap();
    let txt = dir.join("notes.txt"); std::fs::write(&txt, b"x").unwrap();
    let mut c = Counter::new();
    c.load_paths(vec![txt.clone()]);
    assert_eq!(c.sub, "Choose picture files (TIFF, PNG, JPEG, BMP, WebP or GIF).");
    assert!(c.files.is_empty());
    c.load_paths(vec![png, tif, jpg, bad]);
    c.wait_idle();
    assert_eq!(c.files.len(), 4);
    assert_eq!(c.pic.as_ref().unwrap().image.width, 300);
    c.show(3); c.wait_idle();
    assert!(c.sub.starts_with("Could not read broken.png: "), "{}", c.sub);
    c.show(1); c.wait_idle();
    c.apply_preset("nuclei", false); c.settings_changed(); c.run(); c.wait_idle();
    assert_eq!(c.totals(1).n, 15);
    c.remove_file(1); assert_eq!(c.files.len(), 3);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn scale_from_a_known_length_and_the_typed_counts() {
    let mut c = nuclei_counter(10);
    c.more.known = "100".into(); c.scale_by_drawing(); assert!(c.more.measuring);
    c.drag = Some((10.0, 10.0, 210.0, 60.0)); c.finish_drag();
    assert_eq!(c.more.um, "0.5");
    assert_eq!(c.scale_msg, "Measured: 0.5 µm per pixel (200 pixels over 100 µm).");
    c.more.live = "90".into(); c.more.dead = "10".into(); c.show_more();
    assert_eq!(c.via[0].text(), "90.0% viable");
    c.more.colonies = "42, 38".into(); c.more.vol = "0.1".into(); c.more.cfudil = "10000".into(); c.show_more();
    assert!(c.cfu[0].text().contains("CFU per mL"), "{:?}", c.cfu);
}

#[test]
fn levels_keep_white_above_black() {
    let mut c = nuclei_counter(5);
    c.set_level("black", 300.0); assert!(c.lv.white > c.lv.black - 0.0001 || c.lv.black < c.lv.white);
    c.reset_levels(); assert!(c.lv.identity());
    c.set_level("white", 0.0); assert!(c.lv.white > c.lv.black);
    c.auto_levels(); assert!(c.lv.white > c.lv.black && c.lv.gamma == 1.0);
}

#[test]
fn bmp_webp_and_gif_pictures_are_read() {
    let dir = std::env::temp_dir().join(format!("cc-fmt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cs = centres(10, 200.0, 160.0, 30.0, 20.0, 1);
    let img = nuclei(200, 160, &cs, 2);
    let rgba = image::RgbaImage::from_raw(200, 160, img.data.clone()).unwrap();
    let rgb = image::DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
    let mut files = vec![];
    for e in ["bmp", "gif"] { let p = dir.join(format!("p.{e}")); if e == "bmp" { rgb.save(&p).unwrap() } else { rgba.save(&p).unwrap() } files.push(p); }
    let webp = dir.join("p.webp"); rgba.save(&webp).unwrap(); files.push(webp);
    let mut c = Counter::new(); c.load_paths(files); c.wait_idle();
    for i in 0..3 { c.show(i); c.wait_idle(); assert_eq!(c.pic.as_ref().unwrap().image.width, 200, "{}", c.files[i].name); }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_saved_picture_has_the_cells_circled_in_it() {
    let mut c = nuclei_counter(20); c.run(); c.wait_idle();
    let base = (*c.pic.as_ref().unwrap().image).clone();
    let marked = c.marked_image(&base);
    assert_eq!((marked.width, marked.height), (base.width, base.height));
    let cell = c.final_cells(0)[0].clone();
    // the ring is red, a pixel on it differs from the picture and the pictures differ somewhere
    let px = |i: &clonebio_core::cellcount::Image, x: usize, y: usize| { let k = (y * i.width + x) * 4; [i.data[k], i.data[k + 1], i.data[k + 2]] };
    let (rx, ry) = ((cell.x + cell.d / 2.0 + 1.5).round() as usize, cell.y.round() as usize);
    assert_ne!(px(&marked, rx, ry), px(&base, rx, ry));
    c.show = Show::None;
    assert_eq!(c.marked_image(&base).data, base.data, "'Picture only' saves the picture as it is");
}

#[test]
fn the_settings_are_kept_between_runs() {
    let mut c = Counter::new();
    c.apply_preset("nuclei", false); c.st.sens = 7.0; c.show = Show::Numbers; c.conc.chamber = "custom".into(); c.conc.dilution = "2".into(); c.settings_changed();
    let saved = c.to_saved();
    assert_eq!(saved["v"], 3);
    let mut d = Counter::new(); d.load_saved(&saved);
    assert_eq!((d.st.preset, d.st.sens, d.show), ("nuclei", 7.0, Show::Numbers));
    assert_eq!((d.conc.chamber.as_str(), d.conc.dilution.as_str()), ("custom", "2"));
    // settings that sat on the old default move to the round-edge way
    let mut e = Counter::new(); e.load_saved(&serde_json::json!({ "v": 2, "st": { "preset": "green", "bg": 9 } }));
    assert_eq!(e.st.preset, "round"); assert_eq!(e.st.bg, 0.0);
}
