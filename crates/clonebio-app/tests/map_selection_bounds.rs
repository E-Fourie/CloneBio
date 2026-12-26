//! Selecting an annotation on the circular map (a click on a primer, a CDS, a misc_feature, either strand, across the origin) must
//! draw only a bounded band on the ring and a bounded hover outline: no painted vertex outside the ring plus its label area.
use clonebio_app::views::seqview::live_map::{live_scene, LiveGeo};
use clonebio_app::views::seqview::scene_paint::{flatten, selection_band};
use clonebio_core::formats;
use clonebio_core::scene::Item;

fn doc_with_everything() -> formats::Doc {
    let mut d = formats::parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0);
    d.circular = true;
    let n = d.seq.chars().count() as i64;
    let mut id = 900;
    let mut add = |ft: &str, name: &str, strand: i64, locs: &[(i64, i64)]| {
        id += 1;
        let locations: Vec<_> = locs.iter().map(|&(a, b)| serde_json::json!({"from": a, "to": b, "strand": strand})).collect();
        d.features.push(serde_json::from_value(serde_json::json!({"id": id, "type": ft, "name": name, "strand": strand, "locations": locations, "qualifiers": {}})).unwrap());
    };
    for (ft, st) in [("primer_bind", 1), ("primer_bind", -1), ("CDS", 1), ("CDS", -1), ("misc_feature", 0)] {
        add(ft, &format!("{ft}{st}-mid"), st, &[(300, 330)]);
        add(ft, &format!("{ft}{st}-origin"), st, &[(0, 25)]);
        add(ft, &format!("{ft}{st}-end"), st, &[(n - 25, n)]);
        add(ft, &format!("{ft}{st}-wrap"), st, &[(n - 20, n), (0, 20)]);
        add(ft, &format!("{ft}{st}-tiny"), st, &[(700, 701)]);
        add(ft, &format!("{ft}{st}-whole"), st, &[(0, n)]);
    }
    d
}

#[test]
fn every_annotation_paints_within_the_ring_and_its_labels() {
    let doc = doc_with_everything();
    let n = doc.seq.chars().count() as f64;
    let src = doc.clone();
    let doc: clonebio_core::figures::Doc = serde_json::from_value(serde_json::to_value(&doc).unwrap()).unwrap();
    let live = live_scene(&doc, &[], "standard", 900.0);
    let LiveGeo::Ring { cx, cy, r, reach, n: gn } = live.geo else { panic!("circular") };
    assert_eq!(gn, n);
    // the label columns sit at most this far from the centre; the scene is 700 wide
    let limit = reach + 30.0;
    let mut checked = 0;
    // hover outline of every shape that answers to a feature
    for it in &live.scene.items {
        if let Item::Path(p) = it {
            if p.title.is_none() { continue }
            for (poly, _) in flatten(&p.d) {
                for q in &poly {
                    let d = ((q.0 - cx).powi(2) + (q.1 - cy).powi(2)).sqrt();
                    assert!(q.0.is_finite() && q.1.is_finite() && d <= limit && d >= 20.0, "outline vertex {q:?} is {d:.0} from the centre ({:?})", p.title);
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 30);
    // the selection band of every feature's span
    for f in &src.features {
        let (a, b) = (f.locations.iter().map(|l| l.from).min().unwrap(), f.locations.iter().map(|l| l.to).max().unwrap());
        let wrap = f.locations.len() > 1 && f.name.ends_with("wrap");
        let (from, to) = if wrap { (f.locations[0].from as f64, f.locations[1].to as f64) } else { (a as f64, b as f64) };
        if let Some((o, i)) = selection_band(cx, cy, r - 24.0, reach + 6.0, from, to, gn, 7.0) {
            for q in o.iter().chain(i.iter()) {
                let d = ((q.0 - cx).powi(2) + (q.1 - cy).powi(2)).sqrt();
                assert!(d <= reach + 6.0 + 1e-6 && d >= r - 24.0 - 1e-6, "band vertex {d:.1} outside for {:?}", f.name);
            }
        }
    }
}
