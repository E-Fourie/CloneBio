//! Screenshot scenes of this group (`--view seq-map`, `seq-both`, `seq-sequence`, `seq-edit`, `seq-feature`, `seq-insert`, `seq-sel`,
//! `seq-mapsel`, `seq-mapsel-short`, `seq-mapsel-linear`).
//! They use the example plasmid of `clonebio_core::examples`, with a handful of enzymes marked.
use super::editor::{Plan, PlanKind, Range};
use super::dialogs::{EditDialog, FeatureDialog};
use super::workbench::{sites_for, SeqWorkbench};
use crate::{state::hsl, state::Bench, AppCtx};
use clonebio_core::formats;

const ENZYMES: [&str; 8] = ["EcoRI", "BamHI", "HindIII", "KpnI", "SacI", "XbaI", "SalI", "PstI"];

fn example() -> formats::Doc { formats::parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0) }

fn base(f: fn(&mut SeqWorkbench)) -> AppCtx {
    let mut a = AppCtx::default();
    a.benches.push(Bench { id: 2, name: "Example: cut and run a gel".into(), color: hsl(225.0, 62.0, 62.0) });
    a.benches[0].name = "Bench 1".into();
    a.active_bench = 2;
    // each scene is a plain function so it can be registered as the view constructor
    static SCENE: std::sync::Mutex<Option<fn(&mut SeqWorkbench)>> = std::sync::Mutex::new(None);
    *SCENE.lock().unwrap() = Some(f);
    a.register_view(crate::ViewKind::Sequence, |doc| {
        let mut w = SeqWorkbench::new(doc.unwrap_or_else(example));
        let sites = sites_for(&w.ed, &ENZYMES);
        w.set_sites(sites);
        if let Some(f) = *SCENE.lock().unwrap() { f(&mut w) }
        Box::new(w)
    });
    a.open_doc(example());
    a
}

/// Three primers on the example plasmid: forward, reverse, and one across the origin (ids 901..903).
fn add_primers(w: &mut SeqWorkbench) {
    let n = w.ed.n();
    for (id, name, strand, from, to) in [(901, "M13-fwd", 1, 300, 322), (902, "M13-rev", -1, 1000, 1022), (903, "origin-primer", 1, n - 20, 20)] {
        let locs = if from > to { serde_json::json!([{"from": from, "to": n, "strand": strand}, {"from": 0, "to": to, "strand": strand}]) } else { serde_json::json!([{"from": from, "to": to, "strand": strand}]) };
        w.ed.doc.features.push(serde_json::from_value(serde_json::json!({"id": id, "type": "primer_bind", "name": name, "strand": strand, "locations": locs, "qualifiers": {}})).unwrap());
    }
    w.ed.rev += 1;
}

pub fn scene(name: &str) -> Option<AppCtx> {
    Some(match name {
        "seq-map" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1100, to: 1157 })); }),
        "seq-both" => base(|w| { w.mode = 1; w.ed.set_sel(Some(Range { from: 1100, to: 1157 })); }),
        "seq-sequence" => base(|w| { w.mode = 2; w.ed.set_sel(Some(Range { from: 1100, to: 1157 })); w.seq.scroll_to_pos(1100); }),
        // a long selection that runs over the origin, on the ring and on the bar: the band must hug the backbone, not fill the disc
        "seq-mapsel" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1500, to: 1000 })); }),
        "seq-mapsel-plain" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1000, to: 1500 })); }),
        "seq-mapsel-short" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1200, to: 1206 })); }),
        "seq-mapsel-linear" => base(|w| { w.mode = 0; w.ed.doc.circular = Some(false); w.ed.rev += 1; w.ed.set_sel(Some(Range { from: 400, to: 1600 })); }),
        // a click on a primer annotation: the primers are on the map, one is picked as the app picks it (selection = its span)
        "seq-primer" => base(|w| { add_primers(w); w.mode = 0; w.selected_feature = Some(902); w.ed.set_sel(Some(Range { from: 1000, to: 1022 })); }),
        "seq-primer-wrap" => base(|w| { add_primers(w); w.mode = 0; w.selected_feature = Some(903); let n = w.ed.n(); w.ed.set_sel(Some(Range { from: n - 20, to: 20 })); }),
        "seq-mapsel-1" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1200, to: 1201 })); }),
        "seq-mapsel-20" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1200, to: 1220 })); }),
        "seq-mapsel-wrap" => base(|w| { let n = w.ed.n(); w.mode = 0; w.ed.set_sel(Some(Range { from: n - 40, to: 60 })); }),
        "seq-mapsel-wrap-tiny" => base(|w| { let n = w.ed.n(); w.mode = 0; w.ed.set_sel(Some(Range { from: n - 1, to: 1 })); }),
        "seq-mapsel-half" => base(|w| { let n = w.ed.n(); w.mode = 0; w.ed.set_sel(Some(Range { from: n / 4 * 3, to: n / 4 })); }),
        "seq-mapsel-full" => base(|w| { let n = w.ed.n(); w.mode = 0; w.ed.set_sel(Some(Range { from: 0, to: n })); }),
        "seq-mapsel-caret" => base(|w| { w.mode = 0; w.ed.set_sel(Some(Range { from: 1200, to: 1200 })); }),
        "seq-sel" => base(|w| { w.mode = 2; w.ed.set_sel(Some(Range { from: 150, to: 150 })); }),
        "seq-edit" => base(|w| {
            w.mode = 1;
            w.ed.set_sel(Some(Range { from: 8, to: 8 }));
            w.edit_dialog = Some(EditDialog::new(Plan { kind: PlanKind::Insert, from: 8, to: 8, text: "G".into(), typed: true, dir: 0, features: vec![] }));
        }),
        "seq-feature" => base(|w| {
            w.mode = 1;
            if let Some(f) = w.ed.feature(5).or_else(|| w.ed.doc.features.get(1)).cloned() {
                let id = f.id.as_ref().and_then(|v| v.as_i64());
                w.feature_dialog = Some((FeatureDialog::new(&f, w.ed.n(), true, false), id));
            }
        }),
        "seq-primers" | "seq-primer-tail" => base(|w| {
            w.mode = 2; w.ed.set_sel(None);
            // a primer with a tail and one mismatch, a reverse primer, and two aligned reads
            let seq = w.ed.doc.seq.clone();
            let fw: String = seq[190..210].to_string();
            let mut own: Vec<char> = format!("GGGTTT{fw}").chars().collect();
            own[14] = if own[14] == 'A' { 'C' } else { 'A' };
            let own: String = own.into_iter().collect();
            let mk = |id: i64, name: &str, strand: i64, from: i64, to: i64, note: String| serde_json::from_value(serde_json::json!({"id": id, "type": "primer_bind", "name": name, "strand": strand, "locations": [{"from": from, "to": to, "strand": strand}], "qualifiers": {"note": [note]}})).unwrap();
            w.ed.doc.features.push(mk(901, "fwd-tail", 1, 190, 210, format!("primer {own}")));
            w.ed.doc.features.push(mk(902, "rev", -1, 232, 254, String::new()));
            let cells = |from: usize, to: usize, flip: Option<usize>| { let mut v: Vec<char> = vec![' '; seq.len()]; for i in from..to { v[i] = seq.as_bytes()[i] as char; } if let Some(k) = flip { v[k] = if v[k] == 'A' { 'C' } else { 'A' }; } v };
            w.seq.set_tracks(vec![super::ReadTrack { name: "read 1".into(), covered: (150, 260), cells: cells(150, 260, Some(220)), ins: vec![] }, super::ReadTrack { name: "read 2".into(), covered: (200, 270), cells: cells(200, 270, None), ins: vec![] }]); 
        }),
        "seq-insert" => base(|w| { w.mode = 1; w.ed.set_sel(None); w.insert_bases(); if let Some(d) = &mut w.insert_dialog { d.text = "gaattcggatcc".into(); } }),
        _ => return None,
    })
}
