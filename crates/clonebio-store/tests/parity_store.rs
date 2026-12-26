//! The store modules must give exactly what the JavaScript gives. Fixtures come from `d415f88:scripts/parity/store.js`
//! (run by `node d415f88:scripts/rust-parity-gen.js`, or alone: `TZ=UTC node d415f88:scripts/parity/store.js`).
//!
//! JSON compares exactly, except that a whole number written as a float (`2.0`) equals the integer (`2`): JS has one number type.
//! `serde_json` keeps key order here, but objects compare without it; where text is compared (canonical, stringify) the order counts.

use clonebio_core::formats::Doc;
use clonebio_core::sha256::sha256_hex_str;
use clonebio_store::js::Timers;
use clonebio_store::*;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/parity-store-{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap()
}
fn norm(v: Value) -> Value {
    match v {
        Value::Number(n) => match n.as_f64() { Some(f) if !n.is_i64() && !n.is_u64() && f.fract() == 0.0 && f.abs() < 9e15 => Value::from(f as i64), _ => Value::Number(n) },
        Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, norm(v))).collect()),
        o => o,
    }
}
fn val<T: Serialize>(t: &T) -> Value { norm(serde_json::to_value(t).unwrap()) }
fn same(got: Value, want: &Value, ctx: &str) {
    let (g, w) = (norm(got), norm(want.clone()));
    if g != w { panic!("{ctx}\n got:  {}\n want: {}", cut(&g), cut(&w)) }
}
fn cut(v: &Value) -> String { let s = v.to_string(); if s.len() > 1800 { format!("{}...", &s[..1800]) } else { s } }
fn arr(v: &Value) -> &Vec<Value> { v.as_array().unwrap() }
fn s(v: &Value) -> &str { v.as_str().unwrap() }
fn opt_s(v: &Value) -> Option<&str> { v.as_str() }
fn eqs(got: &str, want: &Value, ctx: &str) { if got != s(want) { panic!("{ctx}\n got:  {got:?}\n want: {:?}", s(want)) } }
fn counter(prefix: &'static str) -> (Rc<Cell<usize>>, impl FnMut() -> String) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (n, move || { m.set(m.get() + 1); format!("{prefix}{}", m.get()) })
}
/// `{ ok }` or `{ err }` against what Rust gave.
fn expect<T: Serialize>(got: Result<T, String>, want: &Value, ctx: &str) {
    match (got, want.get("ok"), want.get("err")) {
        (Ok(g), Some(ok), _) => same(val(&g), ok, ctx),
        (Err(e), _, Some(err)) => assert_eq!(&e, s(err), "{ctx}"),
        (Ok(g), _, Some(err)) => panic!("{ctx}: JS failed with {err}, Rust gave {}", cut(&val(&g))),
        (Err(e), Some(_), _) => panic!("{ctx}: Rust failed with {e}"),
        _ => panic!("{ctx}: bad fixture"),
    }
}

/// A fake timer service that logs what it was asked, as the JS fake does.
#[derive(Default)]
struct Fake { next: u64, active: Vec<u64>, log: Vec<Value> }
impl Timers for Fake {
    fn set(&mut self, ms: f64) -> u64 { self.next += 1; self.active.push(self.next); self.log.push(json!(["set", ms])); self.next }
    fn clear(&mut self, id: Option<u64>) { self.log.push(json!(["clear", id])); if let Some(i) = id { self.active.retain(|x| *x != i) } }
}
impl Fake { fn last(&self) -> Option<u64> { self.active.iter().max().copied() } }

// ── batcher ──

#[test]
fn batcher_matches_js() {
    for (n, c) in arr(&fixture("batcher")).iter().enumerate() {
        let o = &c["opts"];
        let d = batcher::Options::default();
        let opts = batcher::Options { delay: o["delay"].as_f64().unwrap_or(d.delay), max_wait: o["maxWait"].as_f64().unwrap_or(d.max_wait), overflow: o["overflow"].as_f64().unwrap_or(d.overflow) };
        let mut b = batcher::Batcher::new(opts);
        let mut t = Fake::default();
        for (k, op) in arr(&c["ops"]).iter().enumerate() {
            let now = op["now"].as_f64().unwrap();
            t.log.clear();
            let mut batches: Vec<Value> = vec![];
            let mut push = |bt: Option<batcher::Batch>| if let Some(bt) = bt { batches.push(json!(["batch", { "items": bt.items, "events": bt.events, "overflow": bt.overflow }])) };
            match s(&op["op"]) {
                "add" => b.add(s(&op["item"]), now, &mut t),
                "addMany" => { let items: Vec<&str> = arr(&op["items"]).iter().map(s).collect(); b.add_many(&items, now, &mut t) }
                "flush" => push(b.flush_now(&mut t)),
                "cancel" => b.cancel(&mut t),
                _ => if t.last().is_some() { push(b.flush_now(&mut t)) },
            }
            let want = &c["trace"][k];
            same(json!(t.log), &want["timers"], &format!("batcher case {n} op {k}: timers"));
            same(json!(batches), &want["batches"], &format!("batcher case {n} op {k}: batches"));
            assert_eq!(b.pending() as i64, want["pending"].as_i64().unwrap(), "batcher case {n} op {k}: pending");
        }
    }
}

// ── diskstamp ──

#[test]
fn diskstamp_matches_js() {
    for (n, c) in arr(&fixture("diskstamp")).iter().enumerate() {
        let get = |k: &str| -> Option<diskstamp::Stamp> { serde_json::from_value(c[k].clone()).unwrap() };
        let (b, w) = (get("baseline"), get("now"));
        assert_eq!(diskstamp::verdict(b.as_ref(), w.as_ref()), s(&c["verdict"]), "case {n}");
        assert_eq!(diskstamp::needs_hash(b.as_ref(), w.as_ref()), c["needsHash"].as_bool().unwrap(), "case {n}");
    }
}

// ── folderdiff ──

#[test]
fn folderdiff_matches_js() {
    for (n, c) in arr(&fixture("folderdiff-diff")).iter().enumerate() {
        let d = folderdiff::diff_dir(arr(&c["before"]), arr(&c["after"]));
        same(json!({ "added": d.added, "removed": d.removed, "changed": d.changed }), &c["expected"], &format!("diff case {n}"));
    }
    for (n, c) in arr(&fixture("folderdiff-renames")).iter().enumerate() {
        same(folderdiff::match_renames(arr(&c["removed"]), arr(&c["added"])).to_json(), &c["expected"], &format!("rename case {n}"));
    }
}

// ── identity ──

#[test]
fn identity_matches_js() {
    let f = fixture("identity");
    for (n, c) in arr(&f["resolve"]).iter().enumerate() {
        let a = if c["anchor"].is_null() { None } else { Some(&c["anchor"]) };
        same(val(&identity::resolve_duplicates(arr(&c["entries"]), a)), &c["expected"], &format!("resolve case {n}"));
    }
    for (n, c) in arr(&f["plan"]).iter().enumerate() {
        let i = &c["input"];
        let current = match &i["current"] { Value::Null => None, cur => Some(identity::Current { id: opt_s(&cur["id"]).map(str::to_string), unreadable: cur["unreadable"].as_bool().unwrap_or(false) }) };
        let (_, mint) = counter("minted-");
        let got = identity::plan_id(identity::PlanIdIn { current, remembered: opt_s(&i["remembered"]), remembered_parent: opt_s(&i["rememberedParent"]), decision: opt_s(&i["decision"]), name: opt_s(&i["name"]), mint, now_iso: s(&i["nowIso"]) });
        same(val(&got), &c["expected"], &format!("planId case {n}: {i}"));
    }
    for c in arr(&f["patch"]) {
        let i = &c["input"];
        let b = |k: &str| i[k].as_bool().unwrap();
        assert_eq!(identity::plan_patch_or_full(&identity::PatchIn { dirty: b("dirty"), own_file: b("ownFile"), carries: b("carries"), same_format: b("sameFormat"), multi_record: b("multiRecord") }), s(&c["expected"]), "{i}");
    }
}

// ── indexcache ──

#[test]
fn indexcache_matches_js() {
    for (n, c) in arr(&fixture("indexcache")).iter().enumerate() {
        let meta = &c["meta"];
        eqs(&indexcache::serialise(arr(&c["entries"]), opt_s(&meta["device"]), opt_s(&meta["built"])), &c["text"], &format!("serialise case {n}"));
        for (k, v) in arr(&c["variants"]).iter().enumerate() {
            let got = indexcache::parse(s(v), "dev12345").map(|m| Value::Array(m.into_iter().map(|(a, b)| json!([a, b])).collect())).unwrap_or(Value::Null);
            same(got, &c["parsed"][k], &format!("parse case {n} variant {k}"));
        }
        let entries = arr(&c["entries"]);
        if !entries.is_empty() {
            let st = &c["stat"];
            let want: Vec<bool> = arr(&c["current"]).iter().map(|b| b.as_bool().unwrap()).collect();
            let size1 = json!(st["size"].as_i64().unwrap() + 1);
            let got = vec![indexcache::is_current(Some(&entries[0]), &st["size"], &st["mtimeMs"]), indexcache::is_current(Some(&entries[0]), &size1, &st["mtimeMs"]), indexcache::is_current(None, &st["size"], &st["mtimeMs"])];
            assert_eq!(got, want, "isCurrent case {n}");
        }
    }
}

// ── versions ──

fn vopts(v: &Value) -> versions::Opts {
    if v.is_null() { return versions::Opts::default() }
    versions::Opts { min_bases: v["minBases"].as_f64(), fraction: v["fraction"].as_f64(), keep_newest: v["keepNewest"].as_f64(), max: v["max"].as_f64(), days: v["days"].as_f64() }
}

#[test]
fn versions_match_js() {
    let f = fixture("versions");
    for (n, c) in arr(&f["destructive"]).iter().enumerate() {
        same(val(&versions::is_destructive(&c["before"], &c["after"], &vopts(&c["opts"]))), &c["expected"], &format!("destructive case {n}"));
    }
    for (n, c) in arr(&f["id"]).iter().enumerate() {
        let iso = Some(&c["iso"]);
        expect(versions::snapshot_id(iso, s(&c["sha"])), &c["expected"], &format!("snapshotId case {n}: {} {}", c["iso"], c["sha"]));
    }
    for c in arr(&f["parse"]) { same(val(&versions::parse_snapshot_id(s(&c["id"]))), &c["expected"], &format!("parse {}", c["id"])) }
    for (n, c) in arr(&f["prune"]).iter().enumerate() {
        same(val(&versions::plan_prune(arr(&c["entries"]), c["now"].as_f64().unwrap(), &vopts(&c["opts"]))), &c["expected"], &format!("prune case {n}"));
    }
    for c in arr(&f["summary"]) { same(val(&versions::summarise(&c["doc"])), &c["expected"], &format!("summary {}", c["doc"])) }
}

// ── seqcompare ──

#[test]
fn seqcompare_matches_js() {
    let f = fixture("seqcompare");
    for (n, c) in arr(&f["compare"]).iter().enumerate() {
        same(val(&seqcompare::compare_docs(&c["a"], &c["b"])), &c["expected"], &format!("compare case {n}"));
    }
    for (n, c) in arr(&f["describe"]).iter().enumerate() {
        let cmp: seqcompare::Comparison = serde_json::from_value(c["cmp"].clone()).unwrap();
        let l = &c["labels"];
        let labels = if l.is_null() { None } else { Some((opt_s(&l["a"]).unwrap_or(""), opt_s(&l["b"]).unwrap_or(""))) };
        same(json!(seqcompare::describe(&cmp, labels)), &c["expected"], &format!("describe case {n}: {}", c["labels"]));
    }
}

// ── drafts ──

#[test]
fn drafts_match_js() {
    let f = fixture("drafts");
    for (n, c) in arr(&f["name"]).iter().enumerate() {
        let d = drafts::Local { year: c["y"].as_i64().unwrap(), month: c["mo"].as_i64().unwrap() + 1, day: c["d"].as_i64().unwrap(), hour: c["h"].as_i64().unwrap(), min: c["mi"].as_i64().unwrap() };
        eqs(&drafts::draft_name(opt_s(&c["name"]).unwrap_or(""), d, opt_s(&c["rand"]).unwrap_or(""), s(&c["platform"])), &c["expected"], &format!("name case {n}: {c}"));
    }
    for c in arr(&f["empty"]) { assert_eq!(drafts::is_empty_doc(&c["doc"]), c["expected"].as_bool().unwrap(), "{}", c["doc"]) }
    for (n, c) in arr(&f["stamp"]).iter().enumerate() {
        let doc: Doc = serde_json::from_value(c["doc"].clone()).unwrap();
        let got = drafts::stamp_new(&doc, s(&c["id"]), "2026-11-12T09:30:05.000Z", opt_s(&c["parent"]));
        same(val(&got), &c["expected"], &format!("stamp case {n}"));
    }
    for (n, c) in arr(&f["recovery"]).iter().enumerate() {
        let h = |k: &str| opt_s(&c["facts"][k]).map(str::to_string);
        let facts = drafts::Facts { disk_hash: h("diskHash"), base_hash: h("baseHash"), draft_hash: h("draftHash"), draft_styled_hash: h("draftStyledHash") };
        assert_eq!(drafts::plan_recovery(&facts), s(&c["expected"]), "recovery case {n}");
    }
    for (n, c) in arr(&f["sched"]).iter().enumerate() {
        let o = &c["opts"];
        let d = drafts::SchedOpts::default();
        let mut sc = drafts::Scheduler::new(drafts::SchedOpts { delay: o["delay"].as_f64().unwrap_or(d.delay), gap: o["gap"].as_f64().unwrap_or(d.gap), big_after: o["bigAfter"].as_f64().unwrap_or(d.big_after), big_gap: o["bigGap"].as_f64().unwrap_or(d.big_gap) });
        let mut t = Fake::default();
        let mut key_of: HashMap<u64, String> = HashMap::new();
        for (k, op) in arr(&c["ops"]).iter().enumerate() {
            let now = op["now"].as_f64().unwrap();
            t.log.clear();
            let mut written: Vec<String> = vec![];
            match s(&op["op"]) {
                "touch" => { sc.touch(s(&op["key"]), op["size"].as_f64().unwrap_or(0.0), now, &mut t); key_of.insert(t.next, s(&op["key"]).to_string()); }
                "cancel" => sc.cancel(s(&op["key"]), &mut t),
                "flushAll" => written = sc.flush_all(now, &mut t),
                _ => if let Some(id) = t.last() { t.active.retain(|x| *x != id); if let Some(w) = sc.fire(&key_of[&id], now) { written.push(w) } },
            }
            let want = &c["trace"][k];
            same(json!(t.log), &want["timers"], &format!("sched case {n} op {k}: timers"));
            same(json!(written), &want["written"], &format!("sched case {n} op {k}: written"));
            assert_eq!(sc.pending() as i64, want["pending"].as_i64().unwrap(), "sched case {n} op {k}: pending");
        }
    }
}

// ── conflictnames ──

#[test]
fn conflictnames_match_js() {
    let f = fixture("conflictnames");
    for c in arr(&f["classify"]) {
        if c.get("skipRust").is_some() { continue }
        same(val(&conflictnames::classify(s(&c["name"]))), &c["expected"], &format!("classify {:?}", c["name"]));
    }
    for (n, c) in arr(&f["find"]).iter().enumerate() {
        let names: Vec<String> = arr(&c["names"]).iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let got = Value::Array(conflictnames::find_conflicts(&names).into_iter().map(|(k, v)| json!([k, v])).collect());
        same(got, &c["expected"], &format!("find case {n}: {}", c["names"]));
    }
    for c in arr(&f["describe"]) { eqs(&conflictnames::describe(s(&c["kind"]), opt_s(&c["original"]).filter(|o| !o.is_empty())), &c["expected"], &format!("describe {c}")) }
}

// ── crashreport ──

#[test]
fn crashreport_matches_js() {
    let f = fixture("crashreport");
    for (n, c) in arr(&f["scrub"]).iter().enumerate() {
        let o: crashreport::ScrubOpts = serde_json::from_value(c["opts"].clone()).unwrap();
        eqs(&crashreport::scrub(s(&c["text"]), &o), &c["expected"], &format!("scrub case {n}: {:?} {}", c["text"], c["opts"]));
    }
    for (n, c) in arr(&f["build"]).iter().enumerate() {
        let q: crashreport::Query = serde_json::from_value(c["q"].clone()).unwrap();
        expect(crashreport::build(&q), &c["expected"], &format!("build case {n}"));
    }
    for c in arr(&f["names"]) { assert_eq!(crashreport::is_report_name(s(&c["name"])), c["expected"].as_bool().unwrap(), "{}", c["name"]) }
}

// ── devicestate ──

#[test]
fn devicestate_matches_js() {
    let f = fixture("devicestate");
    let (_, m) = counter("id");
    let mut m = m;
    same(devicestate::default_device(&mut m), &f["defaults"]["device"], "default device");
    same(devicestate::default_settings(), &f["defaults"]["settings"], "default settings");
    for (n, c) in arr(&f["device"]).iter().enumerate() {
        let (used, mut mint) = counter("id");
        let raw = if c["raw"].is_null() { None } else { Some(&c["raw"]) };
        let got = devicestate::load_device(raw, &mut mint);
        same(got.to_json(), &c["expected"], &format!("device case {n}: {}", c["raw"]));
        assert_eq!(used.get() as i64, c["used"].as_i64().unwrap(), "device case {n}: ids used");
        if !c["text"].is_null() { eqs(&devicestate::stringify(&got.state), &c["text"], &format!("device case {n}: text")) }
    }
    for (n, c) in arr(&f["settings"]).iter().enumerate() {
        let raw = if c["raw"].is_null() { None } else { Some(&c["raw"]) };
        let got = devicestate::load_settings(raw);
        same(got.to_json(), &c["expected"], &format!("settings case {n}: {}", c["raw"]));
        eqs(&devicestate::stringify(&got.state), &c["text"], &format!("settings case {n}: text"));
    }
    for (n, c) in arr(&f["space"]).iter().enumerate() {
        let (used, mut mint) = counter("id");
        same(devicestate::clean_space(&c["z"], &mut mint).unwrap_or(Value::Null), &c["expected"], &format!("space case {n}: {}", c["z"]));
        assert_eq!(used.get() as i64, c["used"].as_i64().unwrap(), "space case {n}: ids used");
    }
    for c in arr(&f["tab"]) { same(devicestate::clean_tab(&c["t"]).unwrap_or(Value::Null), &c["expected"], &format!("tab {}", c["t"])) }
    for c in arr(&f["pin"]) { same(devicestate::clean_pin(&c["p"]).unwrap_or(Value::Null), &c["expected"], &format!("pin {}", c["p"])) }
    for c in arr(&f["strings"]) { eqs(&devicestate::stringify(&c["v"]), &c["text"], &format!("stringify {}", c["v"])) }
}

// ── legacy keys and plan ──

#[test]
fn legacykeys_match_js() {
    let f = fixture("legacy-keys");
    for (n, c) in arr(&f["parse"]).iter().enumerate() {
        let keys = c["keys"].as_object().unwrap();
        same(val(&legacykeys::parse(keys)), &c["expected"], &format!("parse case {n}: {}", c["keys"]));
    }
    for (n, c) in arr(&f["build"]).iter().enumerate() {
        let parsed: legacykeys::Parsed = serde_json::from_value(c["parsed"].clone()).unwrap();
        for (which, keep) in [("fresh", false), ("keep", true)] {
            let (used, mut mint) = counter("n");
            let b = legacykeys::build_state(&parsed, &mut mint, keep);
            let want = &c[which];
            same(json!({ "device": b.device, "settings": b.settings, "spaceIds": b.space_ids }), &json!({ "device": want["device"], "settings": want["settings"], "spaceIds": want["spaceIds"] }), &format!("build case {n} {which}"));
            assert_eq!(used.get() as i64, want["used"].as_i64().unwrap(), "build case {n} {which}: ids used");
        }
    }
}

#[test]
fn legacyplan_matches_js() {
    let hash = |t: &str| sha256_hex_str(t);
    let sanitise = |n: &str| clonebio_core::pathrules::sanitise_name(Some(n), "linux", 120);
    for (n, c) in arr(&fixture("legacy-plan")).iter().enumerate() {
        let parsed: legacykeys::Parsed = serde_json::from_value(c["parsed"].clone()).unwrap();
        same(json!(legacyplan::needs_inspection(&parsed)), &c["needs"], &format!("needsInspection case {n}"));
        let insp: HashMap<String, Option<legacyplan::Inspection>> = arr(&c["inspections"]).iter().map(|p| (s(&p[0]).to_string(), serde_json::from_value(p[1].clone()).unwrap())).collect();
        let planned = legacyplan::plan(&parsed, &insp, &legacyplan::PlanCtx { hash: &hash, sanitise: &sanitise });
        same(val(&planned), &c["plan"], &format!("plan case {n}"));
        let hist: Vec<String> = planned.items.iter().filter(|i| i.action == "recover").map(|i| legacyplan::history_text(&i.item, i.reason.unwrap(), "12 Nov 2026")).collect();
        same(json!(hist), &c["history"], &format!("historyText case {n}"));
        let files: HashMap<i64, String> = arr(&c["files"]).iter().map(|p| (p[0].as_i64().unwrap(), s(&p[1]).to_string())).collect();
        let root = if c["recoveredRoot"].is_null() { None } else { Some((s(&c["recoveredRoot"]["rootId"]).to_string(), s(&c["recoveredRoot"]["path"]).to_string())) };
        let (used, mut mint) = counter("b");
        let b = legacyplan::build_state(&parsed, &planned, &files, &mut legacyplan::BuildCtx { mint_id: &mut mint, recovered_root: root });
        let got = json!({ "device": b.device, "settings": b.settings, "recoveries": b.recoveries, "report": b.report, "spaceIds": b.space_ids, "recoveredSpace": b.recovered_space });
        same(got, &c["built"], &format!("buildState case {n}"));
        assert_eq!(used.get() as i64, c["used"].as_i64().unwrap(), "buildState case {n}: ids used");
    }
}

// ── statestore ──

struct Mem { files: Rc<RefCell<HashMap<String, String>>>, calls: Rc<RefCell<Vec<Value>>>, failing: Vec<String> }
impl statestore::Files for Mem {
    fn read(&mut self, name: &str) -> Result<Option<String>, String> { self.calls.borrow_mut().push(json!(["read", name])); Ok(self.files.borrow().get(name).cloned()) }
    fn write(&mut self, name: &str, text: &str) -> Result<(), String> {
        self.calls.borrow_mut().push(json!(["write", name, text]));
        if self.failing.iter().any(|f| f == name) { return Err(format!("disk full: {name}")) }
        self.files.borrow_mut().insert(name.to_string(), text.to_string());
        Ok(())
    }
}

#[test]
fn statestore_matches_js() {
    for (n, c) in arr(&fixture("statestore")).iter().enumerate() {
        let files = Rc::new(RefCell::new(c["init"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), s(v).to_string())).collect::<HashMap<_, _>>()));
        let calls = Rc::new(RefCell::new(vec![]));
        let mem = Mem { files: files.clone(), calls: calls.clone(), failing: arr(&c["failing"]).iter().map(|v| s(v).to_string()).collect() };
        let now = Rc::new(Cell::new(0.0));
        let nowc = now.clone();
        let (_, ids) = counter("sid-");
        let mut st = statestore::StateStore::new(mem, ids, move || nowc.get());
        let run = |op: &str, state: Option<Value>, st: &mut statestore::StateStore<Mem, _, _>| -> Value {
            let r = match op {
                "saveDevice" => st.save_device(state),
                "saveSettings" => st.save_settings(state),
                _ => st.load().map(|l| json!({ "device": l.device, "settings": l.settings, "deviceReadOnly": l.device_read_only, "settingsReadOnly": l.settings_read_only, "freshDevice": l.fresh_device, "freshSettings": l.fresh_settings })),
            };
            match r { Ok(v) => json!({ "ok": v }), Err(e) => json!({ "err": e }) }
        };
        let mut ops: Vec<(String, Option<Value>, f64)> = vec![("load".into(), None, 0.0)];
        for o in arr(&c["ops"]) { ops.push((s(&o["op"]).to_string(), if o["state"].is_null() { None } else { Some(o["state"].clone()) }, o["now"].as_f64().unwrap())) }
        for (k, (op, state, t)) in ops.into_iter().enumerate() {
            now.set(t);
            let res = run(&op, state, &mut st);
            let want = &c["trace"][k];
            let ctx = format!("statestore case {n} step {k} ({op})");
            same(res, &want["result"], &format!("{ctx}: result"));
            same(json!(st.take_problems()), &want["problems"], &format!("{ctx}: problems"));
            same(json!(calls.borrow_mut().drain(..).collect::<Vec<_>>()), &want["calls"], &format!("{ctx}: file calls"));
        }
        let fin: Map<String, Value> = files.borrow().iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        same(Value::Object(fin), &c["final"], &format!("statestore case {n}: files at the end"));
    }
}

// ── sidecar ──

#[test]
fn sidecar_matches_js() {
    let f = fixture("sidecar");
    for (n, c) in arr(&f["canonical"]).iter().enumerate() { eqs(&sidecar::canonical(&c["v"]), &c["expected"], &format!("canonical case {n}: {}", c["v"])) }
    for (n, c) in arr(&f["parse"]).iter().enumerate() { expect(sidecar::parse_strict(s(&c["text"])), &c["expected"], &format!("parseStrict case {n}: {:?}", c["text"])) }
    for (n, c) in arr(&f["validate"]).iter().enumerate() { same(json!(sidecar::validate(&c["record"])), &c["expected"], &format!("validate case {n}: {}", c["record"])) }
    for (n, c) in arr(&f["read"]).iter().enumerate() {
        let text = if c.get("big").is_some() { "x".repeat(sidecar::LIMIT_RECORD + 1) } else { s(&c["text"]).to_string() };
        same(sidecar::read_record(&text, opt_s(&c["kind"])).to_json(), &c["expected"], &format!("readRecord case {n}: {:?}", c["text"]));
    }
    for (n, c) in arr(&f["make"]).iter().enumerate() {
        let (fl, e) = (&c["f"], &c["expected"]);
        same(sidecar::new_attachment(fl), &e["attachment"], &format!("newAttachment {n}"));
        same(sidecar::new_note(fl), &e["note"], &format!("newNote {n}"));
        same(sidecar::new_version(fl), &e["version"], &format!("newVersion {n}"));
        same(sidecar::new_history(fl), &e["history"], &format!("newHistory {n}"));
        same(sidecar::new_run(fl), &e["run"], &format!("newRun {n}"));
        same(sidecar::new_anchor(fl), &e["anchor"], &format!("newAnchor {n}"));
    }
    for c in arr(&f["owner"]) { assert_eq!(sidecar::owner_matches(&c["owner"], &c["who"]), c["expected"].as_bool().unwrap(), "ownerMatches {} {}", c["owner"], c["who"]) }
    for c in arr(&f["names"]) { assert_eq!(sidecar::is_record_name(s(&c["name"])), c["expected"].as_bool().unwrap(), "isRecordName {}", c["name"]) }
    let k = &f["consts"];
    eqs(sidecar::README_TEXT, &k["readme"], "README_TEXT");
    eqs(sidecar::GITIGNORE_TEXT, &k["gitignore"], "GITIGNORE_TEXT");
    eqs(&sidecar::record_rel("note", s(&k["A1"])), &k["rel"], "recordRel");
    eqs(&sidecar::object_rel(s(&k["objSha"])), &k["obj"], "objectRel");
    same(sidecar::sidecar_info(&json!({ "sidecarId": "sid", "created": "c", "space": { "a": 1 } })), &k["info"], "sidecarInfo");
    same(sidecar::sidecar_info(&json!({ "sidecarId": "sid", "created": "c" })), &k["info2"], "sidecarInfo without a space");
    for c in arr(&f["bytes"]) { eqs(&sidecar::bytes_text(c["b"].as_f64().unwrap()), &c["expected"], &format!("bytesText {}", c["b"])) }
    for (n, c) in arr(&f["report"]).iter().enumerate() {
        let live: Option<Vec<String>> = if c["live"].is_null() { None } else { Some(arr(&c["live"]).iter().map(|v| s(v).to_string()).collect()) };
        let is_live = |o: &Value| o.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty() && live.as_ref().unwrap().iter().any(|l| l == id));
        let rep = sidecar::build_report(&c["facts"], live.as_ref().map(|_| &is_live as &dyn Fn(&Value) -> bool));
        same(rep.to_json(), &c["expected"], &format!("report case {n}"));
    }
}

// ── library-store ──

#[test]
fn librarystore_matches_js() {
    let defaults = json!({ "na": 50, "primerConc": 500, "mg": 1.5, "dntp": 0.2 }).as_object().unwrap().clone();
    for (n, c) in arr(&fixture("librarystore")).iter().enumerate() {
        let mut l = librarystore::LibraryStore::new();
        let i = &c["init"];
        if c["doInit"].as_bool().unwrap() {
            let st = i["state"].as_bool().unwrap();
            l.init(i["hasStore"].as_bool().unwrap(), i["hasSync"].as_bool().unwrap(), st.then(|| c["device"].clone()), st.then(|| c["settings"].clone()));
        }
        let (ro_d, ro_s) = (c["ro"]["device"].as_bool().unwrap(), c["ro"]["settings"].as_bool().unwrap());
        let fail = c["failSync"].as_bool().unwrap();
        let mut t = Fake::default();
        for (k, op) in arr(&c["ops"]).iter().enumerate() {
            t.log.clear();
            let mut saves: Vec<Value> = vec![];
            let mut syncs: Vec<Value> = vec![];
            let mut ret = Value::Null;
            let (key, v) = (op["k"].as_str().unwrap_or(""), op["v"].clone());
            let jobs = |js: Vec<librarystore::Job>, saves: &mut Vec<Value>| for j in js { saves.push(match j { librarystore::Job::SaveSettings(s) => json!(["saveSettings", s]), librarystore::Job::SaveDevice(s) => json!(["saveDevice", s]) }) };
            match s(&op["op"]) {
                "setSetting" => l.set_setting(key, v, &mut t),
                "getSetting" => ret = l.get_setting(key, v),
                "setConditions" => l.set_conditions(v.as_object().unwrap(), &mut t),
                "getConditions" => ret = Value::Object(l.get_conditions(&defaults)),
                "setCellcount" => l.set_cellcount(v, &mut t),
                "getCellcount" => ret = l.get_cellcount().unwrap_or(Value::Null),
                "localSet" => l.local_set(key, v, &mut t),
                "localGet" => ret = l.local_get(key, v),
                "touchDevice" => l.touch_device(&mut t),
                "touchSettings" => l.touch_settings(&mut t),
                "flush" => jobs(l.flush(&mut t), &mut saves),
                "flushSync" => { let mut sync = |name: &str, text: &str| { syncs.push(json!([name, text])); if fail { Err("nope".to_string()) } else { Ok(()) } }; l.flush_sync(&mut t, ro_d, ro_s, &mut sync) }
                _ => if let Some(id) = t.last() { t.active.retain(|x| *x != id); jobs(l.flush(&mut t), &mut saves) },
            }
            let want = &c["trace"][k];
            let ctx = format!("librarystore case {n} op {k} ({})", op["op"]);
            same(ret, &want["ret"], &format!("{ctx}: value"));
            same(json!(t.log), &want["timers"], &format!("{ctx}: timers"));
            same(json!(saves), &want["saves"], &format!("{ctx}: saves"));
            same(json!(syncs), &want["syncs"], &format!("{ctx}: sync writes"));
            assert_eq!(l.change_count() as i64, want["changed"].as_i64().unwrap(), "{ctx}: change events");
        }
        let (d, st) = (l.device().cloned().unwrap_or_else(|| c["device"].clone()), l.settings().cloned().unwrap_or_else(|| c["settings"].clone()));
        same(json!({ "device": d, "settings": st }), &c["final"], &format!("librarystore case {n}: final state"));
    }
}
