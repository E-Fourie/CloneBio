//! Gathers a burst of "something changed here" hints into one pass. Port of `main:app/js/store/batcher.js`.
//!
//! The JS takes timers and a clock; here the host passes the clock (`now`, ms) on each call and a [`Timers`], and calls
//! [`Batcher::flush_now`] when the timer it was given fires (the JS timer callback is exactly `run`).

use crate::js::Timers;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Options { pub delay: f64, pub max_wait: f64, pub overflow: f64 }
impl Default for Options { fn default() -> Self { Options { delay: 300.0, max_wait: 2000.0, overflow: 2000.0 } } }

/// What one pass is told.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch { pub items: Vec<String>, pub events: usize, pub overflow: bool }

pub struct Batcher {
    o: Options,
    items: Vec<String>,
    seen: HashSet<String>,
    events: usize,
    first: f64,
    timer: Option<u64>,
}

impl Batcher {
    pub fn new(o: Options) -> Self { Batcher { o, items: vec![], seen: HashSet::new(), events: 0, first: 0.0, timer: None } }

    fn reset(&mut self) { self.items.clear(); self.seen.clear(); self.events = 0; self.first = 0.0; }

    /// The timer fired, or the host wants the pass now: returns the batch, if anything is waiting.
    pub fn flush_now(&mut self, t: &mut dyn Timers) -> Option<Batch> {
        t.clear(self.timer.take());
        if self.events == 0 { return None }
        let batch = Batch { items: std::mem::take(&mut self.items), events: self.events, overflow: self.events as f64 > self.o.overflow };
        self.reset();
        Some(batch)
    }

    pub fn add(&mut self, item: &str, now: f64, t: &mut dyn Timers) {
        if self.events == 0 { self.first = now }
        self.events += 1;
        if (self.items.len() as f64) < self.o.overflow + 1.0 && self.seen.insert(item.to_string()) { self.items.push(item.to_string()) }
        if self.timer.is_some() { t.clear(self.timer) }
        let wait = f64::max(0.0, f64::min(self.o.delay, self.first + self.o.max_wait - now));
        self.timer = Some(t.set(wait));
    }

    pub fn add_many(&mut self, list: &[&str], now: f64, t: &mut dyn Timers) { for i in list { self.add(i, now, t) } }

    pub fn cancel(&mut self, t: &mut dyn Timers) {
        if self.timer.is_some() { t.clear(self.timer) }
        self.timer = None;
        self.reset();
    }

    pub fn pending(&self) -> usize { self.events }
}
