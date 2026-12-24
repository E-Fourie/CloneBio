//! Measuring bands: the part of `gel-image-tab.js` that calls `core/blot.js` and `core/benchreport.js` (background methods, the camera bit depth,
//! saturation, the sensitivity table, normalising to a loading control or to total protein, a second "stain" picture, the linear range of a
//! dilution series, and the report). Everything numerical is `clonebio_core::blot` and `benchreport`; this file only gathers the inputs from the
//! document and keeps the results. All of it works on the stored pixel values, never on what the screen shows.
use super::model::*;
use clonebio_core::{benchreport, blot, gel_image as A, numfmt};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// The background methods in the order of the list (`#gi-sel-bg`): id and label.
pub const BG_METHODS: [(&str, &str); 6] = [
    ("rolling", "Rolling baseline (as before)"), ("none", "None"), ("constant", "A fixed value"), ("ring-median", "Median of a frame round the band"),
    ("lane-percentile", "Low percentile of the lane outside the bands"), ("edge-line", "Line between the strips above and below"),
];
/// The camera bit depths of the list (`#gi-sel-bits`): the number (0 = the stored values, 16 bit) and label.
pub const BIT_DEPTHS: [(u32, &str); 4] = [(0, "Stored values (16-bit)"), (14, "14-bit"), (12, "12-bit"), (10, "10-bit")];
pub const NORM_MODES: [(&str, &str); 4] = [("off", "Nothing"), ("control", "A loading control band"), ("total", "Whole-lane signal (total protein)"), ("total-pic", "Total protein from a second picture")];

/// What the measuring of one band found besides the rolling-baseline area the profile gives.
#[derive(Clone, Debug, Default)]
pub struct BandQ { pub sat: Option<blot::Saturation>, pub net: Option<f64>, pub neg: u64, pub err: Option<String> }

/// The Normalise and compare card (`S.norm`).
#[derive(Clone, Debug)]
pub struct Norm {
    pub mode: String, pub target: usize, pub control: usize, pub ref_lane: Option<u32>, pub calib: String, pub loads: String,
    pub lmode: String, pub lfirst: String, pub lstep: String, pub lsig: String,
}
impl Default for Norm {
    fn default() -> Self { Norm { mode: "off".into(), target: 1, control: 2, ref_lane: None, calib: String::new(), loads: String::new(), lmode: "typed".into(), lfirst: "1".into(), lstep: "2".into(), lsig: "band".into() } }
}

/// The second picture: the total-protein stain of the same membrane (`S.tp`). It is read for numbers only and never changed.
pub struct Tp { pub name: String, pub w: usize, pub h: usize, pub gray: Vec<u16>, pub raw: Vec<f64>, pub pol: String, pub auto_pol: Option<String>, pub dx: f64, pub dy: f64, pub main_w: usize, pub main_h: usize, pub prov: blot::Provenance }

/// Everything measuring keeps beside the document.
pub struct Quant {
    pub bg_method: String, pub bg_value: f64, pub cam_bits: u32, pub norm: Norm, pub tp: Option<Tp>,
    pub per: HashMap<u32, BandQ>,
    raw: Option<(usize, Rc<Vec<f64>>)>,
    cache: RefCell<Option<(String, Rc<NormOut>)>>,
}
impl Default for Quant {
    fn default() -> Self { Quant { bg_method: "rolling".into(), bg_value: 0.0, cam_bits: 0, norm: Norm::default(), tp: None, per: HashMap::new(), raw: None, cache: RefCell::new(None) } }
}
impl Quant {
    /// A new picture was opened: the second picture and the cached numbers go; the choices (background, bit depth, normalise) stay.
    pub fn new_picture(&mut self) { self.tp = None; self.per.clear(); self.raw = None; *self.cache.borrow_mut() = None; }
    pub fn bits(&self) -> f64 { if self.cam_bits == 0 { 16.0 } else { self.cam_bits as f64 } }
}

/// What the Normalise card makes of the bands (`computeNorm`).
#[derive(Default, Debug)]
pub struct NormOut {
    /// band id -> (text of the Rel. column, its tooltip)
    pub rows: HashMap<u32, (String, String)>,
    /// band id -> "belowRange" or "aboveRange": outside the linear range of the load series
    pub flags: HashMap<u32, String>,
    pub warnings: Vec<String>, pub on: bool,
}

/// One row of the sensitivity table.
pub struct SensLine { pub method: String, pub net: String, pub ratio: String }
pub struct SensTable { pub rows: Vec<SensLine>, pub text: String }

fn pol_of(s: &str) -> String { s.to_string() }
fn precision3(v: f64) -> String { numfmt::js_number_to_string(numfmt::num(&numfmt::to_precision(v, 3))) }
fn fnum(v: f64) -> String { numfmt::js_number_to_string(v) }

impl Model {
    /// The stored values as numbers, converted once per picture.
    fn raw_f64(&mut self) -> Option<Rc<Vec<f64>>> {
        let im = self.img.clone()?; let key = Rc::as_ptr(&im) as usize;
        if self.q.raw.as_ref().is_none_or(|(k, _)| *k != key) { self.q.raw = Some((key, Rc::new(im.gray().iter().map(|&v| v as f64).collect()))); }
        self.q.raw.as_ref().map(|(_, r)| r.clone())
    }
    /// The pixel box of a band: the middle 60% of the lane, the band's rows (`bandRect`).
    pub fn band_rect(&self, b: &Band, l: &Lane) -> Option<blot::Rect> {
        let im = self.img.as_ref()?; let (w, h) = (im.w as f64, im.h as f64);
        let x0 = f64::round(l.x + l.w * 0.2).clamp(0.0, w - 1.0); let x1 = f64::round(l.x + l.w * 0.8).clamp(x0 + 1.0, w);
        let y0 = f64::round(b.y0).clamp(0.0, h - 1.0); let y1 = f64::round(b.y1).clamp(y0 + 1.0, h);
        Some(blot::Rect { x0: x0 as i64, y0: y0 as i64, x1: x1 as i64, y1: y1 as i64 })
    }
    pub fn bg_spec(&self) -> blot::Background {
        blot::Background { method: Some(self.q.bg_method.clone()), value: if self.q.bg_method == "constant" { Some(self.q.bg_value) } else { None }, ..Default::default() }
    }
    fn quant_opts(&self, b: &Band, l: &Lane, rect: &blot::Rect, with_bg: bool) -> blot::QuantOpts {
        let others: Vec<blot::Rect> = self.bands.iter().filter(|q| q.id != b.id && q.lane == l.id).filter_map(|q| self.band_rect(q, l)).collect();
        blot::QuantOpts {
            polarity: Some(pol_of(self.cur_pol())), bit_depth: Some(self.q.bits()), background: if with_bg { Some(self.bg_spec()) } else { None }, others: Some(others),
            lane: Some(blot::Rect { x0: rect.x0, x1: rect.x1, y0: f64::round(l.y0) as i64, y1: f64::round(l.y1) as i64 }),
            provenance: self.prov.as_ref().map(|p| blot::ProvRef { sha256: p.sha256.clone() }), log: Some(blot::LogLen { length: self.log.len() }), extra: Default::default(),
        }
    }
    /// Saturation is always checked; a background other than the rolling baseline replaces the band's number with the core module's (`quantExtras`).
    pub fn quant_extras(&mut self, bi: usize) {
        let Some(raw) = self.raw_f64() else { return };
        let Some(im) = self.img.clone() else { return };
        let b = self.bands[bi].clone();
        let Some(l) = self.lane(b.lane).cloned() else { return };
        let Some(rect) = self.band_rect(&b, &l) else { return };
        let mut q = BandQ::default();
        match blot::saturation(&raw, Some(&rect), &blot::SatOpts { width: im.w as i64, height: im.h as i64, polarity: Some(pol_of(self.cur_pol())), bit_depth: Some(self.q.bits()), ..Default::default() }) {
            Ok(s) => q.sat = Some(s), Err(e) => q.err = Some(e),
        }
        if self.q.bg_method != "rolling" && q.err.is_none() {
            let o = self.quant_opts(&b, &l, &rect, true);
            match blot::quantify(&raw, im.w as i64, im.h as i64, Some(&rect), &o) { Ok(r) => { q.net = Some(r.net_sum); q.neg = r.negative_pixels; } Err(e) => q.err = Some(e) }
        }
        let bm = &mut self.bands[bi];
        bm.sat = q.sat.as_ref().is_some_and(|s| s.saturated);
        if let Some(n) = q.net { bm.area = n; }
        self.q.per.insert(b.id, q);
    }
    /// The background or the bit depth changed: every band is measured again.
    pub fn requant_all(&mut self) {
        self.q.per.retain(|id, _| self.bands.iter().any(|b| b.id == *id));
        for i in 0..self.bands.len() { self.recompute_band(i); }
        self.update_pcts(); *self.q.cache.borrow_mut() = None;
    }
    pub fn set_bg_method(&mut self, m: &str) { self.q.bg_method = m.into(); let v = self.q.bg_value; self.log_op("background", json!({ "method": m, "value": v })); self.requant_all(); self.mark_dirty(); }
    pub fn set_bg_value(&mut self, v: f64) { self.q.bg_value = v; if self.q.bg_method == "constant" { self.requant_all(); } }
    pub fn set_cam_bits(&mut self, b: u32) { self.q.cam_bits = b; self.requant_all(); }
    /// The band the sensitivity table is about: the selected one, else the first.
    fn sens_band(&self) -> Option<(Band, Lane)> {
        let b = self.band_sel.and_then(|id| self.bands.iter().find(|q| q.id == id)).or(self.bands.first())?.clone(); let l = self.lane(b.lane)?.clone(); Some((b, l))
    }
    /// "Sensitivity table": how much the band's number moves with the background method (`#gi-b-sens`).
    pub fn sensitivity_table(&mut self) -> SensTable {
        let none = |t: &str| SensTable { rows: vec![], text: t.into() };
        let Some((b, l)) = self.sens_band() else { return none("Detect bands first.") };
        let Some(raw) = self.raw_f64() else { return none("Detect bands first.") };
        let im = self.img.clone().unwrap(); let Some(rect) = self.band_rect(&b, &l) else { return none("Detect bands first.") };
        let mut ms: Vec<blot::Background> = ["none", "ring-median", "lane-percentile", "edge-line"].iter().map(|m| blot::Background { method: Some((*m).into()), ..Default::default() }).collect();
        if self.q.bg_value > 0.0 { ms.push(blot::Background { method: Some("constant".into()), value: Some(self.q.bg_value), ..Default::default() }); }
        let o = self.quant_opts(&b, &l, &rect, false);
        let r = blot::sensitivity(&raw, im.w as i64, im.h as i64, Some(&rect), &o, &ms, None);
        let rows = r.rows.iter().map(|x| SensLine {
            method: x.method.clone().unwrap_or_default(),
            net: if x.net.is_finite() { super::panels::fmt_int(x.net) } else { x.error.clone().unwrap_or_else(|| "–".into()) },
            ratio: if x.ratio.is_finite() { format!("{:.2}", x.ratio) } else { String::new() },
        }).collect();
        let mut bs: Vec<&Band> = self.bands.iter().filter(|q| q.lane == l.id).collect(); bs.sort_by(|a, c| a.yc.partial_cmp(&c.yc).unwrap());
        let no = bs.iter().position(|q| q.id == b.id).map_or(0, |i| i + 1);
        let spread = if r.spread.is_finite() { format!("{}%", f64::round(r.spread * 100.0)) } else { "more than its own size".into() };
        let text = format!("{} Band {} of lane {}.",
            if r.unstable { format!("The number moves by {spread} with the method: say which one you used.") } else { format!("The number moves by {spread} across these methods.") }, no, self.lane_index(l.id));
        SensTable { rows, text }
    }

    /* ---------- the second picture ---------- */
    /// Open the total-protein picture. It is matched lane for lane to the lanes found here.
    pub fn tp_open(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if self.img.is_none() || self.lanes.is_empty() { return Err("Detect the lanes on the blot first".into()); }
        let d = super::decode::decode(bytes).map_err(|_| "Could not read that image".to_string())?;
        let gray: Vec<u16> = if d.nc == 1 { d.data.clone() } else { d.data.as_chunks::<3>().0.iter().map(|p| (p[0] as f64 * 0.299 + p[1] as f64 * 0.587 + p[2] as f64 * 0.114) as u16).collect() };
        let prov = blot::provenance(bytes, &blot::ProvMeta { name: Some(name.into()), width: Some(d.w as f64), height: Some(d.h as f64), bit_depth: Some(d.bits as f64), channels: Some(d.nc as f64) });
        let im = self.img.clone().unwrap();
        let raw = gray.iter().map(|&v| v as f64).collect();
        self.log_op("total-protein-picture", json!({ "name": name, "sha256": prov.sha256, "width": d.w, "height": d.h }));
        self.q.tp = Some(Tp { name: name.into(), w: d.w, h: d.h, gray, raw, pol: "auto".into(), auto_pol: None, dx: 0.0, dy: 0.0, main_w: im.w, main_h: im.h, prov });
        *self.q.cache.borrow_mut() = None; Ok(())
    }
    pub fn tp_clear(&mut self) { if self.q.tp.take().is_some() { self.log_op("total-protein-clear", json!({})); *self.q.cache.borrow_mut() = None; } }
    pub fn tp_note(&self) -> String {
        match &self.q.tp {
            Some(tp) => format!("Stain picture: {}, {} × {} px, SHA-256 {}… Lanes are matched lane for lane to the lanes found on the blot, and the stain is read from its stored values with a low-percentile background taken in each lane.", tp.name, tp.w, tp.h, &tp.prov.sha256[..12]),
            None => "No second picture. Open the picture of the total-protein stain; it is read for numbers only and never changed.".into(),
        }
    }
    /// The whole-lane signal of every lane on the stain picture (`tpMeasure`): rows by lane id, and warnings.
    fn tp_measure(&mut self) -> (HashMap<u32, blot::TotalRow>, Vec<String>) {
        let mut out = HashMap::new(); let mut warnings = vec![];
        let Some(im) = self.img.clone() else { return (out, warnings) };
        let order = self.lane_order(); let bits = self.q.bits(); let prov = self.q.tp.as_ref().map(|t| blot::ProvRef { sha256: t.prov.sha256.clone() }); let loglen = self.log.len();
        let Some(tp) = self.q.tp.as_mut() else { return (out, warnings) };
        if tp.main_w != im.w || tp.main_h != im.h { warnings.push("The blot picture changed size after the stain picture was opened, so the lanes no longer match: open the stain picture again.".into()); return (out, warnings); }
        let (w, h) = (im.w as f64, im.h as f64);
        let boxes: Vec<blot::LaneRect> = order.iter().map(|l| {
            let x0 = f64::round(l.x + l.w * 0.2).clamp(0.0, w - 1.0); let x1 = f64::round(l.x + l.w * 0.8).clamp(1.0, w);
            blot::LaneRect { id: json!(l.id), x0, x1, y0: f64::round(l.y0).clamp(0.0, h - 1.0), y1: f64::round(l.y1).clamp(1.0, h) }
        }).collect();
        if tp.pol == "auto" && tp.auto_pol.is_none() { tp.auto_pol = Some(A::polarity_evidence(&tp.gray, tp.w, tp.h).pol.to_string()); }
        let pol = if tp.pol == "auto" { tp.auto_pol.clone().unwrap_or_else(|| "bright".into()) } else { tp.pol.clone() };
        let m = blot::map_lanes(&boxes, Some(blot::Size { w, h }), Some(blot::Size { w: tp.w as f64, h: tp.h as f64 }), Some(tp.dx), Some(tp.dy));
        let o = blot::QuantOpts { polarity: Some(pol), bit_depth: Some(bits), background: Some(blot::Background { method: Some("lane-percentile".into()), percentile: Some(10.0), ..Default::default() }), provenance: prov, log: Some(blot::LogLen { length: loglen }), ..Default::default() };
        let laneboxes: Vec<blot::LaneRect> = m.lanes.iter().map(|l| blot::LaneRect { id: l.id.clone(), x0: l.x0, x1: l.x1, y0: l.y0, y1: l.y1 }).collect();
        match blot::total_protein(&tp.raw, tp.w as i64, tp.h as i64, &laneboxes, &o) {
            Ok(res) => {
                warnings.extend(m.warnings.iter().cloned());
                warnings.extend(m.dropped.iter().map(|d| format!("Lane {}: {}", js_id(&d.id), d.reason)));
                warnings.extend(res.warnings.iter().cloned());
                for r in res.rows { if let Some(id) = r.id.as_u64() { out.insert(id as u32, r); } }
            }
            Err(e) => warnings.push(e),
        }
        (out, warnings)
    }

    /* ---------- normalising, the linear range ---------- */
    fn band_sig(&self, b: &Band) -> f64 { self.q.per.get(&b.id).and_then(|q| q.net).unwrap_or(b.area) }
    fn norm_key(&self) -> String {
        let n = &self.q.norm;
        let bands: Vec<(u32, u32, i64, i64, bool)> = self.bands.iter().map(|b| (b.id, b.lane, (b.area * 100.0) as i64, (b.yc * 10.0) as i64, b.sat)).collect();
        let lanes: Vec<(u32, i64, i64, i64, i64)> = self.lanes.iter().map(|l| (l.id, l.x as i64, l.w as i64, l.y0 as i64, l.y1 as i64)).collect();
        let tp = self.q.tp.as_ref().map(|t| (t.name.clone(), t.dx as i64, t.dy as i64, t.pol.clone(), t.prov.sha256.clone()));
        format!("{n:?}{bands:?}{lanes:?}{tp:?}{}{}{}{}", self.q.bg_method, self.q.bg_value, self.q.cam_bits, self.pix_rev)
    }
    /// What the Normalise card makes of the bands, cached while nothing it depends on changes (`computeNorm`).
    pub fn norm_out(&mut self) -> Rc<NormOut> {
        let key = self.norm_key();
        if let Some((k, v)) = &*self.q.cache.borrow() { if *k == key { return v.clone(); } }
        let v = Rc::new(self.compute_norm());
        *self.q.cache.borrow_mut() = Some((key, v.clone())); v
    }
    fn compute_norm(&mut self) -> NormOut {
        let n = self.q.norm.clone(); let mut out = NormOut { on: n.mode != "off", ..Default::default() };
        let order = self.lane_order();
        let sorted = |m: &Model, l: &Lane| -> Vec<Band> { let mut v: Vec<Band> = m.bands.iter().filter(|b| b.lane == l.id).cloned().collect(); v.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap()); v };
        let need_tp = n.mode == "total-pic" || n.lsig == "lane";
        let tpm = if need_tp { if self.q.tp.is_some() { Some(self.tp_measure()) } else { Some((HashMap::new(), vec![])) } } else { None };
        if need_tp && self.q.tp.is_none() { out.warnings.push("Open the total-protein picture (Normalise card) to use it.".into()); }
        if let (Some((_, w)), true) = (&tpm, n.mode == "total-pic") { out.warnings.extend(w.iter().cloned()); }
        let sat_of = |m: &Model, b: &Band| m.q.per.get(&b.id).and_then(|q| q.sat.as_ref()).is_some_and(|s| s.saturated);
        if n.mode != "off" {
            let mut lanes = vec![]; let mut band_ids: Vec<Option<u32>> = vec![];
            for l in &order {
                let bs = sorted(self, l); let t = bs.get(n.target.saturating_sub(1)); let c = bs.get(n.control.saturating_sub(1));
                let tr = tpm.as_ref().and_then(|(rows, _)| rows.get(&l.id));
                let mut flags = vec![];
                if n.mode == "control" && c.is_some_and(|c| sat_of(self, c)) { flags.push("saturated".to_string()); }
                if n.mode == "total-pic" && tr.and_then(|r| r.saturation.as_ref()).is_some_and(|s| s.saturated) { flags.push("saturated".to_string()); }
                let control = match n.mode.as_str() {
                    "total-pic" => tr.map(|r| r.signal).filter(|s| s.is_finite()),
                    "total" => if bs.is_empty() { None } else { Some(bs.iter().map(|b| f64::max(0.0, self.band_sig(b))).sum()) },
                    _ => c.map(|c| self.band_sig(c)),
                };
                lanes.push(blot::NormLane { id: json!(l.id), target: t.map(|t| self.band_sig(t)), control, control_flags: flags });
                band_ids.push(t.map(|t| t.id));
            }
            let reference = match n.ref_lane { Some(r) if order.iter().any(|l| l.id == r) => Some(r), _ => order.first().map(|l| l.id) };
            let refv = reference.map(|r| json!(r));
            let res = blot::normalise(&lanes, refv.as_ref(), None);
            out.warnings.extend(res.warnings.iter().cloned());
            let calib = numfmt::num(&n.calib);
            let cal = if calib > 0.0 {
                Some(blot::calibrate(&[
                    blot::CalBlot { id: json!("first"), calibrator_id: Some(json!("c")), values: vec![blot::CalValue { id: json!("c"), value: Some(calib) }] },
                    blot::CalBlot { id: json!("this"), calibrator_id: refv.clone(), values: res.rows.iter().map(|r| blot::CalValue { id: r.id.clone(), value: r.normalised }).collect() },
                ]))
            } else { None };
            if let Some(c) = &cal { if !c.left.is_empty() { out.warnings.push(format!("Blots not compared: {}", c.left.iter().map(|x| x.reason.clone()).collect::<Vec<_>>().join(" "))); } }
            let scaled = cal.as_ref().and_then(|c| c.blots.iter().find(|b| b.id == json!("this")));
            for (i, r) in res.rows.iter().enumerate() {
                let v = match scaled { Some(s) => s.values[i].value, None => r.relative };
                if let Some(bid) = band_ids[i] {
                    let text = v.map_or("–".to_string(), precision3);
                    let title = r.reason.clone().unwrap_or_else(|| format!("Normalised {}{}", r.normalised.map_or("–".into(), |x| numfmt::js_number_to_string(numfmt::num(&numfmt::to_precision(x, 4)))), if r.warnings.is_empty() { String::new() } else { format!(". {}", r.warnings.join(" ")) }));
                    out.rows.insert(bid, (text, title));
                }
                let li = r.id.as_u64().map_or(0, |id| self.lane_index(id as u32));
                for w in &r.warnings { out.warnings.push(format!("Lane {li}: {w}")); }
            }
        }
        // the linear range of a load series
        let loads: Vec<f64> = if n.lmode == "series" {
            match blot::series_loads(numfmt::num(&n.lfirst), numfmt::num(&n.lstep), order.len() as f64) { Ok(v) => v, Err(e) => { if order.len() >= 3 { out.warnings.push(format!("Series: {e}")); } vec![] } }
        } else { n.loads.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|s| !s.is_empty()).map(numfmt::num).collect() };
        if loads.len() >= 3 {
            if loads.len() != order.len() { out.warnings.push(format!("There are {} loads but {} lanes.", loads.len(), order.len())); }
            else {
                if n.lsig == "lane" && self.q.tp.is_none() { out.warnings.push("The series is set to use the whole lane, but no total-protein picture is open.".into()); }
                let mut pts = vec![]; let mut ids = vec![];
                for (i, l) in order.iter().enumerate() {
                    let bs = sorted(self, l); let t = bs.get(n.target.saturating_sub(1));
                    let (signal, saturated) = if n.lsig == "lane" {
                        let tr = tpm.as_ref().and_then(|(rows, _)| rows.get(&l.id)); (tr.map(|r| r.signal), tr.and_then(|r| r.saturation.as_ref()).is_some_and(|s| s.saturated))
                    } else { (t.map(|t| self.band_sig(t)), t.is_some_and(|t| sat_of(self, t))) };
                    pts.push(blot::Point { load: Some(loads[i]), signal: signal.filter(|s| s.is_finite()), saturated: Some(saturated) }); ids.push(t.map(|t| t.id));
                }
                let lr = blot::auto_linear_range(&pts, None);
                match &lr.range {
                    None => out.warnings.push(format!("Linear range: {}", lr.reason.clone().unwrap_or_default())),
                    Some(r) => {
                        out.warnings.push(format!("Linear range picked automatically: loads {} to {} ({} points, R² {:.3}). {}", fnum(r.lo), fnum(r.hi), r.points, r.r2, lr.note));
                        if !lr.set_aside.is_empty() { out.warnings.push(format!("Left out of the search: {}.", lr.set_aside.iter().map(|x| format!("load {} ({})", x.load.map_or("undefined".into(), fnum), x.reason)).collect::<Vec<_>>().join(", "))); }
                        let (mut res, mut bids) = (vec![], vec![]);
                        for (p, id) in pts.iter().zip(&ids) { if p.signal.is_some_and(|s| s.is_finite()) && p.saturated != Some(true) { if let Some(id) = id { res.push(json!({ "netSum": p.signal, "bandId": id })); bids.push(*id); } } }
                        for f in blot::flag_bands(&res, Some(r)) { let flag = f["rangeFlag"].as_str().unwrap_or(""); if flag != "inRange" { if let Some(id) = f["bandId"].as_u64() { out.flags.insert(id as u32, flag.to_string()); } } }
                    }
                }
            }
        }
        out
    }
    /// The "Rel." value of a band for the CSV.
    pub fn csv_rel(&mut self, band: u32) -> String { self.norm_out().rows.get(&band).map(|r| r.0.clone()).unwrap_or_default() }

    /* ---------- the report ---------- */
    /// The report of this measurement (`buildReport`): the original, the settings, the log, the bands.
    pub fn build_report(&mut self, version: &str) -> Value {
        let cal = self.cal_markers(); let order = self.lane_order(); let mut bands = vec![];
        let norm = self.norm_out();
        for l in &order {
            let mut bs: Vec<Band> = self.bands.iter().filter(|b| b.lane == l.id).cloned().collect(); bs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
            for (i, b) in bs.iter().enumerate() {
                let rf = (b.yc - l.y0) / f64::max(1.0, l.y1 - l.y0);
                let r = cal.as_ref().and_then(|c| c.predict(rf));
                bands.push(json!({ "lane": self.lane_index(l.id), "label": l.label, "band": i + 1, "rf": rf, "size": r.map(|x| x.0), "sizeOutside": r.is_some_and(|x| x.1), "integratedDensity": b.area, "percentOfLane": b.pct, "saturated": b.sat,
                    "relative": norm.rows.get(&b.id).map(|x| x.0.clone()) }));
            }
        }
        let log: Vec<Value> = self.log.entries().iter().map(|e| json!({ "n": e.n, "op": e.op, "cls": e.cls, "params": e.params, "at": e.at })).collect();
        let notes: Vec<Value> = self.q.tp.as_ref().map(|t| vec![json!(format!("Total protein measured on a second picture: {}, SHA-256 {} (read only, lanes matched lane for lane, low-percentile background in each lane).", t.name, t.prov.sha256))]).unwrap_or_default();
        let model_name = if cal.is_some() { format!("{} ({})", if self.cal.model.is_empty() { "size calibration from markers".to_string() } else { self.cal.model.clone() }, if self.cal.kind == SampleKind::Protein { "kDa" } else { "bp" }) } else { String::new() };
        let bg = self.bg_spec();
        let input = json!({
            "title": format!("{} (gel or blot report)", self.name), "version": version, "provenance": self.prov.as_ref().map(|p| serde_json::to_value(p).unwrap()), "log": log, "notes": notes,
            "settings": { "polarity": self.cur_pol(), "background": serde_json::to_value(&bg).unwrap(), "sizeModel": if cal.is_some() { Value::String(model_name) } else { Value::Null },
                "display": { "black": self.lev.black, "white": self.lev.white, "gamma": self.lev.gamma, "invert": self.lev.invert } },
            "bands": bands,
        });
        benchreport::build(&input)
    }
}

fn js_id(v: &Value) -> String { match v { Value::String(s) => s.clone(), other => other.to_string() } }
