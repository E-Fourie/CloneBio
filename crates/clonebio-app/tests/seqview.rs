//! Non-visual tests of the sequence workbench logic: what keys, clicks and windows do to the document and the selection.
//! Ports the intent of `main:test/e2e` scenarios about typing, deleting, undo and annotation editing.
use clonebio_app::views::seqview::dialogs::{FeatureDialog, InsertDialog};
use clonebio_app::views::seqview::editor::{insert_where, Editor, PlanKind, Range};
use clonebio_app::views::seqview::map_view::{cap_note, capped};
use clonebio_app::views::seqview::sequence_view::{grouped, per_row_for};
use clonebio_app::views::seqview::Site;
use clonebio_core::formats::{make_doc, DocParts};

fn plasmid() -> Editor {
    let seq = "ATGGCGGTAACTCTCAACAATCAGAGACTCGTGAAAGAGA".repeat(5);
    let mut doc = make_doc(DocParts { name: Some("t".into()), seq: Some(seq), circular: true, ..Default::default() });
    doc.features.push(serde_json::from_value(serde_json::json!({"id": 1, "type": "CDS", "name": "orf", "strand": 1, "color": "#aabbcc",
        "locations": [{"from": 0, "to": 30, "strand": 1}], "qualifiers": {}})).unwrap());
    Editor::new(&doc)
}

#[test]
fn typing_is_checked_then_applied_and_undone() {
    let mut e = plasmid();
    assert!(e.plan_insert("A", true).is_err(), "no cursor yet: tell the person to click");
    e.set_sel(Some(Range { from: 40, to: 40 }));
    let plan = e.plan_insert("a c g 1", true).unwrap().unwrap();
    assert_eq!(plan.text, "ACG");
    assert_eq!(plan.kind, PlanKind::Insert);
    assert_eq!(e.describe(&plan).title, "Insert 3 bases");
    e.apply_plan(&plan).unwrap();
    assert_eq!(e.n(), 203);
    assert_eq!(e.sel, Some(Range { from: 43, to: 43 }), "the cursor stands after the new bases");
    assert!(e.undo());
    assert_eq!(e.n(), 200);
    assert_eq!(e.sel, Some(Range { from: 40, to: 40 }));
    assert!(e.redo());
    assert_eq!(e.n(), 203);
}

#[test]
fn rejected_letters_are_named() {
    let mut e = plasmid();
    e.set_sel(Some(Range { from: 0, to: 0 }));
    let err = e.plan_insert("AXZ", false).unwrap_err();
    assert_eq!(err, "Not inserted: X, Z is not a DNA code. Use A, C, G, T or an ambiguity code such as N.");
}

#[test]
fn delete_and_backspace_choose_the_right_bases() {
    let mut e = plasmid();
    e.set_sel(Some(Range { from: 10, to: 10 }));
    let p = e.plan_delete(-1).unwrap().unwrap();
    assert_eq!((p.from, p.to), (9, 10));
    let p = e.plan_delete(1).unwrap().unwrap();
    assert_eq!((p.from, p.to), (10, 11));
    e.set_sel(Some(Range { from: 0, to: 0 }));
    assert!(e.plan_delete(-1).unwrap().is_none(), "nothing before the start");
    e.set_sel(Some(Range { from: 5, to: 9 }));
    let p = e.plan_delete(1).unwrap().unwrap();
    assert_eq!((p.from, p.to), (5, 9), "a selection is deleted whole");
    e.set_sel(None);
    assert_eq!(e.plan_delete(1).unwrap_err(), "Click in the sequence first.");
}

#[test]
fn the_check_window_follows_more_keys() {
    let mut e = plasmid();
    e.set_sel(Some(Range { from: 40, to: 40 }));
    let plan = e.plan_insert("A", true).unwrap().unwrap();
    let plan = e.adjust_plan("C", &plan).unwrap().unwrap();
    assert_eq!(plan.text, "AC");
    assert_eq!(e.adjust_plan("J", &plan).unwrap_err(), "J is not valid here.");
    let plan = e.adjust_plan("Backspace", &plan).unwrap().unwrap();
    assert_eq!(plan.text, "A");
    // a pasted (not typed) edit does not grow with keys
    let pasted = e.plan_insert("AC", false).unwrap().unwrap();
    assert!(e.adjust_plan("G", &pasted).unwrap().is_none());
    // a one-base Backspace delete reaches one base further back, Delete one further on
    e.set_sel(Some(Range { from: 10, to: 10 }));
    let d = e.plan_delete(-1).unwrap().unwrap();
    assert_eq!(e.adjust_plan("Backspace", &d).unwrap().unwrap().from, 8);
    let d = e.plan_delete(1).unwrap().unwrap();
    assert_eq!(e.adjust_plan("Delete", &d).unwrap().unwrap().to, 12);
}

#[test]
fn deleting_inside_a_cds_warns_about_the_frame() {
    let mut e = plasmid();
    e.set_sel(Some(Range { from: 3, to: 5 }));
    let plan = e.plan_delete(0).unwrap().unwrap();
    let d = e.describe(&plan);
    assert_eq!(d.title, "Delete 2 bases");
    let text: Vec<String> = d.annotations.iter().map(|(s, _)| s.iter().map(|x| x.text.clone()).collect::<String>()).collect();
    assert_eq!(text[0], "orf (CDS) changes from 30 to 28 bp.");
    assert_eq!(text[1], "Reading frame of orf: a change of 2 bases puts it OUT of frame (frameshift).");
}

#[test]
fn nothing_to_change_is_blocked() {
    let e = plasmid();
    let plan = clonebio_app::views::seqview::editor::Plan { kind: PlanKind::Insert, from: 3, to: 3, text: String::new(), typed: true, dir: 0, features: vec![] };
    let d = e.describe(&plan);
    assert!(d.blocked);
    assert_eq!(d.title, "Nothing to change");
    assert_eq!(d.note.as_deref(), Some("Type bases to insert, or press Esc to cancel."));
}

#[test]
fn cursor_movement_and_shift_selection() {
    let mut e = plasmid();
    e.set_sel(Some(Range { from: 10, to: 10 }));
    e.key_move("ArrowRight", false, 60);
    assert_eq!(e.sel, Some(Range { from: 11, to: 11 }));
    e.key_move("ArrowLeft", true, 60);
    e.key_move("ArrowLeft", true, 60);
    assert_eq!(e.sel, Some(Range { from: 9, to: 11 }));
    assert!(e.focus_at_start, "the moving end is the left one");
    e.key_move("ArrowRight", true, 60);
    assert_eq!(e.sel, Some(Range { from: 10, to: 11 }));
    // an arrow without Shift collapses to the end it points toward
    e.set_sel(Some(Range { from: 20, to: 30 }));
    e.key_move("ArrowLeft", false, 60);
    assert_eq!(e.sel, Some(Range { from: 20, to: 20 }));
    e.key_move("End", false, 60);
    assert_eq!(e.sel, Some(Range { from: 60, to: 60 }));
    e.key_move("Home", false, 60);
    assert_eq!(e.sel, Some(Range { from: 60, to: 60 }), "60 is already the start of the second line");
    e.set_sel(Some(Range { from: 75, to: 75 }));
    e.key_move("Home", false, 60);
    assert_eq!(e.sel, Some(Range { from: 60, to: 60 }));
    e.set_sel(Some(Range { from: 30, to: 30 }));
    e.key_move("Home", false, 60);
    assert_eq!(e.sel, Some(Range { from: 0, to: 0 }));
    e.key_move("ArrowUp", false, 60);
    assert_eq!(e.sel, Some(Range { from: 0, to: 0 }), "clamped at the start");
    e.select_all();
    assert_eq!(e.sel, Some(Range { from: 0, to: 200 }));
}

#[test]
fn annotation_window_saves_checks_and_deletes() {
    let mut e = plasmid();
    let f = e.feature(1).unwrap().clone();
    let mut d = FeatureDialog::new(&f, 200, true, false);
    let c = d.commit().unwrap();
    assert_eq!((c.name.as_str(), c.type_.as_str(), c.strand, c.locations.clone()), ("orf", "CDS", 1, vec![(0, 30)]));
    assert_eq!(c.color, "#aabbcc", "an untouched colour is left as it was");
    e.save_feature(Some(1), &clonebio_app::views::seqview::editor::FeatureChanges { name: "orf2".into(), locations: vec![(0, 30), (60, 90)], note: "hi\nthere".into(), ..c }).unwrap();
    let g = e.feature(1).unwrap();
    assert_eq!(g.name.as_deref(), Some("orf2"));
    assert_eq!(g.locations.len(), 2);
    assert_eq!(g.qualifiers["note"], serde_json::json!(["hi", "there"]));
    assert!(e.undo());
    assert_eq!(e.feature(1).unwrap().name.as_deref(), Some("orf"));
    e.delete_feature(1).unwrap();
    assert!(e.feature(1).is_none());
}

#[test]
fn annotation_window_rejects_bad_positions() {
    let e = plasmid();
    let f = e.feature(1).unwrap().clone();
    // overlapping parts: the sentence of the JS
    let mut g = f.clone();
    g.locations = vec![clonebio_core::edit::Location::new(0, 30, 1), clonebio_core::edit::Location::new(10, 40, 1)];
    let mut d = FeatureDialog::new(&g, 200, true, false);
    assert!(d.commit().is_none());
    // a linear sequence cannot run over the origin
    let mut h = f.clone();
    h.locations = vec![clonebio_core::edit::Location::new(150, 20, 1)];
    let mut d2 = FeatureDialog::new(&h, 200, false, false);
    assert!(d2.commit().is_none());
    let _ = d;
}

#[test]
fn new_annotation_gets_an_id_and_a_colour() {
    let mut e = plasmid();
    let f = clonebio_core::edit::Feature { name: Some("x".into()), type_: Some("promoter".into()), strand: Some(1), locations: vec![clonebio_core::edit::Location::new(100, 150, 1)], ..Default::default() };
    let mut d = FeatureDialog::new(&f, 200, true, true);
    let c = d.commit().unwrap();
    e.save_feature(None, &c).unwrap();
    let added = e.doc.features.last().unwrap();
    assert_eq!(added.id, Some(serde_json::json!(2)));
    assert_eq!(added.locations[0].from, 100);
    assert!(added.color.is_some());
}

#[test]
fn insert_window_text_and_banner() {
    let mut d = InsertDialog::new("At the very end".into(), false);
    assert_eq!(d.banner(), ("Nothing to insert yet".to_string(), false));
    d.text = "atg c 12 xx".into();
    assert_eq!(d.bases(), "ATGC");
    d.rc = true;
    assert_eq!(d.bases(), "GCAT");
    assert!(d.banner().0.starts_with("4 bp will be inserted · GC 50.0%"));
    d.n_mode = true;
    d.n_count = "7".into();
    assert_eq!(d.bases(), "NNNNNNN");
    let p = InsertDialog::new("x".into(), true);
    assert_eq!(p.bases(), "");
}

#[test]
fn where_sentences() {
    let e = plasmid();
    assert_eq!(insert_where(&e.doc, None), "At the very end");
    assert_eq!(insert_where(&e.doc, Some(Range { from: 0, to: 0 })), "At the very start");
    assert_eq!(insert_where(&e.doc, Some(Range { from: 1000 / 10, to: 100 })), "Between base 100 and 101");
    assert_eq!(insert_where(&e.doc, Some(Range { from: 10, to: 20 })), "In place of the selected 10 bp (11..20)");
}

#[test]
fn rows_grouping_and_width() {
    assert_eq!(grouped("ABCDEFGHIJKLMNOPQRSTUVWXYZ", 10), "ABCDEFGHIJ KLMNOPQRST UVWXYZ");
    assert_eq!(grouped("ABC", 0), "ABC");
    // 8.4 px letters in a 1000 px pane: whole groups of ten
    let per = per_row_for(1000.0, 8.4, 10, 0);
    assert_eq!(per % 10, 0);
    assert!(per >= 10);
    assert_eq!(per_row_for(1000.0, 8.4, 10, 25), 25);
}

#[test]
fn map_keeps_the_rarest_fifty_sites() {
    let sites: Vec<Site> = (0..80).map(|i| Site { name: format!("E{i}"), cut_top: i * 10, count: if i < 60 { 1 + (i as usize % 3) } else { 1 }, ..Default::default() }).collect();
    let (keep, was_capped) = capped(&sites);
    assert!(was_capped);
    assert_eq!(keep.len(), 50);
    assert!(keep.windows(2).all(|w| w[0] < w[1]), "kept in their original order");
    assert_eq!(keep.iter().filter(|&&i| sites[i].count == 1).count(), 40, "every unique cutter is kept before any other");
    assert_eq!(cap_note(true), "Top 50 sites shown; go to the Sequence view for all");
    assert_eq!(cap_note(false), "");
}

#[test]
fn undo_history_survives_several_edits() {
    let mut e = plasmid();
    for _ in 0..3 {
        e.set_sel(Some(Range { from: 0, to: 0 }));
        let p = e.plan_insert("G", true).unwrap().unwrap();
        e.apply_plan(&p).unwrap();
    }
    assert_eq!(e.n(), 203);
    assert!(e.dirty());
    assert!(e.undo() && e.undo() && e.undo());
    assert!(!e.undo());
    assert_eq!(e.n(), 200);
    assert!(!e.dirty());
}

// ── parity with workbench.js: copy with annotations, paste, the edit window's lists ──
// (main:test/e2e "copy-paste annotations": a copied stretch carries the annotations inside it; pasting over a stretch replaces those that were wholly inside it)

#[test]
fn copy_carries_annotations_and_paste_places_them() {
    let mut src = plasmid();
    src.set_sel(Some(Range { from: 0, to: 30 }));
    let c = src.copy_payload(false).unwrap();
    assert_eq!(c.text.len(), 30);
    assert_eq!(c.features.len(), 1);
    // paste into another sequence at base 10: the annotation comes with it, shifted
    let mut dst = plasmid();
    dst.set_sel(Some(Range { from: 10, to: 10 }));
    let plan = dst.plan_insert(&c.text, false).unwrap().unwrap();
    assert_eq!(plan.features.len(), 1, "what was copied here is recognised by its bases");
    let d = dst.describe(&plan);
    assert_eq!(d.lists.0.len(), 1, "Annotations that come with it");
    assert_eq!(d.lists.0[0].0[0].text, "orf");
    dst.apply_plan(&plan).unwrap();
    let placed: Vec<_> = dst.doc.features.iter().filter(|f| f.name.as_deref() == Some("orf")).collect();
    assert_eq!(placed.len(), 2);
    assert!(placed.iter().any(|f| f.locations[0].from == 10 && f.locations[0].to == 40));
    // typed bases never bring annotations
    dst.set_sel(Some(Range { from: 0, to: 0 }));
    assert!(dst.plan_insert(&c.text, true).unwrap().unwrap().features.is_empty());
}

#[test]
fn pasting_over_a_stretch_replaces_annotations_inside_it() {
    let mut src = plasmid();
    src.set_sel(Some(Range { from: 0, to: 30 }));
    let c = src.copy_payload(false).unwrap();
    let mut dst = plasmid();
    dst.set_sel(Some(Range { from: 0, to: 30 }));
    let plan = dst.plan_insert(&c.text, false).unwrap().unwrap();
    dst.apply_plan(&plan).unwrap();
    assert_eq!(dst.doc.features.iter().filter(|f| f.name.as_deref() == Some("orf")).count(), 1, "the old one was inside the replaced stretch");
}

#[test]
fn edit_window_lists_the_restriction_sites_that_change() {
    let mut doc = make_doc(DocParts { name: Some("t".into()), seq: Some(format!("{}GAATTC{}", "ACCA".repeat(10), "ACCA".repeat(10))), circular: true, ..Default::default() });
    doc.features.clear();
    let mut e = Editor::new(&doc);
    let eco = clonebio_core::enzymes::by_name("EcoRI").unwrap();
    e.shown = vec![(eco, 1)];
    e.set_sel(Some(Range { from: 42, to: 44 }));
    let plan = e.plan_delete(0).unwrap().unwrap();
    let d = e.describe(&plan);
    assert_eq!(d.lists.1.len(), 1);
    assert_eq!(d.lists.1[0].0[0].text, "EcoRI: 1 site → 0 sites (unique site lost)");
    // an edit elsewhere changes nothing
    e.set_sel(Some(Range { from: 0, to: 2 }));
    let plan = e.plan_delete(0).unwrap().unwrap();
    assert!(e.describe(&plan).lists.1.is_empty());
}

#[test]
fn a_short_in_frame_stretch_between_two_genes_is_translated_as_a_linker() {
    use clonebio_app::views::seqview::sequence_view::linker_features;
    let seq = "ATGGCT".repeat(30);
    let mk = |id: i64, from: i64, to: i64| serde_json::from_value(serde_json::json!({"id": id, "type": "CDS", "name": format!("g{id}"), "strand": 1, "locations": [{"from": from, "to": to, "strand": 1}], "qualifiers": {}})).unwrap();
    let mut doc = make_doc(DocParts { name: Some("t".into()), seq: Some(seq.clone()), ..Default::default() });
    doc.features = vec![mk(1, 0, 30), mk(2, 45, 75), mk(3, 201, 207)];
    let e = Editor::new(&doc);
    let (links, _) = linker_features(&e.doc);
    assert_eq!(links.len(), 1, "gap of 15 between g1 and g2 is in frame; g3 is too far away");
    assert_eq!((links[0].locations[0].from, links[0].locations[0].to), (30, 45));
    // a gap that is not a multiple of three is not a linker
    doc.features = vec![mk(1, 0, 30), mk(2, 46, 76)];
    assert!(linker_features(&Editor::new(&doc).doc).0.is_empty());
    // a codon split across the two parts of one annotation has a narrow band
    let mut doc = make_doc(DocParts { name: Some("t".into()), seq: Some(seq), ..Default::default() });
    doc.features = vec![serde_json::from_value(serde_json::json!({"id": 7, "type": "CDS", "name": "spl", "strand": 1, "locations": [{"from": 0, "to": 4, "strand": 1}, {"from": 10, "to": 18, "strand": 1}], "qualifiers": {}})).unwrap()];
    let (_, split) = linker_features(&Editor::new(&doc).doc);
    assert!(split.contains(&(7, 1)), "second codon is bases 3,4 and 10");
}

// ── the selection on the map (`drawSelection` of map-view.js) ─────────────────────────────────────────────────────────────────

/// The live map reports the same geometry the JS keeps in `state.geo`, so a click and the selection use the figures it drew with.
#[test]
fn the_live_map_reports_its_geometry() {
    use clonebio_app::views::seqview::live_map::{live_scene, LiveGeo};
    let e = plasmid();
    let doc: clonebio_core::figures::Doc = serde_json::from_value(serde_json::to_value(e.to_doc()).unwrap()).unwrap();
    match live_scene(&doc, &[], "standard", 900.0).geo {
        LiveGeo::Ring { cx, cy, r, n, .. } => { assert_eq!((cx, cy, r), (350.0, 358.0, 172.0)); assert_eq!(n, 200.0) }
        g => panic!("a circular sequence must draw a ring, not {g:?}"),
    }
    let mut lin = doc.clone();
    lin.circular = false;
    match live_scene(&lin, &[], "standard", 900.0).geo {
        LiveGeo::Bar { m, span, n, base, h } => { assert_eq!((m, span, n), (56.0, 788.0, 200.0)); assert!(base > 44.0 && h > base, "{base} {h}") }
        g => panic!("a linear sequence must draw a bar, not {g:?}"),
    }
}

/// A selection on the ring is an arc band: every point of it hugs the backbone between `R - 40` and `R + 90`, whatever its length.
/// (It used to be filled as if its outline were convex, which drew a wedge with a straight chord right across the map.)
#[test]
fn a_selection_on_the_ring_is_an_arc_band() {
    use clonebio_app::views::seqview::scene_paint::arc_band;
    let (cx, cy, r) = (350.0f64, 358.0f64, 172.0f64);
    let (r1, r2) = (r - 40.0, r + 90.0);
    let tau = std::f64::consts::TAU;
    // a few bases, most of the plasmid, and the awkward ones either side of half a turn
    for &(a, b) in &[(0.0, 0.02), (0.0, 1.0), (0.0, tau * 0.49), (0.0, tau * 0.51), (0.0, tau * 0.86), (1.5, 1.5 + tau * 0.95)] {
        let (outer, inner) = arc_band(cx, cy, r1, r2, a, b, 7.0);
        assert!(outer.len() > 8 && inner.len() > 8);
        let rad = |p: &(f64, f64)| ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt();
        for p in outer.iter().chain(inner.iter()) {
            let d = rad(p);
            assert!(d >= r1 - 0.01 && d <= r2 + 0.01, "a point {d:.1} from the centre is outside the band {r1}..{r2} (selection {a}..{b})");
        }
        // the ends are the full thickness but for the rounding, which shrinks on a very short selection
        let k = 7.0f64.min((b - a) * r1 / 2.0);
        assert!((rad(&outer[0]) - (r2 - k)).abs() < 0.01 && (rad(&inner[0]) - (r1 + k)).abs() < 0.01, "ends at {} and {}", rad(&outer[0]), rad(&inner[0]));
        let mid = outer[outer.len() / 2];
        assert!((rad(&mid) - r2).abs() < 0.01, "the outer edge runs along R + 90");
        // both chains run the same way round, so the fill between them is a band and never crosses itself
        let ang = |p: &(f64, f64)| { let mut t = (p.0 - cx).atan2(-(p.1 - cy)); while t < a - 0.001 { t += tau } t };
        for ch in [&outer, &inner] { for w in ch.windows(2) { assert!(ang(&w[1]) >= ang(&w[0]) - 1e-6, "the chain turns back on itself") } }
    }
}

/// The corner rounding never eats the shape: a one-base selection is still a wedge of the full thickness.
#[test]
fn a_tiny_selection_still_draws() {
    use clonebio_app::views::seqview::scene_paint::arc_band;
    let (outer, inner) = clonebio_app::views::seqview::scene_paint::arc_band(350.0, 358.0, 132.0, 262.0, 1.0, 1.0005, 7.0);
    let _ = arc_band;
    assert!(outer.len() >= 2 && inner.len() >= 2);
    for p in outer.iter().chain(inner.iter()) {
        assert!(p.0.is_finite() && p.1.is_finite(), "no NaN when the sweep is shorter than the corner");
    }
}

/// The annotation window's positions: what is typed is pulled back to the sequence, written into the box, and a box that holds
/// no number is explained rather than saved.
#[test]
fn annotation_window_tidies_the_positions_it_is_given() {
    let e = plasmid();
    let f = e.feature(1).unwrap().clone();
    let mut d = FeatureDialog::new(&f, 200, true, false);
    assert_eq!(d.parts(), vec![("1".to_string(), "30".to_string())], "the boxes count from 1");
    d.set_part(0, "5", "5000");
    let c = d.commit().expect("a position past the end is pulled back, not refused");
    assert_eq!(c.locations, vec![(4, 200)]);
    assert_eq!(d.parts(), vec![("5".to_string(), "200".to_string())], "and the box shows what was saved");
    assert_eq!(d.error(), "");
    d.set_part(0, "", "30");
    assert!(d.commit().is_none());
    assert_eq!(d.error(), "The positions must be between 1 and 200.");
    d.set_part(0, "1", "30");
    assert!(d.commit().is_some());
    assert_eq!(d.error(), "", "the complaint goes away once it is put right");
}

/// The colour: untouched it stays as the file had it; picked from the palette (or typed) it is saved. The palette offers the
/// pastel colour of every feature type, each once.
#[test]
fn annotation_window_colours() {
    use clonebio_app::views::seqview::dialogs::palette_swatches;
    let e = plasmid();
    let f = e.feature(1).unwrap().clone();
    let mut d = FeatureDialog::new(&f, 200, true, false);
    assert_eq!(d.colour_text(), "#aabbcc");
    assert_eq!(d.commit().unwrap().color, "#aabbcc", "an untouched colour is left as it was");
    assert!(!d.set_colour("rouge"), "nonsense is not a colour");
    assert!(d.set_colour("#a9d6f5"));
    assert_eq!(d.commit().unwrap().color, "#a9d6f5");
    let sw = palette_swatches();
    assert!(sw.len() >= 14);
    assert_eq!(sw.iter().find(|(t, _)| *t == "CDS").map(|(_, c)| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())), Some("#a9d6f5".into()));
    let mut seen: Vec<String> = sw.iter().map(|(_, c)| format!("{:?}", c)).collect();
    seen.sort(); seen.dedup();
    assert_eq!(seen.len(), sw.len(), "no colour is offered twice");
}

#[test]
fn a_selection_across_the_origin_copies_deletes_and_describes_itself() {
    let mut e = plasmid();                       // 200 bp, circular
    let before = e.doc.seq.clone();
    e.set_sel(Some(Range { from: 190, to: 10 }));
    let want = format!("{}{}", &before[190..], &before[..10]);
    assert_eq!(e.selected_text(false).as_deref(), Some(want.as_str()), "copy takes the tail then the head");
    assert!(insert_where(&e.doc, e.sel).starts_with("In place of the selected 20 bp"));
    let p = e.plan_delete(0).unwrap().unwrap();
    e.apply_plan(&p).unwrap();
    assert_eq!(e.doc.seq, before[10..190].to_string(), "both ends are cut");
    assert!(e.undo());
    assert_eq!(e.doc.seq, before);
    // typing over it replaces the same twenty bases
    e.set_sel(Some(Range { from: 190, to: 10 }));
    let p = e.plan_insert("GG", true).unwrap().unwrap();
    e.apply_plan(&p).unwrap();
    assert_eq!(e.doc.seq, format!("{}GG", &before[10..190]));
}
