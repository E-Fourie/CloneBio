//! Screenshot harness (feature `screenshots`, never shipped): `clonebio-app --screenshot out.png [--dark] [--size WxH] [--scale S] [--view name]`.
//!
//! Opens the real window, lays out at `--size` logical points (default 1280x850, the window size of the Electron app) with
//! `--scale` pixels per point (default 1.09375, which makes 1280x850 come out 1400x930 like `docs/screenshots/*.png`), waits a few frames for
//! fonts and layout to settle, asks eframe for the framebuffer, writes a PNG and quits. A window flashes on screen for about a second.
//! `--view` names a demo state: `workspace` (default), `welcome`, `busy`, or `palette` (the command box open); views built later add their own
//! in [`crate::demo`].
use crate::{demo, App, AppCtx};
use eframe::egui::{self, Event, UserData, ViewportCommand};

pub struct Args { pub out: String, pub dark: bool, pub size: (f32, f32), pub scale: f32, pub view: String }

/// Parse `std::env::args()`; `None` if `--screenshot` is absent.
pub fn parse(args: &[String]) -> Option<Args> {
    let mut a = Args { out: String::new(), dark: false, size: (1280.0, 850.0), scale: 1.09375, view: "workspace".into() };
    let mut found = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => { a.out = args.get(i + 1)?.clone(); found = true; i += 1; }
            "--dark" => a.dark = true,
            "--size" => { let s = args.get(i + 1)?; let (w, h) = s.split_once('x')?; a.size = (w.parse().ok()?, h.parse().ok()?); i += 1; }
            "--scale" => { a.scale = args.get(i + 1)?.parse().ok()?; i += 1; }
            "--view" => { a.view = args.get(i + 1)?.clone(); i += 1; }
            _ => {}
        }
        i += 1;
    }
    found.then_some(a)
}

struct Shot { app: App, args: Args, frame: u32, sent: bool }

impl eframe::App for Shot {
    fn update(&mut self, ctx: &egui::Context, f: &mut eframe::Frame) {
        self.frame += 1;
        ctx.request_repaint();
        if self.frame == 1 {
            ctx.set_pixels_per_point(self.args.scale);
            let native = ctx.native_pixels_per_point().unwrap_or(1.0);
            let k = self.args.scale / native;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(self.args.size.0 * k, self.args.size.1 * k)));
        }
        // `--view menu` (File open), `menu-N` (Nth menu), `menu-N-R` (and its row R's flyout), `menu-bar` (the strip only)
        if self.frame == 8 && self.args.view.starts_with("menu") {
            let mut it = self.args.view.split('-').skip(1);
            let k = it.next().and_then(|v| v.parse::<usize>().ok());
            let sub = it.next().and_then(|v| v.parse::<usize>().ok());
            if self.args.view != "menu-bar" { crate::glue::menu::harness_open(ctx, k.unwrap_or(0), sub); }
        }
        eframe::App::update(&mut self.app, ctx, f);
        if self.frame == 30 && !self.sent {
            self.sent = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
        }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(img) = img {
            let [w, h] = img.size;
            let mut buf = image::RgbaImage::new(w as u32, h as u32);
            for (i, c) in img.pixels.iter().enumerate() { let [r, g, b, a] = c.to_srgba_unmultiplied(); buf.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba([r, g, b, a])); }
            buf.save(&self.args.out).expect("write png");
            eprintln!("wrote {} ({}x{})", self.args.out, w, h);
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if self.frame > 200 { std::process::exit(2); }
    }
}

/// Run the harness (blocks until the PNG is written).
pub fn run(args: Args, state: AppCtx) -> eframe::Result {
    let mut state = state;
    state.theme_mode = if args.dark { crate::theme::ThemeMode::Dark } else { crate::theme::ThemeMode::Light };
    if args.view == "palette" { state.palette_open = true; }
    open_shell_scene(&mut state, &args.view);
    let opts = crate::native_options();
    eframe::run_native("CloneBio", opts, Box::new(move |cc| Ok(Box::new(Shot { app: App::new(cc, state), args, frame: 0, sent: false }))))
}

/// Demo state for a `--view` name.
pub fn state_for(view: &str) -> AppCtx { demo::by_name(if matches!(view, "palette" | "bench" | "settings" | "help" | "keys" | "toast") || view.starts_with("menu") || view.starts_with("settings-") { "workspace" } else { view }).unwrap_or_else(demo::workspace) }

/// Shell scenes: `settings`, `settings-N` (page N), `help`, `keys`, `toast`, `menu`.
fn open_shell_scene(state: &mut AppCtx, view: &str) {
    use crate::glue::{dialogs::SettingsState, Modal};
    if view == "settings" || view.starts_with("settings-") {
        let mut s = SettingsState::new(state);
        s.page = view.strip_prefix("settings-").and_then(|n| n.parse().ok()).unwrap_or(0).min(crate::glue::dialogs::PAGES.len() - 1);
        state.glue.modal = Some(Modal::Settings(s));
    }
    if view == "bench" { let b = state.benches[0].clone(); state.glue.modal = Some(Modal::Bench { id: b.id, text: b.name, color: b.color }); }
    if view == "help" { state.glue.modal = Some(Modal::Help { topic: 0, query: String::new() }); }
    if view == "keys" { state.glue.modal = Some(Modal::Shortcuts); }
    if view == "toast" { state.toast("Saved example-plasmid.gb"); state.toast("Could not open that file."); }
    if view.starts_with("menu") { crate::glue::menu::FORCE_BAR.store(true, std::sync::atomic::Ordering::Relaxed); }
}
