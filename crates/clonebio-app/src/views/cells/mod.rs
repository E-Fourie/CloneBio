//! The cell counting group: the Cell Counter (`main:app/js/views/cellcount-tab.js`).
pub mod cellcount;
pub mod marked;
pub mod model;
pub mod synth;

use crate::{state::{AppCtx, Tab}, view::ViewKind};

fn tab_with(view: cellcount::CellCounterView) -> AppCtx {
    let mut a = AppCtx::default();
    let v: Box<dyn crate::view::View> = Box::new(view);
    let (title, meta, icon, dirty) = (v.title(), v.meta(), v.icon(), v.dirty());
    let id = a.next_id; a.next_id += 1;
    a.tabs.push(Tab { id, bench: a.active_bench, pinned: false, kind: ViewKind::Cells, view: Some(v), title, meta, icon, dirty });
    a.active = Some(id);
    a
}

/// Screenshot scene `--view cells` (a counted fluorescence picture) or `--view cells-empty` (nothing open).
pub fn demo_state(counted: bool) -> AppCtx {
    let mut v = cellcount::CellCounterView::new();
    if counted {
        let cs = synth::centres(46, 900.0, 640.0, 42.0, 26.0, 1);
        v.m.load_image("nuclei-dapi.png", synth::nuclei(900, 640, &cs, 2));
        v.m.wait_idle();
        v.m.apply_preset("nuclei", false); v.m.settings_changed();
        v.m.conc.dilution = "1".into();
        v.m.run(); v.m.wait_idle();
    }
    tab_with(v)
}

/// Screenshot scene `--view cells-chamber`: a counting-chamber photograph (323 px squares), a counting area, three pictures.
pub fn demo_chamber() -> AppCtx {
    let mut v = cellcount::CellCounterView::new();
    let rad = 30.0;
    for (k, n) in [26usize, 22, 29].iter().enumerate() {
        let cs: Vec<(f64, f64, f64)> = synth::centres(*n, 1292.0, 970.0, 2.4 * rad, 50.0, 7 + k as u32).into_iter().map(|(x, y)| (x, y, rad)).collect();
        v.m.load_image(&format!("TC_{:03}.tif", k + 1), synth::chamber(1292, 970, &cs, &synth::ChamberOpts { grid: synth::CHAMBER_SQUARE_PX, seed: 31 + k as u32, ..Default::default() }));
    }
    v.m.wait_idle();
    v.m.conc.chamber = "neubauer".into(); v.m.conc.squares = "1".into(); v.m.conc.dilution = "2".into();
    v.m.count_all(); v.m.wait_idle();
    v.m.show(0); v.m.wait_idle();
    v.m.area_mode = true; v.m.drag = Some((0.0, 0.0, 646.0, 646.0)); v.m.finish_drag();
    v.m.show_count();
    tab_with(v)
}
