//! The measuring controls of the Lanes and bands tab: the background method, the camera bit depth, the sensitivity table, and the
//! "Normalise and compare" card (`#gi-sel-bg`, `#gi-sel-bits`, `#gi-b-sens`, `#gi-sel-nmode` and the rest of that card in the JS).
use super::kit::*;
use super::quant::*;
use super::GelImageView;
use crate::widgets::{self, dropdown_w};
use eframe::egui::Ui;
use std::path::PathBuf;

/// What the controls keep between frames (the text boxes, the open table).
#[derive(Default)]
pub struct QUi { pub sens: Option<SensTable>, pub bgval: String, pub target: String, pub control: String, pub dx: String, pub dy: String, pub synced: Option<usize> }

/// The system's open window for a picture or a file, or `None` where there is none (tests, the screenshot harness) or it was cancelled.
pub fn choose_open(title: &str, exts: &[&str], name: &str) -> Option<PathBuf> {
    let n = crate::native::current()?;
    use clonebio_host::dialogs::{FileFilter, OpenDialog};
    n.dialogs.open_dialog(&OpenDialog { title: Some(title.into()), directory: false, multi: false, filters: vec![FileFilter { name: name.into(), extensions: exts.iter().map(|s| s.to_string()).collect() }] }).and_then(|v| v.into_iter().next())
}
/// The system's save window; `default` is the suggested path.
pub fn choose_save(default: &std::path::Path, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    let n = crate::native::current()?;
    use clonebio_host::dialogs::{FileFilter, SaveDialog};
    n.dialogs.save_dialog(&SaveDialog { default_path: default.to_string_lossy().to_string(), filters: filters.iter().map(|(n, e)| FileFilter { name: (*n).into(), extensions: e.iter().map(|s| s.to_string()).collect() }).collect() })
}

impl GelImageView {
    /// "More band options": the background method and the bit depth, then the sensitivity table.
    pub(crate) fn band_quant_options(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        note(ui, "Background method");
        let ids: Vec<&str> = BG_METHODS.iter().map(|m| m.0).collect(); let labels: Vec<&str> = BG_METHODS.iter().map(|m| m.1).collect();
        let mut i = ids.iter().position(|m| *m == self.m.q.bg_method).unwrap_or(0);
        if dropdown_w(ui, "gi-sel-bg", &mut i, &labels, Some(w)) { self.m.push_undo(); self.m.set_bg_method(ids[i]); self.qui.sens = None; }
        if self.m.q.bg_method == "constant" {
            note(ui, "Background value (stored pixel units)");
            if self.qui.bgval.is_empty() && self.m.q.bg_value != 0.0 { self.qui.bgval = fmt_num(self.m.q.bg_value); }
            if let Some(v) = num_box(ui, &mut self.qui.bgval, "0", Some(w)) { self.m.set_bg_value(v.clamp(0.0, 65535.0)); }
        }
        note(ui, "Camera bit depth (for the saturation check)");
        let bl: Vec<&str> = BIT_DEPTHS.iter().map(|b| b.1).collect();
        let mut j = BIT_DEPTHS.iter().position(|b| b.0 == self.m.q.cam_bits).unwrap_or(0);
        if dropdown_w(ui, "gi-sel-bits", &mut j, &bl, Some(w)) { self.m.set_cam_bits(BIT_DEPTHS[j].0); self.qui.sens = None; }
        if B::new("Sensitivity table").small().tip("Show how much the first band's number moves with the background method").show(ui).clicked() { let t = self.m.sensitivity_table(); self.qui.sens = Some(t); }
        if let Some(t) = &self.qui.sens {
            if !t.rows.is_empty() {
                let p = _pal(ui);
                for (k, h) in ["Method", "Net signal", "vs median"].iter().enumerate() { let _ = k; let _ = h; }
                ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for h in ["Method", "Net signal", "vs median"] { ui.label(eframe::egui::RichText::new(h).font(crate::theme::semibold(12.0)).color(p.muted)); } });
                for r in &t.rows { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; ui.label(eframe::egui::RichText::new(format!("{:<16}{:>12}{:>10}", r.method, r.net, r.ratio)).font(crate::theme::mono(12.0)).color(p.ink)); }); }
            }
            let txt = t.text.clone(); note(ui, &txt);
        }
    }

    /// The "Normalise and compare" card.
    pub(crate) fn norm_card(&mut self, ui: &mut Ui) {
        let mut o = *self.open.get("norm").unwrap_or(&false);
        card(ui, false, |ui| {
            details(ui, "norm", "Normalise and compare", &mut o, |ui| {
                let w = ui.available_width(); let w2 = (w - 6.0) / 2.0; let w3 = (w - 12.0) / 3.0;
                note(ui, "Normalise to");
                let ids: Vec<&str> = NORM_MODES.iter().map(|m| m.0).collect(); let labels: Vec<&str> = NORM_MODES.iter().map(|m| m.1).collect();
                let mut i = ids.iter().position(|m| *m == self.m.q.norm.mode).unwrap_or(0);
                if dropdown_w(ui, "gi-sel-nmode", &mut i, &labels, Some(w)) { self.m.q.norm.mode = ids[i].into(); self.m.log_op("normalise", serde_json::json!({ "mode": ids[i] })); }
                if self.m.q.norm.mode == "total-pic" {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if B::new("Open stain picture…").small().tip("Open the picture of the total-protein stain of the same membrane. Its lanes are matched, lane for lane, to the lanes found here.").show(ui).clicked() { self.open_stain(); }
                        if B::new("Remove").small().enabled(self.m.q.tp.is_some()).show(ui).clicked() { self.m.tp_clear(); }
                    });
                    let n = self.m.tp_note(); note(ui, &n);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.vertical(|ui| { ui.set_width(w3); note(ui, "Stain shows as"); let pols = ["auto", "dark", "bright"]; let mut k = self.m.q.tp.as_ref().and_then(|t| pols.iter().position(|p| *p == t.pol)).unwrap_or(0);
                            if dropdown_w(ui, "gi-sel-tppol", &mut k, &["Auto", "Dark on light", "Light on dark"], Some(w3)) { if let Some(t) = self.m.q.tp.as_mut() { t.pol = pols[k].into(); } } });
                        ui.vertical(|ui| { ui.set_width(w3); note(ui, "Shift across (px)"); if let Some(v) = num_box(ui, &mut self.qui.dx, "0", Some(w3)) { if let Some(t) = self.m.q.tp.as_mut() { t.dx = f64::round(v); } } });
                        ui.vertical(|ui| { ui.set_width(w3); note(ui, "Shift down (px)"); if let Some(v) = num_box(ui, &mut self.qui.dy, "0", Some(w3)) { if let Some(t) = self.m.q.tp.as_mut() { t.dy = f64::round(v); } } });
                    });
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.vertical(|ui| { ui.set_width(w2); note(ui, "Target band #"); if self.qui.target.is_empty() { self.qui.target = self.m.q.norm.target.to_string(); }
                        if let Some(v) = num_box(ui, &mut self.qui.target, "1", Some(w2)) { self.m.q.norm.target = f64::max(1.0, f64::floor(v)) as usize; } });
                    if self.m.q.norm.mode == "control" {
                        ui.vertical(|ui| { ui.set_width(w2); note(ui, "Control band #"); if self.qui.control.is_empty() { self.qui.control = self.m.q.norm.control.to_string(); }
                            if let Some(v) = num_box(ui, &mut self.qui.control, "2", Some(w2)) { self.m.q.norm.control = f64::max(1.0, f64::floor(v)) as usize; } });
                    }
                });
                note(ui, "Reference lane (the calibrator)");
                let order = self.m.lane_order();
                let mut names = vec!["First lane".to_string()]; names.extend(order.iter().map(|l| format!("Lane {}", self.m.lane_index(l.id))));
                let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                let mut r = self.m.q.norm.ref_lane.and_then(|id| order.iter().position(|l| l.id == id)).map_or(0, |p| p + 1);
                if dropdown_w(ui, "gi-sel-nref", &mut r, &refs, Some(w)) { self.m.q.norm.ref_lane = if r == 0 { None } else { order.get(r - 1).map(|l| l.id) }; }
                note(ui, "Its value on the first blot (optional, to compare blots)");
                widgets::TextInput::new(&mut self.m.q.norm.calib).width(w).show(ui);
                note(ui, "Loads for the linear range");
                let mut lm = if self.m.q.norm.lmode == "series" { 1 } else { 0 };
                if dropdown_w(ui, "gi-sel-lmode", &mut lm, &["Typed list, in lane order", "A dilution series across the lanes"], Some(w)) { self.m.q.norm.lmode = if lm == 1 { "series".into() } else { "typed".into() }; self.m.log_op("load-series", serde_json::json!({ "mode": self.m.q.norm.lmode })); }
                if self.m.q.norm.lmode == "typed" {
                    note(ui, "Load in each lane, in lane order (optional, checks the linear range)");
                    widgets::TextInput::new(&mut self.m.q.norm.loads).hint("1, 2, 4, 8, 16").width(w).show(ui);
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.vertical(|ui| { ui.set_width(w2); note(ui, "Load in the first lane"); widgets::TextInput::new(&mut self.m.q.norm.lfirst).width(w2).show(ui); });
                        ui.vertical(|ui| { ui.set_width(w2); note(ui, "Each lane is this many times the one before (2 = two-fold, 0.5 = halving)"); widgets::TextInput::new(&mut self.m.q.norm.lstep).width(w2).show(ui); });
                    });
                }
                note(ui, "Signal of the series");
                let mut sg = if self.m.q.norm.lsig == "lane" { 1 } else { 0 };
                if dropdown_w(ui, "gi-sel-lsig", &mut sg, &["The target band", "The whole lane, from the stain picture"], Some(w)) { self.m.q.norm.lsig = if sg == 1 { "lane".into() } else { "band".into() }; }
                note(ui, "Whole-lane signal is only as good as the stain. A saturated or uneven control is flagged below the table. With a series, the straight part is picked for you: the widest run of lanes that stays within 15% of a straight line (a convention of this program), leaving out lanes on saturated pixels.");
            });
        });
        self.open.insert("norm", o);
    }

    /// "Open stain picture…": the system's open window, then the picture is read for numbers only.
    pub(crate) fn open_stain(&mut self) {
        if self.m.lanes.is_empty() { self.toast("Detect the lanes on the blot first"); return; }
        let Some(p) = choose_open("Open the total-protein picture", &["tif", "tiff", "png", "jpg", "jpeg"], "Pictures") else { return };
        match std::fs::read(&p) { Ok(b) => { let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(); match self.m.tp_open(&name, &b) { Ok(_) => { self.qui.dx = "0".into(); self.qui.dy = "0".into(); } Err(e) => self.toast(e) } } Err(e) => self.toast(e.to_string()) }
    }
}
