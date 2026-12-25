//! The Simulate Gel "Stain" dropdown, driven with whole frames and raw pointer events.
use clonebio_app::glue;
use clonebio_app::{demo, shell::Shell, theme, view::ViewKind, AppCtx};
use eframe::egui::{self, Event, Modifiers, RawInput};
use eframe::egui::containers::Popup;

struct Win { ctx: egui::Context, app: AppCtx, shell: Shell, t: f64 }
impl Win {
    fn new() -> Win {
        clonebio_app::glue::menu::NO_BAR.store(true, std::sync::atomic::Ordering::Relaxed); // these positions are the Mac layout: no in-window menu bar
        let mut app = demo::workspace();
        clonebio_app::views::register_all(&mut app);
        app.open_tool(ViewKind::Gel);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        Win { ctx, app, shell: Shell::default(), t: 0.0 }
    }
    fn frame(&mut self, mut raw: RawInput) {
        self.t += 0.016;
        raw.time = Some(self.t);
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 850.0)));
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
    fn open(&self) -> bool { Popup::is_any_open(&self.ctx) }
    fn stain(&mut self) -> usize { self.app.tabs.iter_mut().find(|t| t.kind == ViewKind::Gel).and_then(|t| t.view.as_mut()).and_then(|v| v.as_any_mut()).and_then(|a| a.downcast_mut::<clonebio_app::views::gel::GelView>()).map(|g| g.model.stain).unwrap_or(99) }
}

const STAIN_DD: (f32, f32) = (834.0, 70.0);
const PCT_DD: (f32, f32) = (753.0 / 1.09375 + 0.0, 70.0);
fn row(i: usize) -> f32 { 111.75 + 33.5 * i as f32 }

#[test]
fn the_stain_dropdown_opens_stays_open_and_each_option_applies() {
    let mut w = Win::new();
    w.idle(5);
    assert_eq!(w.stain(), 0, "the default 'white' is 'White on dark'");
    for pick in [1usize, 2, 0, 2, 1, 0] {
        w.click(STAIN_DD.0, STAIN_DD.1);
        assert!(w.open(), "clicking Stain must leave its list open");
        w.idle(3);
        assert!(w.open(), "the list must stay open until a choice is made");
        w.click(STAIN_DD.0, row(pick));
        assert!(!w.open(), "choosing closes the list");
        assert_eq!(w.stain(), pick, "option {pick} must apply");
    }
}

#[test]
fn a_click_outside_closes_it_and_the_other_gel_dropdown_works_too() {
    let mut w = Win::new();
    w.idle(5);
    w.click(STAIN_DD.0, STAIN_DD.1);
    assert!(w.open());
    w.click(900.0, 500.0);
    assert!(!w.open() && w.stain() == 0);
    w.click(PCT_DD.0, PCT_DD.1);
    assert!(w.open(), "the Gel % dropdown must open and stay open");
    w.idle(3);
    assert!(w.open());
    w.click(PCT_DD.0, row(4));
    assert!(!w.open());
}
