//! The plasmid map (`map-view.js`): a ring for circular DNA, a bar for linear, painted from `figures::map_scene`.
//! Click a feature or an enzyme site, drag along the backbone to select, double-click a feature to edit it, zoom 1x to 4x.
use super::editor::{Editor, Range};
use super::scene_paint::{self, fit, inside, paint_scene, Xform};
use super::live_map::{self, LiveSite};
use super::{EditAction, PaneEvent, Site};
use crate::theme::{self, pal};
use clonebio_core::figures::{self};
use clonebio_core::scene::{Item, Scene};
use eframe::egui::{self, Color32, CursorIcon, Rect, Sense, Shape, Stroke, Ui, Vec2};
use std::collections::HashMap;

/// `MAX_SITES` of map-view.js: a long list is cut to the rarest cutters so the map stays readable.
pub const MAX_SITES: usize = 50;

#[derive(Clone, Debug, PartialEq)]
enum Target { Feature(i64), Site(usize) }
struct Hit { target: Target, poly: Option<Vec<(f64, f64)>>, closed: bool, rect: Option<(f64, f64, f64, f64)> }

use super::live_map::LiveGeo as Geo;

pub struct MapPane {
    pub show_features: bool,
    pub show_primers: bool,
    pub sites: Vec<Site>,
    /// Cut positions drawn bold and underlined (`setMarked`).
    pub marked: Vec<i64>,
    /// 1 fits the window, up to 4 (`setZoom`).
    pub zoom: f32,
    /// Aligned reads drawn as rings inside the primers (`setTracks`).
    pub tracks: Vec<super::ReadTrack>,
    /// The press point, whether the pointer has moved, and (on the ring) the angle swept so far in bases, signed and not wrapped: it can
    /// pass the origin, so the arc dragged is the one the pointer went round, never the opposite one.
    drag: Option<(i64, bool)>,
    sweep: (i64, f64),
    hover: Option<Target>,
    cache: Option<Cache>,
}
#[allow(dead_code)] // not called today; kept as part of the module's helper set
struct Cache { key: (u64, u32, bool, bool, usize, i32), scene: Scene, bb: (f64, f64, f64, f64), hits: Vec<Hit>, geo: Geo, capped: bool, shown: Vec<usize>, site_rects: Vec<(usize, (f64, f64, f64, f64))> }

impl Default for MapPane {
    fn default() -> Self { MapPane { show_features: true, show_primers: true, sites: vec![], marked: vec![], zoom: 1.0, tracks: vec![], drag: None, sweep: (0, 0.0), hover: None, cache: None } }
}

/// The 50 sites to draw: the rarest cutters first, kept in their original order (`setSites`).
pub fn capped(sites: &[Site]) -> (Vec<usize>, bool) {
    if sites.len() <= MAX_SITES { return ((0..sites.len()).collect(), false) }
    let mut idx: Vec<usize> = (0..sites.len()).collect();
    idx.sort_by(|&a, &b| sites[a].count.max(1).cmp(&sites[b].count.max(1)).then(a.cmp(&b)));
    idx.truncate(MAX_SITES);
    idx.sort();
    (idx, true)
}

/// "Top 50 sites shown; go to the Sequence view for all" (`capNote`), or empty.
pub fn cap_note(capped: bool) -> String { if capped { format!("Top {MAX_SITES} sites shown; go to the Sequence view for all") } else { String::new() } }

/// The arc a drag on the ring has swept from `start`, `sweep` bases (signed, clockwise positive): a range, wrapping through the origin
/// (`from > to`) when it crosses it, and the whole molecule once it has gone a full turn.
pub fn arc_swept(start: i64, sweep: i64, n: i64) -> Range {
    if sweep.abs() >= n { return Range { from: 0, to: n } }
    let end = start + sweep;
    let (a, b) = if sweep >= 0 { (start, end) } else { (end, start) };
    if a < 0 { Range { from: a + n, to: b } } else if b > n { Range { from: a, to: b - n } } else { Range { from: a, to: b } }
}

/// A position (base boundary) from a point of the scene (`posAt`).
fn pos_at(geo: Geo, n: i64, x: f64, y: f64) -> i64 {
    match geo {
        Geo::Ring { cx, cy, .. } => {
            let mut a = (x - cx).atan2(-(y - cy));
            if a < 0.0 { a += std::f64::consts::TAU }
            ((a / std::f64::consts::TAU * n as f64).round() as i64) % n.max(1)
        }
        Geo::Bar { m, span, .. } => (((x - m) / span) * n as f64).round().clamp(0.0, n as f64) as i64,
        Geo::None => 0,
    }
}

impl MapPane {
    pub fn set_sites(&mut self, sites: Vec<Site>) { self.sites = sites; self.cache = None; }
    pub fn set_tracks(&mut self, t: Vec<super::ReadTrack>) { self.tracks = t; self.cache = None; }
    pub fn cap_note(&self) -> String { cap_note(self.cache.as_ref().is_some_and(|c| c.capped)) }

    fn build(&mut self, ed: &Editor, width: f64) {
        let key = (ed.rev, ed.doc.features.len() as u32, self.show_features, self.show_primers, self.sites.len(), width as i32 / 8);
        if self.cache.as_ref().is_some_and(|c| c.key == key) { return }
        let mut doc: figures::Doc = serde_json::from_value(serde_json::to_value(ed.to_doc()).unwrap_or_default()).unwrap_or_else(|_| figures::Doc { name: String::new(), molecule: None, seq: String::new(), circular: false, features: vec![], extra: Default::default() });
        doc.features.retain(|f| if f.ftype == "primer_bind" { self.show_primers } else { self.show_features });
        let n = doc.seq.chars().count() as i64;
        let (shown, was_capped) = capped(&self.sites);
        let live_sites: Vec<LiveSite> = shown.iter().map(|&i| { let s = &self.sites[i]; LiveSite { name: s.name.clone(), others: s.others.clone(), pos: s.cut_top as f64, count: s.count } }).collect();
        let live = live_map::live_scene_with(&doc, &live_sites, "standard", width, &self.tracks);
        let scene = live.scene;
        // which drawn thing is which: shapes are matched to annotations by their sentence, labels and pills by the rectangles the layout reports
        let by_title: HashMap<String, i64> = doc.features.iter().filter_map(|f| Some((clonebio_core::a11y::describe_feature(f, n, doc.molecule.as_deref()), f.id.as_ref()?.as_i64()?))).collect();
        let mut hits = vec![];
        let geo = live.geo;
        for item in &scene.items {
            if let Item::Path(p) = item {
                if let Some(&id) = p.title.as_ref().and_then(|t| by_title.get(t)) {
                    for (poly, closed) in scene_paint::flatten(&p.d) { hits.push(Hit { target: Target::Feature(id), poly: Some(poly), closed, rect: None }) }
                }
            }
        }
        let mut site_rects = vec![];
        for h in &live.hits {
            if let Some(id) = h.feature { hits.push(Hit { target: Target::Feature(id), poly: None, closed: true, rect: Some(h.rect) }) }
            if let Some(i) = h.site { hits.push(Hit { target: Target::Site(shown[i]), poly: None, closed: true, rect: Some(h.rect) }); site_rects.push((shown[i], h.rect)); }
        }
        let bb = scene_paint::bounds(&scene, false);
        // the live map crops its viewBox to the drawing plus 16 units (`fit()` in map-view.js), so the padding scales with the map
        let bb = (bb.0 - 16.0, bb.1 - 16.0, bb.2 + 16.0, bb.3 + 16.0);
        self.cache = Some(Cache { key, scene, bb, hits, geo, capped: was_capped, shown, site_rects });
    }

    fn target_at(c: &Cache, x: f64, y: f64) -> Option<Target> {
        // labels first (they sit on top), then shapes from the last drawn
        c.hits.iter().rev().find(|h| h.rect.is_some_and(|r| x >= r.0 && x <= r.2 && y >= r.1 && y <= r.3))
            .or_else(|| c.hits.iter().rev().find(|h| h.poly.as_ref().is_some_and(|p| inside(p, x, y))))
            .map(|h| h.target.clone())
    }

    /// Draw the map into `ui` (the whole pane). Returns what the person did.
    pub fn ui(&mut self, ui: &mut Ui, ed: &Editor) -> Vec<PaneEvent> {
        let p = pal(ui.ctx());
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, p.panel);
        let mut events = vec![];
        let n = ed.n();
        if n == 0 { return events }
        self.build(ed, area.width() as f64);
        let Some(c) = self.cache.as_ref() else { return events };
        let zoom = self.zoom.clamp(1.0, 4.0);
        let xf0 = fit(area, c.bb, 0.0, 1.0);
        // zoomed: the drawing is bigger than the pane and scrolls; kept simple with a pan offset held in egui memory
        let id = ui.id().with("map-pan");
        let mut pan: Vec2 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(Vec2::ZERO);
        if zoom <= 1.0 { pan = Vec2::ZERO }
        let resp = ui.interact(area, ui.id().with("map"), Sense::click_and_drag());
        let xf = Xform { origin: fit(area, c.bb, 0.0, zoom).origin + pan, scale: xf0.scale * zoom };
        let painter = ui.painter_at(area);
        paint_scene(&painter, xf, &c.scene, p, false);

        // marked sites: bold and underlined in the accent colour (`.map-site.marked`)
        for (i, b) in &c.site_rects {
            if self.marked.contains(&self.sites[*i].cut_top) {
                painter.rect_filled(Rect::from_min_max(xf.pt(b.0, b.1), xf.pt(b.2, b.3)), 3.0, p.accent_a(25.0));
                painter.line_segment([xf.pt(b.0, b.3 - 1.0), xf.pt(b.2, b.3 - 1.0)], Stroke::new(1.0_f32, p.accent_strong));
            }
        }
        // the selection (`drawSelection`): an arc band hugging the backbone ring, or a bar across the linear map.
        // `.map-selection { fill: accent; stroke: accent; stroke-width: 14; stroke-linejoin: round; opacity: .3 }`, so what is painted is
        // the whole band (the path is drawn 7 units smaller and the stroke gives it back) with 7-unit rounded corners.
        if let Some(r) = ed.sel.filter(|r| r.from != r.to) {
            const IN: f64 = 7.0;
            let col = p.accent_a(30.0);
            match c.geo {
                Geo::Ring { cx, cy, r: rad, reach, n: gn } => {
                    // the ring, its feature lanes and a little either side: not out over the labels
                    let (r1, r2) = (rad - 24.0, reach + 6.0);
                    // one band, even over the origin (`from > to`); an empty selection draws nothing
                    if let Some((outer, inner)) = scene_paint::selection_band(cx, cy, r1, r2, r.from as f64, r.to as f64, gn, IN) {
                        let (o, i): (Vec<_>, Vec<_>) = (outer.iter().map(|q| xf.pt(q.0, q.1)).collect(), inner.iter().map(|q| xf.pt(q.0, q.1)).collect());
                        scene_paint::fill_band(&painter, &o, &i, col);
                        // the mesh has hard edges; a half-strength hairline round the outline gets egui's feathering without doubling the .3 layer
                        let edge_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), col.a() / 2);
                        let edge = |points: Vec<eframe::egui::Pos2>| Shape::Path(eframe::egui::epaint::PathShape { points, closed: true, fill: Color32::TRANSPARENT, stroke: eframe::egui::epaint::PathStroke::new(1.0_f32, edge_col) });
                        let whole = o.first().zip(o.last()).is_some_and(|(a, b)| a.distance(*b) < 0.01);
                        if whole {
                            let (mut a, mut b) = (o.clone(), i.clone());
                            a.pop(); b.pop();
                            painter.add(edge(a)); painter.add(edge(b));
                        } else if let Some(ring) = scene_paint::selection_outline(cx, cy, r1, r2, r.from as f64, r.to as f64, gn, IN) {
                            painter.add(edge(ring.iter().map(|q| xf.pt(q.0, q.1)).collect()));
                        }
                    }
                }
                Geo::Bar { m, span, base, h, .. } => {
                    let _ = base;
                    let x = |q: i64| m + q as f64 / n as f64 * span;
                    let (a, b) = (r.from.min(r.to), r.from.max(r.to));
                    let (x0, x1) = (x(a), x(b));
                    let w = x1 - x0;
                    // wide: y 47 + stroke 7 either side; narrow: a plain 3-radius bar, no stroke
                    let (rect, rad) = if w > 16.0 { (Rect::from_min_max(xf.pt(x0, 40.0), xf.pt(x1, h - 10.0)), IN as f32) }
                        else { (Rect::from_min_max(xf.pt(x0, 40.0), xf.pt(x0 + w.max(2.0), h - 10.0)), 3.0) };
                    painter.rect_filled(rect, (rad * xf.scale).clamp(0.0, 255.0) as u8, col);
                }
                Geo::None => {}
            }
        }

        // pointer
        let ptr = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
        let under = ptr.and_then(|q| { let (x, y) = xf.inv(q); Self::target_at(c, x, y) });
        self.hover = under.clone();
        crate::views::workbench::share_pane_response(resp.clone(), match &under {
            Some(Target::Feature(id)) => crate::views::workbench::CtxTarget::Feature(*id),
            Some(Target::Site(i)) => { let s = &self.sites[*i]; crate::views::workbench::CtxTarget::Site { pos: s.cut_top.max(0), name: s.label() } }
            None => crate::views::workbench::CtxTarget::Bare,
        });
        if let Some(t) = &under {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if let Target::Feature(fid) = t {
                // `.map-feature:hover { stroke-width: 1.6 }`
                for h in c.hits.iter().filter(|h| h.target == Target::Feature(*fid)) {
                    if let Some(poly) = &h.poly {
                        let pts: Vec<_> = poly.iter().map(|q| xf.pt(q.0, q.1)).collect();
                        // an open sub-path (an arc, a bracket) is traced as it is: closing it drew a long straight line between its ends
                        painter.add(if h.closed { Shape::closed_line(pts, Stroke::new(1.6_f32, p.map_stroke)) } else { Shape::line(pts, Stroke::new(1.6_f32, p.map_stroke)) });
                    }
                }
            }
            if let Some(q) = ptr { let tip = match t { Target::Feature(fid) => ed.feature(*fid).map(|f| {
                let locs: Vec<(i64, i64)> = f.locations.iter().map(|l| (l.from, l.to)).collect();
                let at = clonebio_core::layout::locations_text(&locs, ed.n());
                if f.type0() == "primer_bind" { format!("Primer {} {}", f.name.clone().unwrap_or_default(), at) } else { format!("{} ({}) {}", f.name.clone().unwrap_or_default(), f.type0(), at) }
            }), Target::Site(_) => Some("Click to go to this site. Shift-click another to select and copy between them.".to_string()) }; if let Some(tip) = tip { let _ = q; resp.clone().on_hover_text(tip); } }
        }
        let shift = ui.input(|i| i.modifiers.shift);
        // the map takes the keyboard on a press, and then handles Copy, Cut, Paste, Delete and stepping through the annotations
        if resp.is_pointer_button_down_on() || resp.clicked() { resp.request_focus(); }
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape: false }));
        if resp.has_focus() {
            crate::views::workbench::note_pane_keys(ui.ctx());
            for e in ui.input(|i| i.events.clone()) {
                use egui::{Event, Key};
                match e {
                    Event::Copy => events.push(PaneEvent::Edit(EditAction::Copy)),
                    Event::Cut => events.push(PaneEvent::Edit(EditAction::Cut)),
                    Event::Paste(t) if !t.is_empty() => events.push(PaneEvent::Edit(EditAction::Paste(t))),
                    Event::Key { key, pressed: true, modifiers, .. } if !modifiers.command && !modifiers.alt => match key {
                        Key::Backspace => events.push(PaneEvent::Edit(EditAction::Delete(-1))),
                        Key::Delete => events.push(PaneEvent::Edit(EditAction::Delete(1))),
                        Key::ArrowRight | Key::ArrowDown if !modifiers.shift => events.push(PaneEvent::Step(1)),
                        Key::ArrowLeft | Key::ArrowUp if !modifiers.shift => events.push(PaneEvent::Step(-1)),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        if resp.double_clicked() { if let Some(Target::Feature(id)) = under { events.push(PaneEvent::EditFeature(id)); self.drag = None; return events } }
        if resp.drag_started() || resp.clicked() && self.drag.is_none() {
            // Where the button went down, not where the pointer is once egui has called it a drag (a few pixels on): `pointerdown` in
            // map-view.js. Using the later spot made a selection start late in whichever direction it was dragged.
            let (press, under) = match (resp.drag_started(), ui.input(|i| i.pointer.press_origin())) {
                (true, Some(o)) => { let (x, y) = xf.inv(o); (Some(o), Self::target_at(c, x, y)) }
                _ => (ptr, under.clone()),
            };
            match &under {
                Some(Target::Feature(id)) => if let Some(f) = ed.feature(*id) {
                    let range = if f.locations.len() == 1 { Range { from: f.locations[0].from, to: f.locations[0].to } } else { Range { from: f.locations.iter().map(|l| l.from).min().unwrap_or(0), to: f.locations.iter().map(|l| l.to).max().unwrap_or(0) } };
                    events.push(PaneEvent::Feature { id: *id, range, shift });
                },
                Some(Target::Site(i)) => { let s = &self.sites[*i]; events.push(PaneEvent::Site { pos: s.cut_top.max(0), name: s.label(), shift }) }
                None => if let Some(q) = press { let (x, y) = xf.inv(q); let b = pos_at(c.geo, n, x, y); self.drag = Some((b, false)); self.sweep = (b, 0.0); }
            }
        }
        if let (Some((start, moved)), true) = (self.drag, resp.dragged()) {
            if let Some(q) = ptr {
                let (x, y) = xf.inv(q); let b = pos_at(c.geo, n, x, y);
                if let Geo::Ring { .. } = c.geo {
                    // each move adds the shortest signed step round the ring, so the total can pass the origin and grow past half a turn
                    let (last, total) = self.sweep;
                    let step = (b - last + n + n / 2).rem_euclid(n) - n / 2;
                    self.sweep = (b, (total + step as f64).clamp(-(n as f64), n as f64));
                    if b != start || moved { self.drag = Some((start, true)); events.push(PaneEvent::Select(Some(arc_swept(start, self.sweep.1 as i64, n)))); }
                } else if b != start || moved { self.drag = Some((start, true)); events.push(PaneEvent::Select(Some(Range { from: start.min(b), to: start.max(b) }))); }
            }
        }
        if resp.drag_stopped() || (resp.clicked() && under.is_none()) {
            if let Some((start, moved)) = self.drag {
                if !moved {
                    // Shift-click on the bare map stretches the selection (or cursor) to that base; a plain click clears it
                    if let (true, Some(_)) = (shift, ed.sel) {
                        let a = ed.ends().0;
                        let range = if ed.doc.is_circular() { let (f, b) = ((start - a).rem_euclid(n), (a - start).rem_euclid(n)); if f <= b { Range { from: a, to: start } } else { Range { from: start, to: a } } } else { Range { from: a.min(start), to: a.max(start) } };
                        events.push(PaneEvent::Select(Some(range)));
                    } else { events.push(PaneEvent::Select(None)) }
                }
            }
            self.drag = None;
        }
        // pan a zoomed map with the scroll wheel
        if zoom > 1.0 && resp.hovered() {
            let d = ui.input(|i| i.smooth_scroll_delta);
            if d != Vec2::ZERO { pan += d; let lim = Vec2::new(area.width(), area.height()) * (zoom - 1.0) / 2.0; pan = pan.clamp(-lim, lim); }
        }
        ui.ctx().data_mut(|dm| dm.insert_temp(id, pan));
        let _ = (theme::font(1.0), Color32::WHITE);
        let _: Option<&egui::Response> = None;
        events
    }
}
