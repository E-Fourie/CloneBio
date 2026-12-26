//! The windows of the application glue: Settings, the user guide, the shortcuts list, About, the update bar
//! and the folder pane of the sidebar. Ports of `settings-dialog.js`, `help-dialog.js`, `folder-pane.js` and the
//! update bar of `app.js`.
use super::{Cmd, Modal};
use crate::{
    help_data::TOPICS, state::AppCtx,
    theme::{self, pal, Palette},
    widgets::{self, checkbox, dialog_buttons, radio, Btn, Dialog, TextInput},
};
use clonebio_core::thermo;
use clonebio_host::dialogs::{BoxKind, MessageBox};
use clonebio_net::updates::{self, Check};
use eframe::egui::{self, pos2, vec2, Color32, Context, RichText, Sense, Stroke, Ui};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `[id, name, one line about the page]` of the Settings window.
pub const PAGES: [(&str, &str, &str); 9] = [
    ("general", "General", "How CloneBio looks and behaves, and what version you have."),
    ("enzymes", "Enzymes", "Which enzymes are shown, and how methylation affects them."),
    ("gels", "Simulate Gel", "What a new simulated gel starts with."),
    ("gelimages", "Gel images", "What the Gel Image Editor starts with."),
    ("primers", "Primers", "Conditions used for melting temperatures and primer checks."),
    ("cloning", "Cloning", "What the cloning wizards start with."),
    ("codons", "Codons and proteins", "Host and choices for turning proteins into DNA."),
    ("alignment", "Alignment", "Scores used when sequences are lined up."),
    ("blast", "BLAST", "Searching NCBI from the BLAST tab."),
];

pub struct SettingsState { pub page: usize, pub fields: HashMap<&'static str, String> }
impl SettingsState {
    pub fn new(app: &AppCtx) -> Self {
        let mut s = SettingsState { page: 0, fields: HashMap::new() };
        let c = thermo::load_conditions(non_empty(&app.glue.settings["pcrConditions"]));
        s.fields.insert("mono", c.mono_mm.to_string()); s.fields.insert("mg", c.mg_mm.to_string());
        s.fields.insert("dntp", c.dntp_mm.to_string()); s.fields.insert("primer", c.primer_nm.to_string());
        s.fields.insert("email", app.ncbi_email.clone());
        s
    }
}
fn non_empty(v: &Value) -> Option<&Value> { if v.as_object().is_none_or(|o| o.is_empty()) { None } else { Some(v) } }

fn set_setting(app: &mut AppCtx, key: &str, v: Value) { app.glue.settings["settings"][key] = v; super::apply_settings(app); }

// ───────────────────────────────────────────────────────────── the update bar

pub fn check_updates(app: &mut AppCtx, manual: bool) {
    let Some(n) = app.glue.native.clone() else { if manual { app.toast("Update checks work in the desktop app."); } return };
    app.glue.update.manual = manual;
    app.glue.update.waiting = true;
    let slot = app.glue.update.shared.clone();
    let env = updates::Env { platform: n.platform.os.clone(), portable: n.portable.portable };
    std::thread::spawn(move || {
        let t = clonebio_net::transport::UreqTransport::new();
        let r = updates::check(VERSION, &t, &env);
        *slot.lock().unwrap() = Some(r);
    });
    app.glue.settings["settings"]["lastUpdateCheck"] = json!(n.platform.now_ms() as i64);
}

/// The bar under the title bar: "CloneBio x is available." with its buttons (nothing when there is nothing to say).
pub fn update_bar(ui: &mut Ui, app: &mut AppCtx, p: &'static Palette) {
    let arrived = app.glue.update.shared.lock().unwrap().take();
    if let Some(r) = arrived {
        app.glue.update.waiting = false;
        // A check the person asked for answers in a system dialog: the bar below the title bar sits in the main window, which is
        // behind the Settings window when the check was started from there.
        let ask = |app: &AppCtx, kind: BoxKind, msg: &str, buttons: &[&str]| -> usize {
            app.glue.native.clone().map(|n| n.dialogs.message_box(&MessageBox::ask(kind, msg, "", buttons))).unwrap_or(0)
        };
        let manual = app.glue.update.manual;
        match &r {
            Check::Available { version, download, url, .. } => {
                app.glue.update.shown = Some(r.clone());
                if manual {
                    let install = super::update::action(app, &r) == updates::Action::Install;
                    let label = if install { "Update now" } else if download.is_some() { "Download" } else { "Open page" };
                    if ask(app, BoxKind::Question, &format!("CloneBio {version} is available."), &["Later", label]) == 1 {
                        if install { super::update::start(app, &r); }
                        else if let Some(n) = app.glue.native.clone() { n.dialogs.open_external(&download.clone().unwrap_or_else(|| url.clone())); }
                        app.glue.update.shown = None;
                    }
                }
            }
            Check::Latest { version } => if manual { ask(app, BoxKind::Info, &format!("You have the newest version ({version})."), &["OK"]); },
            Check::Error { message } => if manual { ask(app, BoxKind::Warning, message, &["OK"]); },
        }
    }
    let text = match (&app.glue.update.shown, &app.glue.update.note) { (Some(Check::Available { version, .. }), _) => format!("CloneBio {version} is available."), (_, Some(n)) => n.clone(), _ => return };
    let install = app.glue.update.shown.clone().filter(|c| super::update::action(app, c) == updates::Action::Install);
    let (url, label) = match &app.glue.update.shown { Some(Check::Available { download, url, .. }) => (Some(download.clone().unwrap_or_else(|| url.clone())), if download.is_some() { "Download" } else { "Open page" }), _ => (None, "") };
    let (mut open, mut later, mut go) = (false, false, false);
    egui::Frame::NONE.fill(theme::mix(p.accent, 30.0, p.panel)).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(RichText::new(&text).font(theme::font(13.0)).color(p.ink));
            if install.is_some() { if Btn::new(if app.glue.x.install.busy { "Updating…" } else { "Update now" }).primary().show(ui).clicked() && !app.glue.x.install.busy { go = true; } if Btn::new("Open page").show(ui).clicked() { open = true; } }
            else if url.is_some() && Btn::new(label).primary().show(ui).clicked() { open = true; }
            if Btn::new(if url.is_some() { "Later" } else { "OK" }).show(ui).clicked() { later = true; }
        });
    });
    widgets::hairline(ui, p.line);
    if go { if let Some(c) = install.clone() { super::update::start(app, &c); } return }
    let url = if install.is_some() { match &app.glue.update.shown { Some(Check::Available { url, .. }) => Some(url.clone()), _ => url } } else { url };
    if open { if let (Some(u), Some(n)) = (url, app.glue.native.clone()) { n.dialogs.open_external(&u); } }
    if later || open { app.glue.update.shown = None; app.glue.update.note = None; }
}

// ───────────────────────────────────────────────────────────── the folder pane

#[derive(Default)]
pub struct FolderPaneState { pub search: HashMap<String, String>, pub open_dirs: std::collections::HashSet<(String, String)>, pub cache: HashMap<(String, String), (Vec<Value>, f64)> }

type Row = (String, String, bool, usize);

fn walk(app: &mut AppCtx, n: &crate::native::Native, root: &str, dir: &str, depth: usize, now: f64, out: &mut Vec<Row>) {
    let key = (root.to_string(), dir.to_string());
    let stale = app.glue.folder.cache.get(&key).is_none_or(|(_, t)| now - t > 3.0);
    if stale { let r = n.folders.list_dir(root, dir, None); app.glue.folder.cache.insert(key.clone(), (r.entries, now)); }
    let entries = app.glue.folder.cache.get(&key).map(|c| c.0.clone()).unwrap_or_default();
    let mut here: Vec<(String, String, bool)> = entries.iter().map(|e| (e["rel"].as_str().unwrap_or("").to_string(), e["name"].as_str().unwrap_or("").to_string(), e["kind"] == "dir")).collect();
    here.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    for (rel, nm, is_dir) in here {
        if !is_dir && !clonebio_host::extensions::is_listed_in_folder(&nm.rsplit('.').next().unwrap_or("").to_lowercase()) { continue }
        let open = is_dir && app.glue.folder.open_dirs.contains(&(root.to_string(), rel.clone()));
        out.push((rel.clone(), nm, is_dir, depth));
        if open { walk(app, n, root, &rel, depth + 1, now, out); }
    }
}

/// `folder-pane.js`: each folder of the bench with a search box and its sequence files (folders open on click); click a file to open it.
pub fn folder_pane(ui: &mut Ui, app: &mut AppCtx, p: &'static Palette) {
    let folders = app.glue.bench_folders.get(&app.active_bench).cloned().unwrap_or_default();
    let Some(n) = app.glue.native.clone() else { return };
    if folders.is_empty() { return }
    let now = ui.input(|i| i.time);
    let mut open_path: Option<std::path::PathBuf> = None;
    let mut remove: Option<String> = None;
    ui.add_space(8.0);
    for (root, path) in &folders {
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string_lossy().to_string());
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            widgets::section_label(ui, &name);
            if widgets::icon_button(ui, crate::icons::Icon::Close, "Close this folder").clicked() { remove = Some(root.clone()); }
        });
        let q = app.glue.folder.search.entry(root.clone()).or_default();
        ui.add_space(2.0);
        TextInput::new(q).hint("Search this folder").width(ui.available_width() - 6.0).show(ui);
        ui.add_space(4.0);
        let query = q.trim().to_lowercase();
        if query.is_empty() {
            let mut out = vec![];
            walk(app, &n, root, "", 0, now, &mut out);
            if out.is_empty() { ui.label(RichText::new("No sequence files here.").font(theme::font(12.5)).color(p.muted)); }
            for (rel, nm, is_dir, depth) in out.into_iter().take(400) {
                let opened = app.glue.folder.open_dirs.contains(&(root.clone(), rel.clone()));
                let label = format!("{}{}{}", "    ".repeat(depth), if is_dir { if opened { "v " } else { "> " } } else { "" }, nm);
                let r = ui.add(egui::Label::new(RichText::new(label).font(theme::font(13.0)).color(p.ink)).truncate().sense(egui::Sense::click()));
                if r.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
                if !is_dir { widgets::ctx_menu(&r, |ui| { if let Some(f) = n.folders.resolve(root, &rel) { super::ctxmenus::file_menu(ui, &f, &mut app.glue.acts); } }); }
                if r.clicked() {
                    if is_dir { let k = (root.clone(), rel.clone()); if !app.glue.folder.open_dirs.remove(&k) { app.glue.folder.open_dirs.insert(k); } }
                    else if let Some(f) = n.folders.resolve(root, &rel) { open_path = Some(f); }
                }
            }
        } else {
            let (hits, _) = n.folders.find(root, &query, Some(100));
            if hits.is_empty() { ui.label(RichText::new("Nothing matches.").font(theme::font(12.5)).color(p.muted)); }
            for h in hits {
                let rel = h["rel"].as_str().unwrap_or("").to_string();
                if h["kind"] == "dir" { continue }
                let nm = h["name"].as_str().unwrap_or(&rel).to_string();
                let r = ui.add(egui::Label::new(RichText::new(nm).font(theme::font(13.0)).color(p.ink)).truncate().sense(egui::Sense::click()));
                widgets::ctx_menu(&r, |ui| { if let Some(f) = n.folders.resolve(root, &rel) { super::ctxmenus::file_menu(ui, &f, &mut app.glue.acts); } });
                if r.clicked() { if let Some(f) = n.folders.resolve(root, &rel) { open_path = Some(f); } }
            }
        }
        ui.add_space(6.0);
    }
    if let Some(r) = remove {
        n.roots.remove_folder(&r);
        if let Some(l) = app.glue.bench_folders.get_mut(&app.active_bench) { l.retain(|(x, _)| *x != r); }
    }
    if let Some(f) = open_path { super::open_paths(app, &[f]); }
}

// ───────────────────────────────────────────────────────────── the modal windows

pub fn show(ctx: &Context, app: &mut AppCtx) {
    let Some(mut modal) = app.glue.modal.take() else { return };
    let p = pal(ctx);
    let mut keep = true;
    let toasts: Vec<String> = vec![];
    match &mut modal {
        Modal::Settings(st) => keep = settings_window(ctx, app, st, p),
        Modal::Help { topic, query } => keep = help_window(ctx, topic, query, p),
        Modal::Shortcuts => keep = shortcuts_window(ctx, p),
        Modal::SelfTest(st) => keep = crate::views::design::hud::selftest_window(ctx, st, p),
        Modal::About => keep = false,
        Modal::Rename { .. } | Modal::Bench { .. } => keep = super::ctxmenus::dialog(ctx, app, &mut modal),
        Modal::Note { tab, text, items } => { let t = *tab; keep = super::extras::note_dialog(ctx, app, t, text, items); }
        Modal::Picker { picker, docs, path } => {
            if let Some(ans) = picker.show(ctx) {
                keep = false;
                if let Some(pk) = ans {
                    let single = pk.indices.len() == 1;
                    let mut opened = 0;
                    for i in pk.indices { if let Some(d) = docs.get(i).cloned() { super::open_doc_from(app, d, path.clone().filter(|_| single), "fasta"); opened += 1; } }
                    if opened > 0 { let nm = path.as_ref().map(|p| super::base_name(p)).unwrap_or_default(); app.toast(if opened == 1 { format!("Opened 1 record from \"{nm}\".") } else { format!("Opened {opened} records from \"{nm}\".") }); }
                }
            }
        }
        Modal::Molecule { ask, name, bytes, path } => {
            if let Some(ans) = ask.show(ctx) {
                keep = false;
                let parsed = if ans.is_empty() { clonebio_core::formats::parse(name, bytes, None) } else { clonebio_core::formats::reparse_as(name, bytes, ans) };
                if let Ok(pr) = parsed { let fmt = pr.format.clone(); for mut d in pr.docs { if super::generic_name(&d.name) { d.name = super::stem(name); } super::open_doc_from(app, d, path.clone(), &fmt); } }
            }
        }
    }
    for t in toasts { app.toast(t); }
    if keep && app.glue.modal.is_none() { app.glue.modal = Some(modal); }
}

/// The text of a guide topic: `## ` headings, `- ` bullets, paragraphs; `.help-text` (14px/1.55, h3 15px, lists indented 40px).
fn help_text(ui: &mut Ui, text: &str, p: &'static Palette) {
    let w = ui.available_width().min(70.0 * 7.7);
    let lh = 14.0 * 1.55;
    for block in text.split('\n') {
        let b = block.trim();
        if b.is_empty() { continue }
        if let Some(h) = b.strip_prefix("## ") {
            ui.add_space(20.0);
            ui.label(RichText::new(h).font(theme::bold(15.0)).color(p.ink));
            ui.add_space(6.0);
        } else if let Some(li) = b.strip_prefix("- ") {
            let g = widgets::wrapped(ui.painter(), li, theme::font(14.0), p.ink, w - 40.0, lh);
            let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 8.0), Sense::hover());
            ui.painter().circle_filled(egui::pos2(r.min.x + 32.0, r.min.y + 4.0 + lh / 2.0), 2.5, p.ink);
            ui.painter().galley(egui::pos2(r.min.x + 40.0, r.min.y + 4.0 + 2.0), g, Color32::PLACEHOLDER);
        } else {
            let g = widgets::wrapped(ui.painter(), b, theme::font(14.0), p.ink, w, lh);
            let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
            ui.painter().galley(egui::pos2(r.min.x, r.min.y + 8.0 + 2.0), g, Color32::PLACEHOLDER);
        }
    }
}

fn help_window(ctx: &Context, topic: &mut usize, query: &mut String, p: &'static Palette) -> bool {
    let mut open = true;
    let mut close = false;
    let q = query.trim().to_lowercase();
    let list: Vec<usize> = (0..TOPICS.len()).filter(|&i| q.is_empty() || format!("{} {}", TOPICS[i].1, TOPICS[i].2).to_lowercase().contains(&q)).collect();
    if !list.contains(topic) { if let Some(&f) = list.first() { *topic = f; } }
    let (cur, picked) = (*topic, std::cell::Cell::new(None));
    Dialog::new("dlg-help", "User guide").width(860.0).show_split(ctx, &mut open, |ui| {
        widgets::split_layout(ui, "help", |ui| {
            TextInput::new(query).hint("Search the guide").width(ui.available_width()).show(ui);
            ui.add_space(6.0);
            for &i in &list { if widgets::nav_button(ui, TOPICS[i].1, cur == i, 13.5).clicked() { picked.set(Some(i)); } }
            if list.is_empty() { ui.label(RichText::new("Nothing matches.").font(theme::font(12.5)).color(p.muted)); }
        }, |ui| {
            if let Some(t) = list.contains(&cur).then(|| TOPICS[cur]) {
                ui.label(RichText::new(t.1).font(theme::bold(14.0)).color(p.ink));
                ui.add_space(8.0);
                help_text(ui, t.2, p);
            }
        });
    }, |ui| { if Btn::new("Close").primary().show(ui).clicked() { close = true; } });
    if let Some(i) = picked.get() { *topic = i; }
    open && !close
}

fn shortcuts_window(ctx: &Context, p: &'static Palette) -> bool {
    let mut open = true;
    let mut close = false;
    let m = crate::palette::MOD;
    let mac = cfg!(target_os = "macos");
    let groups: Vec<(&str, Vec<(&str, String)>)> = vec![
        ("Files", vec![("New sequence", format!("{m} N")), ("New protein sequence", format!("{m} Shift N")), ("New gel", format!("{m} Shift G")), ("Cloning", format!("{m} Shift K")), ("Alignment", format!("{m} Shift A")), ("New annotation from selection", format!("{m} T")), ("New primer (check where it binds)", format!("{m} R")), ("Insert bases (type or paste a sequence)", format!("{m} I")), ("Settings", format!("{m} ,")), ("Open files", format!("{m} O")), ("Open a folder", format!("{m} Shift O")), ("Save (to the file you last saved)", format!("{m} S")), ("Save as…", format!("{m} Shift S")), ("Export as FASTA", format!("{m} Shift E")), ("Close tab", format!("{m} W"))]),
        ("Around the app", vec![("Search or run a command", format!("{m} K")), ("Show or hide the sidebar", format!("{m} B"))]),
        ("Tabs", vec![("Next tab", "Ctrl Tab".into()), ("Previous tab", "Ctrl Shift Tab".into()), ("Go to tab 1–8 (9 is the last)", format!("{m} 1…9"))]),
        ("Editing the sequence", vec![("Type bases at the cursor", "A C G T …".into()), ("Delete before / after the cursor", "Backspace / Delete".into()), ("Undo / redo", format!("{m} Z / {}", if mac { "⇧⌘Z" } else { "Ctrl Y" })), ("Cut, copy, paste", format!("{m} X / C / V")), ("Copy the reverse complement", format!("{m} Shift C"))]),
        ("Moving and selecting", vec![("Move the cursor", "Arrow keys".into()), ("Select with the keyboard", "Shift + arrows".into()), ("Start / end of row", "Home / End".into()), ("Select everything", format!("{m} A")), ("Find (or type a base number to go to it)", format!("{m} F")), ("Next / previous match", "Enter / Shift Enter".into())]),
        ("Help", vec![("This list", format!("{m} /"))]),
    ];
    Dialog::new("dlg-keys", "Keyboard shortcuts").width(640.0 - 28.0).show(ctx, &mut open, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        for (title, rows) in &groups {
            // `.keys th`: 12px muted, padding 10px 0 4px
            let g = widgets::text_galley(ui.painter(), title, theme::bold(12.0), p.muted);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0 + 18.0 + 4.0), Sense::hover());
            ui.painter().galley(egui::pos2(r.min.x, r.min.y + 10.0 + 9.0 - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            for (what, keys) in rows {
                let kw = widgets::text_galley(ui.painter(), keys, theme::mono(12.0), p.muted).size().x + 14.0;
                let gl = widgets::wrapped(ui.painter(), what, theme::font(13.0), p.ink, ui.available_width() - kw - 16.0, 19.5);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), gl.size().y.max(19.5) + 6.0 + 1.0), Sense::hover());
                ui.painter().galley(egui::pos2(r.min.x, r.min.y + 3.0 + 2.0), gl, Color32::PLACEHOLDER);
                ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(r.min.x, r.max.y - 1.0), vec2(r.width(), 1.0)), 0.0, p.line);
                let kr = egui::Rect::from_min_size(egui::pos2(r.max.x - kw, r.center().y - 10.0), vec2(kw, 20.0));
                ui.painter().rect(kr, egui::CornerRadius::same(4), p.bg, egui::Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
                let kg = widgets::text_galley(ui.painter(), keys, theme::mono(12.0), p.muted);
                ui.painter().galley(kr.center() - kg.size() / 2.0, kg, Color32::PLACEHOLDER);
            }
            ui.add_space(14.0);
        }
        dialog_buttons(ui, |ui| { if Btn::new("Close").primary().show(ui).clicked() { close = true; } });
    });
    open && !close
}

fn settings_window(ctx: &Context, app: &mut AppCtx, st: &mut SettingsState, p: &'static Palette) -> bool {
    let mut open = true;
    let mut close = false;
    let (cur_page, picked) = (st.page, std::cell::Cell::new(None));
    Dialog::new("dlg-settings", "Settings").width(860.0).show_split(ctx, &mut open, |ui| {
        widgets::split_layout(ui, "st", |ui| {
            for (i, pg) in PAGES.iter().enumerate() { if widgets::nav_button(ui, pg.1, cur_page == i, 13.5).clicked() { picked.set(Some(i)); } }
        }, |ui| {
            {
                let (id, name, line) = PAGES[st.page];
                ui.label(RichText::new(name).font(theme::semibold(20.0)).color(p.ink));
                ui.add_space(4.0);
                ui.label(RichText::new(line).font(theme::font(13.0)).color(p.muted));
                ui.add_space(6.0);
                match id {
                    "general" => {
                        // `.settings-dlg section { padding: 18px 0; border-bottom: 1px solid var(--line); display: grid; gap: 12px }`
                        let rule = |ui: &mut Ui| { let r = ui.available_rect_before_wrap(); ui.painter().line_segment([pos2(r.min.x, ui.cursor().min.y), pos2(r.max.x, ui.cursor().min.y)], Stroke::new(1.0_f32, p.line)); ui.add_space(1.0); };
                        ui.add_space(18.0);
                        ui.spacing_mut().item_spacing.y = 12.0;
                        ui.label(RichText::new("Appearance").font(theme::semibold(14.0)).color(p.ink));
                        let mut mode = match app.glue.settings["ui"]["theme"].as_str() { Some("light") => 1usize, Some("dark") => 2, _ => 0 };
                        let before = mode;
                        ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 22.0; radio(ui, &mut mode, 0, "Follow my computer"); radio(ui, &mut mode, 1, "Light"); radio(ui, &mut mode, 2, "Dark"); });
                        if mode != before { app.glue.settings["ui"]["theme"] = json!(["system", "light", "dark"][mode]); super::apply_settings(app); }
                        ui.add_space(6.0);
                        rule(ui);
                        ui.add_space(6.0);
                        ui.label(RichText::new("Updates").font(theme::semibold(14.0)).color(p.ink));
                        let mut on = app.glue.settings["settings"]["checkUpdates"].as_bool().unwrap_or(true);
                        if checkbox(ui, &mut on, "Look for a newer CloneBio when it starts (about once a day)").changed() { set_setting(app, "checkUpdates", json!(on)); }
                        ui.add_space(-10.0);
                        ui.horizontal(|ui| { ui.add_space(24.0); ui.vertical(|ui| { ui.label(RichText::new("Asks GitHub for the latest release. Nothing about you or your files is sent, only an ordinary web request. On the Mac and in the installed Windows app, Update now downloads and installs it (the app checks the download before installing); the portable Windows file offers a download instead. Desktop app only.").font(theme::font(12.5)).color(p.muted)); }); });
                        if Btn::new("Check now").show(ui).clicked() { app.glue.queue.push(Cmd::CheckUpdates); }
                        ui.add_space(6.0);
                        rule(ui);
                        ui.add_space(6.0);
                        let head = ui.label(RichText::new("About CloneBio").font(theme::semibold(14.0)).color(p.ink));
                        if st.fields.remove("goto_about").is_some() { head.scroll_to_me(Some(egui::Align::TOP)); }
                        super::settings_pages::about_page(ui, app, p);
                    }
                    "primers" => {
                        ui.label(RichText::new("Reaction conditions").font(theme::semibold(14.0)).color(p.ink));
                        ui.label(RichText::new("Used for melting temperatures and primer checks, everywhere in the program.").font(theme::font(12.5)).color(p.muted));
                        ui.add_space(6.0);
                        let cur = thermo::load_conditions(non_empty(&app.glue.settings["pcrConditions"]));
                        let ids: Vec<String> = thermo::presets().keys().cloned().collect();
                        let labels: Vec<&str> = ids.iter().map(|i| thermo::presets()[i].label.as_str()).collect();
                        let mut sel = ids.iter().position(|i| *i == cur.preset).unwrap_or(0);
                        let mut reset = false;
                        ui.horizontal(|ui| {
                            ui.label("Buffer");
                            if widgets::dropdown_w(ui, "st-preset", &mut sel, &labels, Some(320.0)) {
                                let c = thermo::apply_change(&app.glue.settings["pcrConditions"], &json!({ "preset": ids[sel] }));
                                app.glue.settings["pcrConditions"] = thermo::to_stored(&serde_json::to_value(&c).unwrap_or_default());
                                super::apply_settings(app);
                                reset = true;
                            }
                        });
                        if reset { let page = st.page; *st = SettingsState::new(app); st.page = page; }
                        for (k, label, key) in [("mono", "Monovalent salt (mM)", "mono_mM"), ("mg", "Magnesium (mM)", "mg_mM"), ("dntp", "dNTPs (mM)", "dntp_mM"), ("primer", "Primer (nM)", "primer_nM")] {
                            ui.horizontal(|ui| {
                                ui.add_sized(vec2(190.0, 24.0), egui::Label::new(RichText::new(label).font(theme::font(13.0)).color(p.ink)));
                                let f = st.fields.entry(k).or_default();
                                if TextInput::new(f).width(100.0).show(ui).changed() {
                                    if let Ok(v) = f.trim().parse::<f64>() {
                                        let c = thermo::apply_change(&app.glue.settings["pcrConditions"], &json!({ key: v }));
                                        app.glue.settings["pcrConditions"] = thermo::to_stored(&serde_json::to_value(&c).unwrap_or_default());
                                        super::apply_settings(app);
                                    }
                                }
                            });
                        }
                    }
                    "enzymes" => super::settings_pages::enzymes_page(ui, app, st, p),
                    "gels" => super::settings_pages::defaults_group(ui, app, st, "Simulate Gel", p),
                    "gelimages" => super::settings_pages::defaults_group(ui, app, st, "Gel images", p),
                    "cloning" => super::settings_pages::defaults_group(ui, app, st, "Cloning", p),
                    "codons" => super::settings_pages::defaults_group(ui, app, st, "Codons and proteins", p),
                    "alignment" => super::settings_pages::defaults_group(ui, app, st, "Alignment", p),
                    "blast" => {
                        ui.label(RichText::new("Searches").font(theme::semibold(14.0)).color(p.ink));
                        super::settings_pages::defaults_group(ui, app, st, "BLAST", p);
                        ui.add_space(14.0);
                        ui.label(RichText::new("Contact e-mail for NCBI").font(theme::semibold(14.0)).color(p.ink));
                        ui.label(RichText::new("NCBI asks programs that search it to say who is asking. This is sent with a BLAST search or a protein download, and nowhere else. It is optional.").font(theme::font(12.5)).color(p.muted));
                        ui.add_space(6.0);
                        let f = st.fields.entry("email").or_default();
                        if TextInput::new(f).hint("you@example.org").width(320.0).show(ui).changed() { let v = f.trim().to_string(); set_setting(app, "blastEmail", json!(v)); }
                    }
                    _ => {}
                }
            }
        });
    }, |ui| { if Btn::new("Done").primary().show(ui).clicked() { close = true; } });
    if let Some(i) = picked.get() { st.page = i; }
    open && !close
}
