//! Crash reports, written on this computer and nowhere else. Port of `main:electron/crashhost.js`. When the program hits an unexpected
//! error it writes one small readable text file into `<app data>/CrashReports` (see `clonebio_store::crashreport` for what the text
//! holds and what it leaves out). Nothing is sent: there is no network code in this file.
//!
//! `install(proc, app)` in the JS hooked process events; here the window crate calls [`CrashHost::on_uncaught`],
//! [`CrashHost::on_unhandled_rejection`], [`CrashHost::on_render_gone`] and [`CrashHost::on_child_gone`] from the matching hooks
//! (a panic hook, the webview's process-gone event).

use crate::atomic::write_file_atomic;
use crate::platform::Clock;
use clonebio_store::crashreport as CR;
use clonebio_store::js::slice16;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const KEEP: usize = 20;
pub const PER_RUN: usize = 5;
const SEEN_FILE: &str = ".seen";

#[derive(Debug, Clone, PartialEq)]
pub struct ReportFile { pub name: String, pub file: PathBuf, pub time: String }

/// What a report is about.
#[derive(Debug, Clone, Default)]
pub struct Event { pub kind: String, pub message: String, pub stack: String, pub detail: String }

pub struct CrashHost {
    dir: PathBuf,
    clock: Arc<dyn Clock>,
    /// The fixed parts of every report (app, versions, platform, scrub); `kind`, `time`, `message`, `stack` and `detail` are filled per event.
    base: CR::Query,
    keep: usize,
    notify: Option<Box<dyn Fn(&ReportFile) + Send + Sync>>,
    state: Mutex<(usize, HashSet<String>)>,
}

impl CrashHost {
    pub fn new(dir: &Path, clock: Arc<dyn Clock>, base: CR::Query) -> Self {
        CrashHost { dir: dir.to_path_buf(), clock, base, keep: KEEP, notify: None, state: Mutex::new((0, HashSet::new())) }
    }
    pub fn with_max_reports(mut self, n: usize) -> Self { self.keep = n; self }
    pub fn with_notify(mut self, f: impl Fn(&ReportFile) + Send + Sync + 'static) -> Self { self.notify = Some(Box::new(f)); self }

    /// The folder (made when first needed).
    pub fn folder(&self) -> &Path { let _ = std::fs::create_dir_all(&self.dir); &self.dir }

    /// Newest first.
    pub fn list(&self) -> Vec<ReportFile> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return vec![] };
        let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| CR::is_report_name(n)).collect();
        names.sort();
        names.reverse();
        names.into_iter().map(|name| {
            // crash-YYYYMMDD-HHMMSS-: the digits joined
            let time = name.get(6..21).map(|s| s.replace('-', "")).unwrap_or_default();
            ReportFile { file: self.dir.join(&name), name, time }
        }).collect()
    }

    fn prune(&self) {
        for r in self.list().into_iter().skip(self.keep) { let _ = std::fs::remove_file(&r.file); }
    }

    /// The same error repeating in a loop is written once, and a run never writes more than `PER_RUN` files. Never fails: a crash
    /// report must never be the cause of another crash.
    pub fn record(&self, q: &Event) -> Option<ReportFile> {
        let mut st = self.state.lock().unwrap();
        if st.0 >= PER_RUN { return None }
        let key = format!("{}|{}", q.kind, slice16(&q.message, 0, 120));
        if !st.1.insert(key) { return None }
        let mut query = self.base.clone();
        query.kind = Some(q.kind.clone());
        query.time = Some(self.clock.now_ms());
        query.message = Some(q.message.clone());
        query.stack = Some(q.stack.clone());
        query.detail = Some(q.detail.clone());
        let rep = CR::build(&query).ok()?;
        self.folder();
        let mut name = rep.name.clone();
        let mut n = 1;
        while self.dir.join(&name).exists() { n += 1; name = rep.name.trim_end_matches(".txt").to_string() + &format!("-{n}.txt"); }
        let file = self.dir.join(&name);
        write_file_atomic(&file, rep.text.as_bytes()).ok()?;
        st.0 += 1;
        drop(st);
        self.prune();
        Some(ReportFile { name, file, time: String::new() })
    }

    fn seen_name(&self) -> String { std::fs::read_to_string(self.dir.join(SEEN_FILE)).map(|s| s.trim().to_string()).unwrap_or_default() }

    /// The newest report that the person has not been told about, or `None`.
    pub fn unseen(&self) -> Option<ReportFile> {
        let all = self.list();
        let first = all.into_iter().next()?;
        if first.name > self.seen_name() { Some(first) } else { None }
    }

    pub fn mark_seen(&self, name: &str) {
        self.folder();
        let _ = write_file_atomic(&self.dir.join(SEEN_FILE), format!("{name}\n").as_bytes());   // told again next time
    }

    fn tell(&self, r: &Option<ReportFile>) { if let (Some(n), Some(r)) = (&self.notify, r) { n(r) } }

    pub fn on_uncaught(&self, message: &str, stack: &str) {
        let r = self.record(&Event { kind: "uncaught-exception".into(), message: message.into(), stack: stack.into(), detail: String::new() });
        self.tell(&r);
    }
    pub fn on_unhandled_rejection(&self, message: &str, stack: &str) {
        self.record(&Event { kind: "unhandled-rejection".into(), message: message.into(), stack: stack.into(), detail: String::new() });
    }
    /// A render process that was ended on purpose, or by the system closing the app, is not a crash.
    pub fn on_render_gone(&self, reason: &str, exit_code: i64) {
        if matches!(reason, "clean-exit" | "killed") { return }
        let r = self.record(&Event { kind: "renderer-gone".into(), message: format!("The window's process ended: {reason}"), stack: String::new(), detail: format!("exit code {exit_code}") });
        self.tell(&r);
    }
    pub fn on_child_gone(&self, kind: &str, reason: &str, exit_code: i64) {
        if matches!(reason, "clean-exit" | "killed") { return }
        let t = if kind.is_empty() { "helper" } else { kind };
        self.record(&Event { kind: "child-gone".into(), message: format!("A {t} process ended: {reason}"), stack: String::new(), detail: format!("exit code {exit_code}") });
    }
}
