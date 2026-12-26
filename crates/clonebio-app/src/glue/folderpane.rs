//! The folder pane of the sidebar (`folder-pane.js`): the folders of the bench with a name, Refresh and Close, a "Find a file…" box that
//! searches the index, the tree with the length of each file, a mark on a file that carries the same identifier as another and on a
//! copy a sync tool left, "Show more files…" for a long folder, a count at the foot, and Locate… / Remove for a folder that is gone.
use super::open_paths;
use crate::{state::AppCtx, theme::{self, Palette}, widgets::{self, Btn, TextInput}};
use eframe::egui::{self, RichText, Ui};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const DUP_TITLE: &str = "Same identifier as another file (a copy). Neither file is changed; saving the copy gives it an identifier of its own.";
pub const CONFLICT_TITLE: &str = "Looks like a copy left by a sync tool. Neither file is changed; File, Resolve Sync Conflict lets you compare and choose.";

#[derive(Default, Clone)]
pub struct Dir { pub entries: Vec<Value>, pub next: Option<String>, pub total: usize, pub soft: bool, pub error: Option<String>, pub at: f64, pub want_more: bool }

#[derive(Default)]
pub struct Fp {
    pub search: HashMap<String, String>,
    pub open: HashSet<(String, String)>,
    pub dirs: HashMap<(String, String), Dir>,
    pub info: HashMap<(String, String), Value>,
    pub dups: HashMap<String, HashSet<String>>,
    pub conflicts: HashMap<String, HashSet<String>>,
    pub dups_at: HashMap<String, f64>,
    /// Whether a folder has a supported file anywhere below it: (answer, when it was worked out).
    pub has_files: std::cell::RefCell<HashMap<(String, String), (bool, f64)>>,
}

fn load(fp: &mut Fp, n: &crate::native::Native, root: &str, rel: &str, more: bool, now: f64) {
    let key = (root.to_string(), rel.to_string());
    let cursor = if more { fp.dirs.get(&key).and_then(|d| d.next.clone()) } else { None };
    if more && cursor.is_none() { return }
    let r = n.folders.list_dir(root, rel, cursor.as_deref());
    let d = fp.dirs.entry(key).or_default();
    d.at = now; d.want_more = false;
    match r.error { Some(e) => { d.error = Some(e); d.entries.clear(); d.next = None; }
        None => { d.error = None; if more { d.entries.extend(r.entries); } else { d.entries = r.entries; } d.next = r.next; d.total = r.total; d.soft = r.soft; } }
}

/// The lengths of the files that are on screen, read a few at a time.
fn fill_details(fp: &mut Fp, n: &crate::native::Native, root: &str, rels: &[String]) {
    let want: Vec<String> = rels.iter().filter(|r| !fp.info.contains_key(&(root.to_string(), (*r).clone()))).take(40).cloned().collect();
    if want.is_empty() { return }
    for x in n.folders.details(root, &want) { if let Some(rel) = x["rel"].as_str() { fp.info.insert((root.to_string(), rel.to_string()), x.clone()); } }
    for r in want { fp.info.entry((root.to_string(), r)).or_insert(Value::Null); }
}

fn label(fp: &Fp, root: &str, rel: &str) -> String {
    match fp.info.get(&(root.to_string(), rel.to_string())) {
        Some(d) if d["len"].is_number() => format!("{} · {} {}", rel, thousands(d["len"].as_f64().unwrap_or(0.0) as u64), if d["mol"] == "protein" { "aa" } else { "bp" }),
        _ => rel.to_string(),
    }
}
fn is_dup(fp: &Fp, root: &str, rel: &str) -> bool {
    fp.dups.get(root).is_some_and(|s| s.contains(rel)) || fp.info.get(&(root.to_string(), rel.to_string())).is_some_and(|d| d["dup"] == true)
}

const ROW_H: f32 = 24.0;

/// One `.fp-file` / `.fp-dirbtn` row: full width, 24px, rounded hover wash, the name cut with an ellipsis, and the badges after it.
/// `chevron` is `Some(open)` for a folder (drawn as a triangle: the bundled fonts have no ▸ / ▾).
fn row(ui: &mut Ui, p: &Palette, name: &str, depth: usize, color: egui::Color32, chevron: Option<bool>, badges: &[(&str, &str)], tip: Option<String>) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        if resp.hovered() { painter.rect_filled(rect, egui::CornerRadius::same(6), p.ink_a(8.0)); ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        let mut x = rect.min.x + 8.0 + depth as f32 * 10.0;
        if let Some(open) = chevron {
            let c = egui::pos2(x + 4.0, rect.center().y);
            let pts = if open { vec![c + egui::vec2(-3.5, -2.0), c + egui::vec2(3.5, -2.0), c + egui::vec2(0.0, 2.5)] } else { vec![c + egui::vec2(-2.0, -3.5), c + egui::vec2(-2.0, 3.5), c + egui::vec2(2.5, 0.0)] };
            crate::icons::round_fill(&painter, &pts, p.muted, 0.6);
            x += 13.0;
        }
        let mut badge_w = 0.0;
        let mut gal = vec![];
        for (t, _) in badges { let g = painter.layout_no_wrap((*t).to_string(), theme::font(11.0), p.muted); badge_w += g.size().x + 4.0; gal.push(g); }
        let avail = (rect.max.x - 6.0 - x - badge_w).max(10.0);
        let mut job = egui::text::LayoutJob::single_section(name.to_string(), egui::TextFormat::simple(if color == p.accent_strong { theme::semibold(13.0) } else { theme::font(13.0) }, color)); // `.fp-file.open { color: var(--accent-strong); font-weight: 600 }`
        job.wrap = egui::text::TextWrapping { max_width: avail, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let g = painter.layout_job(job);
        let tw = g.size().x;
        painter.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, color);
        let mut bx = x + tw + 4.0;
        for g in gal { let sz = g.size(); painter.galley(egui::pos2(bx, rect.center().y - sz.y / 2.0), g, p.muted); bx += sz.x + 4.0; }
    }
    let _ = badges;
    match tip { Some(t) => resp.on_hover_text(t), None => resp }
}

fn file_row(ui: &mut Ui, fp: &Fp, p: &Palette, root: &str, rel: &str, name: &str, depth: usize, open_now: bool) -> egui::Response {
    let dup = is_dup(fp, root, rel);
    let conflict = fp.conflicts.get(root).is_some_and(|s| s.contains(rel));
    let mut tip = label(fp, root, rel);
    if dup { tip.push_str(&format!(" · {}", DUP_TITLE)); }
    if conflict { tip.push_str(&format!(" · {}", CONFLICT_TITLE)); }
    let mut badges: Vec<(&str, &str)> = vec![];
    if dup { badges.push(("≈", DUP_TITLE)); }
    if conflict { badges.push(("copy", CONFLICT_TITLE)); }
    row(ui, p, name, depth, if open_now { p.accent_strong } else { p.ink }, None, &badges, Some(tip))
}

/// A 24px square button painted with `draw` (the bundled fonts have no ↻, so it is drawn).
pub fn glyph_button(ui: &mut Ui, p: &Palette, tip: &str, draw: impl FnOnce(&egui::Painter, egui::Rect, egui::Color32)) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 28.0), egui::Sense::click());
    let hover = resp.hovered();
    if hover { ui.painter().rect_filled(rect, egui::CornerRadius::same(7), p.icon_hover()); ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    draw(ui.painter(), egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0)), if hover { p.ink } else { p.muted });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    resp.on_hover_text(tip)
}
pub fn draw_refresh(pt: &egui::Painter, r: egui::Rect, c: egui::Color32) {
    let st = egui::Stroke::new(1.5_f32, c);
    let ctr = r.center(); let rad = 5.2;
    let pts: Vec<egui::Pos2> = (0..=22).map(|i| { let a = (-40.0f32 + i as f32 * 14.5).to_radians(); ctr + egui::vec2(a.cos(), a.sin()) * rad }).collect();
    crate::icons::round_polyline(pt, &pts, st);
    let tip = *pts.last().unwrap();
    crate::icons::round_polyline(pt, &[tip + egui::vec2(-3.2, -0.4), tip, tip + egui::vec2(0.6, -3.4)], st);
}
/// Where the header's three parts sit in a row of width `w` starting at `min`: the find box, then Refresh, Close (each 26x28, 2px apart).
pub fn header_rects(min: egui::Pos2, w: f32) -> [egui::Rect; 3] {
    let bw = 26.0; let gap = 2.0;
    let sw = (w - 2.0 * bw - 2.0 * gap).max(60.0);
    let mut x = min.x;
    let search = egui::Rect::from_min_size(egui::pos2(x, min.y), egui::vec2(sw, 28.0)); x += sw + gap;
    let mut out = [search; 3];
    for i in 1..3 { out[i] = egui::Rect::from_min_size(egui::pos2(x, min.y), egui::vec2(bw, 28.0)); x += bw + gap; }
    out
}

pub fn folder_pane(ui: &mut Ui, app: &mut AppCtx, p: &'static Palette) {
    let folders = app.glue.bench_folders.get(&app.active_bench).cloned().unwrap_or_default();
    let Some(n) = app.glue.native.clone() else { return };
    if folders.is_empty() { return }
    let now = ui.input(|i| i.time);
    let mut fp = std::mem::take(&mut app.glue.x.fp);
    let (mut open_path, mut remove, mut locate, mut refresh, mut close_bench) = (None::<std::path::PathBuf>, None::<String>, None::<String>, false, false);
    let open_files: HashSet<std::path::PathBuf> = app.glue.files.values().filter_map(|f| f.path.clone()).collect();
    ui.add_space(8.0);
    // `.folder-pane.in-bench`: ONE row, the find box then Refresh and Close (no heading, no text buttons)
    let mut search_text = std::mem::take(fp.search.entry(String::new()).or_default());
    let row_w = ui.available_width() - 4.0;
    let rects = header_rects(ui.cursor().min, row_w);
    ui.allocate_exact_size(egui::vec2(row_w, 28.0), egui::Sense::hover());
    {
        let at = |ui: &mut Ui, r: egui::Rect, f: &mut dyn FnMut(&mut Ui)| { ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| f(ui)); };
        at(ui, rects[0], &mut |ui| { TextInput::new(&mut search_text).hint("Find a file…").width(rects[0].width()).font_size(12.5).pad(10, 5).show(ui); });
        at(ui, rects[1], &mut |ui| { if glyph_button(ui, p, "Look for new files", draw_refresh).clicked() { refresh = true; } });
        at(ui, rects[2], &mut |ui| { if glyph_button(ui, p, "Close folder and its bench", |pt, r, c| { let st = egui::Stroke::new(1.6_f32, c); crate::icons::round_segment(pt, r.center() + egui::vec2(-4.5, -4.5), r.center() + egui::vec2(4.5, 4.5), st); crate::icons::round_segment(pt, r.center() + egui::vec2(-4.5, 4.5), r.center() + egui::vec2(4.5, -4.5), st); }).clicked() { close_bench = true; } });
    }
    ui.add_space(4.0);
    for (root, path) in &folders {
        if folders.len() > 1 { ui.label(RichText::new(path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).font(theme::semibold(12.5)).color(p.ink)); }
        if !path.is_dir() {
            ui.label(RichText::new("Folder not found.").font(theme::font(12.5)).color(p.muted));
            if Btn::new("Locate…").show(ui).clicked() { locate = Some(root.clone()); }
            if Btn::new("Remove from the list").show(ui).clicked() { remove = Some(root.clone()); }
            continue;
        }
        if refresh { n.folders.rescan(root); fp.dirs.retain(|k, _| k.0 != *root); fp.info.retain(|k, _| k.0 != *root); fp.has_files.borrow_mut().retain(|k, _| k.0 != *root); }
        // the marks: copies and sync copies, looked up every few seconds
        if fp.dups_at.get(root).is_none_or(|t| now - t > 5.0 || refresh) {
            fp.dups_at.insert(root.clone(), now);
            fp.dups.insert(root.clone(), n.folders.duplicates(root).into_iter().collect());
            fp.conflicts.insert(root.clone(), n.folders.conflicts(root).iter().filter_map(|c| c["rel"].as_str().map(str::to_string)).collect());
        }
        let query = search_text.trim().to_lowercase();
        if !query.is_empty() {
            let (hits, indexing) = n.folders.find(root, &query, Some(200));
            let files: Vec<&Value> = hits.iter().filter(|h| h["kind"] != "dir").collect();
            if files.is_empty() { ui.label(RichText::new(if indexing { "Nothing yet; still reading the folder…" } else { "No file matches." }).font(theme::font(12.5)).color(p.muted)); }
            let rels: Vec<String> = files.iter().filter_map(|h| h["rel"].as_str().map(str::to_string)).collect();
            fill_details(&mut fp, &n, root, &rels);
            for h in &files {
                let rel = h["rel"].as_str().unwrap_or("").to_string();
                let nm = h["name"].as_str().unwrap_or(&rel).to_string();
                let abs = n.folders.resolve(root, &rel);
                let r = file_row(ui, &fp, p, root, &rel, &nm, 0, abs.as_ref().is_some_and(|a| open_files.contains(a)));
                widgets::ctx_menu(&r, |ui| { if let Some(f) = &abs { super::ctxmenus::file_menu(ui, f, &mut app.glue.acts); } });
                if r.clicked() { open_path = abs; }
            }
            if !files.is_empty() { ui.label(RichText::new(format!("{} found{}", files.len(), if indexing { " so far" } else { "" })).font(theme::font(11.5)).color(p.muted)); }
        } else {
            // the tree: every open folder is listed again every few seconds (a folder that was not listed yet is listed now)
            let mut todo: Vec<String> = vec![String::new()];
            let mut guard = 0;
            while let Some(dir) = todo.pop() {
                guard += 1; if guard > 400 { break }
                let key = (root.clone(), dir.clone());
                if fp.dirs.get(&key).is_none_or(|d| now - d.at > 3.0) { let wasmore = fp.dirs.get(&key).is_some_and(|d| d.next.is_some()); if !wasmore || !fp.dirs.contains_key(&key) { load(&mut fp, &n, root, &dir, false, now); } else if let Some(d) = fp.dirs.get_mut(&key) { d.at = now; } }
                if let Some(d) = fp.dirs.get(&key) { for e in &d.entries { if e["kind"] == "dir" { let r = e["rel"].as_str().unwrap_or("").to_string(); if fp.open.contains(&(root.clone(), r.clone())) { todo.push(r); } } } }
            }
            let visible = ordered(&fp, root, &n, now);
            let rels: Vec<String> = visible.iter().filter(|r| !r.2 && !r.0.starts_with('\u{1}')).take(80).map(|r| r.0.clone()).collect();
            fill_details(&mut fp, &n, root, &rels);
            if visible.is_empty() { ui.label(RichText::new("No sequence files in this folder.").font(theme::font(12.5)).color(p.muted)); }
            for (rel, nm, is_dir, depth) in visible.iter().take(600) {
                if let Some(dir) = rel.strip_prefix("\u{1}more:") {
                    if Btn::new("Show more files…").show(ui).clicked() { load(&mut fp, &n, root, dir, true, now); }
                    continue;
                }
                if rel.is_empty() { ui.label(RichText::new(nm).font(theme::font(12.5)).color(p.muted)); continue }
                if *is_dir {
                    let k = (root.clone(), rel.clone());
                    let opened = fp.open.contains(&k);
                    let r = row(ui, p, nm, *depth, p.ink, Some(opened), &[], None);
                    if r.clicked() && !fp.open.remove(&k) { fp.open.insert(k); }
                } else {
                    let abs = n.folders.resolve(root, rel);
                    let r = file_row(ui, &fp, p, root, rel, nm, *depth, abs.as_ref().is_some_and(|a| open_files.contains(a)));
                    widgets::ctx_menu(&r, |ui| { if let Some(f) = &abs { super::ctxmenus::file_menu(ui, f, &mut app.glue.acts); } });
                    if r.clicked() { open_path = abs; }
                }
            }
            let top = fp.dirs.get(&(root.clone(), String::new())).cloned().unwrap_or_default();
            if top.total > 0 || !top.entries.is_empty() {
                let total = top.total.max(top.entries.len());
                ui.label(RichText::new(format!("{total} item{}{}", if total == 1 { "" } else { "s" }, if top.soft { " (a very large folder)" } else { "" })).font(theme::font(11.5)).color(p.muted));
            }
        }
        ui.add_space(6.0);
    }
    fp.search.insert(String::new(), search_text);
    app.glue.x.fp = fp;
    if let Some(r) = locate {
        if let Some(chosen) = n.dialogs.open_dialog(&clonebio_host::dialogs::OpenDialog { title: Some("Locate the folder".into()), directory: true, ..Default::default() }).and_then(|v| v.into_iter().next()) {
            n.roots.remove_folder(&r);
            let f = n.roots.add_folder(&chosen);
            if let Some(l) = app.glue.bench_folders.get_mut(&app.active_bench) { for e in l.iter_mut() { if e.0 == r { *e = (f.root_id.clone(), f.path.clone()); } } }
            app.glue.x.fp = Fp::default();
        }
    }
    if let Some(r) = remove {
        n.roots.remove_folder(&r);
        if let Some(l) = app.glue.bench_folders.get_mut(&app.active_bench) { l.retain(|(x, _)| *x != r); }
    }
    if let Some(f) = open_path { open_paths(app, &[f]); }
    if close_bench { super::ctxmenus::close_folder_bench(app); }
}

/// The rows in tree order: each folder, then (when open) what is inside it.
fn ordered(fp: &Fp, root: &str, n: &crate::native::Native, now: f64) -> Vec<(String, String, bool, usize)> {
    fn walk(fp: &Fp, n: &crate::native::Native, now: f64, root: &str, dir: &str, depth: usize, out: &mut Vec<(String, String, bool, usize)>) {
        let Some(d) = fp.dirs.get(&(root.to_string(), dir.to_string())) else { return };
        if let Some(e) = &d.error { out.push((String::new(), e.clone(), false, depth)); return }
        let mut sub: Vec<(String, String, bool)> = d.entries.iter().map(|e| (e["rel"].as_str().unwrap_or("").to_string(), e["name"].as_str().unwrap_or("").to_string(), e["kind"] == "dir")).collect();
        sub.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        for (rel, nm, is_dir) in sub {
            if !is_dir && !clonebio_host::extensions::is_listed_in_folder(&nm.rsplit('.').next().unwrap_or("").to_lowercase()) { continue }
            if is_dir && !has_supported(fp, n, now, root, &rel) { continue }
            out.push((rel.clone(), nm, is_dir, depth));
            if is_dir && fp.open.contains(&(root.to_string(), rel.clone())) { walk(fp, n, now, root, &rel, depth + 1, out); }
        }
        if d.next.is_some() { out.push((format!("\u{1}more:{dir}"), String::new(), false, depth)); }
    }
    let mut out = vec![];
    walk(fp, n, now, root, "", 0, &mut out);
    out
}

fn thousands(n: u64) -> String { let t = n.to_string(); let mut o = String::new(); for (i, c) in t.chars().enumerate() { if i > 0 && (t.len() - i).is_multiple_of(3) { o.push(','); } o.push(c); } o }

const HAS_MAX_DEPTH: usize = 8;
const HAS_MAX_ENTRIES: usize = 20_000;
const HAS_TTL: f64 = 15.0;

/// Whether `dir` holds a file CloneBio can open, at any depth (symlinked folders are not followed). The walk stops after
/// `HAS_MAX_DEPTH` levels or `HAS_MAX_ENTRIES` names (a tree that big is then shown rather than hidden).
pub fn tree_has_supported(dir: &std::path::Path) -> bool {
    fn go(dir: &std::path::Path, depth: usize, seen: &mut usize) -> bool {
        let Ok(rd) = std::fs::read_dir(dir) else { return false };
        let mut subs = vec![];
        for e in rd.flatten() {
            *seen += 1;
            if *seen > HAS_MAX_ENTRIES { return true }
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_string();
            if ft.is_file() { if name.contains('.') && clonebio_host::extensions::is_listed_in_folder(&name.rsplit('.').next().unwrap_or("").to_lowercase()) { return true } }
            else if ft.is_dir() && !name.starts_with('.') { subs.push(e.path()); }
        }
        if depth >= HAS_MAX_DEPTH { return true }
        subs.iter().any(|d| go(d, depth + 1, seen))
    }
    go(dir, 0, &mut 0)
}

/// `tree_has_supported` for a folder of the pane, remembered for a few seconds (and until Refresh).
fn has_supported(fp: &Fp, n: &crate::native::Native, now: f64, root: &str, rel: &str) -> bool {
    let key = (root.to_string(), rel.to_string());
    if let Some((v, at)) = fp.has_files.borrow().get(&key) { if now - at < HAS_TTL { return *v } }
    let v = n.folders.resolve(root, rel).is_none_or(|p| tree_has_supported(&p));
    fp.has_files.borrow_mut().insert(key, (v, now));
    v
}
