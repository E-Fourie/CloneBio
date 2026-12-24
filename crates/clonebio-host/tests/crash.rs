//! Port of C5 to C9 of test/crashreport.test.js (C1 to C4 are the pure rules in clonebio-store), plus a differential test of the file
//! names and texts against electron/crashhost.js.
mod common;
use clonebio_host::crash::*;
use clonebio_host::platform::Clock;
use clonebio_store::crashreport as CR;
use common::*;
use std::sync::{Arc, Mutex};

/// `now: () => (t += step)`
struct Stepping(Mutex<f64>, f64);
impl Clock for Stepping { fn now_ms(&self) -> f64 { let mut t = self.0.lock().unwrap(); *t += self.1; *t } }
fn clock(t0: f64, step: f64) -> Arc<dyn Clock> { Arc::new(Stepping(Mutex::new(t0), step)) }

// Date.UTC(2026, 10, 12, 9, 0, 0)
const T0: f64 = 1_794_474_000_000.0;

fn base() -> CR::Query {
    serde_json::from_value(serde_json::json!({
        "app": { "version": "0.3.0", "packaged": true }, "versions": { "electron": "44.9.2", "chrome": "140", "node": "22" },
        "platform": { "os": "darwin", "arch": "arm64", "release": "27.2.0" }, "scrub": { "appRoot": "/Applications/CloneBio.app/Contents/Resources/app", "home": "/Users/jsmith" }
    })).unwrap()
}
fn ev(kind: &str, message: &str, stack: &str) -> Event { Event { kind: kind.into(), message: message.into(), stack: stack.into(), detail: String::new() } }

#[test]
fn c5_a_report_is_one_file_a_repeat_is_written_once_and_a_run_writes_at_most_five() {
    let t = Tmp::new("crash");
    let dir = t.join("CrashReports");
    let h = CrashHost::new(&dir, clock(T0, 1000.0), base());
    let r = h.record(&ev("uncaught-exception", "boom", "Error: boom\n at a (b.js:1:1)")).unwrap();
    assert!(r.file.exists() && r.file.parent().unwrap() == dir);
    assert!(h.record(&ev("uncaught-exception", "boom", "")).is_none(), "a repeat is not written again");
    for i in 0..10 { h.record(&ev("page-error", &format!("different {i}"), "")); }
    assert_eq!(h.list().len(), 5);
    assert!(leftovers(&dir).is_empty(), "no half-written files");
    assert!(std::fs::read_to_string(&r.file).unwrap().contains("boom"));
}

#[test]
fn c6_old_reports_are_pruned_and_a_report_is_told_about_once() {
    let t = Tmp::new("crash");
    let dir = t.join("CrashReports");
    let h = CrashHost::new(&dir, clock(T0, 1000.0), base()).with_max_reports(3);
    let mut t10 = 1_794_477_600_000.0 - 60000.0;       // 10:00:00 after the first step
    for i in 0..5 {
        t10 += 0.0;
        CrashHost::new(&dir, clock(t10 + 60000.0 * i as f64, 60000.0), base()).with_max_reports(3).record(&ev("page-error", &format!("run {i}"), ""));
    }
    let names: Vec<String> = h.list().into_iter().map(|r| r.name).collect();
    assert_eq!(names.len(), 3);
    assert!(names[0] > names[2], "newest first");
    assert_eq!(h.unseen().unwrap().name, names[0]);
    h.mark_seen(&names[0]);
    assert!(h.unseen().is_none());
    // Date.UTC(2026, 10, 13)
    let later = Arc::new(Stepping(Mutex::new(1_794_528_000_000.0 - 0.0), 0.0));
    CrashHost::new(&dir, later, base()).with_max_reports(3).record(&ev("uncaught-exception", "later one", ""));
    assert!(h.unseen().is_some(), "a newer report is new again");
}

#[test]
fn c7_the_hooks_write_a_report_for_each_kind_of_failure_and_ignore_a_clean_exit() {
    let t = Tmp::new("crash");
    let dir = t.join("CrashReports");
    let notes = Arc::new(Mutex::new(vec![]));
    let n2 = notes.clone();
    let h = CrashHost::new(&dir, clock(T0, 1000.0), base()).with_notify(move |r| n2.lock().unwrap().push(r.name.clone()));
    h.on_uncaught("fatal thing", "");
    h.on_unhandled_rejection("promise thing", "");
    h.on_render_gone("crashed", 11);
    h.on_render_gone("clean-exit", 0);
    h.on_render_gone("killed", 9);
    h.on_child_gone("GPU", "oom", 1);
    let mut kinds: Vec<String> = h.list().iter().map(|r| { let n = &r.name; n[22..n.len() - 4].to_string() }).collect();
    kinds.sort();
    assert_eq!(kinds, vec!["child-gone", "renderer-gone", "uncaught-exception", "unhandled-rejection"]);
    assert_eq!(notes.lock().unwrap().len(), 2, "the person is told at once about the fatal ones only");
}

#[test]
fn c8_writing_a_report_never_fails_even_when_the_folder_cannot_be_written() {
    let t = Tmp::new("crash");
    let blocker = t.join("file");
    std::fs::write(&blocker, "x").unwrap();
    let h = CrashHost::new(&blocker.join("CrashReports"), clock(T0, 0.0), base());
    assert!(h.record(&ev("uncaught-exception", "x", "")).is_none());
    assert!(h.list().is_empty());
}

#[test]
fn c9_nothing_in_the_crash_code_can_send_anything() {
    let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/crash.rs")).unwrap();
    let code: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    for bad in ["std::net", "TcpStream", "UdpSocket", "reqwest", "hyper", "ureq", "curl", "http://", "https://", "Command::new"] {
        assert!(!code.contains(bad), "{bad}");
    }
}

#[test]
fn differential_against_the_js_module() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let script = r#"
const fs=require('fs'),path=require('path'),crashhost=require(ROOT+'/electron/crashhost.js');
const dir=path.join(process.cwd(),'CrashReports'); let t=Date.UTC(2026,10,12,9,0,0);
const base={app:{version:'0.3.0',packaged:true},versions:{electron:'44.9.2',chrome:'140',node:'22'},platform:{os:'darwin',arch:'arm64',release:'27.2.0'},scrub:{appRoot:'/Applications/CloneBio.app/Contents/Resources/app',home:'/Users/jsmith'}};
const h=crashhost.create(Object.assign({dir,now:()=>(t+=1000)},base));
h.record({kind:'uncaught-exception',message:'boom at /Users/jsmith/x.gb',stack:'Error: boom\n at a (/Applications/CloneBio.app/Contents/Resources/app/b.js:1:1)'});
h.record({kind:'page-error',message:'ACGTACGTACGTACGTAC bad',detail:'d'});
h.record({kind:'uncaught-exception',message:'boom at /Users/jsmith/x.gb'});
const out={}; for(const n of fs.readdirSync(dir).sort()) out[n]=fs.readFileSync(path.join(dir,n),'utf8');
console.log(JSON.stringify(out));
"#;
    let tj = Tmp::new("crash-js");
    let js: serde_json::Value = serde_json::from_str(node(script, tj.p()).unwrap().trim()).unwrap();
    let t = Tmp::new("crash");
    let dir = t.join("CrashReports");
    let h = CrashHost::new(&dir, clock(T0, 1000.0), base());
    h.record(&Event { kind: "uncaught-exception".into(), message: "boom at /Users/jsmith/x.gb".into(), stack: "Error: boom\n at a (/Applications/CloneBio.app/Contents/Resources/app/b.js:1:1)".into(), detail: String::new() });
    h.record(&Event { kind: "page-error".into(), message: "ACGTACGTACGTACGTAC bad".into(), stack: String::new(), detail: "d".into() });
    h.record(&ev("uncaught-exception", "boom at /Users/jsmith/x.gb", ""));
    let mut rs = serde_json::Map::new();
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for n in names { rs.insert(n.clone(), serde_json::Value::String(std::fs::read_to_string(dir.join(&n)).unwrap())); }
    assert_eq!(js, serde_json::Value::Object(rs));
}
