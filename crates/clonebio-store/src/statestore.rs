//! Loads and saves device-state.json and settings.json through a small file interface that is given in.
//! Port of `main:app/js/store/statestore.js`. Nothing here touches the disk, the clock or a random source on its own.
//! A newer-schema file is never rewritten, a damaged file is kept aside under another name (never deleted), and settings.json keeps its
//! five previous versions as settings.1.json ... settings.5.json.
//!
//! The JS is asynchronous and queues its saves; here the host calls one method at a time, which is the same order.

use crate::devicestate as ds;
use serde_json::{json, Value};

pub const KEEP: usize = 5;
const ROTATE_EVERY_MS: f64 = 10.0 * 60.0 * 1000.0;

pub fn names() -> Vec<String> {
    let mut v: Vec<String> = ["device-state.json", "settings.json", "device-state.bad.json", "settings.bad.json"].iter().map(|s| s.to_string()).collect();
    for n in 1..=5 { v.push(format!("settings.{n}.json")) }
    v
}

/// The file interface: names are plain file names in the app-data folder.
pub trait Files {
    /// The text of the file, or None when there is no such file.
    fn read(&mut self, name: &str) -> Result<Option<String>, String>;
    /// The whole file at once; the implementation writes it atomically.
    fn write(&mut self, name: &str, text: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loaded { pub device: Value, pub settings: Value, pub device_read_only: bool, pub settings_read_only: bool, pub fresh_device: bool, pub fresh_settings: bool }

pub struct StateStore<F: Files, I: FnMut() -> String, N: FnMut() -> f64> {
    files: F,
    ids: I,
    now: N,
    problems: Vec<String>,
    device: Option<Value>,
    settings: Option<Value>,
    device_ro: bool,
    settings_ro: bool,
    last_rotate: f64,
}

enum Read { Missing, Unreadable, Json(Value) }

impl<F: Files, I: FnMut() -> String, N: FnMut() -> f64> StateStore<F, I, N> {
    /// `ids` makes new identifiers; `now` is the clock in ms.
    pub fn new(files: F, ids: I, now: N) -> Self {
        StateStore { files, ids, now, problems: vec![], device: None, settings: None, device_ro: false, settings_ro: false, last_rotate: f64::NEG_INFINITY }
    }

    /// The sentences for the person that `on_problem` would have been given since the last call.
    pub fn take_problems(&mut self) -> Vec<String> { std::mem::take(&mut self.problems) }
    pub fn files(&mut self) -> &mut F { &mut self.files }
    pub fn device(&self) -> Option<&Value> { self.device.as_ref() }
    pub fn settings(&self) -> Option<&Value> { self.settings.as_ref() }
    pub fn read_only(&self) -> (bool, bool) { (self.device_ro, self.settings_ro) }

    fn read_json(&mut self, name: &str, bad: &str) -> Result<Read, String> {
        let Some(text) = self.files.read(name)? else { return Ok(Read::Missing) };
        match serde_json::from_str::<Value>(&text) {
            Ok(v) => Ok(Read::Json(v)),
            Err(_) => {
                let _ = self.files.write(bad, &text);          // keeping a copy is best effort
                self.problems.push(format!("The saved {} could not be read; a copy was kept as {bad}.", if name == "settings.json" { "settings" } else { "arrangement" }));
                Ok(Read::Unreadable)
            }
        }
    }

    pub fn load(&mut self) -> Result<Loaded, String> {
        let d = self.read_json("device-state.json", "device-state.bad.json")?;
        let unreadable = json!({ "kind": "unreadable" });
        let raw = match &d { Read::Missing => None, Read::Unreadable => Some(&unreadable), Read::Json(v) => Some(v) };
        let ids = &mut self.ids;
        let dl = ds::load_device(raw, &mut || ids());
        self.device = Some(dl.state.clone());
        self.device_ro = dl.read_only;
        if let (Some(p), false) = (&dl.problem, matches!(d, Read::Unreadable)) { self.problems.push(p.clone()) }
        let s = self.read_json("settings.json", "settings.bad.json")?;
        let raw = match &s { Read::Missing => None, Read::Unreadable => Some(&unreadable), Read::Json(v) => Some(v) };
        let sl = ds::load_settings(raw);
        self.settings = Some(sl.state.clone());
        self.settings_ro = sl.read_only;
        if let (Some(p), false) = (&sl.problem, matches!(s, Read::Unreadable)) { self.problems.push(p.clone()) }
        Ok(Loaded { device: dl.state, settings: sl.state, device_read_only: self.device_ro, settings_read_only: self.settings_ro, fresh_device: dl.fresh, fresh_settings: sl.fresh })
    }

    // settings: before a new version replaces the old one, the old one is kept (shifted down the five slots), at most every ten minutes
    fn rotate_settings(&mut self) -> Result<(), String> {
        if (self.now)() - self.last_rotate < ROTATE_EVERY_MS { return Ok(()) }
        let Some(current) = self.files.read("settings.json")? else { return Ok(()) };
        for n in (2..=KEEP).rev() {
            if let Some(prev) = self.files.read(&format!("settings.{}.json", n - 1))? { self.files.write(&format!("settings.{n}.json"), &prev)? }
        }
        self.files.write("settings.1.json", &current)?;
        self.last_rotate = (self.now)();
        Ok(())
    }

    /// `{ skipped: true }` or `{ ok: true }`.
    pub fn save_device(&mut self, state: Option<Value>) -> Result<Value, String> {
        if self.device_ro { return Ok(json!({ "skipped": true })) }
        if let Some(s) = state.filter(|s| !s.is_null()) { self.device = Some(s) }
        let text = ds::stringify(self.device.as_ref().unwrap_or(&Value::Null));
        self.files.write("device-state.json", &text)?;
        Ok(json!({ "ok": true }))
    }

    /// `{ skipped: true }`, `{ ok: true, unchanged: true }` or `{ ok: true }`.
    pub fn save_settings(&mut self, state: Option<Value>) -> Result<Value, String> {
        if self.settings_ro { return Ok(json!({ "skipped": true })) }
        if let Some(s) = state.filter(|s| !s.is_null()) { self.settings = Some(s) }
        let text = ds::stringify(self.settings.as_ref().unwrap_or(&Value::Null));
        if self.files.read("settings.json")?.as_deref() == Some(text.as_str()) { return Ok(json!({ "ok": true, "unchanged": true })) }
        let _ = self.rotate_settings();          // the older copies are a convenience: the save itself goes on
        self.files.write("settings.json", &text)?;
        Ok(json!({ "ok": true }))
    }
}
