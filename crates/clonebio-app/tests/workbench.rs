//! Non-visual tests of the workbench: what a click, a tick or a key does to the selection and the document, and the text it produces.
use clonebio_app::views::workbench::{
    enzyme_chips::{names_in, suggestions, EnzymeChips},
    feature_detect::FeatureDetect,
    fragment_strip::{plan, Piece, Spec},
    model::{Info, Model},
    record_picker::{MoleculeAsk, Picked, Record, RecordPicker, LONG},
    site_picker::SitePicker,
    Tab, WorkbenchView,
};
use clonebio_core::formats::{parse_genbank, Doc};
use eframe::egui::Color32;

fn example() -> Doc { parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0) }
fn model() -> Model { Model::new(example(), false) }

#[test]
fn digest_of_example_matches_the_screenshot() {
    let mut m = model();
    m.digest.enzymes = vec!["EcoRI".into(), "HindIII".into()];
    let r = m.digest_result();
    assert_eq!(r.fragments.len(), 2);
    assert_eq!(r.fragments.iter().map(|f| f.length).collect::<Vec<_>>(), vec![51, 2606]);
    assert_eq!(Model::digest_chip_label(&r, "EcoRI"), Some(("1 site".into(), false)));
    assert_eq!(Model::digest_chip_label(&r, "HindIII"), Some(("1 site".into(), false)));
    assert!(m.explain(&r).is_some());
    // clicking fragment 1 selects it; the status line says so
    assert!(m.select_fragment(1));
    assert_eq!(m.selection, Some((1101, 1152)));
    assert!(m.status_text().starts_with("Selected 1102..1152 · 51 bp · GC "));
}

#[test]
fn digest_notes_and_gel_request() {
    let mut m = model();
    assert_eq!(m.gel_setup(), Err("Add at least one enzyme first."));
    m.digest.enzymes = vec!["NotAnEnzyme".into()];
    m.digest.partial = true;
    assert!(m.gel_setup().is_ok());
    m.digest.enzymes = vec!["EcoRI".into()];
    m.digest.partial = false;
    let r = m.digest_result();
    assert!(m.digest_notes(&r).is_empty());
    m.digest.enzymes = vec!["BsaI".into()];
    let r = m.digest_result();
    if r.per_enzyme[0].sites == 0 { assert_eq!(m.digest_notes(&r).last().unwrap(), "None of these enzymes cut this sequence."); }
}

#[test]
fn cut_lists_follow_the_chosen_list_and_ticks() {
    let mut m = model();
    let rows = m.cut_rows("");
    assert!(!rows.is_empty() && rows.iter().all(|r| r.cuts == "1"), "unique6 lists only single cutters");
    let eco = rows.iter().find(|r| r.name == "EcoRI").expect("EcoRI cuts once");
    assert!(eco.shown && eco.ends == "5' 4 nt" && eco.positions == "1101");
    // unticking an enzyme in the list hides it; ticking brings it back
    m.tick_enzyme("EcoRI", false);
    assert!(!m.cut_rows("").iter().find(|r| r.name == "EcoRI").unwrap().shown);
    assert!(m.map_sites().iter().all(|s| !s.name.contains("EcoRI")));
    m.tick_enzyme("EcoRI", true);
    assert!(m.map_sites().iter().any(|s| s.name.contains("EcoRI") && s.pos == 1101));
    // changing the list resets the ticks
    m.tick_enzyme("EcoRI", false);
    m.set_filter("dual");
    assert!(m.hide.is_empty() && m.extra.is_empty());
    // the Golden Gate list shows enzymes that do not cut
    m.set_filter("gg");
    assert!(m.cut_rows("").iter().any(|r| r.no_cut));
    // search finds enzymes that do not cut too
    let s = m.cut_rows("gaattc");
    assert!(s.iter().any(|r| r.name == "EcoRI"));
}

#[test]
fn clicking_an_enzyme_goes_round_its_sites() {
    let mut m = model();
    let name = m.scan().iter().find(|x| x.sites.len() == 2).map(|x| x.enzyme.name.clone()).expect("an enzyme cutting twice");
    let a = m.visit_next_site(&name).unwrap();
    assert!(a.ends_with("(1 of 2)"));
    let first = m.selection.unwrap();
    assert_eq!(first.0, first.1);
    let b = m.visit_next_site(&name).unwrap();
    assert!(b.ends_with("(2 of 2)"));
    let c = m.visit_next_site(&name).unwrap();
    assert!(c.ends_with("(1 of 2)") && m.selection == Some(first));
    assert!(m.status_text().starts_with("Cursor "));
    assert!(m.info.site.is_some() && m.info.enzyme.as_deref() == Some(name.as_str()));
}

#[test]
fn features_table_selection_and_keys() {
    let mut m = model();
    let rows = m.feature_rows("");
    assert!(rows.windows(2).all(|w| !w[0].location.is_empty() && !w[1].location.is_empty()));
    let ori = m.feature_rows("ori");
    assert_eq!(ori.len(), 1);
    assert_eq!(ori[0].length, "501 bp");
    assert_eq!(m.feature_count_text(), format!("{} annotations", m.doc.features.len()));
    assert_eq!(m.select_feature(ori[0].id), Some((1556, 2057)));
    assert_eq!(m.info.feature, Some(ori[0].id));
    // Right walks to the next annotation along the sequence, Left back
    let before = m.info.feature;
    m.step_feature(1);
    assert_ne!(m.info.feature, before);
    m.step_feature(-1);
    assert_eq!(m.info.feature, before);
    m.delete_feature(ori[0].id);
    assert!(m.feature_rows("ori").is_empty() && m.selection.is_none());
}

#[test]
fn history_goes_back_and_forward_and_tracks_dirty() {
    let mut m = model();
    assert!(!m.dirty());
    let n = m.doc.features.len();
    m.add_features(vec![clonebio_core::formats::Feature::new("misc_feature", "x", 1, vec![clonebio_core::location::Part::new(0, 10, 1)], clonebio_core::formats::Quals::new())], "Added x");
    assert_eq!(m.doc.features.len(), n + 1);
    assert!(m.dirty() && m.can_undo() && m.history.len() == 2);
    assert!(m.undo());
    assert_eq!(m.doc.features.len(), n);
    assert!(!m.dirty());
    assert!(m.redo() && m.doc.features.len() == n + 1);
    m.goto(0);
    m.toggle_topology().unwrap();
    assert!(!m.doc.circular && m.history.len() == 2, "a new step after going back drops the later ones");
    m.mark_saved();
    assert!(!m.dirty());
}

#[test]
fn find_selects_hits_and_numbers() {
    let mut m = model();
    m.find.query = "atggcggtaa".into();
    m.run_find(false);
    assert_eq!(m.selection, Some((0, 10)));
    assert!(m.find.count.starts_with("1 of "));
    m.find.query = "100".into();
    m.run_find(false);
    assert_eq!(m.selection, Some((99, 100)));
    assert_eq!(m.find.count, "base 100");
    m.find.query = "99999".into();
    m.run_find(false);
    assert_eq!(m.find.count, "outside 1–2657");
    m.find.query = "GGGGGGGGGGGGGGGGGGGG".into();
    m.run_find(false);
    assert_eq!(m.find.count, "no matches");
    // opening Find with a short selection uses it as the query
    m.select(Some((0, 6)), Info::default());
    m.find.query.clear();
    m.open_find();
    assert!(m.find.open && m.find.query == "ATGGCG");
}

#[test]
fn status_line_texts() {
    let mut m = model();
    assert!(m.status_text().starts_with("GC "));
    m.cap_note = "Top 50 sites shown; go to the Sequence view for all".into();
    assert!(m.status_text().ends_with("· * Top 50 sites shown; go to the Sequence view for all"));
    m.select(Some((10, 10)), Info::default());
    assert_eq!(m.status_text(), "Cursor between 10 and 11");
    m.select(Some((0, 2657)), Info::default());
    assert!(m.status_text().contains("Selected 1..2657 · 2,657 bp · GC "));
}

#[test]
fn chips_add_remove_and_suggest() {
    assert_eq!(names_in("ecori, HindIII; ecori bogus"), vec!["EcoRI", "HindIII"]);
    let mut c = EnzymeChips::default();
    c.input = "eco".into();
    assert!(suggestions(&c.input, &c.names).len() == 8 && suggestions("eco", &[]).iter().all(|n| n.to_lowercase().contains("eco")));
    assert!(suggestions("zzzz", &[]).is_empty());
    c.input = "ecori".into();
    assert!(c.enter() && c.names == vec!["EcoRI"] && c.input.is_empty());
    c.input = "hindi".into();
    assert!(c.enter(), "the first suggestion is taken");
    assert_eq!(c.names.len(), 2);
    assert!(c.backspace() && c.names == vec!["EcoRI"]);
    assert!(!c.backspace() || c.names.is_empty());
    assert!(!c.remove("EcoRI"));
    assert!(!c.add("not an enzyme") && c.names.is_empty());
}

#[test]
fn site_picker_holds_two() {
    let doc = example();
    let mut p = SitePicker::new(&doc, &[], None);
    assert!(!p.sites.is_empty() && p.sites.iter().all(|s| s.count <= 2));
    assert!(p.labelled().is_empty());
    assert_eq!(p.toggle("EcoRI"), vec!["EcoRI"]);
    assert_eq!(p.toggle("HindIII"), vec!["EcoRI", "HindIII"]);
    assert_eq!(p.toggle("XbaI"), vec!["HindIII", "XbaI"], "a third click drops the oldest");
    assert_eq!(p.toggle("XbaI"), vec!["HindIII"]);
    assert_eq!(p.marked(), vec![1152]);
}

#[test]
fn fragment_strip_stacks_names_and_wraps() {
    let spec = Spec { name: "x".into(), length: 1000, circular: true, color: Color32::GRAY, pieces: vec![
        Piece { from: 100, to: 300, used: true, left: vec!["EcoRI".into()], right: vec!["HindIII".into()] },
        Piece { from: 300, to: 100, used: false, left: vec!["HindIII".into()], right: vec!["EcoRI".into()] },
        Piece { from: 305, to: 310, used: false, left: vec!["Close1".into()], right: vec![] },
    ] };
    let p = plan(&spec);
    assert_eq!(p.rects.len(), 4, "the piece over the end is drawn as two bars");
    assert_eq!(p.cuts.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["EcoRI", "HindIII", "Close1"]);
    assert_eq!(p.cuts[0].tier, 0);
    assert_eq!(p.cuts[2].tier, 1, "a name too close to the last goes up a tier");
    assert_eq!(p.top, 16.0);
}

#[test]
fn feature_detect_finds_and_adds() {
    let mut m = model();
    let mut fd = FeatureDetect::default();
    fd.detect(&m.doc);
    let r = fd.results.clone().unwrap();
    // every new library match starts ticked, ORFs never do
    assert!(r.iter().enumerate().all(|(i, x)| fd.picked.contains(&i) == (!x.existing && !x.orf)));
    fd.orfs = true; fd.min_codons = 30;
    fd.detect(&m.doc);
    assert!(fd.results.as_ref().unwrap().iter().any(|x| x.orf));
    fd.select_all_new();
    let before = m.doc.features.len();
    let add = fd.features_to_add();
    let k = add.len();
    m.add_features(add, "Changed annotations");
    assert_eq!(m.doc.features.len(), before + k);
    assert_eq!(FeatureDetect::added_message(1), "Added 1 annotation.");
    assert_eq!(FeatureDetect::added_message(2), "Added 2 annotations.");
}

#[test]
fn record_picker_rules() {
    let recs = vec![Record { name: "alpha".into(), length: 100 }, Record { name: "beta".into(), length: 2_500_000 }, Record { name: "gamma".into(), length: 10 }];
    let mut p = RecordPicker::new("f.fa", recs, false);
    assert_eq!(p.help_text(), "f.fa holds 3 records. Tick the ones to open; each opens in its own tab.");
    assert_eq!(p.count_text(), "1 record ticked");
    assert_eq!(p.try_open(), Some(Picked { indices: vec![0], window: None }));
    p.find = "A".into();
    assert_eq!(p.shown(), vec![0, 1, 2]);
    p.find = "gam".into();
    assert_eq!(p.shown(), vec![2]);
    p.tick_all_shown();
    assert_eq!(p.count_text(), "2 records ticked");
    p.clear();
    assert!(p.try_open().is_none());
    // one long record offers a stretch, starting at the first million
    p.tick(1, true);
    assert!(p.long_one().is_some() && p.to == LONG.to_string());
    p.use_window = true;
    p.from = "10".into(); p.to = "20".into();
    assert_eq!(p.try_open(), Some(Picked { indices: vec![1], window: Some((9, 20)) }));
    p.to = "3000000".into();
    assert!(p.try_open().is_none());
    assert_eq!(p.count_text(), "The stretch must lie between base 1 and base 2,500,000, with the end not before the start.");
    let a = MoleculeAsk::new("seq1", "ACDEFG", "f.fa");
    assert_eq!(a.sentence(), ("seq1 (from f.fa) is too short to tell: ".to_string(), "ACDEFG".to_string(), false));
}

#[test]
fn view_wiring() {
    use clonebio_app::View;
    let mut v = WorkbenchView::new(Some(example()));
    assert_eq!((v.title().as_str(), v.meta().as_str(), v.layout), ("synPUC", "2,657 bp", 1));
    // a tab opens the dock, the same tab again closes it
    v.click_tab(Tab::Digest);
    assert!(v.dock_open && v.tab == Tab::Digest);
    v.click_tab(Tab::Digest);
    assert!(!v.dock_open);
    v.click_tab(Tab::Features);
    v.click_tab(Tab::History);
    assert!(v.dock_open && v.tab == Tab::History);
    // Find from a layout showing only the map switches to both
    v.set_layout(0);
    v.find();
    assert_eq!(v.layout, 1);
    // Find known features opens the Features tab and runs
    v.detect_features();
    assert!(v.tab == Tab::Features);
    // a protein has no map and no DNA tabs
    let prot = clonebio_core::formats::make_doc(clonebio_core::formats::DocParts { name: Some("p".into()), molecule: Some("protein".into()), seq: Some("MKV".into()), ..Default::default() });
    let p = WorkbenchView::new(Some(prot));
    assert_eq!(p.layout, 2);
    assert_eq!(Tab::all(false), vec![Tab::Features, Tab::History, Tab::Protein]);
    assert_eq!(p.meta(), "3 aa");
}

#[test]
fn context_actions_ask_for_dialogs() {
    use clonebio_app::views::workbench::Request;
    let mut v = WorkbenchView::new(Some(example()));
    v.model.digest.enzymes = vec!["EcoRI".into()];
    assert!(v.take_requests().is_empty());
    v.requests.push(Request::NewAnnotation);
    assert_eq!(v.take_requests(), vec![Request::NewAnnotation]);
    assert!(v.take_requests().is_empty());
}

// ── figure export (workbench.js figureFor / "Save map as SVG…", "Save rows as PDF…") and the History protocol card ──
use clonebio_app::views::workbench::{prefs, Request};

#[test]
fn saving_the_map_and_the_rows_hands_the_glue_a_real_file() {
    let mut w = WorkbenchView::new(Some(example()));
    w.export_figure(true, "svg");
    w.export_figure(true, "pdf");
    w.export_figure(false, "svg");
    w.export_figure(false, "pdf");
    let reqs = w.take_requests();
    let files: Vec<(&String, &Vec<u8>, &String)> = reqs.iter().filter_map(|r| if let Request::SaveFile { name, bytes, ext } = r { Some((name, bytes, ext)) } else { None }).collect();
    assert_eq!(files.len(), 4);
    assert!(files[0].1.starts_with(b"<?xml") || files[0].1.starts_with(b"<svg"));
    assert!(files[0].0.ends_with("-map") && files[0].2 == "svg");
    assert!(files[1].1.starts_with(b"%PDF") && files[1].2 == "pdf");
    assert!(files[2].0.ends_with("-rows") && files[2].2 == "svg");
    assert!(files[3].1.starts_with(b"%PDF"));
}

#[test]
fn layout_choices_round_trip() {
    use clonebio_app::views::workbench::Display;
    let mut d = Display::default();
    d.map_above = true; d.palette = 1; d.per_row = "80".into(); d.spaced = false;
    let snap = prefs::snapshot(2, 0.55, Some(300.0), &d);
    let (mut l, mut sp, mut dh, mut d2) = (1usize, 0.42f32, None, Display::default());
    prefs::apply(&snap, &mut l, &mut sp, &mut dh, &mut d2, true, true);
    assert_eq!((l, sp, dh), (2, 0.55, Some(300.0)));
    assert!(d2.map_above && !d2.spaced && d2.palette == 1 && d2.per_row == "80");
    // a protein or an empty sequence keeps the layout it must have
    let (mut l, mut sp, mut dh, mut d3) = (2usize, 0.42f32, None, Display::default());
    prefs::apply(&snap_with_layout(0), &mut l, &mut sp, &mut dh, &mut d3, false, true);
    assert_eq!(l, 2);
}
fn snap_with_layout(l: usize) -> serde_json::Value { prefs::snapshot(l, 0.5, None, &clonebio_app::views::workbench::Display::default()) }

#[test]
fn the_map_saves_as_a_real_png() {
    let mut w = WorkbenchView::new(Some(example()));
    w.export_figure(true, "png");
    let reqs = w.take_requests();
    let Some(Request::SaveFile { bytes, ext, .. }) = reqs.into_iter().find(|r| matches!(r, Request::SaveFile { .. })) else { panic!("no file") };
    assert_eq!(ext, "png");
    if let Ok(p) = std::env::var("CB_PNG_OUT") { std::fs::write(p, &bytes).unwrap(); }
    let img = image::load_from_memory(&bytes).expect("a PNG that decodes").to_rgb8();
    assert!(img.width() > 400 && img.height() > 400);
    // it has drawn something: not all white, and the corners are the white page
    assert_eq!(img.get_pixel(0, 0).0, [255, 255, 255]);
    let dark = img.pixels().filter(|p| p.0[0] < 200).count();
    assert!(dark > 2000, "{dark} drawn pixels");
    // anti-aliased: more than a few distinct greys on the edges
    let tones: std::collections::HashSet<[u8; 3]> = img.pixels().map(|p| p.0).collect();
    assert!(tones.len() > 40, "{} tones", tones.len());
}

// ── aligned reads under the sequence (workbench.js addAligned / pushTracks) ──
#[test]
fn reads_line_up_under_the_sequence_and_go_when_it_changes() {
    let doc = example();
    let seq = doc.seq.clone();
    let read: String = seq[200..320].to_string();
    // a read with one base changed, and the reverse complement of another stretch
    let mut changed: Vec<char> = seq[400..520].chars().collect();
    changed[60] = if changed[60] == 'A' { 'C' } else { 'A' };
    let changed: String = changed.into_iter().collect();
    let rc = clonebio_core::dna::reverse_complement(&seq[600..720]);
    let mut w = WorkbenchView::new(Some(doc));
    let added = w.show_reads(&[("r1".into(), read), ("r2".into(), changed), ("r3".into(), rc)]);
    assert_eq!(added, 3);
    assert!(w.model.reads[0].track.mismatches == 0 && w.model.reads[0].track.covered == [200, 320]);
    assert_eq!(w.model.reads[1].track.mismatches, 1);
    assert!(w.model.reads[2].reversed, "the read was on the other strand");
    assert_eq!(w.model.visible_reads().len(), 3);
    w.model.reads[1].visible = false;
    assert_eq!(w.model.visible_reads().len(), 2);
    // an edit makes the old alignment meaningless
    w.model.doc.seq.push('A');
    assert!(w.model.drop_stale_reads());
    assert!(w.model.reads.is_empty());
}

#[test]
fn custom_enzyme_lists_come_from_the_settings_and_drive_the_menu() {
    use clonebio_app::views::workbench::lists;
    let settings = serde_json::json!({ "settings": { "enzymeLists": [{ "id": "x", "name": "Mine", "enzymes": ["EcoRI", "HindIII", "NotAnEnzyme"] }], "hiddenLists": ["neb"] } });
    let (l, h) = lists::read(&settings);
    assert_eq!(l.len(), 1);
    assert_eq!(lists::lists_value(&l), settings["settings"]["enzymeLists"]);
    let mut m = model();
    m.custom_lists = l; m.hidden_lists = h;
    let offered = m.offered();
    assert!(offered.iter().any(|o| o.0 == "list:x" && o.1 == "Mine (mine)"));
    assert!(!offered.iter().any(|o| o.0 == "neb"), "a built-in list that is switched off is not offered");
    m.set_filter("list:x");
    let names: Vec<String> = m.base_enzymes().iter().map(|r| r.enzyme.name.clone()).collect();
    assert_eq!(names, vec!["EcoRI".to_string(), "HindIII".to_string()], "unknown names are dropped, order kept");
}
