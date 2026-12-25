//! Rules for keeping unsaved work as real files. Port of `main:app/js/store/drafts.js`.
//! No files, no clock of its own: the date, the random text, and the clock and timers of the scheduler are all given.

use crate::js::Timers;
use clonebio_core::docid::{self, StampOpts};
use clonebio_core::formats::{Doc, HistoryItem};
use clonebio_core::pathrules;
use serde_json::Value;

/// A local date and time as the JS `Date` getters give them (month is 1-12 here; JS counts from 0).
#[derive(Debug, Clone, Copy)]
pub struct Local { pub year: i64, pub month: i64, pub day: i64, pub hour: i64, pub min: i64 }

fn pad(n: i64) -> String { format!("{n:02}") }

/// `Name-20261111-0932-a1b2.gb`
pub fn draft_name(name: &str, date: Local, rand4: &str, platform: &str) -> String {
    let stem = pathrules::sanitise_name(Some(if name.is_empty() { "Untitled" } else { name }), platform, 60);
    let stamp = format!("{}{}{}-{}{}", date.year, pad(date.month), pad(date.day), pad(date.hour), pad(date.min));
    let r = if rand4.is_empty() { "0000" } else { rand4 };
    let r4: String = r.encode_utf16().take(4).collect::<Vec<u16>>().pipe_str();
    format!("{stem}-{stamp}-{r4}.gb")
}

trait PipeStr { fn pipe_str(self) -> String; }
impl PipeStr for Vec<u16> { fn pipe_str(self) -> String { String::from_utf16_lossy(&self) } }

/// A document with nothing in it: it is never written as a draft.
pub fn is_empty_doc(doc: &Value) -> bool {
    let has = |k: &str| match doc.get(k) { Some(Value::String(s)) => !s.is_empty(), Some(Value::Array(a)) => !a.is_empty(), _ => false };
    doc.is_null() || (!has("seq") && !has("features") && !has("primers"))
}

/// A copy of the document with an identifier and a "Created" history line, for a file the app makes.
pub fn stamp_new(doc: &Doc, id: &str, now_iso: &str, parent: Option<&str>) -> Doc {
    let mut out = docid::stamp(doc, &StampOpts { id: Some(id.into()), parent: parent.map(str::to_string), history: vec![] });
    let mut history = out.meta.history.take().unwrap_or_default();
    if history.is_empty() { history.push(HistoryItem { at: now_iso.into(), label: "Created".into() }) }
    out.meta.history = Some(history);
    out
}

/// Hashes of the file now, the file when the edits began, and the draft.
#[derive(Debug, Clone, Default)]
pub struct Facts { pub disk_hash: Option<String>, pub base_hash: Option<String>, pub draft_hash: Option<String>, pub draft_styled_hash: Option<String> }

/// `complete`, `restore`, `conflict` or `restore-missing`.
pub fn plan_recovery(f: &Facts) -> &'static str {
    let Some(d) = f.disk_hash.as_ref() else { return "restore-missing" };
    if Some(d) == f.draft_hash.as_ref() || Some(d) == f.draft_styled_hash.as_ref() { return "complete" }
    if Some(d) == f.base_hash.as_ref() { return "restore" }
    "conflict"
}

#[derive(Debug, Clone)]
pub struct SchedOpts { pub delay: f64, pub gap: f64, pub big_after: f64, pub big_gap: f64 }
impl Default for SchedOpts { fn default() -> Self { SchedOpts { delay: 2000.0, gap: 10000.0, big_after: 20e6, big_gap: 60000.0 } } }

struct Job { key: String, timer: Option<u64>, last: f64, size: f64 }

/// When to write: 2 seconds after the last change, at most every 10 seconds (60 for very large documents).
/// `write(key)` of the JS is the return value of [`Scheduler::fire`] and [`Scheduler::flush_all`].
pub struct Scheduler { o: SchedOpts, jobs: Vec<Job> }

impl Scheduler {
    pub fn new(o: SchedOpts) -> Self { Scheduler { o, jobs: vec![] } }

    pub fn touch(&mut self, key: &str, size: f64, now: f64, t: &mut dyn Timers) {
        let i = match self.jobs.iter().position(|j| j.key == key) {
            Some(i) => i,
            None => { self.jobs.push(Job { key: key.into(), timer: None, last: f64::NEG_INFINITY, size: 0.0 }); self.jobs.len() - 1 }
        };
        let o = self.o.clone();
        let j = &mut self.jobs[i];
        j.size = if size != 0.0 && !size.is_nan() { size } else if j.size != 0.0 { j.size } else { 0.0 };
        if j.timer.is_some() { t.clear(j.timer) }
        let gap = if j.size > o.big_after { o.big_gap } else { o.gap };
        let wait = f64::max(o.delay, j.last + gap - now);
        j.timer = Some(t.set(wait));
    }

    /// The timer of `key` fired: the key to write now.
    pub fn fire(&mut self, key: &str, now: f64) -> Option<String> {
        let j = self.jobs.iter_mut().find(|j| j.key == key)?;
        j.timer?;
        j.timer = None;
        j.last = now;
        Some(key.to_string())
    }

    pub fn cancel(&mut self, key: &str, t: &mut dyn Timers) {
        if let Some(i) = self.jobs.iter().position(|j| j.key == key) {
            if self.jobs[i].timer.is_some() { t.clear(self.jobs[i].timer) }
            self.jobs.remove(i);
        }
    }

    /// Everything waiting is written now (the window is closing): the keys, in order.
    pub fn flush_all(&mut self, now: f64, t: &mut dyn Timers) -> Vec<String> {
        let mut out = vec![];
        for j in &mut self.jobs {
            if j.timer.is_some() { t.clear(j.timer); j.timer = None; j.last = now; out.push(j.key.clone()) }
        }
        out
    }

    pub fn pending(&self) -> usize { self.jobs.iter().filter(|j| j.timer.is_some()).count() }
}
