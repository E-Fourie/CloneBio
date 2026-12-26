//! The viewer's non-GL logic: the command language, scene building, session files, record ids. Fixtures come from the core crate.
use clonebio_app::views::structure::{cmd::{FetchSource, Request}, scene::*, structure_ids, StructureView};
use clonebio_app::view::View;
use clonebio_core::formats::{make_doc, DocParts};

fn fx(n: &str) -> Vec<u8> { std::fs::read(format!("{}/../clonebio-core/tests/fixtures/structure/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
fn view(files: &[&str]) -> StructureView { let mut v = StructureView::new(); for f in files { v.load_bytes(f, &fx(f)).unwrap(); } v }
fn n(v: &StructureView, q: &str) -> usize { Session::count(&v.sess.select(q).unwrap()) }

#[test]
fn defaults_follow_viewer_habits() {
    let v = view(&["1HSG.pdb"]);
    let o = &v.sess.objs[0];
    // protein = cartoon, ligand = sticks, water hidden
    assert_eq!(o.reps.iter().filter(|r| **r & R_CARTOON != 0).count(), 1514);
    assert_eq!(o.reps.iter().filter(|r| **r & R_STICKS != 0).count(), 45);
    assert_eq!(o.reps.iter().filter(|r| **r == 0).count(), 127);
    assert!(o.ss_from_file);
}

#[test]
fn show_hide_color_select() {
    let mut v = view(&["1CRN.pdb"]);
    v.sess.exec("show sticks, resn CYS").unwrap();
    assert_eq!(v.sess.objs[0].reps.iter().filter(|r| **r & R_STICKS != 0).count(), n(&v, "resn CYS"));
    v.sess.exec("hide sticks, all").unwrap();
    assert_eq!(v.sess.objs[0].reps.iter().filter(|r| **r & R_STICKS != 0).count(), 0);
    v.sess.exec("color red, resn CYS").unwrap();
    let red = parse_color("red").unwrap();
    assert!(v.sess.objs[0].atoms().iter().enumerate().filter(|(_, a)| a.res_name == "CYS").all(|(i, _)| v.sess.objs[0].col[i] == red));
    v.sess.exec("select cys, resn CYS").unwrap();
    assert_eq!(v.sess.sels["cys"][0].iter().filter(|b| **b).count(), n(&v, "resn CYS"));
    assert_eq!(n(&v, "cys and name SG"), 6);
    assert!(v.sess.exec("color notacolour").is_err());
    assert!(v.sess.exec("show nonsense").is_err());
    assert!(v.sess.exec("frobnicate").is_err());
    v.sess.exec("color ss").unwrap();
    v.sess.exec("color rainbow").unwrap();
    v.sess.exec("color hydro, polymer").unwrap();
    // set / bg_color
    v.sess.exec("bg_color white").unwrap();
    assert_eq!(v.sess.settings.bg, [1.0, 1.0, 1.0]);
    v.sess.exec("set stick_radius, 0.3").unwrap();
    assert_eq!(v.sess.settings.stick_radius, 0.3);
    assert!(v.sess.exec("set stick_radius, abc").is_err());
}

#[test]
fn measurements_match_geometry() {
    let mut v = view(&["1UBQ.pdb"]);
    let o = v.sess.exec("distance d1, /A/1/CA, /A/2/CA").unwrap();
    assert!(o.text.contains("3.8"), "{}", o.text); // consecutive CA atoms of a trans peptide are 3.8 A apart
    let a = v.sess.exec("angle /A/1/CA, /A/2/CA, /A/3/CA").unwrap();
    assert!(a.text.contains("degrees"));
    let d = v.sess.exec("dihedral /A/1/CA, /A/2/CA, /A/3/CA, /A/4/CA").unwrap();
    assert!(d.text.contains("dihedral"));
    assert_eq!(v.sess.measures.len(), 3);
    let m = v.sess.measures[0].clone();
    assert!((v.sess.measure_value(&m).unwrap() - 3.8).abs() < 0.1);
    assert!(v.sess.exec("distance d2, /A/1/CA, /A/999/CA").is_err());
    v.sess.exec("delete d1").unwrap();
    assert_eq!(v.sess.measures.len(), 2);
}

#[test]
fn labels_and_remove() {
    let mut v = view(&["1UBQ.pdb"]);
    v.sess.exec("label /A/5/CA, resn+resi").unwrap();
    assert!(v.sess.objs[0].labels.values().any(|t| t == "VAL5"));
    let before = v.sess.objs[0].n_atoms();
    v.sess.exec("remove solvent").unwrap();
    assert_eq!(v.sess.objs[0].n_atoms(), before - 58);
    assert_eq!(v.sess.objs[0].reps.len(), v.sess.objs[0].n_atoms());
    assert_eq!(v.sess.objs[0].col.len(), v.sess.objs[0].n_atoms());
}

#[test]
fn super_recovers_a_rigid_move() {
    let mut v = view(&["1UBQ.pdb"]);
    // a second copy, rotated and shifted by a known transform
    let mut s = clonebio_core::structure::parse(&String::from_utf8(fx("1UBQ.pdb")).unwrap()).unwrap();
    let rig = clonebio_core::structure::geom::Rigid::from_axis_angle([1.0, 2.0, 0.5], 55.0, [12.0, -7.0, 3.0]);
    for a in s.models[0].iter_mut() { a.pos = rig.apply(a.pos) }
    v.sess.add("moved", s, "test", "");
    let before = v.sess.coords_of("moved and name CA").unwrap();
    let ref_ca = v.sess.coords_of("1UBQ and name CA").unwrap();
    assert!(clonebio_core::structure::geom::rmsd_no_fit(&before, &ref_ca) > 5.0);
    let o = v.sess.exec("super moved, 1UBQ").unwrap();
    assert!(o.text.contains("RMS = 0.000"), "{}", o.text);
    let after = v.sess.coords_of("moved and name CA").unwrap();
    assert!(clonebio_core::structure::geom::rmsd_no_fit(&after, &ref_ca) < 1e-3);
    assert!(v.sess.exec("super moved, moved").is_err());
}

#[test]
fn requests_for_the_window() {
    let mut v = view(&["1CRN.pdb"]);
    assert_eq!(v.sess.exec("fetch 1ubq").unwrap().requests, vec![Request::Fetch { source: FetchSource::Pdb, id: "1ubq".into() }]);
    assert_eq!(v.sess.exec("fetch af:P69905").unwrap().requests, vec![Request::Fetch { source: FetchSource::AlphaFold, id: "P69905".into() }]);
    assert!(v.sess.exec("fetch ../../etc/passwd").is_err());
    assert_eq!(v.sess.exec("png out.png, 800, 600").unwrap().requests, vec![Request::Png { path: "out.png".into(), w: Some(800), h: Some(600) }]);
    assert!(matches!(v.sess.exec("save s.cbs").unwrap().requests[0], Request::SaveSession(_)));
    assert!(matches!(v.sess.exec("save s.pdb").unwrap().requests[0], Request::SavePdb(..)));
}

#[test]
fn geometry_build_counts() {
    let mut v = view(&["1HSG.pdb"]);
    v.sess.exec("show surface, chain A and polymer").unwrap();
    let g = v.sess.build_geom();
    assert_eq!(g.sticks.len() / 14, v.sess.objs[0].bonds.iter().filter(|(a, b)| v.sess.objs[0].reps[*a as usize] & R_STICKS != 0 && v.sess.objs[0].reps[*b as usize] & R_STICKS != 0).count());
    assert_eq!(g.spheres.len() / 7, 45); // sticks' atoms are rounded with spheres, nothing else is spheres
    assert!(g.mesh_i.len() > 30000 && g.mesh_i.len().is_multiple_of(3));
    assert!(g.surf_i.len() > 30000);
    for i in &g.mesh_i { assert!((*i as usize) < g.mesh_v.len() / 9); }
    for i in &g.surf_i { assert!((*i as usize) < g.surf_v.len() / 9); }
    // hiding everything leaves nothing to draw
    v.sess.exec("hide everything").unwrap();
    let g = v.sess.build_geom();
    assert!(g.mesh_i.is_empty() && g.surf_i.is_empty() && g.sticks.is_empty() && g.spheres.is_empty());
}

#[test]
fn picking_finds_the_atom_under_the_pointer() {
    let mut v = view(&["1CRN.pdb"]);
    v.sess.exec("hide everything").unwrap();
    v.sess.exec("show spheres").unwrap();
    let (w, h) = (800.0, 600.0);
    let o = &v.sess.objs[0];
    // project each of a few atoms and check that clicking there returns an atom at that place (the front-most one)
    for i in [0usize, 50, 120, 300] {
        let (x, y, d) = v.sess.cam.project(o.atoms()[i].pos, w, h).unwrap();
        let hit = v.sess.pick(x, y, w, h).unwrap();
        let hp = v.sess.objs[0].atoms()[hit.1].pos;
        let (hx, hy, hd) = v.sess.cam.project(hp, w, h).unwrap();
        assert!(hd <= d + 1e-6 && ((hx - x).powi(2) + (hy - y).powi(2)).sqrt() < 40.0);
    }
    assert!(v.sess.pick(2.0, 2.0, w, h).is_none());
}

#[test]
fn session_round_trip_keeps_coordinates_and_style() {
    let mut v = view(&["1HSG.pdb", "1CRN.pdb"]);
    v.sess.exec("color red, resn MK1").unwrap();
    v.sess.exec("show surface, 1CRN").unwrap();
    v.sess.exec("select lig, organic").unwrap();
    v.sess.exec("bg_color white").unwrap();
    v.sess.cam.orbit(0.4, 0.2);
    let path = std::env::temp_dir().join(format!("cb-session-{}.cbs", std::process::id()));
    v.save_session(&path).unwrap();
    let mut w = StructureView::new();
    w.load_session(&std::fs::read_to_string(&path).unwrap()).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(w.sess.objs.len(), 2);
    for k in 0..2 {
        assert_eq!(v.sess.objs[k].n_atoms(), w.sess.objs[k].n_atoms());
        assert_eq!(v.sess.objs[k].reps, w.sess.objs[k].reps);
        assert_eq!(v.sess.objs[k].col, w.sess.objs[k].col);
        for (a, b) in v.sess.objs[k].atoms().iter().zip(w.sess.objs[k].atoms()) { assert!(clonebio_core::structure::geom::distance(a.pos, b.pos) < 1e-3) }
    }
    assert!(w.sess.sels.contains_key("lig"));
    assert_eq!(w.sess.settings.bg, [1.0, 1.0, 1.0]);
    assert!((w.sess.cam.rot[0][2] - v.sess.cam.rot[0][2]).abs() < 1e-9);
    assert!(w.load_session("{}").is_err() && w.load_session("nope").is_err());
}

#[test]
fn ensembles_have_models_to_play() {
    let mut v = StructureView::new();
    v.load_bytes("1L2Y.pdb.gz", &fx("1L2Y.pdb.gz")).unwrap();
    assert_eq!(v.sess.n_states(), 38);
    let p0 = v.sess.objs[0].atoms()[5].pos;
    v.sess.exec("frame 7").unwrap();
    assert_eq!(v.sess.state(), 6);
    assert_ne!(v.sess.objs[0].atoms()[5].pos, p0);
    // the bonds are those of model 1 and fit every model
    let g = v.sess.build_geom();
    assert!(!g.mesh_i.is_empty());
}

#[test]
fn sequence_link_and_record_ids() {
    let ubq = "MQIFVKTLTGKTITLEVEPSDTIENVKAKIQDKEGIPPDQQRLIFAGKQLEDGRTLSDYNIQKESTLHLVLRLRGG";
    let mut v = StructureView::new();
    v.set_doc(make_doc(DocParts { name: Some("ubiquitin".into()), molecule: Some("protein".into()), seq: Some(format!("MGSSHHHHHH{ubq}")), ..Default::default() }));
    v.load_bytes("1UBQ.pdb", &fx("1UBQ.pdb")).unwrap();
    assert!(v.link_msg.contains("76 residues") && v.link_msg.contains("100%"), "{}", v.link_msg);
    v.sess.exec("color match").unwrap();
    let o = &v.sess.objs[0];
    assert!(o.matches.as_ref().unwrap().iter().filter(|m| **m == Some(true)).count() > 600);
    // ids in a record
    let mut d = make_doc(DocParts { name: Some("x".into()), molecule: Some("protein".into()), seq: Some("MQIF".into()), ..Default::default() });
    d.meta.dblink = Some(vec!["PDB: 1UBQ".into(), "UniProtKB/Swiss-Prot: P0CG48".into()]);
    let ids = structure_ids(&d);
    assert!(ids.contains(&(FetchSource::Pdb, "1UBQ".into())) && ids.contains(&(FetchSource::AlphaFold, "P0CG48".into())), "{ids:?}");
    d.meta.dblink = None;
    d.meta.accession = Some("NP_000509.1".into());
    assert!(structure_ids(&d).is_empty());
}

#[test]
fn text_loading_failures_are_plain() {
    let mut v = StructureView::new();
    assert!(v.load_bytes("x.pdb", b"hello").unwrap_err().contains("not a PDB"));
    assert!(v.load_bytes("x.pdb.gz", &[0x1f, 0x8b, 1, 2, 3]).is_err());
}
