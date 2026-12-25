//! The look of CloneBio: a translation of `main:app/css/theme.css` and the control rules in `main:app/css/app.css`.
//!
//! * Colours: [`Palette`] has one field per CSS variable (`--bg` is `Palette::bg`, `--accent-strong` is `accent_strong`, ...).
//!   Get the live one with [`pal`]`(ui.ctx())`; it follows light/dark. `color-mix(in srgb, X p%, Y)` is [`mix`].
//! * Sizes: the CSS pixel is one egui point, so numbers in the stylesheet are used as they are. Constants are in [`px`].
//! * Fonts: [`install_fonts`] embeds Inter (400/600/700, Latin subset) and Hack (mono). The CSS asks for `system-ui`, which is
//!   San Francisco on a Mac and Segoe UI on Windows; neither can be embedded (licences), Inter is the closest open one.
//!   Use [`font`], [`semibold`], [`bold`], [`mono`] to ask for a size and weight; do not build a `FontId` by hand.
//! * [`apply`] sets egui's `Visuals` and `Style` so that even a plain `ui.button()` or `ui.text_edit_singleline()` looks right.
//!   The custom widgets in [`crate::widgets`] are exact to the CSS; the plain ones are close.
use eframe::egui::{
    self, epaint::Shadow, style::{ScrollStyle, Selection, WidgetVisuals}, Color32, Context, CornerRadius, FontData, FontDefinitions,
    FontFamily, FontId, Margin, Stroke, TextStyle, Vec2, Visuals,
};
use std::{collections::BTreeMap, sync::{Arc, OnceLock}};

/// Sizes and numbers from the stylesheets, in CSS px = egui points.
pub mod px {
    pub const SIDEBAR_W: f32 = 268.0;
    /// `TITLEBAR_H` in main:electron/main.js and `.topbar`/`.sb-top` height.
    pub const TITLEBAR_H: f32 = 46.0;
    /// Room for the macOS traffic lights (`.sb-top { padding-left: 84px }` on darwin).
    pub const TRAFFIC_LIGHTS_W: f32 = 84.0;
    pub const FONT_BASE: f32 = 14.0;
    pub const FONT_UI: f32 = 13.0;
    pub const FONT_SMALL: f32 = 12.0;
    pub const FONT_LABEL: f32 = 11.0;
    pub const LINE_HEIGHT: f32 = 1.5;
    /// `button { border-radius: 6px }`
    pub const R_BUTTON: u8 = 6;
    /// inputs, selects and dropdown buttons
    pub const R_INPUT: u8 = 8;
    pub const R_ICON_BTN: u8 = 7;
    pub const R_SIDEBAR_ITEM: u8 = 9;
    pub const R_MENU: u8 = 10;
    pub const R_DROPDOWN_MENU: u8 = 12;
    pub const R_DIALOG: u8 = 10;
    pub const R_COMMAND_BOX: u8 = 16;
    pub const R_CARD: u8 = 14;
    pub const R_PILL: u8 = 255;
    pub const ICON_BTN: f32 = 30.0;
    pub const CHECKBOX: f32 = 17.0;
    pub const SCROLLBAR: f32 = 10.0;
}

/// One field per CSS custom property of `theme.css` (plus `--ctl-line` from app.css).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32, pub bar: Color32, pub panel: Color32, pub ink: Color32, pub muted: Color32, pub line: Color32,
    pub accent: Color32, pub accent_ink: Color32, pub accent_strong: Color32, pub hover: Color32, pub accent_soft: Color32,
    pub map_track: Color32, pub map_line: Color32, pub map_stroke: Color32, pub map_text: Color32, pub sel: Color32,
    pub primer: Color32, pub site_bg: Color32, pub site: Color32, pub row: Color32, pub row_on: Color32, pub error: Color32,
    /// `--ctl-line: color-mix(in srgb, var(--ink) 32%, var(--line))`, the border of inputs, dropdowns and tick boxes.
    pub ctl_line: Color32,
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 { Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8) }
const fn hex(v: u32) -> Color32 { Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8) }

/// CSS `color-mix(in srgb, a pct%, b)`: premultiplied interpolation like the browser (so `mix(ink, 8, TRANSPARENT)` is ink at 8% alpha).
pub fn mix(a: Color32, pct: f32, b: Color32) -> Color32 {
    let p = (pct / 100.0).clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let (aa, ba) = (aa as f32 / 255.0, ba as f32 / 255.0);
    let alpha = aa * p + ba * (1.0 - p);
    if alpha <= 0.0 { return Color32::TRANSPARENT; }
    let ch = |x: u8, y: u8| ((x as f32 * aa * p + y as f32 * ba * (1.0 - p)) / alpha).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(ch(ar, br), ch(ag, bg), ch(ab, bb), (alpha * 255.0).round() as u8)
}

impl Palette {
    pub fn light() -> Self {
        let (ink, line) = (hex(0x20242a), hex(0xdcd7c9));
        Palette {
            dark: false,
            bg: hex(0xffffff), bar: hex(0xe9e5d9), panel: hex(0xfffdf8), ink, muted: hex(0x67685f), line,
            accent: hex(0x98c6c3), accent_ink: hex(0x12303a), accent_strong: hex(0x2f7f7a), hover: rgba(0, 0, 0, 0.05), accent_soft: rgba(47, 127, 122, 0.14),
            map_track: hex(0xece8dc), map_line: hex(0x8a8b82), map_stroke: rgba(0, 0, 0, 0.35), map_text: hex(0x20242a), sel: rgba(152, 198, 195, 0.45),
            primer: hex(0x2f78bd), site_bg: rgba(168, 214, 184, 0.6), site: hex(0x20242a), row: hex(0xf5f2e9), row_on: hex(0xdcefe9), error: hex(0xb42318),
            ctl_line: mix(ink, 32.0, line),
        }
    }
    pub fn dark() -> Self {
        let (ink, line) = (hex(0xededeb), hex(0x333333));
        Palette {
            dark: true,
            bg: hex(0x121212), bar: hex(0x090909), panel: hex(0x1c1c1c), ink, muted: hex(0x9b9b97), line,
            accent: hex(0x98c6c3), accent_ink: hex(0x12303a), accent_strong: hex(0x98c6c3), hover: rgba(255, 255, 255, 0.07), accent_soft: rgba(152, 198, 195, 0.16),
            map_track: hex(0x2a2a2a), map_line: hex(0x7a7a76), map_stroke: rgba(255, 255, 255, 0.3), map_text: hex(0xededeb), sel: rgba(152, 198, 195, 0.30),
            primer: hex(0x7db8ec), site_bg: rgba(168, 214, 184, 0.3), site: hex(0xededeb), row: hex(0x232323), row_on: hex(0x263b39), error: hex(0xff8a80),
            ctl_line: mix(ink, 32.0, line),
        }
    }
    /// `color-mix(in srgb, var(--ink) pct%, transparent)`: the hover wash used all over app.css.
    pub fn ink_a(&self, pct: f32) -> Color32 { mix(self.ink, pct, Color32::TRANSPARENT) }
    /// `color-mix(in srgb, var(--accent) pct%, transparent)`: the selected row, the active menu item.
    pub fn accent_a(&self, pct: f32) -> Color32 { mix(self.accent, pct, Color32::TRANSPARENT) }
    /// `color-mix(in srgb, var(--accent) pct%, var(--panel))`
    pub fn accent_on_panel(&self, pct: f32) -> Color32 { mix(self.accent, pct, self.panel) }
    /// The glow of a focused input: `0 0 0 3px color-mix(in srgb, var(--accent) 35%, transparent)`.
    pub fn focus_ring(&self) -> Color32 { self.accent_a(35.0) }
    /// Neutral wash used for icon-button hover, `rgba(127,136,150,.18)`.
    pub fn icon_hover(&self) -> Color32 { rgba(127, 136, 150, 0.18) }
    pub fn icon_hover_strong(&self) -> Color32 { rgba(127, 136, 150, 0.28) }
    /// The sidebar tint: `color-mix(in srgb, var(--space-c) 14%, var(--bar))`.
    pub fn sidebar_bg(&self, space: Color32) -> Color32 { mix(space, 14.0, self.bar) }
    /// `.sb-ico` colour: `color-mix(in srgb, var(--space-c) 70%, var(--ink))`.
    pub fn space_ink(&self, space: Color32) -> Color32 { mix(space, 70.0, self.ink) }
}

static LIGHT: OnceLock<Palette> = OnceLock::new();
static DARK: OnceLock<Palette> = OnceLock::new();
pub fn light() -> &'static Palette { LIGHT.get_or_init(Palette::light) }
pub fn dark() -> &'static Palette { DARK.get_or_init(Palette::dark) }
/// The palette for the current theme of `ctx`.
pub fn pal(ctx: &Context) -> &'static Palette { if ctx.style().visuals.dark_mode { dark() } else { light() } }

// ---------------------------------------------------------------- fonts

pub const SEMIBOLD: &str = "semibold";
pub const BOLD: &str = "bold";
/// Weight 400, 600, 700 of the UI font.
pub fn fam_regular() -> FontFamily { FontFamily::Proportional }
pub fn fam_semibold() -> FontFamily { FontFamily::Name(SEMIBOLD.into()) }
pub fn fam_bold() -> FontFamily { FontFamily::Name(BOLD.into()) }
/// Inter against San Francisco (measured against the real app on macOS, same strings and sizes): regular text under 20 px is
/// about 3.2% wider in Inter (14 px: 461 px against 444 px; 13 px: 159 against 155), semibold and bold under 20 px match exactly,
/// and large bold titles (28 px) are 5% wider (SF switches to its tighter Display cut). Scaling the size by these ratios makes
/// line breaks and widths come out as in the real app; Inter's taller x-height then lands close to SF's.
const REGULAR_SCALE: f32 = 0.968;
const DISPLAY_SCALE: f32 = 0.95;
/// Regular weight (400) at `size` px.
pub fn font(size: f32) -> FontId { FontId::new(size * if size >= 20.0 { DISPLAY_SCALE } else { REGULAR_SCALE }, fam_regular()) }
/// Weight 600.
pub fn semibold(size: f32) -> FontId { FontId::new(if size >= 20.0 { size * DISPLAY_SCALE } else { size }, fam_semibold()) }
/// Weight 700.
pub fn bold(size: f32) -> FontId { FontId::new(if size >= 20.0 { size * DISPLAY_SCALE } else { size }, fam_bold()) }
/// The monospace face (`ui-monospace, Menlo, Consolas`): Hack, which shares Menlo's ancestry.
pub fn mono(size: f32) -> FontId { FontId::new(size, FontFamily::Monospace) }

/// Embed the fonts. Called once by [`apply`]'s first run (see [`App`](crate::App)).
pub fn install_fonts(ctx: &Context) { install_fonts_with(ctx, true) }
/// Only the embedded faces (what the glyph-coverage test checks, so it does not pass on a machine whose system fonts hide a gap).
pub fn install_bundled_fonts(ctx: &Context) { install_fonts_with(ctx, false) }
fn install_fonts_with(ctx: &Context, system: bool) {
    let mut d = FontDefinitions::empty();
    let mut add = |name: &str, bytes: &'static [u8]| { d.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes))); };
    add("inter-400", include_bytes!("../assets/fonts/Inter-400.ttf"));
    add("inter-600", include_bytes!("../assets/fonts/Inter-600.ttf"));
    add("inter-700", include_bytes!("../assets/fonts/Inter-700.ttf"));
    add("hack", include_bytes!("../assets/fonts/Hack-Regular.ttf"));
    add("fallback", include_bytes!("../assets/fonts/CloneBio-Fallback.ttf"));
    // Inter is a Latin subset: anything it lacks (triangles, warning sign, prime, Greek...) falls through to the fallback face and then Hack,
    // never to egui's tofu "?". `scripts/gen-fallback-font.py` builds the fallback face; the `glyph_coverage` test keeps the chain honest.
    let tail = |mut v: Vec<String>| { v.extend(["fallback".to_string(), "hack".to_string()]); v };
    d.families.insert(FontFamily::Proportional, tail(vec!["inter-400".into()]));
    d.families.insert(fam_semibold(), tail(vec!["inter-600".into(), "inter-400".into()]));
    d.families.insert(fam_bold(), tail(vec!["inter-700".into(), "inter-400".into()]));
    d.families.insert(FontFamily::Monospace, vec!["hack".into(), "inter-400".into(), "fallback".into()]);
    // Last resort for characters in a user's own file names and notes (arrows, maths, symbols, accents Inter's subset lacks): the system's small
    // symbol font where there is one, read from disk rather than embedded. CJK and emoji stay out: those fonts are tens of megabytes.
    if system { for path in ["/System/Library/Fonts/Apple Symbols.ttf", "C:\\Windows\\Fonts\\seguisym.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            d.font_data.insert("system-symbols".into(), Arc::new(FontData::from_owned(bytes)));
            for fam in d.families.values_mut() { fam.push("system-symbols".into()); }
            break;
        }
    } }
    ctx.set_fonts(d);
}

// ---------------------------------------------------------------- shadows

fn shadow(y: i8, blur: u8, alpha: f32) -> Shadow { Shadow { offset: [0, y], blur, spread: 0, color: rgba(0, 0, 0, alpha) } }
/// `0 24px 70px rgba(0,0,0,.4)`: the command box.
pub fn shadow_command() -> Shadow { shadow(24, 70, 0.4) }
/// `0 10px 30px rgba(0,0,0,.28)`: the right-click menu.
pub fn shadow_menu() -> Shadow { shadow(10, 30, 0.28) }
/// `0 12px 34px rgba(0,0,0,.28)`: dropdown menus.
pub fn shadow_dropdown() -> Shadow { shadow(12, 34, 0.28) }
/// `0 12px 34px rgba(0,0,0,.24)`: floating cards.
pub fn shadow_card() -> Shadow { shadow(12, 34, 0.24) }
/// `0 4px 16px rgba(0,0,0,.14)`: toasts.
pub fn shadow_toast() -> Shadow { shadow(4, 16, 0.14) }

// ---------------------------------------------------------------- applying

/// Which theme the user asked for (Settings > Theme: System / Light / Dark).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode { #[default] System, Light, Dark }

impl ThemeMode {
    /// Resolve to dark or not; `System` follows the operating system.
    pub fn is_dark(self, ctx: &Context) -> bool {
        match self { ThemeMode::Light => false, ThemeMode::Dark => true, ThemeMode::System => ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(false) }
    }
}

fn wv(p: &Palette, fill: Color32, stroke: Stroke, fg: Color32, radius: u8) -> WidgetVisuals {
    let _ = p;
    WidgetVisuals { bg_fill: fill, weak_bg_fill: fill, bg_stroke: stroke, corner_radius: CornerRadius::same(radius), fg_stroke: Stroke::new(1.0_f32, fg), expansion: 0.0 }
}

/// Set egui's Visuals and Style from the palette. Call when the theme changes (cheap enough to call every frame, but needless).
pub fn apply(ctx: &Context, dark: bool) {
    let p = if dark { dark_ref() } else { light() };
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.dark_mode = dark;
    v.override_text_color = Some(p.ink);
    v.hyperlink_color = p.accent_strong;
    v.faint_bg_color = p.row;
    v.extreme_bg_color = p.panel; // text edit background
    v.code_bg_color = p.bg;
    v.warn_fg_color = p.error;
    v.error_fg_color = p.error;
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CornerRadius::same(px::R_DIALOG);
    v.window_shadow = shadow_card();
    v.popup_shadow = shadow_menu();
    v.menu_corner_radius = CornerRadius::same(px::R_MENU);
    v.selection = Selection { bg_fill: p.sel, stroke: Stroke::new(1.0_f32, p.accent_strong) };
    v.text_cursor.stroke = Stroke::new(2.0_f32, p.accent);
    v.striped = false;
    v.slider_trailing_fill = true;
    v.indent_has_left_vline = false;
    v.button_frame = true;
    v.widgets.noninteractive = wv(p, p.bg, Stroke::new(1.0_f32, p.line), p.ink, px::R_BUTTON);
    // `button`: panel background, 1px line border; hover: accent border (app.css line 5).
    v.widgets.inactive = wv(p, p.panel, Stroke::new(1.0_f32, p.line), p.ink, px::R_BUTTON);
    v.widgets.hovered = wv(p, p.panel, Stroke::new(1.0_f32, p.accent), p.ink, px::R_BUTTON);
    v.widgets.active = wv(p, p.accent_on_panel(28.0), Stroke::new(1.0_f32, p.accent), p.ink, px::R_BUTTON);
    v.widgets.open = wv(p, p.panel, Stroke::new(1.0_f32, p.accent), p.ink, px::R_BUTTON);
    ctx.set_visuals(v);

    let mut s = (*ctx.style()).clone();
    let mut ts = BTreeMap::new();
    ts.insert(TextStyle::Small, font(px::FONT_SMALL));
    ts.insert(TextStyle::Body, font(px::FONT_BASE));
    ts.insert(TextStyle::Button, font(px::FONT_BASE));
    ts.insert(TextStyle::Heading, semibold(20.0));
    ts.insert(TextStyle::Monospace, mono(12.0));
    s.text_styles = ts;
    s.spacing.item_spacing = Vec2::new(8.0, 6.0);
    s.spacing.button_padding = Vec2::new(12.0, 6.0); // `button { padding: 6px 12px }`
    s.spacing.window_margin = Margin::same(22);
    s.spacing.menu_margin = Margin::same(5);
    s.spacing.interact_size = Vec2::new(30.0, 24.0);
    s.spacing.icon_width = px::CHECKBOX;
    s.spacing.icon_width_inner = 9.0;
    s.spacing.icon_spacing = 7.0;
    s.spacing.indent = 18.0;
    s.spacing.text_edit_width = 220.0;
    s.spacing.tooltip_width = 360.0;
    s.spacing.scroll = ScrollStyle {
        // solid: the 10px gutter is reserved beside the content (5px thumb + 2.5px each side), so a bar never covers anything
        floating: false, bar_width: px::SCROLLBAR / 2.0, floating_width: px::SCROLLBAR / 2.0, floating_allocated_width: 0.0, handle_min_length: 24.0,
        bar_inner_margin: px::SCROLLBAR / 4.0, bar_outer_margin: px::SCROLLBAR / 4.0, foreground_color: false,
        dormant_background_opacity: 0.0, active_background_opacity: 0.0, interact_background_opacity: 0.0,
        dormant_handle_opacity: 1.0, active_handle_opacity: 1.0, interact_handle_opacity: 1.0,
    };
    s.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    ctx.set_style(s);
}

fn dark_ref() -> &'static Palette { dark() }

/// Scrollbar thumb colours (`color-mix(ink 22%)` resting, 42% hover). Used by [`crate::widgets::scroll_area`].
pub fn scroll_thumb(p: &Palette, hover: bool) -> Color32 { p.ink_a(if hover { 42.0 } else { 22.0 }) }
