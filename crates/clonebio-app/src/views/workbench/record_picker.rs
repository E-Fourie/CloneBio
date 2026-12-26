//! `record-picker.js`: a file with many records is not opened as many tabs at once. A dialog lists the records, the person ticks the ones to open,
//! and for one long record may open only a stretch of it. Also [`MoleculeAsk`], the question for a sequence too short to tell DNA from protein.
//! The logic ([`RecordPicker`] fields and methods) has no drawing; [`RecordPicker::show`] draws the dialog and returns the answer.
use crate::{theme::{self, pal}, widgets::{self, dialog_buttons, scroll_area, Btn, Dialog, TextInput}};
use eframe::egui::{Context, RichText, Ui};
use std::collections::BTreeSet;

pub const LONG: usize = 1_000_000;
/// At most this many rows are listed; "use Find to narrow the list".
pub const LIST_MAX: usize = 500;

#[derive(Clone, Debug)]
pub struct Record { pub name: String, pub length: usize }

/// What the dialog gives back: the ticked records (in file order), and the stretch of one long record (0-based, half open).
#[derive(Clone, Debug, PartialEq)]
pub struct Picked { pub indices: Vec<usize>, pub window: Option<(usize, usize)> }

pub struct RecordPicker {
    pub open: bool,
    pub file_name: String,
    pub records: Vec<Record>,
    pub title: String,
    pub help: Option<String>,
    pub action: String,
    pub ticked: BTreeSet<usize>,
    pub find: String,
    pub from: String,
    pub to: String,
    pub use_window: bool,
    /// Replaces the count line, for the "stretch must lie between" complaint.
    pub complaint: Option<String>,
}

impl RecordPicker {
    /// `all_ticked`: tick every record to start with; otherwise only the first.
    pub fn new(file_name: &str, records: Vec<Record>, all_ticked: bool) -> RecordPicker {
        let ticked = if all_ticked { (0..records.len()).collect() } else { [0usize].into_iter().filter(|i| *i < records.len()).collect() };
        let mut p = RecordPicker { open: true, file_name: file_name.into(), records, title: "Choose what to open".into(), help: None, action: "Open".into(), ticked, find: String::new(), from: "1".into(), to: String::new(), use_window: false, complaint: None };
        p.sync();
        p
    }
    pub fn help_text(&self) -> String {
        match &self.help { Some(h) => h.clone(), None => format!("{} holds {} records. Tick the ones to open; each opens in its own tab.", self.file_name, crate::fmt_int(self.records.len())) }
    }
    /// The records matching Find (a name contains what was typed, ignoring case).
    pub fn shown(&self) -> Vec<usize> {
        let q = self.find.trim().to_lowercase();
        (0..self.records.len()).filter(|&i| q.is_empty() || self.records[i].name.to_lowercase().contains(&q)).collect()
    }
    pub fn count_text(&self) -> String {
        if let Some(c) = &self.complaint { return c.clone(); }
        let k = self.ticked.len();
        format!("{} {}{}", k, if k == 1 { "record ticked" } else { "records ticked" }, if k > 20 { "; opening many tabs at once can be slow" } else { "" })
    }
    /// The one ticked record, when it is long enough to offer opening only a stretch.
    pub fn long_one(&self) -> Option<&Record> {
        if self.ticked.len() != 1 { return None; }
        self.records.get(*self.ticked.iter().next()?).filter(|r| r.length > LONG)
    }
    /// After a tick changes: the "To base" box starts at the end of the first million bases of a long record.
    pub fn sync(&mut self) {
        self.complaint = None;
        if let Some(r) = self.long_one() { let len = r.length; if self.to.trim().is_empty() { self.to = len.min(LONG).to_string(); } }
    }
    pub fn tick(&mut self, i: usize, on: bool) { if on { self.ticked.insert(i); } else { self.ticked.remove(&i); } self.sync(); }
    /// "Tick all shown": the rows listed (the first 500).
    pub fn tick_all_shown(&mut self) { for i in self.shown().into_iter().take(LIST_MAX) { self.ticked.insert(i); } self.sync(); }
    pub fn clear(&mut self) { self.ticked.clear(); self.sync(); }
    /// The Open button: the ticked records, with the stretch if asked for; an error line if the stretch is not inside the record.
    pub fn try_open(&mut self) -> Option<Picked> {
        if self.ticked.is_empty() { return None; }
        let indices: Vec<usize> = self.ticked.iter().copied().collect();
        let mut window = None;
        if self.long_one().is_some() && self.use_window {
            let one = &self.records[indices[0]];
            let from = self.from.trim().parse::<f64>().unwrap_or(f64::NAN).floor();
            let to = self.to.trim().parse::<f64>().unwrap_or(f64::NAN).floor();
            if from >= 1.0 && to >= from && to <= one.length as f64 { window = Some((from as usize - 1, to as usize)); }
            else { self.complaint = Some(format!("The stretch must lie between base 1 and base {}, with the end not before the start.", crate::fmt_int(one.length))); return None; }
        }
        Some(Picked { indices, window })
    }

    /// Draw the dialog. `Some(answer)` when it was answered: `Some(Picked)` for Open, `None` for Cancel or Esc (the dialog is then closed).
    pub fn show(&mut self, ctx: &Context) -> Option<Option<Picked>> {
        if !self.open { return None; }
        let p = pal(ctx);
        let mut answer: Option<Option<Picked>> = None;
        let mut open = true;
        let title = self.title.clone();
        let max_list = ctx.content_rect().height() * 0.4;
        Dialog::new("dlg-records", &title).width(560.0).show(ctx, &mut open, |ui| {
            ui.label(RichText::new(self.help_text()).font(theme::font(13.0)).color(p.muted));
            ui.add_space(10.0);
            ui.label(RichText::new("Find").font(theme::font(13.0)).color(p.ink));
            ui.add_space(2.0);
            TextInput::new(&mut self.find).width(ui.available_width()).show(ui).changed();
            ui.add_space(8.0);
            let shown = self.shown();
            let part: Vec<usize> = shown.iter().copied().take(LIST_MAX).collect();
            ui.scope(|ui| {
                ui.set_max_height(max_list);
                scroll_area(ui, "rp-list", true, false, |ui| {
                    ui.set_min_height(0.0);
                    for &i in &part {
                        let mut on = self.ticked.contains(&i);
                        let r = &self.records[i];
                        let label = format!("{}   {}", r.name, if r.length > 0 { format!("{} bases", crate::fmt_int(r.length)) } else { String::new() });
                        if widgets::checkbox(ui, &mut on, label.trim_end()).clicked() { self.tick(i, on); }
                    }
                    if shown.len() > part.len() { ui.label(RichText::new(format!("…and {} more; use Find to narrow the list.", crate::fmt_int(shown.len() - part.len()))).font(theme::font(13.0)).color(p.muted)); }
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new(self.count_text()).font(theme::font(13.0)).color(p.muted));
            if self.long_one().is_some() {
                ui.add_space(8.0);
                ui.label(RichText::new("This record is long. You can open only a stretch of it; features are cut at the edges.").font(theme::font(13.0)).color(p.muted));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| { ui.label(RichText::new("From base").font(theme::font(13.0)).color(p.ink)); TextInput::new(&mut self.from).width(150.0).show(ui); });
                    ui.vertical(|ui| { ui.label(RichText::new("To base").font(theme::font(13.0)).color(p.ink)); TextInput::new(&mut self.to).width(150.0).show(ui); });
                });
                ui.add_space(6.0);
                widgets::checkbox(ui, &mut self.use_window, "Open only this stretch");
            }
            // buttons are added right to left, so the main button is first
            dialog_buttons(ui, |ui| {
                if Btn::new(&self.action).primary().enabled(!self.ticked.is_empty()).show(ui).clicked() { if let Some(pk) = self.try_open() { answer = Some(Some(pk)); } }
                if Btn::new("Cancel").show(ui).clicked() { answer = Some(None); }
                if Btn::new("Clear").show(ui).clicked() { self.clear(); }
                if Btn::new("Tick all shown").show(ui).clicked() { self.tick_all_shown(); }
            });
        });
        if !open && answer.is_none() { answer = Some(None); }
        if answer.is_some() { self.open = false; }
        answer
    }
}

/// `askMolecule`: "Is this DNA or protein?" for a sequence too short to tell (never silently decided). `show` returns `Some("DNA")`,
/// `Some("protein")`, or `Some("")` when closed with Esc (the guess then stays, with its note).
pub struct MoleculeAsk { pub open: bool, pub name: String, pub letters: String, pub file_name: String }
impl MoleculeAsk {
    pub fn new(name: &str, letters: &str, file_name: &str) -> Self { MoleculeAsk { open: true, name: name.into(), letters: letters.into(), file_name: file_name.into() } }
    /// "name (from file) is too short to tell: ACGT…"
    pub fn sentence(&self) -> (String, String, bool) {
        let shown: String = self.letters.chars().take(60).collect();
        let from = if !self.file_name.is_empty() && self.file_name != self.name { format!(" (from {})", self.file_name) } else { String::new() };
        (format!("{}{} is too short to tell: ", self.name, from), shown, self.letters.chars().count() > 60)
    }
    pub fn show(&mut self, ctx: &Context) -> Option<&'static str> {
        if !self.open { return None; }
        let p = pal(ctx);
        let mut ans: Option<&'static str> = None;
        let mut open = true;
        let (pre, letters, more) = self.sentence();
        Dialog::new("dlg-molecule", "Is this DNA or protein?").width(520.0).show(ctx, &mut open, |ui: &mut Ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new(pre).font(theme::font(13.0)).color(p.muted));
                ui.label(RichText::new(letters).font(theme::mono(12.0)).color(p.ink));
                if more { ui.label(RichText::new("…").font(theme::font(13.0)).color(p.muted)); }
            });
            dialog_buttons(ui, |ui| {
                if Btn::new("Protein").show(ui).clicked() { ans = Some("protein"); }
                if Btn::new("DNA").primary().show(ui).clicked() { ans = Some("DNA"); }
            });
        });
        if !open && ans.is_none() { ans = Some(""); }
        if ans.is_some() { self.open = false; }
        ans
    }
}
