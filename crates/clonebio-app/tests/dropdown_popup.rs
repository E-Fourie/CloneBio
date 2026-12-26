//! The Cell Counter's "What are you counting?" list, driven with whole frames and raw pointer events: it has the longest labels in the
//! app, and it was the one that spilled its text out of the popup and over the pane beside it.
use clonebio_app::{demo, glue, shell::Shell, theme, view::ViewKind, AppCtx};
use eframe::egui::{self, Event, Modifiers, Rect, RawInput};
use eframe::egui::containers::Popup;

struct Win { ctx: egui::Context, app: AppCtx, shell: Shell, t: f64, size: egui::Vec2 }
impl Win {
    fn new(view: &str, size: egui::Vec2) -> Win {
        clonebio_app::glue::menu::NO_BAR.store(true, std::sync::atomic::Ordering::Relaxed); // these positions are the Mac layout: no in-window menu bar
        let mut app = demo::by_name(view).unwrap();
        clonebio_app::views::register_all(&mut app);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        Win { ctx, app, shell: Shell::default(), t: 0.0, size }
    }
    fn frame(&mut self, mut raw: RawInput) {
        self.t += 0.016;
        raw.time = Some(self.t);
        raw.screen_rect = Some(Rect::from_min_size(egui::pos2(0.0, 0.0), self.size));
        let (ctx, app, shell) = (&self.ctx, &mut self.app, &mut self.shell);
        let _ = ctx.run(raw, |c| { glue::frame(c, app); shell.ui(c, app); glue::late(c, app); });
    }
    fn idle(&mut self, n: usize) { for _ in 0..n { self.frame(RawInput::default()); } }
    fn click(&mut self, x: f32, y: f32) {
        let pos = egui::pos2(x, y);
        let mut m = RawInput::default(); m.events.push(Event::PointerMoved(pos)); self.frame(m);
        for pressed in [true, false] {
            let mut d = RawInput::default();
            d.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            self.frame(d);
        }
        self.idle(2);
    }
    fn scroll(&mut self, x: f32, y: f32, dy: f32) {
        let pos = egui::pos2(x, y);
        let mut m = RawInput::default();
        m.events.push(Event::PointerMoved(pos));
        m.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), modifiers: Modifiers::NONE });
        self.frame(m);
        self.idle(3);
    }
    fn open(&self) -> bool { Popup::is_any_open(&self.ctx) }
    /// The rect of the list that is open now (a closed one leaves its last size behind in memory, so go by what is open).
    fn popup(&self) -> Rect {
        let ids = self.ctx.memory(|m| m.layer_ids().collect::<Vec<_>>());
        for l in ids {
            if !Popup::is_id_open(&self.ctx, l.id) { continue }
            if let Some(r) = self.ctx.memory(|m| m.area_rect(l.id)) { if r.width() > 40.0 { return r } }
        }
        panic!("no list is open");
    }
    fn preset(&mut self) -> String {
        self.app.tabs.iter_mut().find(|t| t.kind == ViewKind::Cells).and_then(|t| t.view.as_mut()).and_then(|v| v.as_any_mut())
            .and_then(|a| a.downcast_mut::<clonebio_app::views::cells::cellcount::CellCounterView>()).map(|c| c.m.preset().id.to_string()).unwrap_or_default()
    }
}

/// The "What are you counting?" button in the `cells` scene at 1280x850 (see `--view cells` of the screenshot harness).
const WHAT: (f32, f32) = (427.0, 587.0);

#[test]
fn the_list_is_wide_enough_for_every_option_and_stays_inside_the_window() {
    let mut w = Win::new("cells", egui::vec2(1280.0, 850.0));
    w.idle(6);
    let button = Rect::from_min_size(egui::pos2(283.0, 571.0), egui::vec2(290.0, 33.0));
    w.click(WHAT.0, WHAT.1);
    assert!(w.open(), "the list must open and stay open");
    let r = w.popup();
    assert!(r.width() > button.width() + 60.0, "the list has to be wider than the button for labels this long, got {}", r.width());
    assert!(r.min.x >= 0.0 && r.max.x <= 1280.0, "it must not run off the window: {r:?}");
    assert!(r.height() <= 342.0, "at most 340px tall, got {}", r.height());
    // eight options at 33.5 plus 5px of padding each side: it fits whole, so nothing is cut off
    assert!((r.height() - (8.0 * 33.5 + 10.0)).abs() < 3.0, "all eight rows, no scrolling: {}", r.height());
}

#[test]
fn it_opens_upwards_when_there_is_no_room_below_and_downwards_when_there_is() {
    let mut w = Win::new("cells", egui::vec2(1280.0, 850.0));
    w.idle(6);
    w.click(WHAT.0, WHAT.1);
    let r = w.popup();
    assert!(r.max.y < WHAT.1, "there are only ~250px below the button, so the list goes above it: {r:?}");
    assert!(r.max.y <= 571.0 - 6.0 + 1.0, "6px clear of the button, as dropdown.js leaves");
    w.click(WHAT.0, WHAT.1);
    assert!(!w.open());
    // the "Colour channel" button just under it has the same problem, and four options fit below
    w.click(WHAT.0, 654.0);
    let r = w.popup();
    assert!(r.min.y > 654.0, "four rows fit in the room below: {r:?}");
}

#[test]
fn picking_an_option_applies_it_and_closes_the_list() {
    let mut w = Win::new("cells", egui::vec2(1280.0, 850.0));
    w.idle(6);
    assert_eq!(w.preset(), "nuclei");
    w.click(WHAT.0, WHAT.1);
    let r = w.popup();
    // the first row, "Round cells on bright field (counting chamber)"
    w.click(r.min.x + 40.0, r.min.y + 5.0 + 33.5 / 2.0);
    assert!(!w.open(), "choosing closes the list");
    assert_eq!(w.preset(), "round", "the first row applies");
}

#[test]
fn a_list_too_long_for_the_window_scrolls_inside_itself() {
    // eighteen GenBank feature types in the annotation dialog's Type list
    let mut w = Win::new("seq-feature", egui::vec2(1280.0, 850.0));
    w.idle(6);
    w.click(713.0, 282.0);
    assert!(w.open(), "the Type list must open");
    let r = w.popup();
    // (the rect carries the menu's 1px border on each side)
    assert!((r.height() - 342.0).abs() < 1.5, "eighteen rows is 613px, held to the 340px cap, got {}", r.height());
    assert!(r.max.y <= 850.0 && r.min.y >= 0.0, "and it stays in the window: {r:?}");
    // the rows move under the pointer, and the list does not resize or close while they do
    w.scroll(r.center().x, r.center().y, -120.0);
    assert!(w.open(), "scrolling must not close it");
    let after = w.popup();
    assert!((after.height() - r.height()).abs() < 1.0 && after.min == r.min, "it stays put while its rows move");
}
