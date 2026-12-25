//! Settings and the PCR conditions, as the state logic of `main:app/js/library-store.js`: which object a value lives in, what is dirty,
//! and what has to be saved. The JS keeps this in a module-level object on `self` and calls the state store itself; here the
//! caller owns the value, the 400 ms timer is the caller's ([`Timers`]; call [`LibraryStore::flush`] when it fires) and the
//! saves are returned as [`Job`]s for the host to hand to the state store.
//!
//! `window.layout`, `split`, `dockH` and `sidebar` go with the device state; everything else of `local` goes with the settings.

use crate::devicestate;
use crate::js::Timers;
use serde_json::{json, Map, Value};

const WINDOW_KEYS: [&str; 4] = ["layout", "split", "dockH", "sidebar"];
const FLUSH_AFTER_MS: f64 = 400.0;

/// A save the host must make.
#[derive(Debug, Clone, PartialEq)]
pub enum Job { SaveSettings(Value), SaveDevice(Value) }

#[derive(Default)]
pub struct LibraryStore {
    has_store: bool,
    has_sync: bool,
    device: Option<Value>,
    settings: Option<Value>,
    timer: Option<u64>,
    dirty_device: bool,
    dirty_settings: bool,
    // before init (or with no store) values live in memory only
    memory: Map<String, Value>,
    changes: u64,
}

fn strip(k: &str) -> &str { k.strip_prefix("clonebio.").unwrap_or(k) }
fn obj<'a>(v: &'a mut Value, k: &str) -> &'a mut Map<String, Value> {
    let o = v.as_object_mut().expect("an object");
    if !o.get(k).is_some_and(Value::is_object) { o.insert(k.into(), json!({})); }
    o.get_mut(k).unwrap().as_object_mut().unwrap()
}

impl LibraryStore {
    pub fn new() -> Self {
        let mut memory = Map::new();
        for k in ["settings", "pcrConditions", "cellcount", "ui", "window"] { memory.insert(k.into(), json!({})); }
        LibraryStore { memory, ..Default::default() }
    }

    /// Once at start, before the first setting is read. `has_store`: saves go through the state store; `has_sync`: the window can write
    /// in one step as it closes.
    pub fn init(&mut self, has_store: bool, has_sync: bool, device: Option<Value>, settings: Option<Value>) {
        self.has_store = has_store;
        self.has_sync = has_sync;
        self.device = device;
        self.settings = settings;
    }

    pub fn device(&self) -> Option<&Value> { self.device.as_ref() }
    pub fn settings(&self) -> Option<&Value> { self.settings.as_ref() }
    /// How many times the JS would have told its listeners (settings and conditions changed).
    pub fn change_count(&self) -> u64 { self.changes }
    pub fn pending_timer(&self) -> Option<u64> { self.timer }

    fn s_obj(&mut self, k: &str) -> &mut Map<String, Value> {
        match self.settings.as_mut() {
            Some(s) => obj(s, k),
            None => self.memory.get_mut(k).and_then(Value::as_object_mut).expect("memory"),
        }
    }
    fn w_obj(&mut self) -> &mut Map<String, Value> {
        match self.device.as_mut() {
            Some(d) => obj(d, "window"),
            None => self.memory.get_mut("window").and_then(Value::as_object_mut).expect("memory"),
        }
    }
    fn later(&mut self, t: &mut dyn Timers) {
        t.clear(self.timer.take());
        self.timer = Some(t.set(FLUSH_AFTER_MS));
    }

    /// The timer fired, or the host wants what is waiting out now: the saves to make.
    pub fn flush(&mut self, t: &mut dyn Timers) -> Vec<Job> {
        t.clear(self.timer.take());
        let mut jobs = vec![];
        if !self.has_store { return jobs }
        if self.dirty_settings { self.dirty_settings = false; jobs.push(Job::SaveSettings(self.settings.clone().unwrap_or(Value::Null))) }
        if self.dirty_device { self.dirty_device = false; jobs.push(Job::SaveDevice(self.device.clone().unwrap_or(Value::Null))) }
        jobs
    }

    /// The window is closing: what is waiting goes out now. `sync(name, text)` writes at once and may fail (the flag then stays set).
    pub fn flush_sync(&mut self, t: &mut dyn Timers, device_read_only: bool, settings_read_only: bool, sync: &mut dyn FnMut(&str, &str) -> Result<(), String>) {
        t.clear(self.timer.take());
        if !self.has_store || !self.has_sync { return }
        if self.dirty_device && !device_read_only && sync("device-state.json", &devicestate::stringify(self.device.as_ref().unwrap_or(&Value::Null))).is_ok() { self.dirty_device = false }
        if self.dirty_settings && !settings_read_only && sync("settings.json", &devicestate::stringify(self.settings.as_ref().unwrap_or(&Value::Null))).is_ok() { self.dirty_settings = false }
    }

    /// The device state was changed by the caller and should be saved.
    pub fn touch_device(&mut self, t: &mut dyn Timers) { self.dirty_device = true; self.later(t) }
    pub fn touch_settings(&mut self, t: &mut dyn Timers) { self.dirty_settings = true; self.later(t) }

    pub fn get_setting(&mut self, k: &str, fallback: Value) -> Value { self.s_obj("settings").get(k).cloned().unwrap_or(fallback) }
    pub fn set_setting(&mut self, k: &str, value: Value, t: &mut dyn Timers) {
        self.s_obj("settings").insert(k.into(), value);
        self.dirty_settings = true;
        self.later(t);
        self.changes += 1;
    }

    /// The PCR conditions: `defaults` (the primer module's) with the saved ones over them.
    pub fn get_conditions(&mut self, defaults: &Map<String, Value>) -> Map<String, Value> {
        let mut out = defaults.clone();
        for (k, v) in self.s_obj("pcrConditions").iter() { out.insert(k.clone(), v.clone()); }
        out
    }
    pub fn set_conditions(&mut self, c: &Map<String, Value>, t: &mut dyn Timers) {
        match self.settings.as_mut() {
            Some(s) => { s.as_object_mut().unwrap().insert("pcrConditions".into(), Value::Object(c.clone())); }
            None => { self.memory.insert("pcrConditions".into(), Value::Object(c.clone())); }
        }
        self.dirty_settings = true;
        self.later(t);
        self.changes += 1;
    }

    pub fn get_cellcount(&self) -> Option<Value> {
        match self.settings.as_ref() { Some(s) => s.get("cellcount").cloned(), None => self.memory.get("cellcount").cloned() }
    }
    pub fn set_cellcount(&mut self, v: Value, t: &mut dyn Timers) {
        match self.settings.as_mut() {
            Some(s) => { s.as_object_mut().unwrap().insert("cellcount".into(), v); }
            None => { self.memory.insert("cellcount".into(), v); }
        }
        self.dirty_settings = true;
        self.later(t);
    }

    /// Layout choices: a leading `clonebio.` is ignored.
    pub fn local_get(&mut self, k: &str, fallback: Value) -> Value {
        let n = strip(k);
        let v = if WINDOW_KEYS.contains(&n) { self.w_obj().get(n).cloned() } else { self.s_obj("ui").get(n).cloned() };
        v.unwrap_or(fallback)
    }
    pub fn local_set(&mut self, k: &str, value: Value, t: &mut dyn Timers) {
        let n = strip(k).to_string();
        if WINDOW_KEYS.contains(&n.as_str()) { self.w_obj().insert(n, value); self.dirty_device = true } else { self.s_obj("ui").insert(n, value); self.dirty_settings = true }
        self.later(t);
    }
}
