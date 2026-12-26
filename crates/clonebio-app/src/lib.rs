//! CloneBio, native: the egui application foundation.
//!
//! * [`theme`]   colours, sizes, fonts and `apply()` (translation of `main:app/css/theme.css`)
//! * [`icons`]   the icon set of `main:app/js/icons.js`, drawn as vectors
//! * [`widgets`] buttons, chips, tabs, inputs, dropdowns, menus, dialogs, toasts, tables, scroll areas
//! * [`shell`]   the window layout: title bar, sidebar, top bar, stage, dock, status line
//! * [`state`]   [`AppCtx`]: tabs, benches, sidebar, theme, toasts
//! * [`view`]    the [`View`] trait every screen implements
//! * [`palette`] the Cmd/Ctrl+K command box
//! * `screenshot` (feature `screenshots`): render to PNG for appearance checks
//!
//! How to add a screen: `docs/rust-rewrite/ui/BUILDING-VIEWS.md`.
pub mod icons;
pub mod palette;
pub mod raster;
pub mod shell;
pub mod sidebar_sel;
#[cfg(feature = "screenshots")]
pub mod screenshot;
pub mod state;
pub mod swipe;
pub mod theme;
pub mod view;
pub mod views;
pub mod widgets;
pub mod demo;
pub mod glue;
pub mod help_data;
pub mod native;
#[cfg(target_os = "macos")]
pub mod macmenu;

pub use state::AppCtx;
pub use view::{View, ViewKind};

use eframe::egui;

/// `2657` -> `"2,657"`
pub fn fmt_int(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(','); } out.push(c); }
    out
}

/// The eframe application: owns the shared state and the shell.
pub struct App { pub ctx: AppCtx, pub shell: shell::Shell, applied: Option<bool> }

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, mut ctx: AppCtx) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        // Cmd +/- belong to the plasmid map, not to the whole window: egui's own keyboard zoom is off, and a window left zoomed by an
        // older build comes back to 1 (`glue::extras::zoom_keys` handles the keys).
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        cc.egui_ctx.set_zoom_factor(1.0);
        #[cfg(target_os = "macos")]
        if ctx.glue.native.is_some() { macmenu::install(&cc.egui_ctx); }
        views::register_all(&mut ctx);
        App { ctx, shell: shell::Shell::default(), applied: None }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { let p = if self.ctx.dark { theme::dark() } else { theme::light() }; p.bg.to_normalized_gamma_f32() }
    fn update(&mut self, ectx: &egui::Context, _: &mut eframe::Frame) {
        // light/dark follows the OS unless the user chose one
        let dark = self.ctx.theme_mode.is_dark(ectx);
        if self.applied != Some(dark) { theme::apply(ectx, dark); self.applied = Some(dark); }
        self.ctx.dark = dark;
        #[cfg(target_os = "macos")]
        macmenu::place_traffic_lights(16.0, theme::px::TITLEBAR_H as f64 / 2.0);
        widgets::begin_frame();
        glue::frame(ectx, &mut self.ctx);
        glue::extras::zoom_keys(ectx, &mut self.ctx);
        self.shell.ui(ectx, &mut self.ctx);
        glue::late(ectx, &mut self.ctx);
        widgets::block_main_window(ectx);
    }
}

/// Window options: 1280x850 like the real app, no OS title bar (we draw ours), 720x480 minimum.
pub fn native_options() -> eframe::NativeOptions {
    let mut v = egui::ViewportBuilder::default().with_title("CloneBio").with_inner_size([1280.0, 850.0]).with_min_inner_size([900.0, 600.0]);
    if shell::IS_MAC {
        // macOS keeps its traffic lights; the content runs under them, as Electron's `hiddenInset` did.
        v = v.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false).with_titlebar_buttons_shown(true);
    } else {
        v = v.with_decorations(false);
    }
    // Without an icon eframe puts its own default "e" in the Dock and the taskbar. On the Mac an EMPTY icon tells eframe to leave the Dock
    // alone, so the app bundle's icon.icns is used (the system sizes and styles it, as it did for the Electron app). Windows and Linux get the picture.
    if shell::IS_MAC {
        v = v.with_icon(egui::IconData::default());
    } else if let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon-256.png")) {
        let img = img.to_rgba8();
        let (width, height) = img.dimensions();
        v = v.with_icon(egui::IconData { rgba: img.into_raw(), width, height });
    }
    eframe::NativeOptions { viewport: v, ..Default::default() }
}
