//! The enzyme lists editor: which built-in lists appear in the "Which enzymes" menus, and the person's own lists (a name and the
//! enzymes in it). Port of the "Enzyme lists" section of `settings-dialog.js`; the lists are kept in the settings
//! (`enzymeLists`: `[{ id, name, enzymes }]`, `hiddenLists`) and read by the workbench from there.
use super::enzyme_chips::EnzymeChips;
use crate::widgets::{self, dialog_buttons, Btn, Dialog, TextInput};
use crate::theme::{self, pal};
use clonebio_core::enzymelists::{self, CustomList};
use eframe::egui::{Context, RichText};
use serde_json::{json, Value};

/// The lists as stored.
pub fn read(settings: &Value) -> (Vec<(CustomList, Vec<String>)>, Vec<String>) {
    let lists = settings["settings"]["enzymeLists"].as_array().map(|a| a.iter().filter_map(|l| {
        let id = l["id"].as_str()?.to_string();
        let name = l["name"].as_str().unwrap_or("").to_string();
        let enz = l["enzymes"].as_array().map(|e| e.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        Some((CustomList { id, name }, enz))
    }).collect()).unwrap_or_default();
    let hidden = settings["settings"]["hiddenLists"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    (lists, hidden)
}

pub fn lists_value(lists: &[(CustomList, Vec<String>)]) -> Value { Value::Array(lists.iter().map(|(c, e)| json!({ "id": c.id, "name": c.name, "enzymes": e })).collect()) }

#[derive(Default)]
pub struct ListsEditor { pub open: bool, sel: usize, new_name: String, chips: Option<(usize, EnzymeChips)> }

pub enum Change { Lists(Vec<(CustomList, Vec<String>)>), Hidden(Vec<String>) }

impl ListsEditor {
    pub fn show(&mut self, ctx: &Context, lists: &[(CustomList, Vec<String>)], hidden: &[String]) -> Option<Change> {
        if !self.open { return None }
        let p = pal(ctx);
        let mut open = self.open;
        let mut change = None;
        let mut done = false;
        Dialog::new("enzyme-lists", "Enzyme lists").width(540.0).show(ctx, &mut open, |ui| {
            ui.label(RichText::new("Choose which lists appear in the enzyme menus, and make your own.").font(theme::font(12.5)).color(p.muted));
            ui.add_space(8.0);
            for (v, label) in enzymelists::BUILTIN.iter() {
                let mut on = !hidden.iter().any(|h| h == v);
                if widgets::checkbox(ui, &mut on, label).changed() {
                    let mut h: Vec<String> = hidden.to_vec();
                    if on { h.retain(|x| x != v) } else { h.push(v.to_string()) }
                    change = Some(Change::Hidden(h));
                }
            }
            ui.add_space(12.0);
            ui.label(RichText::new("Your own lists").font(theme::semibold(13.0)).color(p.ink));
            let mut sel = self.sel.min(lists.len().saturating_sub(1));
            if !lists.is_empty() {
                let names: Vec<String> = lists.iter().map(|(c, _)| c.name.clone()).collect();
                let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                widgets::dropdown(ui, "wb-mylists", &mut sel, &refs);
            } else { ui.label(RichText::new("No lists of your own yet.").font(theme::font(12.5)).color(p.muted)); }
            if self.sel != sel { self.sel = sel; self.chips = None; }
            ui.horizontal(|ui| {
                TextInput::new(&mut self.new_name).hint("Name a new list").show(ui);
                if Btn::new("Add list").show(ui).clicked() && !self.new_name.trim().is_empty() {
                    let mut l = lists.to_vec();
                    let id = format!("l{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
                    l.push((CustomList { id, name: self.new_name.trim().to_string() }, vec![]));
                    self.sel = l.len() - 1; self.new_name.clear(); self.chips = None;
                    change = Some(Change::Lists(l));
                }
            });
            if let Some((c, enz)) = lists.get(sel) {
                ui.add_space(8.0);
                let mut name = c.name.clone();
                ui.label(RichText::new("Name").font(theme::font(12.0)).color(p.muted));
                if TextInput::new(&mut name).show(ui).changed() && !name.trim().is_empty() {
                    let mut l = lists.to_vec(); l[sel].0.name = name; change = Some(Change::Lists(l));
                }
                ui.label(RichText::new("Enzymes (type a name, then Enter or a comma)").font(theme::font(12.0)).color(p.muted));
                if self.chips.as_ref().is_none_or(|(i, _)| *i != sel) { self.chips = Some((sel, EnzymeChips::with(enz))); }
                let w = ui.available_width();
                if let Some((_, chips)) = &mut self.chips {
                    if chips.show(ui, ("wb-list-chips", sel), w) { let mut l = lists.to_vec(); l[sel].1 = chips.names.clone(); change = Some(Change::Lists(l)); }
                }
                if Btn::new("Delete this list").show(ui).clicked() { let mut l = lists.to_vec(); l.remove(sel); self.sel = 0; self.chips = None; change = Some(Change::Lists(l)); }
            }
            dialog_buttons(ui, |ui| { if Btn::new("Done").primary().show(ui).clicked() { done = true; } });
        });
        self.open = open && !done;
        change
    }
}
