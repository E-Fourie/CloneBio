//! The document-model modules must give exactly what the JavaScript gives: edit, oplog, idpatch, docdiff, records, rows,
//! find, orfs, featuredetect, clip, transfer, session, provenance. Fixtures come from
//! `d415f88:scripts/parity/docmodel.js` (run by `node d415f88:scripts/rust-parity-gen.js`).
//!
//! JSON compares exactly, except that a whole number written as a float (`2.0`) equals the integer (`2`): JS has one number type.
mod common;

use clonebio_core::dna::Range;
use clonebio_core::edit::{self, Document, Feature};
use clonebio_core::{clip, docdiff, featuredetect as fd, find, idpatch, oplog, orfs, provenance, records, rows, session, transfer};
use serde::Serialize;
use serde_json::{json, Map, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/parity-docmodel-{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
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
fn cut(v: &Value) -> String { let s = v.to_string(); if s.len() > 1500 { format!("{}...", &s[..1500]) } else { s } }
fn doc(v: &Value) -> Document { serde_json::from_value(v.clone()).unwrap() }
fn arr(v: &Value) -> &Vec<Value> { v.as_array().unwrap() }
fn s(v: &Value) -> &str { v.as_str().unwrap() }
fn i(v: &Value) -> i64 { v.as_i64().unwrap() }
fn opt_f(v: &Value, k: &str) -> Option<f64> { v.get(k).and_then(Value::as_f64) }
/// `{ ok }` or `{ err }` from the JS against what Rust gave.
fn expect<T: Serialize>(got: Result<T, String>, want: &Value, ctx: &str) {
    match (got, want.get("ok"), want.get("err")) {
        (Ok(g), Some(ok), _) => same(val(&g), ok, ctx),
        (Err(e), _, Some(err)) => assert_eq!(&e, s(err), "{ctx}"),
        (Ok(g), _, Some(err)) => panic!("{ctx}: JS failed with {err}, Rust gave {}", cut(&val(&g))),
        (Err(e), Some(_), _) => panic!("{ctx}: Rust failed with {e}"),
        _ => panic!("{ctx}: bad fixture"),
    }
}

// ── edit ──

#[test]
fn edit_matches_js() {
    let f = fixture("edit");
    for (n, c) in arr(&f["replace"]).iter().enumerate() {
        expect(edit::replace_range(&doc(&c["doc"]), i(&c["from"]), i(&c["to"]), s(&c["text"])), &c["expected"], &format!("replace case {n}: {}..{} {:?}", c["from"], c["to"], c["text"]));
    }
    for (n, c) in arr(&f["check"]).iter().enumerate() {
        let d = Document { molecule: Some(s(&c["molecule"]).into()), ..Default::default() };
        same(val(&edit::check_insert(&d, s(&c["raw"]))), &c["expected"], &format!("check {n}"));
    }
    for c in arr(&f["map"]) {
        let a: Vec<i64> = arr(c).iter().map(i).collect();
        assert_eq!(edit::map_start(a[0], a[1], a[2], a[3]), a[4], "{a:?}");
        assert_eq!(edit::map_end(a[0], a[1], a[2], a[3]), a[5], "{a:?}");
    }
}

// ── oplog ──

fn clock() -> Box<dyn FnMut() -> i64> { let mut t = 1000; Box::new(move || { t += 7; t }) }
fn omap(v: &Value) -> oplog::Doc { v.as_object().unwrap().clone() }
fn limit(v: &Value) -> Option<usize> { v.get("limit").and_then(Value::as_u64).map(|x| x as usize) }
fn try_summary(h: &mut oplog::History) -> Result<Value, String> {
    Ok(json!({
        "events": h.events(), "ops": h.ops(), "snapshot": h.snapshot(), "list": h.list()?, "archive": h.archive(), "verify": h.verify(),
        "canUndo": h.can_undo(), "canRedo": h.can_redo(), "current": h.current()?,
    }))
}
fn summary(h: &mut oplog::History) -> Value { try_summary(h).unwrap_or_else(|e| panic!("summary: {e}")) }

#[test]
fn oplog_scenarios_match_js() {
    let f = fixture("oplog");
    for (n, sc) in arr(&f["scenarios"]).iter().enumerate() {
        let mut h = oplog::History::new(omap(&sc["doc"]), sc.get("selection").cloned().unwrap_or(Value::Null), limit(sc), clock());
        for (k, st) in arr(&sc["steps"]).iter().enumerate() {
            let ctx = format!("scenario {n} step {k} ({})", st["op"]);
            match s(&st["op"]) {
                "commit" => h.commit(&omap(&st["next"]), st.get("sel").cloned(), st.get("before").cloned(), st.get("label").and_then(Value::as_str)).unwrap(),
                "undo" => same(json!(h.undo().unwrap()), &st["res"], &ctx),
                "redo" => same(json!(h.redo().unwrap()), &st["res"], &ctx),
                "goto" => same(json!(h.goto(i(&st["i"])).unwrap()), &st["res"], &ctx),
                "dropCache" => h.drop_cache(),
                _ => same(summary(&mut h), &st["res"], &ctx),
            }
        }
        same(summary(&mut h), &sc["final"], &format!("scenario {n} final"));
        let snap = &sc["final"]["snapshot"];
        let mut h2 = oplog::History::new(omap(&sc["doc"]), sc.get("selection").cloned().unwrap_or(Value::Null), limit(sc), clock());
        let loaded = h2.load(&snap["ops"], &snap["at"]).and_then(|_| try_summary(&mut h2));
        expect(loaded, &sc["load"], &format!("scenario {n} load"));
    }
}

#[test]
fn oplog_restore_matches_js() {
    let f = fixture("oplog");
    for (n, c) in arr(&f["restores"]).iter().enumerate() {
        let got = oplog::restore(&omap(&c["current"]), &c["saved"], c.get("selection").cloned().unwrap_or(Value::Null), limit(c), clock()).and_then(|mut h| try_summary(&mut h));
        expect(got, &c["expected"], &format!("restore {n} ({})", c["label"]));
    }
    for c in arr(&f["loadErrors"]) {
        let mut h = oplog::History::new(omap(&c["doc"]), Value::Null, None, clock());
        let label = s(&c["label"]);
        let got: Result<Value, String> = match label {
            "not an array" => h.load(&json!("x"), &json!(0)).map(|_| Value::Null),
            "at not an integer" => h.load(&json!([]), &json!(1.5)).map(|_| Value::Null),
            "at too large" => h.load(&json!([]), &json!(1)).map(|_| Value::Null),
            "after an edit" => { let mut d = omap(&c["doc"]); d.insert("name".into(), json!("q")); h.commit(&d, None, None, Some("x")).unwrap(); h.load(&json!([]), &json!(0)).map(|_| Value::Null) }
            _ => h.load(&json!([]), &json!(0)).and_then(|_| try_summary(&mut h)),
        };
        expect(got, &c["expected"], label);
    }
}

#[test]
fn oplog_patches_match_js() {
    let f = fixture("oplog");
    for (n, c) in arr(&f["patches"]).iter().enumerate() {
        let (a, b, un) = (omap(&c["a"]), omap(&c["b"]), omap(&c["unrelated"]));
        let p = oplog::make_patch(&a, &b);
        same(val(&p), &c["patch"], &format!("patch {n}"));
        assert_eq!(oplog::kind_of(&p), s(&c["kind"]), "kind {n}");
        same(val(&oplog::invert(&p)), &c["inverted"], &format!("invert {n}"));
        let wrap = |r: Result<oplog::Doc, String>| r;
        expect(wrap(oplog::apply_patch(&a, &p, false, false)), &c["forwards"], &format!("forwards {n}"));
        expect(wrap(oplog::apply_patch(&b, &p, true, false)), &c["backwards"], &format!("backwards {n}"));
        expect(wrap(oplog::apply_patch(&un, &p, false, false)), &c["wrong"], &format!("wrong {n}"));
        expect(wrap(oplog::apply_patch(&a, &p, false, true)), &c["headerFree"], &format!("headerFree {n}"));
        expect(wrap(oplog::apply_patch(&b, &p, true, true)), &c["headerFreeBack"], &format!("headerFreeBack {n}"));
    }
    for c in arr(&f["equal"]) {
        assert_eq!(oplog::deep_equal(&c["a"], &c["b"]), c["eq"].as_bool().unwrap(), "{} vs {}", c["a"], c["b"]);
    }
}

// ── docdiff ──

#[test]
fn docdiff_matches_js() {
    let f = fixture("docdiff");
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let max = c["opts"].get("maxText").and_then(Value::as_u64).map(|x| x as usize);
        same(val(&docdiff::diff(&doc(&c["a"]), &doc(&c["b"]), max)), &c["expected"]["ok"], &format!("diff {n}"));
    }
    for (n, c) in arr(&f["seqCases"]).iter().enumerate() {
        let r = docdiff::seq_edits(s(&c["a"]), s(&c["b"]));
        let mut want = json!({ "edits": r.edits, "truncated": r.truncated });
        if r.coarse { want["coarse"] = json!(true) }
        same(want, &c["expected"], &format!("seqEdits {n}"));
    }
    for c in arr(&f["mapPos"]) {
        let edits: Vec<docdiff::SeqEdit> = arr(&c["edits"]).iter().map(|e| docdiff::SeqEdit { at: i(&e["at"]) as usize, del: s(&e["del"]).into(), ins: s(&e["ins"]).into() }).collect();
        assert_eq!(docdiff::map_pos(i(&c["p"]), false, &edits), i(&c["start"]));
        assert_eq!(docdiff::map_pos(i(&c["p"]), true, &edits), i(&c["end"]));
    }
}

// ── records ──

#[test]
fn records_match_js() {
    let f = fixture("records");
    for c in arr(&f["scan"]) { same(val(&records::scan(s(&c["text"]))), &c["expected"], &format!("scan {}", c["name"])) }
    for (n, c) in arr(&f["reads"]).iter().enumerate() {
        let e = &c["entry"];
        let entry = records::Record { index: i(&e["index"]) as usize, name: s(&e["name"]).into(), length: e["length"].as_number().unwrap().clone(), start: i(&e["start"]) as usize, end: i(&e["end"]) as usize };
        let file = c.get("fileName").and_then(Value::as_str);
        expect(records::read(s(&c["text"]), &entry, file), &c["expected"], &format!("read {n}"));
    }
    for (n, c) in arr(&f["windows"]).iter().enumerate() { expect(records::window_of(&doc(&c["doc"]), i(&c["from"]), i(&c["to"])), &c["expected"], &format!("window {n}")) }
    for c in arr(&f["lists"]) { expect(records::window_list(i(&c["length"]), i(&c["size"])), &c["expected"], &format!("list {c}")) }
}

// ── rows ──

fn sizes(v: &Value) -> Option<rows::Sizes> {
    if v.is_null() { return None }
    let d = rows::Sizes::default();
    Some(rows::Sizes { base: opt_f(v, "base").unwrap_or(d.base), comp: opt_f(v, "comp").unwrap_or(d.comp), feature_lane: opt_f(v, "featureLane").unwrap_or(d.feature_lane), trans_lane: opt_f(v, "transLane").unwrap_or(d.trans_lane), gap: opt_f(v, "gap").unwrap_or(d.gap) })
}

#[test]
fn rows_match_js() {
    let f = fixture("rows");
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let o = &c["opts"];
        let opts = rows::Opts { per_row: opt_f(o, "perRow").unwrap(), group: opt_f(o, "group").unwrap(), translations: o["translations"].as_bool().unwrap(), complement: o["complement"].as_bool().unwrap(), max_lanes: i(&o["maxLanes"]) as usize };
        let d = doc(&c["doc"]);
        let m = rows::build_model(&d, Some(opts));
        let want = &c["model"];
        same(json!({ "n": m.n, "perRow": m.per_row, "group": m.group, "rowCount": m.row_count, "featureLanes": m.feature_lanes, "translationLanes": m.translation_lanes, "translations": m.translations, "complement": m.complement }), want, &format!("model {n}"));
        for (k, r) in arr(&c["rows"]).iter().enumerate() { same(val(&m.row(k as i64).unwrap()), r, &format!("case {n} row {k}")) }
        for (k, b) in [(0, -1i64), (1, m.row_count)] { expect(m.row(b), &c["bad"][k], &format!("bad row {b}")) }
        let sz = sizes(&c["sizes"]);
        let h = rows::heights(&m, sz);
        same(val(&h), &c["heights"], &format!("heights {n}"));
        for sc in arr(&c["scrolls"]) { same(val(&rows::window_rows(&h.tops, sc["top"].as_f64().unwrap(), sc["view"].as_f64().unwrap(), sc.get("over").and_then(Value::as_i64))), &sc["res"], &format!("scroll {n} {sc}")) }
        same(val(&rows::pages(&m, sz, c["page"].as_f64().unwrap())), &c["pages"], &format!("pages {n}"));
        for (k, ff) in d.features.iter().enumerate() { same(val(&rows::codons_of(&d.seq, ff)), &c["codons"][k]["ok"], &format!("codons {n} feature {k}")) }
    }
    for c in arr(&f["clamp"]) {
        let v = match &c["v"] { Value::String(t) => match t.as_str() { "Infinity" => f64::INFINITY, "-Infinity" => f64::NEG_INFINITY, _ => f64::NAN }, x => x.as_f64().unwrap() };
        assert_eq!(rows::clamp_per_row(v), c["expected"].as_f64().unwrap(), "clamp {}", c["v"]);
    }
    for c in arr(&f["windowRows"]) {
        let tops: Vec<f64> = arr(&c["tops"]).iter().map(|x| x.as_f64().unwrap()).collect();
        same(val(&rows::window_rows(&tops, c["top"].as_f64().unwrap(), c["view"].as_f64().unwrap(), c.get("over").and_then(Value::as_i64))), &c["expected"], &format!("windowRows {c}"));
    }
}

// ── find ──

#[test]
fn find_matches_js() {
    let f = fixture("find");
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let o = &c["opts"];
        let opts = find::FindOpts { both_strands: o.get("bothStrands").and_then(Value::as_bool).unwrap_or(true), mismatches: opt_f(o, "mismatches").unwrap_or(0.0) };
        same(val(&find::find_all(&doc(&c["doc"]), s(&c["query"]), Some(opts))), &c["expected"], &format!("find {n}: {}", c["query"]));
    }
    for c in arr(&f["clean"]) { assert_eq!(find::clean_query(c["molecule"].as_str(), s(&c["raw"])), s(&c["expected"]), "clean {}", c["raw"]) }
}

// ── orfs ──

#[test]
fn orfs_match_js() {
    let f = fixture("orfs");
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let o = &c["opts"];
        let mut opts = orfs::OrfOpts::default();
        if let Some(m) = o.get("minCodons").and_then(Value::as_u64) { opts.min_codons = m as usize }
        if let Some(st) = o.get("starts") { opts.starts = st.as_array().map(|a| a.iter().map(|x| s(x).to_string()).collect()) }
        if let Some(st) = o.get("strands") { opts.strands = arr(st).iter().map(i).collect() }
        opts.circular = o.get("circular").and_then(Value::as_bool).unwrap_or(false);
        same(val(&orfs::find_orfs(s(&c["seq"]), &opts)), &c["expected"], &format!("orfs {n}"));
    }
}

// ── featuredetect ──

fn library(v: &Value) -> Vec<fd::LibraryEntry> { serde_json::from_value(v.clone()).unwrap() }

#[test]
fn feature_tables_match_the_js_data() {
    let dir = env!("CARGO_MANIFEST_DIR");
    for (name, got) in [("feature-library", val(&fd::feature_library())), ("protein-features", val(&fd::protein_features())), ("protein-tags", val(&fd::protein_tags()))] {
        let want: Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/data/{name}.json")).unwrap()).unwrap();
        same(got, &want, name);
    }
}

#[test]
fn featuredetect_matches_js() {
    let f = fixture("featuredetect");
    for (n, c) in arr(&f["detect"]).iter().enumerate() {
        let lib = if c["library"].is_null() { fd::feature_library().to_vec() } else { library(&c["library"]) };
        same(val(&fd::detect(&doc(&c["doc"]), &lib, opt_f(&c["opts"], "minIdentity"))), &c["expected"], &format!("detect {n}"));
    }
    for (n, c) in arr(&f["proteins"]).iter().enumerate() {
        let lib: Vec<fd::ProteinEntry> = if c["proteins"].is_null() { fd::protein_features().to_vec() } else { serde_json::from_value(c["proteins"].clone()).unwrap() };
        same(val(&fd::detect_proteins(&doc(&c["doc"]), &lib, opt_f(&c["opts"], "minIdentity"), opt_f(&c["opts"], "minCoverage"))), &c["expected"], &format!("proteins {n}"));
    }
    for (n, c) in arr(&f["tags"]).iter().enumerate() {
        let tags: Vec<fd::TagEntry> = if c["tags"].is_null() { fd::protein_tags().to_vec() } else { serde_json::from_value(c["tags"].clone()).unwrap() };
        same(val(&fd::detect_tags(&doc(&c["doc"]), &tags)), &c["expected"], &format!("tags {n}"));
    }
    for (n, c) in arr(&f["learn"]).iter().enumerate() {
        let docs: Vec<Document> = arr(&c["docs"]).iter().map(doc).collect();
        let ml = c["opts"].get("minLength").and_then(Value::as_u64).map(|x| x as usize);
        let xl = c["opts"].get("maxLength").and_then(Value::as_u64).map(|x| x as usize);
        same(val(&fd::learn(&docs, ml, xl)), &c["expected"], &format!("learn {n}"));
    }
    for c in arr(&f["merges"]) { same(val(&fd::merge(&library(&c["a"]), &library(&c["b"]))), &c["expected"], "merge") }
    for (n, c) in arr(&f["approx"]).iter().enumerate() {
        let got: Vec<Value> = fd::approximate(s(&c["text"]), s(&c["pattern"]), i(&c["maxMis"]) as usize).into_iter().map(|(a, b)| json!([a, b])).collect();
        same(Value::Array(got), &c["expected"], &format!("approximate {n}"));
    }
}

// ── clip ──

#[test]
fn clip_matches_js() {
    let f = fixture("clip");
    assert_eq!(clip::MIME, s(&f["mime"]));
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let got = clip::extract(&doc(&c["doc"]), Range { from: i(&c["from"]), to: i(&c["to"]) }, c["reverse"].as_bool().unwrap());
        same(val(&got), &c["expected"], &format!("extract {n}: {}..{} reverse {}", c["from"], c["to"], c["reverse"]));
    }
    for (n, c) in arr(&f["places"]).iter().enumerate() {
        let feats: Vec<Feature> = serde_json::from_value(c["features"].clone()).unwrap();
        same(val(&clip::place(&feats, i(&c["offset"]))), &c["expected"], &format!("place {n}"));
    }
}

// ── transfer ──

#[test]
fn transfer_matches_js() {
    let f = fixture("transfer");
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let mut o = transfer::TransferOpts::default();
        let q = &c["opts"];
        if let Some(x) = opt_f(q, "minIdentity") { o.min_identity = x }
        if let Some(x) = opt_f(q, "maxGapShare") { o.max_gap_share = x }
        if let Some(x) = opt_f(q, "minCoverage") { o.min_coverage = x }
        if let Some(x) = q.get("mode").and_then(Value::as_str) { o.mode = x.into() }
        let got = transfer::transfer(&doc(&c["source"]), &doc(&c["target"]), Some(&o));
        expect(got.clone(), &c["expected"], &format!("transfer {n}"));
        if let Ok(r) = got {
            let targets: Vec<Value> = r.features.iter().filter_map(|e| e.target.as_ref().map(val)).collect();
            same(val(&transfer::features_to_add(&r, None)), &Value::Array(targets.clone()), "featuresToAdd all");
            if let Some(k) = r.features.iter().position(|e| e.target.is_some()) {
                same(val(&transfer::features_to_add(&r, Some(&[k]))), &json!([targets[0]]), "featuresToAdd picked");
            }
            assert!(transfer::features_to_add(&r, Some(&[])).is_empty());
        }
    }
    for c in arr(&f["cols"]) { same(json!(transfer::columns(s(&c["a"]), s(&c["b"]))), &c["expected"], "columns") }
}

// ── session ──

#[test]
fn session_matches_js() {
    let f = fixture("session");
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let items = arr(&c["items"]).clone();
        let extra: Option<Map<String, Value>> = c.get("extra").map(|e| e.as_object().unwrap().clone());
        let packed = session::pack(&items, c.get("cap").and_then(Value::as_f64), extra.as_ref());
        same(val(&packed), &c["packed"], &format!("pack {n}"));
        let text = session::serialise(&items, &packed, i(&c["active"]), extra.as_ref());
        // key order inside items is kept (the maps keep insertion order), so the text is the same
        let (a, b): (Value, Value) = (serde_json::from_str(&text).unwrap(), serde_json::from_str(s(&c["serialised"])).unwrap());
        same(a, &b, &format!("serialise {n}"));
        assert_eq!(text.encode_utf16().count(), s(&c["serialised"]).encode_utf16().count(), "serialise length {n}");
        assert_eq!(session::warning(&packed.dropped), s(&c["warning"]), "warning {n}");
    }
    for c in arr(&f["warnings"]) { assert_eq!(session::only_copy(&c["it"]), c["onlyCopy"].as_bool().unwrap(), "{}", c["it"]) }
    for c in arr(&f["dropped"]) {
        let d: Vec<session::Dropped> = arr(&c["dropped"]).iter().map(|x| session::Dropped { index: 0, name: x["name"].clone(), size: 0, only_copy: x["onlyCopy"].as_bool().unwrap() }).collect();
        assert_eq!(session::warning(&d), s(&c["expected"]));
    }
}

// ── provenance ──

#[test]
fn provenance_matches_js() {
    let f = fixture("provenance");
    let methods: Vec<&str> = arr(&f["methods"]).iter().map(s).collect();
    assert_eq!(methods, provenance::METHODS.to_vec());
    for t in arr(&f["tools"]) { assert_eq!(provenance::tool_for(s(&t[0])), Some(s(&t[1]))) }
    assert_eq!(provenance::tool_for("zzz"), None);
    for c in arr(&f["fingerprints"]) {
        let d = doc(&c["doc"]);
        assert_eq!(provenance::fingerprint(&d), s(&c["fingerprint"]));
        for (k, role) in arr(&c["roles"]).iter().enumerate() { same(provenance::input_ref(&d, role.as_str()), &c["refs"][k], "inputRef") }
        // the sha-256 itself is checked against the platform's by the JS tests; here it must match the JS value (above)
    }
    for (n, c) in arr(&f["runs"]).iter().enumerate() {
        let sp = &c["spec"];
        let docs: Vec<Document> = arr(&sp["inputs"]).iter().map(|x| doc(&x["doc"])).collect();
        let inputs: Vec<provenance::SpecInput> = arr(&sp["inputs"]).iter().zip(&docs).map(|(x, d)| provenance::SpecInput { role: x.get("role").and_then(Value::as_str), doc: d }).collect();
        let settings = sp.get("settings").cloned().unwrap_or(Value::Null);
        let got = provenance::make_run(s(&sp["method"]), &inputs, &settings, c.get("version").and_then(Value::as_str));
        expect(got, &c["expected"], &format!("makeRun {n} {}", sp["method"]));
    }
    for (n, c) in arr(&f["replays"]).iter().enumerate() {
        let docs: Vec<Document> = arr(&c["docs"]).iter().map(doc).collect();
        let version = c["env"].get("version").and_then(Value::as_str);
        same(val(&provenance::replay(&c["run"], &docs, version)), &c["expected"], &format!("replay {n} ({})", c["label"]));
    }
    for c in arr(&f["describes"]) { assert_eq!(provenance::describe(&c["run"]), s(&c["expected"]), "describe {}", c["run"]) }
}

// ── idpatch ──

fn latin1(t: &str) -> Vec<u8> { t.chars().map(|c| c as u32 as u8).collect() }

#[test]
fn idpatch_matches_js() {
    let f = fixture("idpatch");
    let inputs: Vec<Vec<u8>> = arr(&f["inputs"]).iter().map(|x| latin1(s(&x["bytes"]))).collect();
    for (n, c) in arr(&f["cases"]).iter().enumerate() {
        let w = &c["want"];
        let want = idpatch::Want {
            id: w.get("id").and_then(Value::as_str).unwrap_or("").into(), parent: w.get("parent").and_then(Value::as_str).map(String::from),
            history: w.get("history").map(|h| arr(h).iter().map(|x| idpatch::HistoryLine { at: s(&x["at"]).into(), label: s(&x["label"]).into() }).collect()).unwrap_or_default(),
        };
        let got = idpatch::patch_record_text(&inputs[i(&c["input"]) as usize], &want);
        let label = format!("idpatch {n} ({})", f["inputs"][i(&c["input"]) as usize]["label"]);
        match &c["expected"] {
            Value::Null => assert!(got.is_none(), "{label}: JS gave null"),
            Value::String(t) => assert_eq!(got.as_deref(), Some(latin1(t).as_slice()), "{label}"),
            e => panic!("{label}: JS threw {e}"),
        }
    }
}
