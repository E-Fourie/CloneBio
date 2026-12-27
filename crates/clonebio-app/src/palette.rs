//! The command palette (`main:app/js/palette.js`, `.cmd*` in app.css): Cmd/Ctrl+K, type to filter, arrows and Enter.
//! The command list is a stub: open items, the five tools, and a few shell actions. Add real commands to [`items`].
use crate::{icons::Icon, state::{AppCtx, TabId}, theme::{self, pal, px}, view::ViewKind, widgets::{self, kbd_sized, TextInput}};
use eframe::egui::{self, vec2, Area, Color32, Context, CornerRadius, Frame, Id, Key, Margin, Order, Sense, Stroke};

#[derive(Clone, Debug)]
pub enum Action { Focus(TabId), OpenTool(ViewKind), NewSequence, NewBench, ToggleSidebar, ToggleTheme, Toast(&'static str), Cmd(crate::glue::Cmd) }

#[derive(Clone, Debug)]
pub struct Item { pub label: String, pub group: &'static str, pub hint: String, pub icon: Option<Icon>, pub action: Action }

#[derive(Default)]
pub struct PaletteState { pub query: String, pub active: usize, was_open: bool }

pub const MOD: &str = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };

/// Everything the palette can run, like `openPalette()` in app.js.
pub fn items(ctx: &AppCtx) -> Vec<Item> {
    use crate::glue::Cmd;
    let mut v = vec![];
    for t in &ctx.tabs {
        let hint = if ctx.benches.len() > 1 { ctx.benches.iter().find(|b| b.id == t.bench).map(|b| b.name.clone()).unwrap_or_default() } else { String::new() };
        v.push(Item { label: t.title.clone(), group: "Open items", hint, icon: Some(t.icon), action: Action::Focus(t.id) });
    }
    // the order and wording of `openPalette()` in app.js; the shortcut hints use ⇧ and ⌥ on every platform there
    let act = |label: &str, hint: String, icon, action| Item { label: label.into(), group: "Actions", hint, icon, action };
    let m = |k: &str| format!("{MOD} {k}");
    v.push(act("New sequence", m("N"), None, Action::NewSequence));
    v.push(act("New protein sequence", m("⇧ N"), None, Action::Cmd(Cmd::NewProtein)));
    v.push(act("Open files…", m("O"), None, Action::Cmd(Cmd::Open)));
    v.push(act("Open a folder…", m("⇧ O"), None, Action::Cmd(Cmd::OpenFolder)));
    v.push(act("New Bench", String::new(), None, Action::NewBench));
    for k in ViewKind::TOOLS { v.push(act(k.tool_label(), String::new(), None, Action::OpenTool(k))); }
    v.push(act("Open a gel image…", String::new(), None, Action::Cmd(Cmd::Open)));
    for (label, id) in [("Cloning: restriction cloning", "restriction"), ("Cloning: Golden Gate", "golden"), ("Cloning: overlap assembly", "overlap"), ("Cloning: TA / blunt", "ends"), ("Cloning: ligation calculator", "ligation")] { v.push(act(label, String::new(), None, Action::Cmd(Cmd::Cloning(id)))); }
    let seq = ctx.active.and_then(|id| ctx.tabs.iter().find(|t| t.id == id)).is_some_and(|t| t.kind == ViewKind::Sequence);
    if seq {
        v.push(act("Save", m("S"), None, Action::Cmd(Cmd::Save)));
        v.push(act("Save as…", m("⇧ S"), None, Action::Cmd(Cmd::SaveAs)));
        v.push(act("Export as FASTA…", String::new(), None, Action::Cmd(Cmd::ExportFasta)));
        for k in crate::glue::ExportKind::ALL { v.push(act(&format!("Export: {}", k.label()), String::new(), None, Action::Cmd(Cmd::Export(k)))); }
        v.push(act("Find known features", m("⇧ D"), None, Action::Cmd(Cmd::DetectFeatures)));
        v.push(act("Find in sequence", m("F"), None, Action::Cmd(Cmd::Find)));
        v.push(act("Insert bases…", m("I"), None, Action::Cmd(Cmd::InsertBases)));
        v.push(act("Copy reverse complement", m("⇧ C"), None, Action::Cmd(Cmd::CopyRc)));
        v.push(act("Copy as 1-letter amino acids", String::new(), None, Action::Cmd(Cmd::CopyAa1)));
        v.push(act("Copy as 3-letter amino acids", String::new(), None, Action::Cmd(Cmd::CopyAa3)));
        v.push(act("New annotation from selection", m("T"), None, Action::Cmd(Cmd::NewAnnotation)));
        v.push(act("New primer from selection", m("R"), None, Action::Cmd(Cmd::NewPrimer)));
        for (label, tab) in [("Cuts and enzymes", crate::views::workbench::Tab::Cuts), ("Digest", crate::views::workbench::Tab::Digest), ("Primers", crate::views::workbench::Tab::Primers), ("Features list", crate::views::workbench::Tab::Features), ("Protein", crate::views::workbench::Tab::Protein)] { v.push(act(&format!("Show {label}"), String::new(), None, Action::Cmd(Cmd::DockTab(tab)))); }
        v.push(act("Close tab", m("W"), None, Action::Cmd(Cmd::CloseTab)));
    }
    if seq {
        for (label, id) in [("CRISPR: guide finder (Cas9, Cas12a)", "crispr-guides"), ("CRISPR: Cas13 guides (RNA targeting)", "crispr-cas13"), ("CRISPR: prime editing pegRNAs", "crispr-prime"), ("CRISPR: Sanger edit inference (ICE)", "crispr-ice"), ("CRISPR: amplicon NGS editing analysis", "crispr-amplicon")] { v.push(act(label, String::new(), None, Action::Cmd(Cmd::Ext(id)))); }
    }
    v.push(act("Gateway cloning (BP / LR)", String::new(), None, Action::Cmd(Cmd::Cloning("gateway"))));
    v.push(act("Show or hide the sidebar", m("B"), None, Action::ToggleSidebar));
    v.push(act("Settings", m(","), None, Action::Cmd(Cmd::Settings)));
    v.push(act("User guide", "F1".into(), None, Action::Cmd(Cmd::Help)));
    v.push(act("Keyboard shortcuts", m("/"), None, Action::Cmd(Cmd::Shortcuts)));
    v.push(act("Run the self-test", String::new(), None, Action::Cmd(Cmd::SelfTest)));
    v.push(act("Check for updates", String::new(), None, Action::Cmd(Cmd::CheckUpdates)));
    v.push(act("Switch light and dark", String::new(), None, Action::ToggleTheme));
    for (label, c) in [("qPCR primer and probe design", Cmd::Assay(0)), ("LAMP primer design", Cmd::Assay(1)), ("RNA folding (minimum free energy)", Cmd::Assay(2)), ("Sanger reads", Cmd::NewSanger), ("Align reads from a BAM file", Cmd::NewBam)] { v.push(act(label, String::new(), None, Action::Cmd(c))); }
    v
}

pub fn run(ctx: &mut AppCtx, a: Action) {
    match a {
        Action::Focus(id) => ctx.active = Some(id),
        Action::OpenTool(k) => ctx.open_tool(k),
        Action::NewSequence => { ctx.open(ViewKind::Sequence, None); }
        Action::NewBench => ctx.new_bench(),
        Action::ToggleSidebar => ctx.toggle_sidebar(),
        Action::ToggleTheme => ctx.theme_mode = if ctx.dark { theme::ThemeMode::Light } else { theme::ThemeMode::Dark },
        Action::Toast(m) => ctx.toast(m),
        Action::Cmd(c) => ctx.glue.queue.push(c),
    }
}

/// Draw the palette if open. Returns the action to run, if one was chosen.
pub fn show(egui_ctx: &Context, app: &mut AppCtx, st: &mut PaletteState) {
    if !app.palette_open { st.was_open = false; return; }
    if !st.was_open { st.query.clear(); st.active = 0; st.was_open = true; }
    let p = pal(egui_ctx);
    let screen = egui_ctx.content_rect();
    // backdrop
    Area::new(Id::new("cmd-backdrop")).order(Order::Foreground).fixed_pos(screen.min).show(egui_ctx, |ui| {
        let r = ui.allocate_rect(screen, Sense::click());
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(115));
        if r.clicked() { app.palette_open = false; }
    });
    let all = items(app);
    let q = st.query.trim().to_lowercase();
    let shown: Vec<&Item> = all.iter().filter(|i| q.is_empty() || format!("{} {}", i.label, i.group).to_lowercase().contains(&q)).collect();
    st.active = st.active.min(shown.len().saturating_sub(1));
    let (down, up, enter, esc) = egui_ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if down { st.active = (st.active + 1).min(shown.len().saturating_sub(1)); }
    if up { st.active = st.active.saturating_sub(1); }
    let w = 620f32.min(screen.width() * 0.92);
    let mut chosen: Option<Action> = None;
    let frame = Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(px::R_COMMAND_BOX)).shadow(theme::shadow_command());
    Area::new(Id::new("cmd-box")).order(Order::Foreground).fixed_pos(egui::pos2(screen.center().x - w / 2.0, screen.min.y + screen.height() * 0.12)).show(egui_ctx, |ui| {
        frame.show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // the input row
            Frame::NONE.inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(32.0); // `.cmd-in { padding: 4px 0 }` on a 24px line
                    ui.spacing_mut().item_spacing.x = 10.0;
                    crate::icons::icon(ui, Icon::Search, 18.0, p.muted);
                    let id = Id::new("cmd-input");
                    let r = TextInput::new(&mut st.query).id(id).borderless().font_size(16.0).hint("Search open items, or type a command").width(ui.available_width()).show(ui);
                    r.request_focus();
                    if r.changed() { st.active = 0; }
                });
            });
            widgets::hairline(ui, p.line);
            Frame::NONE.inner_margin(Margin::same(6)).show(ui, |ui| {
                // `.cmd-list { max-height: min(52vh, 420px) }`: as tall as its rows, up to that. The height is worked out from the rows
                // rather than left to egui: an `Area` lays its content out inside last frame's rectangle, so a list that once came out short
                // (the first frame, or a search with few hits) could never grow back to full height.
                let mut rows_h: f32 = if shown.is_empty() { 18.0 + 21.0 + 18.0 } else { 0.0 };
                let mut grp = "\u{0}";
                for it in &shown { if it.group != grp && !it.group.is_empty() { rows_h += 10.0 + 16.5 + 4.0; } grp = it.group; rows_h += 14.0 * 1.5 + 16.0; }
                let list_h = (screen.height() * 0.52).min(420.0).min(rows_h.ceil());
                widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("cmd-list").min_scrolled_height(list_h).max_height(list_h).auto_shrink([false, false]), |ui| {
                    if shown.is_empty() {
                        ui.add_space(18.0);
                        ui.vertical_centered(|ui| ui.label(egui::RichText::new("Nothing matches.").color(p.muted).font(theme::font(14.0))));
                        ui.add_space(18.0);
                    }
                    let mut last = "\u{0}";
                    for (i, it) in shown.iter().enumerate() {
                        if it.group != last && !it.group.is_empty() {
                            ui.add_space(10.0);
                            let g = widgets::tracked(ui.painter(), &it.group.to_uppercase(), theme::semibold(11.0), p.muted, 0.06 * 11.0);
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 11.0 * 1.5), Sense::hover());
                            ui.painter().galley(egui::pos2(r.min.x + 10.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                            ui.add_space(4.0);
                        }
                        last = it.group;
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0 * 1.5 + 16.0), Sense::click());
                        if resp.hovered() && resp.contains_pointer() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) { st.active = i; }
                        if i == st.active { ui.painter().rect_filled(rect, CornerRadius::same(9), p.accent_a(28.0)); if down || up { ui.scroll_to_rect(rect, None); } }
                        let mut x = rect.min.x + 10.0;
                        if let Some(ic) = it.icon { crate::icons::paint(ui.painter(), egui::Rect::from_center_size(egui::pos2(x + 8.5, rect.center().y), vec2(17.0, 17.0)), ic, p.muted); }
                        if it.icon.is_some() { x += 17.0 + 10.0; }
                        let hint_w = if it.hint.is_empty() { 0.0 } else { 70.0 };
                        let g = widgets::ellipsis(ui.painter(), &it.label, theme::font(14.0), p.ink, rect.max.x - x - 10.0 - hint_w);
                        ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                        if !it.hint.is_empty() {
                            let gh = widgets::kbd_galley(ui.painter(), &it.hint, 11.0, p.muted);
                            let kw = gh.size().x + 12.0 + 2.0;
                            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::pos2(rect.max.x - 10.0 - kw, rect.center().y - 7.5), vec2(kw, 15.0))));
                            kbd_sized(&mut child, &it.hint, 11.0, 5.0);
                        }
                        if resp.clicked() { chosen = Some(it.action.clone()); }
                    }
                });
            });
        });
    });
    if enter { if let Some(it) = shown.get(st.active) { chosen = Some(it.action.clone()); } }
    if let Some(a) = chosen { app.palette_open = false; run(app, a); }
    if esc { app.palette_open = false; }
}
