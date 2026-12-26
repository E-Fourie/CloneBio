//! The enzyme picker of `main:app/js/views/enzyme-chips.js`: chips for the chosen enzymes and a box to type another; a menu of up to eight
//! matches; Enter or a comma adds, Backspace on an empty box removes the last chip, Escape clears the box, pasting adds the names.
use super::model::parse_enzymes;
use crate::theme::{self, pal, px};
use crate::widgets;
use clonebio_core::enzymes;
use eframe::egui::{self, pos2, vec2, Area, Color32, CornerRadius, Event, Frame, Id, Key, Margin, Modifiers, Order, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui};

/// The names to offer for what is typed: not already chosen, containing the text; names starting with it come first; at most eight.
pub fn suggestions(query: &str, have: &[String]) -> Vec<String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() { return vec![]; }
    let mut hits: Vec<String> = enzymes::catalog().iter().map(|e| e.name.clone()).filter(|n| !have.contains(n) && n.to_lowercase().contains(&q)).collect();
    hits.sort_by(|a, b| {
        let (sa, sb) = (a.to_lowercase().starts_with(&q), b.to_lowercase().starts_with(&q));
        sb.cmp(&sa).then_with(|| enzymes::locale_compare(a, b))
    });
    hits.truncate(8);
    hits
}

/// What Enter does with the typed text: the exact enzyme if it is one, else the first suggestion, else the text as it is.
pub fn enter_choice(typed: &str, have: &[String]) -> String {
    if !parse_enzymes(typed.trim()).0.is_empty() && parse_enzymes(typed.trim()).1.is_empty() { return typed.to_string(); }
    suggestions(typed, have).into_iter().next().unwrap_or_else(|| typed.to_string())
}

/// Add the enzymes named in `text` to `list` (each once). True if the list changed.
pub fn add_names(list: &mut Vec<String>, text: &str) -> bool {
    let mut changed = false;
    for n in parse_enzymes(text).0 { if !list.contains(&n) { list.push(n); changed = true; } }
    changed
}

/// Draw the picker. `value` holds the chosen names separated by spaces. Returns true when the list changed.
pub fn enzyme_chips(ui: &mut Ui, id: impl std::hash::Hash, value: &mut String, hint: &str, font: f32) -> bool {
    let p = pal(ui.ctx());
    let base = ui.make_persistent_id(id);
    let (input_id, typed_id, menu_id) = (base.with("in"), base.with("typed"), base.with("menu"));
    let mut list = parse_enzymes(value).0;
    let mut dedup: Vec<String> = vec![]; for n in list.drain(..) { if !dedup.contains(&n) { dedup.push(n); } }
    let mut list = dedup;
    let mut changed = false;
    let mut typed: String = ui.data(|d| d.get_temp(typed_id)).unwrap_or_default();
    let was_focused = ui.memory(|m| m.has_focus(input_id));

    // keys that act on the box (before the text edit sees them)
    if was_focused {
        let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if enter && !typed.trim().is_empty() { let pick = enter_choice(&typed, &list); changed |= add_names(&mut list, &pick); typed.clear(); }
        if typed.is_empty() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) && !list.is_empty() { list.pop(); changed = true; }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) { typed.clear(); }
        let pasted: Vec<String> = ui.input_mut(|i| { let mut v = vec![]; i.events.retain(|e| if let Event::Paste(s) = e { v.push(s.clone()); false } else { true }); v });
        for s in pasted { changed |= add_names(&mut list, &s); typed.clear(); }
    }

    let w = ui.available_width();
    let border = if was_focused { p.accent } else { p.ctl_line };
    let frame = Frame::NONE.fill(p.panel).corner_radius(CornerRadius::same(px::R_INPUT)).inner_margin(Margin { left: 8, right: 8, top: if font < 13.0 { 8 } else { 4 }, bottom: 4 }).stroke(Stroke::new(1.0_f32, border));
    let mut prep = frame.begin(ui);
    prep.content_ui.set_width((w - 18.0).max(10.0));
    prep.content_ui.set_min_height(if font < 13.0 { 40.0 - 14.0 } else { 39.0 - 10.0 }) /* the 'every lane' box has a 4px margin above its 12px input */;
    let mut remove: Option<usize> = None;
    let mut edit_rect = Rect::NOTHING;
    prep.content_ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.spacing_mut().interact_size.y = 0.0;
        for (i, n) in list.iter().enumerate() { let (_, x) = widgets::chip(ui, n, true, false); if x { remove = Some(i); } }
        let width = (ui.available_size_before_wrap().x - 4.0 - 6.0).max(86.0);
        let r = ui.add(TextEdit::singleline(&mut typed).id(input_id).frame(false).font(theme::font(font)).text_color(p.ink)
            .hint_text(egui::RichText::new(hint).color(p.muted.gamma_multiply(0.8))).margin(Margin::symmetric(2, 4)).desired_width(width));
        edit_rect = r.rect;
    });
    let mut r = prep.content_ui.min_rect();
    let m = prep.frame.inner_margin;
    r = Rect::from_min_max(r.min - vec2(m.left as f32, m.top as f32), r.max + vec2(m.right as f32, m.bottom as f32));
    let focused_now = ui.memory(|m| m.has_focus(input_id));
    if focused_now { ui.painter().rect_stroke(r.expand(3.0), CornerRadius::same(px::R_INPUT + 3), Stroke::new(3.0_f32, p.focus_ring()), StrokeKind::Inside); }
    let resp = prep.allocate_space(ui);
    prep.paint(ui);
    let box_resp = ui.interact(resp.rect, base.with("box"), Sense::click());
    prep.content_ui.min_rect(); // keep the borrow checker's view of prep ending here
    if box_resp.clicked() { ui.memory_mut(|m| m.request_focus(input_id)); }
    if let Some(i) = remove { list.remove(i); changed = true; }

    // a comma ends a name
    if typed.contains(',') {
        let text = std::mem::take(&mut typed);
        let first = text.split(',').next().unwrap_or("").to_string();
        let pick = enter_choice(&first, &list);
        changed |= add_names(&mut list, &pick);
        for rest in text.split(',').skip(1) { changed |= add_names(&mut list, rest); }
    }

    // the menu of matches
    let hits = suggestions(&typed, &list);
    let last_menu: Option<Rect> = ui.data(|d| d.get_temp(menu_id));
    let pointer_in_menu = last_menu.is_some_and(|m| ui.input(|i| i.pointer.hover_pos().is_some_and(|p| m.contains(p))));
    let mut menu_rect: Option<Rect> = None;
    if !typed.trim().is_empty() && (focused_now || pointer_in_menu) {
        let screen = ui.ctx().content_rect();
        let left = r.min.x.min(screen.max.x - 200.0).max(8.0);
        let a = Area::new(menu_id.with("area")).order(Order::Foreground).fixed_pos(pos2(left, r.max.y + 4.0)).show(ui.ctx(), |ui| {
            Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(4)).shadow(theme::shadow_dropdown()).show(ui, |ui| {
                ui.set_min_width(180.0 - 10.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if hits.is_empty() {
                    ui.add_space(0.0);
                    let g = widgets::text_galley(ui.painter(), "No such enzyme", theme::font(12.5), p.muted);
                    let (rr, _) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 12.5 * 1.5 + 12.0), Sense::hover());
                    ui.painter().galley(pos2(rr.min.x + 8.0, rr.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                }
                for (i, n) in hits.iter().enumerate() {
                    let g = widgets::text_galley(ui.painter(), n, theme::font(14.0), p.ink);
                    let (rr, rs) = ui.allocate_exact_size(vec2(ui.available_width().max(g.size().x + 16.0), 14.0 * 1.5 + 12.0), Sense::click());
                    if i == 0 || rs.hovered() { ui.painter().rect_filled(rr, CornerRadius::same(6), p.accent_a(30.0)); }
                    ui.painter().galley(pos2(rr.min.x + 8.0, rr.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                    // like a mouse-down in the browser: add as soon as it is pressed
                    if rs.hovered() && ui.input(|i| i.pointer.primary_pressed()) {
                        changed |= add_names(&mut list, n);
                        typed.clear();
                        ui.memory_mut(|m| m.request_focus(input_id));
                    }
                }
            });
        });
        menu_rect = Some(a.response.rect);
    }
    ui.data_mut(|d| { match menu_rect { Some(m) => d.insert_temp(menu_id, m), None => { d.remove::<Rect>(menu_id); } } d.insert_temp(typed_id, typed.clone()); });
    let _ = edit_rect;
    if changed { *value = list.join(" "); }
    changed
}

#[allow(dead_code)]
fn _unused(_: Id) {}
