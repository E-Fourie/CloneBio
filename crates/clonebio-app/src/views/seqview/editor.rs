//! The editing model of the sequence workbench, without any drawing: the document, its undo history, the selection and the
//! "plan" of an edit (what typing, pasting, deleting or Insert bases will do) with its description for the check window.
//! Port of the editing half of `sequence-view.js` (keys -> actions) and of `workbench.js` (`planFor`, `adjustPlan`, `describeEdit`,
//! `resultOf`, `applyPlan`, `commitFeatures`). All logic is `clonebio_core::edit` and `oplog`; this file only strings it together.
use crate::fmt_int;
use clonebio_core::edit::{self, Document, Feature, Location};
use clonebio_core::formats::{self, Doc};
use clonebio_core::{layout, oplog};
use serde_json::{json, Value};

/// A selection or a caret (`from == to`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range { pub from: i64, pub to: i64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanKind { Insert, Replace, Delete }

/// An edit before it is made: `text` replaces bases `[from, to)` (`from > to` is a stretch over the origin).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan { pub kind: PlanKind, pub from: i64, pub to: i64, pub text: String, pub typed: bool, pub dir: i32,
    /// Annotations that came with pasted bases (copied in CloneBio), placed when the edit is made.
    pub features: Vec<Feature> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone { Plain, Ok, Bad, Muted }

/// Text with some words in bold.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg { pub text: String, pub bold: bool }
fn seg(t: impl Into<String>, bold: bool) -> Seg { Seg { text: t.into(), bold } }

#[derive(Clone, Debug, PartialEq)]
pub struct Tile { pub label: String, pub value: String, pub extra: String, pub wide: bool, pub mono: Option<Tone> }

/// What the edit window shows (`describeEdit`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Description {
    pub title: String,
    pub blocked: bool,
    /// Shown instead of the body when nothing would change.
    pub note: Option<String>,
    /// `(context before, removed, added, context after)` of the preview line.
    pub preview: Option<(String, String, String, String)>,
    pub tiles: Vec<Tile>,
    pub annotations: Vec<(Vec<Seg>, Tone)>,
    /// "Annotations that come with it" and "Restriction sites you are showing".
    pub lists: (Vec<(Vec<Seg>, Tone)>, Vec<(Vec<Seg>, Tone)>),
    pub bad: Option<String>,
}

pub struct Editor {
    pub doc: Document,
    pub hist: oplog::History,
    pub sel: Option<Range>,
    /// The selection's moving end is its start (dragged or extended leftwards).
    pub focus_at_start: bool,
    /// Counts every change of the document, so views can cache what they drew.
    pub rev: u64,
    /// The enzymes being shown and how often each cuts now, so the edit window can say which sites change.
    pub shown: Vec<(&'static clonebio_core::enzymes::Enzyme, usize)>,
}

fn sel_value(r: Option<Range>) -> Value { match r { Some(r) => json!({"from": r.from, "to": r.to}), None => Value::Null } }
fn sel_of(v: &Value) -> Option<Range> { Some(Range { from: v.get("from")?.as_i64()?, to: v.get("to")?.as_i64()? }) }
fn to_map(d: &Document) -> oplog::Doc { match serde_json::to_value(d) { Ok(Value::Object(m)) => m, _ => Default::default() } }
fn from_map(m: oplog::Doc) -> Document { serde_json::from_value(Value::Object(m)).unwrap_or_default() }
fn fid(f: &Feature) -> Option<i64> { f.id.as_ref().and_then(|v| v.as_i64()) }

pub fn unit(d: &Document) -> &'static str { if d.is_protein() { "amino acid" } else { "base" } }
fn count(d: &Document, k: usize) -> String { format!("{} {}{}", fmt_int(k), unit(d), if k == 1 { "" } else { "s" }) }
fn n_of(d: &Document) -> i64 { edit::u16_len(&d.seq) as i64 }

fn shorten(s: &str, k: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= k { return s.to_string() }
    let head: String = c[..k.div_ceil(2)].iter().collect();
    let tail: String = c[c.len() - k / 4..].iter().collect();
    format!("{head}…{tail}")
}

static CLIP_MEMORY: std::sync::Mutex<Option<clonebio_core::clip::Clipping>> = std::sync::Mutex::new(None);
/// What was last copied in CloneBio: the bases and the annotations inside them (`CloneBio.clipMemory`).
pub fn clip_memory() -> Option<clonebio_core::clip::Clipping> { CLIP_MEMORY.lock().ok().and_then(|g| g.clone()) }
pub fn set_clip_memory(c: Option<clonebio_core::clip::Clipping>) { if let Ok(mut g) = CLIP_MEMORY.lock() { *g = c } }
fn clean(t: &str) -> String { t.to_uppercase().chars().filter(|c| c.is_ascii_uppercase() || *c == '*').collect() }

impl Editor {
    /// `copyPayload`: the selection with the annotations inside it, kept in memory so a paste can bring them along.
    pub fn copy_payload(&self, reverse: bool) -> Option<clonebio_core::clip::Clipping> {
        let r = self.sel?;
        if r.from == r.to { return None }
        let c = clonebio_core::clip::extract(&self.doc, clonebio_core::dna::Range { from: r.from, to: r.to }, reverse);
        set_clip_memory(Some(c.clone()));
        Some(c)
    }
    /// `pastedFeatures`: the annotations that came with the text being pasted, if it is what was last copied in CloneBio.
    pub fn pasted_features(&self, text: &str) -> Vec<Feature> {
        if self.doc.molecule.as_deref() != Some("DNA") { return vec![] }
        match clip_memory() { Some(c) if clean(&c.text) == text => c.features, _ => vec![] }
    }
}

impl Editor {
    pub fn new(doc: &Doc) -> Editor {
        let document = Document::from_formats(doc).unwrap_or_default();
        let hist = edit::create_history(&document, Value::Null, None, Box::new(|| 0));
        Editor { doc: document, hist, sel: None, focus_at_start: false, rev: 0, shown: vec![] }
    }
    pub fn n(&self) -> i64 { n_of(&self.doc) }
    /// The document in the form the rest of the app uses.
    pub fn to_doc(&self) -> Doc { serde_json::from_value(serde_json::to_value(&self.doc).unwrap()).unwrap_or_else(|_| formats::make_doc(Default::default())) }
    pub fn dirty(&self) -> bool { self.hist.can_undo() }

    // ── the selection ──
    pub fn set_sel(&mut self, r: Option<Range>) {
        if r.is_none_or(|r| r.from == r.to) { self.focus_at_start = false }
        self.sel = r;
    }
    pub fn select_all(&mut self) { self.sel = Some(Range { from: 0, to: self.n() }); self.focus_at_start = false }
    /// `(anchor, focus)`: the fixed and the moving end.
    pub fn ends(&self) -> (i64, i64) {
        match self.sel { None => (0, 0), Some(r) => if self.focus_at_start { (r.to, r.from) } else { (r.from, r.to) } }
    }
    /// Move the cursor to `target`, or grow the selection to it (Shift).
    pub fn move_focus(&mut self, target: i64, extend: bool) {
        let f = target.clamp(0, self.n());
        let (anchor, _) = self.ends();
        let a = if extend { anchor } else { f };
        self.focus_at_start = extend && f < a;
        self.sel = Some(Range { from: a.min(f), to: a.max(f) });
    }
    /// An arrow, Home or End key (`sequence-view.js` keydown). `per_row` is the bases on a line. Returns the new focus.
    pub fn key_move(&mut self, key: &str, shift: bool, per_row: i64) -> Option<i64> {
        let (_, focus) = self.ends();
        let mut target = match key {
            "ArrowLeft" => focus - 1, "ArrowRight" => focus + 1, "ArrowUp" => focus - per_row, "ArrowDown" => focus + per_row,
            "Home" => focus / per_row * per_row, "End" => self.n().min((focus / per_row + 1) * per_row),
            _ => return None,
        };
        // an arrow with a selection and no Shift collapses it to the end it points toward
        if let Some(r) = self.sel { if !shift && r.from != r.to && (key == "ArrowLeft" || key == "ArrowRight") { target = if key == "ArrowLeft" { r.from } else { r.to } } }
        self.move_focus(target, shift);
        Some(self.ends().1)
    }

    // ── plans ──
    /// `planFor` for typed or pasted text. `Err` is the sentence to show as a toast; `Ok(None)` means nothing to do.
    pub fn plan_insert(&self, raw: &str, typed: bool) -> Result<Option<Plan>, String> {
        let c = edit::check_insert(&self.doc, raw);
        if !c.rejected.is_empty() {
            return Err(format!("Not inserted: {}{}", c.rejected.join(", "), if self.doc.is_protein() { " is not an amino acid letter." } else { " is not a DNA code. Use A, C, G, T or an ambiguity code such as N." }));
        }
        if c.text.is_empty() { return Ok(None) }
        let Some(r) = self.sel else { return Err("Click in the sequence to choose where to type.".into()) };
        let features = if typed { vec![] } else { self.pasted_features(&c.text) };
        Ok(Some(Plan { kind: if r.from == r.to { PlanKind::Insert } else { PlanKind::Replace }, from: r.from, to: r.to, text: c.text, typed, dir: 0, features }))
    }
    /// `planFor` for Delete (`dir` 1), Backspace (-1) and Cut (0).
    pub fn plan_delete(&self, dir: i32) -> Result<Option<Plan>, String> {
        let Some(r) = self.sel else { return Err("Click in the sequence first.".into()) };
        let n = self.n();
        if dir == 0 || r.from != r.to { return Ok(Some(Plan { kind: PlanKind::Delete, from: r.from, to: r.to, text: String::new(), typed: false, dir: 0, features: vec![] })) }
        let p = r.from;
        if dir < 0 && p > 0 { return Ok(Some(Plan { kind: PlanKind::Delete, from: p - 1, to: p, text: String::new(), typed: false, dir: -1, features: vec![] })) }
        if dir > 0 && p < n { return Ok(Some(Plan { kind: PlanKind::Delete, from: p, to: p + 1, text: String::new(), typed: false, dir: 1, features: vec![] })) }
        Ok(None)
    }
    /// Keys pressed while the check window is open (`adjustPlan`). `Err` is a toast; `Ok(None)` ignores the key.
    pub fn adjust_plan(&self, key: &str, plan: &Plan) -> Result<Option<Plan>, String> {
        let mut ch = key.chars();
        if let (Some(c), None) = (ch.next(), ch.next()) {
            if (c.is_ascii_alphabetic() || c == '*') && plan.typed {
                let k = edit::check_insert(&self.doc, key);
                if !k.rejected.is_empty() { return Err(format!("{} is not valid here.", key.to_uppercase())) }
                return Ok(Some(Plan { text: format!("{}{}", plan.text, k.text), ..plan.clone() }));
            }
        }
        if key == "Backspace" {
            if plan.typed && !plan.text.is_empty() { let mut t = plan.text.clone(); t.pop(); return Ok(Some(Plan { text: t, ..plan.clone() })) }
            if plan.kind == PlanKind::Delete && plan.dir < 0 && plan.from > 0 { return Ok(Some(Plan { from: plan.from - 1, ..plan.clone() })) }
        }
        if key == "Delete" && plan.kind == PlanKind::Delete && plan.dir > 0 && plan.to < self.n() { return Ok(Some(Plan { to: plan.to + 1, ..plan.clone() })) }
        Ok(None)
    }
    pub fn removed_of(&self, p: &Plan) -> String {
        if p.from <= p.to { edit::u16_slice(&self.doc.seq, p.from as usize, p.to as usize) }
        else { format!("{}{}", edit::u16_slice(&self.doc.seq, p.from as usize, usize::MAX), edit::u16_slice(&self.doc.seq, 0, p.to as usize)) }
    }
    /// The document the edit would give (`resultOf`).
    pub fn result_of(&self, p: &Plan) -> Result<Document, String> {
        let mut next = if p.from <= p.to { edit::replace_range(&self.doc, p.from, p.to, &p.text)? }
        else { let n = self.n(); let a = edit::replace_range(&self.doc, 0, p.to, "")?; edit::replace_range(&a, p.from - p.to, n - p.to, &p.text)? };
        if p.features.is_empty() { return Ok(next) }
        // Pasting annotated DNA over a stretch replaces the annotations that were wholly inside it, instead of leaving them
        // stretched over the new bases.
        if p.from < p.to {
            let inside = |f: &Feature| f.locations.iter().all(|l| l.from <= l.to && l.from >= p.from && l.to <= p.to);
            let gone: Vec<Option<Value>> = self.doc.features.iter().filter(|f| inside(f)).map(|f| f.id.clone()).collect();
            if !gone.is_empty() { next.features.retain(|f| !gone.contains(&f.id)); }
        }
        let mut max_id = next.features.iter().filter_map(fid).max().unwrap_or(0);
        let at = if p.from <= p.to { p.from } else { p.from - p.to };
        for mut f in clonebio_core::clip::place(&p.features, at) {
            max_id += 1; f.id = Some(json!(max_id));
            if f.color.is_none() { f.color = Some(formats::color_for_type(f.type0()).to_string()) }
            next.features.push(f);
        }
        Ok(next)
    }
    pub fn caret_after(p: &Plan) -> i64 { (if p.from <= p.to { p.from } else { p.from - p.to }) + edit::u16_len(&p.text) as i64 }

    /// The check window's contents for a plan (`describeEdit`; the restriction-site list needs the enzyme scan and is added by the workbench).
    pub fn describe(&self, plan: &Plan) -> Description {
        let d = &self.doc;
        let n = self.n();
        let removed = self.removed_of(plan);
        let text = &plan.text;
        let eff = match (!removed.is_empty(), !text.is_empty()) { (true, true) => "replace", (true, false) => "delete", (false, true) => "insert", _ => "none" };
        if eff == "none" {
            return Description { title: "Nothing to change".into(), blocked: true, note: Some(format!("Type {}s to insert, or press Esc to cancel.", unit(d))), ..Default::default() };
        }
        let (rl, tl) = (removed.chars().count(), text.chars().count());
        let title = match eff { "insert" => format!("Insert {}", count(d, tl)), "delete" => format!("Delete {}", count(d, rl)), _ => format!("Replace {} with {}", count(d, rl), count(d, tl)) };
        let wrap = plan.from > plan.to;
        let where_ = if eff == "insert" {
            if plan.from == 0 { "at the very start".to_string() } else if plan.from == n { "at the very end".to_string() }
            else { format!("between {} {} and {}", unit(d), fmt_int(plan.from as usize), fmt_int(plan.from as usize + 1)) }
        } else { layout::range_text(plan.from, plan.to, n) };
        let mut out = Description { title, ..Default::default() };
        let ctx_a = if wrap { String::new() } else { format!("{}{}", if plan.from > 12 { "…" } else { "" }, edit::u16_slice(&d.seq, (plan.from - 12).max(0) as usize, plan.from as usize)) };
        let ctx_b = if wrap { String::new() } else { format!("{}{}", edit::u16_slice(&d.seq, plan.to as usize, (plan.to + 12) as usize), if plan.to + 12 < n { "…" } else { "" }) };
        out.preview = Some((ctx_a, if removed.is_empty() { String::new() } else { shorten(&removed, 80) }, if text.is_empty() { String::new() } else { shorten(text, 80) }, ctx_b));
        let delta = tl as i64 - rl as i64;
        let tile = |label: &str, value: String, extra: String, wide: bool, mono: Option<Tone>| Tile { label: label.into(), value, extra, wide, mono };
        let mut tiles = vec![tile("Where", where_, String::new(), true, None)];
        if rl > 0 { tiles.push(tile("Removing", shorten(&removed, 28), count(d, rl), true, Some(Tone::Bad))) }
        if tl > 0 { tiles.push(tile("Adding", shorten(text, 28), count(d, tl), true, Some(Tone::Ok))) }
        tiles.push(tile("Length", format!("{} → {} {}", fmt_int(n as usize), fmt_int((n + delta) as usize), if d.is_protein() { "aa" } else { "bp" }), format!("{}{}", if delta >= 0 { "+" } else { "" }, delta), false, None));
        if tl > 0 && !d.is_protein() {
            let f = clonebio_core::primers::dna_facts(text, &clonebio_core::primers::conditions(&Value::Null));
            tiles.push(tile("GC", if f.gc.is_finite() { format!("{:.1}%", f.gc) } else { "–".into() }, String::new(), false, None));
            if f.tm.is_finite() { tiles.push(tile("Tm", format!("{:.1} °C", f.tm), String::new(), false, None)) }
        }
        out.tiles = tiles;
        let next = match self.result_of(plan) { Ok(x) => x, Err(e) => { out.bad = Some(e); out.blocked = true; return out } };
        let len_of = |f: &Feature, len: i64| -> i64 { f.locations.iter().map(|l| if l.from <= l.to { l.to - l.from } else { len - l.from + l.to }).sum() };
        let nn = n_of(&next);
        for f in &d.features {
            let g = next.features.iter().find(|x| x.id == f.id);
            let name = f.name.clone().unwrap_or_default();
            let nm = |tail: &str| vec![seg(name.clone(), true), seg(format!(" ({}){}", f.type0(), tail), false)];
            let Some(g) = g else { out.annotations.push((nm(" is removed: all of it is deleted."), Tone::Bad)); continue };
            let (a, b) = (len_of(f, n), len_of(g, nn));
            if a != b {
                out.annotations.push((nm(&format!(" changes from {} to {}{}.", fmt_int(a as usize), fmt_int(b as usize), if d.is_protein() { " aa" } else { " bp" })), Tone::Plain));
                if f.type0() == "CDS" && d.molecule.as_deref() == Some("DNA") {
                    let diff = (b - a).abs();
                    let ok = (b - a) % 3 == 0;
                    let (u, s) = (unit(d), if diff == 1 { "" } else { "s" });
                    let msg = if ok { format!("stays in frame (a change of {diff} {u}{s} is a multiple of 3).") } else { format!("a change of {diff} {u}{s} puts it OUT of frame (frameshift).") };
                    out.annotations.push((vec![seg(format!("Reading frame of {name}: {msg}"), false)], if ok { Tone::Ok } else { Tone::Bad }));
                }
            }
        }
        if !plan.features.is_empty() {
            for f in plan.features.iter().take(8) { out.lists.0.push((vec![seg(f.name.clone().unwrap_or_default(), true), seg(format!(" ({})", f.type0()), false)], Tone::Ok)); }
            if plan.features.len() > 8 { out.lists.0.push((vec![seg(format!("and {} more", plan.features.len() - 8), false)], Tone::Muted)); }
        }
        // restriction sites among the enzymes being shown
        if !d.is_protein() && n <= 30000 && !self.shown.is_empty() {
            let mut changes: Vec<(Vec<Seg>, Tone)> = vec![];
            for (e, a) in &self.shown {
                let b = clonebio_core::enzymes::find_sites(&next.seq, next.is_circular(), e).len();
                if *a != b {
                    let plural = |k: usize| if k == 1 { "site" } else { "sites" };
                    let (tail, tone) = if *a == 1 && b == 0 { (" (unique site lost)", Tone::Bad) } else if b == 1 && *a != 1 { (" (now unique)", Tone::Ok) } else { ("", Tone::Plain) };
                    changes.push((vec![seg(format!("{}: {} {} → {} {}{}", e.name, a, plural(*a), b, plural(b), tail), false)], if tone == Tone::Plain { Tone::Plain } else { tone }));
                }
            }
            let more = changes.len().saturating_sub(8);
            out.lists.1 = changes.into_iter().take(8).collect();
            if more > 0 { out.lists.1.push((vec![seg(format!("and {more} more"), false)], Tone::Muted)); }
        }
        out
    }

    // ── making changes ──
    fn commit(&mut self, next: Document, sel: Option<Range>, label: &str) -> Result<(), String> {
        self.hist.commit(&to_map(&next), Some(sel_value(sel)), Some(sel_value(self.sel)), Some(label))?;
        self.doc = next;
        self.sel = sel;
        self.focus_at_start = false;
        self.rev += 1;
        Ok(())
    }
    /// `applyPlan`: make the edit, put the cursor after it, record it in the history.
    pub fn apply_plan(&mut self, plan: &Plan) -> Result<(), String> {
        let next = self.result_of(plan)?;
        let c = Self::caret_after(plan);
        let (removed, added) = (self.removed_of(plan).chars().count(), plan.text.chars().count());
        let u = if self.doc.is_protein() { " aa" } else { " bp" };
        let label = if removed > 0 && added > 0 { format!("Replaced {removed} with {added}{u}") } else if added > 0 { format!("Inserted {added}{u}") } else { format!("Deleted {removed}{u}") };
        self.commit(next, Some(Range { from: c, to: c }), &label)
    }
    /// The text of the selection (what Copy puts on the clipboard).
    pub fn selected_text(&self, reverse: bool) -> Option<String> {
        let r = self.sel?;
        if r.from == r.to { return None }
        let t = if r.from <= r.to { edit::u16_slice(&self.doc.seq, r.from as usize, r.to as usize) } else { format!("{}{}", edit::u16_slice(&self.doc.seq, r.from as usize, usize::MAX), edit::u16_slice(&self.doc.seq, 0, r.to as usize)) };
        Some(if reverse { clonebio_core::dna::reverse_complement(&t) } else { t })
    }
    pub fn undo(&mut self) -> bool {
        match self.hist.undo() { Ok(Some(u)) => { self.rev += 1; self.doc = from_map(u.doc); self.sel = sel_of(&u.selection); self.focus_at_start = false; true } _ => false }
    }
    pub fn redo(&mut self) -> bool {
        match self.hist.redo() { Ok(Some(s)) => { self.rev += 1; self.doc = from_map(s.doc); self.sel = sel_of(&s.selection); self.focus_at_start = false; true } _ => false }
    }

    /// `commitFeatures`: replace the annotation list (ids are given to new ones) as one history step.
    pub fn commit_features(&mut self, features: Vec<Feature>, label: &str) -> Result<(), String> {
        let mut max_id = features.iter().filter_map(fid).max().unwrap_or(0);
        let with_ids: Vec<Feature> = features.into_iter().map(|mut f| {
            if fid(&f).unwrap_or(0) == 0 { max_id += 1; f.id = Some(json!(max_id)); if f.color.is_none() { f.color = Some(formats::color_for_type(f.type0()).to_string()) } }
            f
        }).collect();
        let mut next = self.doc.clone();
        next.features = with_ids;
        let sel = self.sel;
        self.commit(next, sel, label)
    }
    pub fn feature(&self, id: i64) -> Option<&Feature> { self.doc.features.iter().find(|f| fid(f) == Some(id)) }
    /// Save the feature window: `onSave` of `editFeatureById` (`id` `None` adds a new annotation).
    pub fn save_feature(&mut self, id: Option<i64>, c: &FeatureChanges) -> Result<(), String> {
        let mut features = self.doc.features.clone();
        let mut q = id.and_then(|i| self.feature(i)).map(|f| f.qualifiers.clone()).unwrap_or_default();
        q.insert("label".into(), json!([c.name]));
        if c.note.is_empty() { q.shift_remove("note"); } else { q.insert("note".into(), json!(c.note.split('\n').collect::<Vec<_>>())); }
        match id {
            Some(i) => {
                let Some(pos) = features.iter().position(|f| fid(f) == Some(i)) else { return Err("That annotation is gone.".into()) };
                let old = features[pos].clone();
                let locations = c.locations.iter().enumerate().map(|(k, l)| { let mut x = old.locations.get(k).cloned().unwrap_or_default(); x.from = l.0; x.to = l.1; x.strand = Some(c.strand); x }).collect();
                features[pos] = Feature { name: Some(c.name.clone()), type_: Some(c.type_.clone()), strand: Some(c.strand), color: Some(c.color.clone()), locations, qualifiers: q, ..old };
                self.commit_features(features, "Changed annotations")
            }
            None => {
                let locations = c.locations.iter().map(|l| Location::new(l.0, l.1, c.strand)).collect();
                features.push(Feature { id: Some(json!(0)), name: Some(c.name.clone()), type_: Some(c.type_.clone()), strand: Some(c.strand), color: Some(c.color.clone()), locations, qualifiers: q, ..Default::default() });
                self.commit_features(features, &format!("Added {}", c.name))
            }
        }
    }
    pub fn delete_feature(&mut self, id: i64) -> Result<(), String> {
        let features = self.doc.features.iter().filter(|f| fid(f) != Some(id)).cloned().collect();
        self.commit_features(features, "Changed annotations")
    }
}

/// What the annotation window returns (`changes` of `editFeature`): positions 0-based, half-open.
#[derive(Clone, Debug, PartialEq)]
pub struct FeatureChanges { pub name: String, pub type_: String, pub strand: i64, pub locations: Vec<(i64, i64)>, pub color: String, pub note: String }

/// The "Where" sentence of the Insert bases window (`insertBases` in workbench.js).
pub fn insert_where(d: &Document, sel: Option<Range>) -> String {
    let n = edit::u16_len(&d.seq) as i64;
    let r = sel.unwrap_or(Range { from: n, to: n });
    let prot = d.is_protein();
    if r.from == r.to {
        if r.from == 0 { "At the very start".into() } else if r.from == n { "At the very end".into() }
        else { format!("Between {} {} and {}", if prot { "residue" } else { "base" }, fmt_int(r.from as usize), fmt_int(r.from as usize + 1)) }
    } else {
        let len = if r.from <= r.to { r.to - r.from } else { n - r.from + r.to };
        format!("In place of the selected {} {} ({})", fmt_int(len as usize), if prot { "aa" } else { "bp" }, layout::range_text(r.from, r.to, n))
    }
}
