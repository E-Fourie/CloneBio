//! Non-visual tests of the Simulate Gel tab: what clicks and typing do to the lanes, what a lane turns into, the picture's numbers,
//! the enzyme picker's rules, and the saved SVG/PDF. (The JS had no end-to-end scenario for the gel; these follow gel-tab.js and gel-view.js.)
use clonebio_app::views::gel::{canvas, chips, model::*, png};
use clonebio_core::formats::{parse_genbank, Doc};

fn plasmid() -> Doc { parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0) }
fn seqs<'a>(d: &'a Doc) -> Vec<SeqRef<'a>> { vec![SeqRef { tab_id: 7, name: "example-plasmid", doc: d }] }
fn sizes(r: &Resolved) -> Vec<i64> { r.bands.iter().map(|b| b.size as i64).collect() }

#[test]
fn starts_with_a_ladder_then_a_lane_for_each_open_sequence() {
    let d = plasmid();
    let m = GelModel::start(&seqs(&d));
    assert_eq!(m.lanes.len(), 2);
    assert_eq!(m.lanes[0].ty, LaneType::Ladder);
    assert_eq!(m.lanes[1].ty, LaneType::Digest);
    assert_eq!(m.lanes[1].tab_id, Some(7));
    // seeing the same sequence again adds nothing; a removed lane stays removed
    let mut m = m;
    assert!(!m.import_new(&seqs(&d)));
    let id = m.lanes[1].id;
    m.remove(id);
    assert!(!m.import_new(&seqs(&d)));
    assert_eq!(m.lanes.len(), 1);
}

#[test]
fn buttons_add_move_remove_and_clear() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&s);
    m.add(LaneType::Sizes, &s);
    let ids: Vec<u32> = m.lanes.iter().map(|l| l.id).collect();
    m.move_left(ids[0]);                       // first lane cannot go further left
    assert_eq!(m.lanes[0].id, ids[0]);
    m.move_right(ids[0]);
    assert_eq!(m.lanes[1].id, ids[0]);
    m.move_right(ids[2]);                      // last lane cannot go further right
    assert_eq!(m.lanes[2].id, ids[2]);
    m.remove(ids[1]);
    assert_eq!(m.lanes.len(), 2);
    m.clear(&s);
    assert_eq!(m.lanes.len(), 1);
    assert_eq!(m.lanes[0].ty, LaneType::Ladder);
}

#[test]
fn a_digest_lane_gives_the_fragments_and_a_label() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&s);
    m.lanes[1].enzymes = "ecori hindiii".into();
    let r = m.resolve(&m.lanes[1], &s);
    assert_eq!(r.label, "example-plasmid · EcoRI + HindIII");
    assert_eq!(r.problem, "");
    assert_eq!(sizes(&r).iter().sum::<i64>(), 2657);
    assert_eq!(r.bands.len(), 2);
    m.lanes[1].partial = true;
    assert!(m.resolve(&m.lanes[1], &s).label.ends_with("(partial)"));
    m.lanes[1].partial = false;
    m.lanes[1].enzymes = String::new();
    let r = m.resolve(&m.lanes[1], &s);
    assert_eq!(r.label, "example-plasmid · no enzyme");
    assert_eq!(sizes(&r), vec![2657]);
}

#[test]
fn problems_are_said_in_the_lane() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&s);
    m.lanes[1].enzymes = "EcoRI Banana".into();
    assert_eq!(m.resolve(&m.lanes[1], &s).problem, "Not an enzyme: Banana");
    // a lane whose sequence was closed
    assert_eq!(m.resolve(&m.lanes[1], &[]).problem, "That sequence is not open any more.");
    assert_eq!(m.resolve(&m.lanes[1], &[]).label, "(closed)");
    m.add(LaneType::Sizes, &s);
    m.lanes[2].sizes = "2500 1000 abc 500".into();
    let r = m.resolve(&m.lanes[2], &s);
    assert_eq!(r.problem, "Not sizes: abc");
    assert_eq!(sizes(&r), vec![2500, 1000, 500]);
    assert_eq!(r.label, "Typed fragment sizes");
    m.lanes[2].label = "mine".into();
    assert_eq!(m.resolve(&m.lanes[2], &s).label, "mine");
}

#[test]
fn ladders_resolve_to_published_bands_and_custom_ladders_to_typed_ones() {
    let mut m = GelModel::start(&[]);
    let r = m.resolve(&m.lanes[0], &[]);
    assert!(r.ladder);
    assert_eq!(r.label, "Invitrogen 1 Kb Plus (10787018) ladder");
    assert_eq!(sizes(&r).len(), 18);
    assert_eq!(r.bands.iter().find(|b| b.size == 1500.0).unwrap().intensity, 1.0);
    m.lanes[0].ladder = "custom".into();
    m.lanes[0].custom_sizes = "3000, 1.5k 750".into();
    let r = m.resolve(&m.lanes[0], &[]);
    assert_eq!(r.label, "Custom ladder");
    assert_eq!(sizes(&r), vec![3000, 1500, 750]);
}

#[test]
fn the_all_lanes_bar_sets_every_digest_lane() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&[]);
    assert_eq!(m.set_all_enzymes("EcoRI"), Err("Add a DNA lane first."));
    m = GelModel::start(&s);
    m.add(LaneType::Digest, &s);
    assert!(m.set_all_enzymes("hindiii, ecori").is_ok());
    assert!(m.lanes.iter().filter(|l| l.ty == LaneType::Digest).all(|l| l.enzymes == "HindIII EcoRI"));
    assert_eq!(m.lanes[0].enzymes, "");
}

#[test]
fn digests_sent_from_other_tools_update_in_place() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&s);
    let setup = DigestSetup { tab_id: 7, enzymes: vec!["EcoRI".into(), "HindIII".into()], partial: false, src: Some("digest-tab".into()), label: String::new() };
    // the sequence's own plain lane is used first
    m.add_digest(&setup, false, &s);
    assert_eq!(m.lanes.len(), 2);
    assert_eq!(m.lanes[1].enzymes, "EcoRI HindIII");
    // sending again does not pile up copies
    m.add_digest(&setup, false, &s);
    assert_eq!(m.lanes.len(), 2);
    // with singles: the pair plus one lane each; sending again with fewer removes the extras
    m.add_digest(&setup, true, &s);
    assert_eq!(m.lanes.len(), 4);
    m.add_digest(&setup, false, &s);
    assert_eq!(m.lanes.len(), 2);
    m.add_sizes(&[2500, 1000], "PCR", &s);
    assert_eq!(m.lanes.last().unwrap().sizes, "2500 1000");
    assert_eq!(m.lanes.last().unwrap().label, "PCR");
}

#[test]
fn the_picture_has_six_wells_numbered_lanes_and_a_wrapped_key() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&s);
    m.lanes[1].enzymes = "EcoRI HindIII".into();
    let r = m.resolve_all(&s);
    let measure = |t: &str| clonebio_core::scene::text_width(t, 12.0, Some("sans"), false) as f32;
    let l = canvas::compute(&r, 1.0, 1.0, &measure);
    assert_eq!(l.lanes.len(), 6);
    assert_eq!(l.lanes.iter().map(|x| x.head.as_str()).collect::<Vec<_>>(), ["MW", "1", "", "", "", ""]);
    assert_eq!(l.key.len(), 2);
    assert_eq!(l.key[0].0, "MW");
    assert_eq!(l.key[1].1, vec!["example-plasmid · EcoRI + HindIII".to_string()]);
    assert_eq!((l.first, l.last), (Some(0), Some(0)));
    assert_eq!(l.caption, "1% agarose · simulated; sizes in bp");
    assert_eq!(l.w, 380.0f32.max(76.0 + 6.0 * 60.0 + 76.0));
    // bigger fragments run less far
    let ladder = &l.lanes[0].bands;
    assert!(ladder.windows(2).all(|w| w[0].1 < w[1].1));
    // more spread pulls the bands further from the wells
    let wide = canvas::compute(&r, 1.0, 1.5, &measure);
    assert!(wide.lanes[0].bands.last().unwrap().1 > l.lanes[0].bands.last().unwrap().1);
    // many lanes widen the picture
    let many: Vec<Resolved> = (0..9).map(|_| r[1].clone()).collect();
    assert_eq!(canvas::compute(&many, 1.0, 1.0, &measure).w, 76.0 + 9.0 * 60.0 + 76.0);
}

#[test]
fn long_labels_wrap_at_spaces_and_inside_long_words() {
    let m = |t: &str| t.chars().count() as f32 * 10.0;
    assert_eq!(canvas::wrap("aaa bbb ccc", 75.0, &m), vec!["aaa bbb", "ccc"]);
    assert_eq!(canvas::wrap("abcdefghij", 40.0, &m), vec!["abcd", "efgh", "ij"]);
    assert_eq!(canvas::wrap("", 40.0, &m), vec![String::new()]);
}

#[test]
fn saved_figures_are_real_svg_and_pdf() {
    let d = plasmid();
    let s = seqs(&d);
    let mut m = GelModel::start(&s);
    m.lanes[1].enzymes = "EcoRI".into();
    let r = m.resolve_all(&s);
    let svg = String::from_utf8(m.svg(&r)).unwrap();
    assert!(svg.starts_with("<svg") || svg.contains("<svg"));
    assert!(svg.contains("1% agarose"));
    assert!(svg.contains("MW"));
    let pdf = m.pdf(&r);
    assert!(pdf.starts_with(b"%PDF-"));
    m.stain = 2; m.percent = 2.0;
    assert!(String::from_utf8(m.svg(&r)).unwrap().contains("2% agarose"));
}

#[test]
fn enzyme_picker_rules() {
    let have: Vec<String> = vec![];
    let hits = chips::suggestions("ecor", &have);
    assert_eq!(hits[0], "EcoRI");
    assert!(hits.len() <= 8);
    assert!(chips::suggestions("", &have).is_empty());
    // names already chosen are not offered again
    assert!(!chips::suggestions("ecori", &["EcoRI".to_string()]).contains(&"EcoRI".to_string()));
    // names that start with the text come before names that only contain it
    let h = chips::suggestions("hind", &have);
    assert!(h[0].to_lowercase().starts_with("hind"));
    // Enter takes the exact enzyme when typed in full, else the first suggestion
    assert_eq!(chips::enter_choice("ecori", &have), "ecori");
    assert_eq!(chips::enter_choice("ecor", &have), "EcoRI");
    let mut list = vec![];
    assert!(chips::add_names(&mut list, "ecori, HINDIII nonsense"));
    assert_eq!(list, vec!["EcoRI", "HindIII"]);
    assert!(!chips::add_names(&mut list, "EcoRI"));
}

#[test]
fn png_writer_makes_a_readable_header() {
    let rgba = vec![255u8; 3 * 2 * 4];
    let p = png::encode_rgba(3, 2, &rgba);
    assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert_eq!(&p[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(p[16..20].try_into().unwrap()), 3);
    assert_eq!(u32::from_be_bytes(p[20..24].try_into().unwrap()), 2);
    assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
}

#[test]
fn the_saved_picture_is_rendered_offscreen_at_twice_the_size() {
    let d = plasmid(); let s = seqs(&d);
    let mut m = GelModel::start(&s); m.lanes[1].enzymes = "EcoRI HindIII".into();
    let r = m.resolve_all(&s);
    let measure = |t: &str| clonebio_core::scene::text_width(t, 12.0, Some("sans"), false) as f32;
    let l = canvas::compute(&r, 1.0, 1.0, &measure);
    let png = clonebio_app::views::gel::render::render_png(&l, 0, 1.0, true, 2.0);
    let img = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!((img.width(), img.height()), ((l.w * 2.0).ceil() as u32, (l.h * 2.0).ceil() as u32));
    assert_eq!(img.get_pixel(1, 1).0, [255, 255, 255], "white outside the slab");
    let mid = img.get_pixel((l.slab_x as u32 + 30) * 2, (l.gel_top as u32 + 200) * 2).0; assert!(mid[0] < 60, "dark slab inside: {mid:?}");
    let bright = img.pixels().filter(|p| p.0[0] > 200 && p.0[1] > 200 && p.0[2] > 200).count(); assert!(bright > 100_000, "bands and text are drawn on the white page");
}

#[test]
fn settings_choose_what_a_new_gel_starts_with() {
    let mut v = clonebio_app::views::gel::GelView::new();
    v.apply_settings(&serde_json::json!({ "settings": { "gelLadder": "neb-100bp", "gelPercent": "2", "gelStain": "ink", "gelCustomLadder": "500, 250", "dam": false, "dcm": true } }));
    assert_eq!(v.model.default_ladder, "neb-100bp"); assert_eq!(v.model.percent, 2.0); assert_eq!(v.model.stain, 2);
    assert_eq!(v.model.last_custom, "500, 250"); assert!(!v.model.dam && v.model.dcm);
    let l = v.model.new_lane(clonebio_app::views::gel::model::LaneType::Ladder, &[]); assert_eq!(l.ladder, "neb-100bp"); assert_eq!(l.custom_sizes, "500, 250");
}
